//! The loopback listener EVE SSO redirects the browser to after login.

use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

use crate::LoginError;
use crate::http;

/// How long one connection may take to send its request. Browsers open
/// speculative connections that never send anything; each is served on its
/// own task, so they can't hold up the real callback.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

const DONE_PAGE: &str = "<!doctype html><meta charset=utf-8><title>Polarized</title>\
<p>Logged in. You can close this tab and go back to Polarized.</p>";
const FAILED_PAGE: &str = "<!doctype html><meta charset=utf-8><title>Polarized</title>\
<p>The login didn't complete. Go back to Polarized and try again.</p>";
const OLDER_LOGIN_PAGE: &str = "<!doctype html><meta charset=utf-8><title>Polarized</title>\
<p>This tab is from an older login. You can close it.</p>";

/// Bound to `localhost:<port>` (IPv4, and IPv6 where available) until
/// dropped.
pub(crate) struct Listener {
    port: u16,
    v4: TcpListener,
    v6: Option<TcpListener>,
}

impl Listener {
    /// Binds the callback port. A port another program holds is
    /// [`LoginError::PortInUse`]; there's no fallback port, because EVE SSO
    /// only redirects to the one registered callback URL.
    ///
    /// Port 0, for tests, takes any port that is free.
    pub async fn bind(port: u16) -> Result<Self, LoginError> {
        let mut tries = if port == 0 { 20 } else { 1 };
        loop {
            tries -= 1;
            match Self::bind_both(port).await {
                // Free on IPv4, but another program has it on IPv6.
                Err(LoginError::PortInUse { .. }) if tries > 0 => {}
                bound => return bound,
            }
        }
    }

    async fn bind_both(port: u16) -> Result<Self, LoginError> {
        let v4 = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
            .await
            .map_err(|e| bind_error(port, e))?;
        let port = v4.local_addr().map_err(LoginError::Listen)?.port();
        // `localhost` may resolve to ::1 first. Take it too so nothing else
        // can, but carry on without it where the OS has no IPv6.
        let v6 = match TcpListener::bind(SocketAddr::from((Ipv6Addr::LOCALHOST, port))).await {
            Ok(l) => Some(l),
            Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
                return Err(LoginError::PortInUse { port });
            }
            Err(_) => None,
        };
        Ok(Self { port, v4, v6 })
    }

    /// The redirect URI to register and send: `http://localhost:<port>/callback`.
    pub fn redirect_uri(&self) -> String {
        format!("http://localhost:{}/callback", self.port)
    }

    /// Waits up to `timeout` for the browser to arrive at `/callback` with
    /// this login's `state`, and returns the authorization code.
    ///
    /// A callback with another (or no) `state` is from an older login (a
    /// leftover tab, say): it gets a page saying so and the wait goes on. If the wait
    /// times out after one, the error is [`LoginError::StateMismatch`]
    /// rather than [`LoginError::TimedOut`], as a clue.
    ///
    /// Meanwhile each text from `pasted`, if given, is taken as the
    /// redirect URL pasted by a user whose browser couldn't load it
    /// ([`pasted_code`]): the first one ends the wait, with its code or why
    /// it has none. `pasted` closing just stops it being read.
    pub async fn wait_for_code(
        self,
        state: &str,
        timeout: Duration,
        mut pasted: Option<&mut mpsc::Receiver<String>>,
    ) -> Result<String, LoginError> {
        let state: Arc<str> = state.into();
        let (tx, mut rx) = mpsc::channel(4);
        let deadline = tokio::time::sleep(timeout);
        tokio::pin!(deadline);
        let mut saw_older_login = false;
        loop {
            let accepted = tokio::select! {
                () = &mut deadline => {
                    return Err(if saw_older_login {
                        LoginError::StateMismatch
                    } else {
                        LoginError::TimedOut
                    });
                }
                outcome = rx.recv() => {
                    match outcome.expect("this loop holds a sender") {
                        Err(LoginError::StateMismatch) => {
                            saw_older_login = true;
                            continue;
                        }
                        outcome => return outcome,
                    }
                }
                text = recv(&mut pasted) => match text {
                    Some(text) if text.trim().is_empty() => continue,
                    Some(text) => return pasted_code(&text, &state),
                    None => {
                        pasted = None;
                        continue;
                    }
                },
                accepted = self.v4.accept() => accepted,
                accepted = accept(&self.v6) => accepted,
            };
            let Ok((stream, _)) = accepted else { continue };
            let (tx, state) = (tx.clone(), state.clone());
            tokio::spawn(async move {
                if let Ok(Some(outcome)) =
                    tokio::time::timeout(REQUEST_TIMEOUT, serve(stream, &state)).await
                {
                    let _ = tx.send(outcome).await;
                }
            });
        }
    }
}

/// The next pasted text; never, with nothing to read.
async fn recv(pasted: &mut Option<&mut mpsc::Receiver<String>>) -> Option<String> {
    match pasted {
        Some(rx) => rx.recv().await,
        None => std::future::pending().await,
    }
}

async fn accept(listener: &Option<TcpListener>) -> io::Result<(TcpStream, SocketAddr)> {
    match listener {
        Some(l) => l.accept().await,
        None => std::future::pending().await,
    }
}

/// Serves one connection. `None` if it wasn't the callback; a callback with
/// the wrong `state` is [`LoginError::StateMismatch`].
async fn serve(mut stream: TcpStream, state: &str) -> Option<Result<String, LoginError>> {
    let request = http::read_request(&mut stream).await.ok()?;
    if request.method != "GET" || request.path() != "/callback" {
        let _ = http::respond(&mut stream, "404 Not Found", "text/plain", "not found").await;
        return None;
    }
    let outcome = outcome(&request.query(), state);
    let (status, page) = match outcome {
        Ok(_) => ("200 OK", DONE_PAGE),
        Err(LoginError::StateMismatch) => ("400 Bad Request", OLDER_LOGIN_PAGE),
        Err(_) => ("400 Bad Request", FAILED_PAGE),
    };
    let _ = http::respond(&mut stream, status, "text/html; charset=utf-8", page).await;
    Some(outcome)
}

/// What a callback's query says: the authorization code, or why there is
/// none. Another (or no) `state` than `state` is
/// [`LoginError::StateMismatch`].
fn outcome(query: &[(String, String)], state: &str) -> Result<String, LoginError> {
    let param = |name: &str| {
        query
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    };
    if param("state").as_deref() != Some(state) {
        Err(LoginError::StateMismatch)
    } else if let Some(error) = param("error") {
        Err(LoginError::Denied(
            param("error_description").unwrap_or(error),
        ))
    } else if let Some(code) = param("code") {
        Ok(code)
    } else {
        Err(LoginError::Denied(
            "EVE SSO sent no authorization code".into(),
        ))
    }
}

/// The authorization code in a redirect URL the user pasted, after their
/// browser failed to load it. One from another login (its `state` isn't
/// `state`) is [`LoginError::PastedStateMismatch`]; text that isn't a
/// redirect URL is [`LoginError::NotARedirect`].
pub(crate) fn pasted_code(text: &str, state: &str) -> Result<String, LoginError> {
    let url = url::Url::parse(text.trim()).map_err(|_| LoginError::NotARedirect)?;
    let query: Vec<(String, String)> = url.query_pairs().into_owned().collect();
    if !query.iter().any(|(k, _)| k == "state") {
        return Err(LoginError::NotARedirect);
    }
    outcome(&query, state).map_err(|e| match e {
        LoginError::StateMismatch => LoginError::PastedStateMismatch,
        e => e,
    })
}

fn bind_error(port: u16, e: io::Error) -> LoginError {
    if e.kind() == io::ErrorKind::AddrInUse {
        LoginError::PortInUse { port }
    } else {
        LoginError::Listen(e)
    }
}
