//! The control socket: how the subcommands reach the installation while
//! `run` holds its data directory.
//!
//! `run` listens on `<data_dir>/control.sock`, a Unix socket only its user
//! (and root) can open. A client connects, writes one request and closes
//! its side; `run` answers with `ok` or `error` on the first line, then the
//! text to print, and closes. One request per connection.

use std::io;
use std::path::{Path, PathBuf};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

pub use crate::command::Request;

/// The socket's file name in the data directory.
pub const SOCKET: &str = "control.sock";

/// The largest request `run` reads: an invite is well under this.
pub const MAX_REQUEST: u64 = 64 * 1024;

/// The control socket of the installation in `data_dir`.
pub fn socket_path(data_dir: &Path) -> PathBuf {
    data_dir.join(SOCKET)
}

/// The running process's answer to a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// Whether the request succeeded.
    pub ok: bool,
    /// What to print: on stdout if `ok`, else on stderr.
    pub text: String,
}

/// Sends `request` to the `run` process on `data_dir`. Fails with
/// [`io::ErrorKind::NotFound`] or [`io::ErrorKind::ConnectionRefused`] when
/// none is running.
pub async fn send(data_dir: &Path, request: &Request) -> io::Result<Reply> {
    let mut stream = UnixStream::connect(socket_path(data_dir)).await?;
    stream.write_all(encode(request).as_bytes()).await?;
    stream.shutdown().await?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await?;
    let (status, text) = answer.split_once('\n').unwrap_or((&answer, ""));
    match status {
        "ok" => Ok(Reply {
            ok: true,
            text: text.to_owned(),
        }),
        "error" => Ok(Reply {
            ok: false,
            text: text.to_owned(),
        }),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the running polarized-headless gave an answer this version doesn't understand",
        )),
    }
}

/// A request as sent: the subcommand on the first line, each argument on
/// a line of its own after it.
pub fn encode(request: &Request) -> String {
    let lines: Vec<String> = match request {
        Request::Join { invite, character } => {
            let mut lines = vec!["join".to_owned(), invite.clone()];
            lines.extend(character.clone());
            lines
        }
        Request::Leave(map) => vec!["leave".to_owned(), map.clone()],
        Request::List => vec!["list".to_owned()],
        Request::Invite(map) => vec!["invite".to_owned(), map.clone()],
        Request::Switch { map, character, on } => vec![
            "switch".to_owned(),
            map.clone(),
            character.clone(),
            if *on { "on" } else { "off" }.to_owned(),
        ],
        Request::Characters => vec!["characters".to_owned()],
        Request::Logout(character) => vec!["logout".to_owned(), character.clone()],
        Request::AddCharacter { id, name } => {
            vec!["add-character".to_owned(), id.to_string(), name.clone()]
        }
    };
    lines.join("\n")
}

/// Reads back what [`encode`] wrote.
pub fn decode(text: &str) -> Option<Request> {
    let mut lines = text.split('\n').map(str::to_owned);
    let command = lines.next()?;
    let mut arg = || lines.next();
    let request = match command.as_str() {
        "join" => Request::Join {
            invite: arg()?,
            character: arg(),
        },
        "leave" => Request::Leave(arg()?),
        "list" => Request::List,
        "invite" => Request::Invite(arg()?),
        "switch" => Request::Switch {
            map: arg()?,
            character: arg()?,
            on: match arg()?.as_str() {
                "on" => true,
                "off" => false,
                _ => return None,
            },
        },
        "characters" => Request::Characters,
        "logout" => Request::Logout(arg()?),
        "add-character" => Request::AddCharacter {
            id: arg()?.parse().ok()?,
            name: arg()?,
        },
        _ => return None,
    };
    Some(request)
}

/// The answer to a request, as `run` writes it.
pub fn answer(result: &Result<String, String>) -> String {
    match result {
        Ok(text) => format!("ok\n{text}"),
        Err(message) => format!("error\n{message}\n"),
    }
}

/// Reads one request from `stream` (up to [`MAX_REQUEST`] bytes).
pub async fn read_request(stream: &mut UnixStream) -> io::Result<Option<Request>> {
    let mut text = String::new();
    (&mut *stream)
        .take(MAX_REQUEST)
        .read_to_string(&mut text)
        .await?;
    Ok(decode(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_survive_the_wire() {
        for request in [
            Request::Join {
                invite: "pz1:abc".into(),
                character: None,
            },
            Request::Join {
                invite: "pz1:abc".into(),
                character: Some("Arr Glarks".into()),
            },
            Request::Leave("Home chain".into()),
            Request::List,
            Request::Invite("0123".into()),
            Request::Switch {
                map: "Home chain".into(),
                character: "Arr Glarks".into(),
                on: false,
            },
            Request::Characters,
            Request::Logout("2112625428".into()),
            Request::AddCharacter {
                id: 2112625428,
                name: "Arr Glarks".into(),
            },
        ] {
            assert_eq!(decode(&encode(&request)), Some(request));
        }
    }
}
