//! The control socket: how `join`, `leave`, `list` and `invite` reach the
//! installation while `run` holds its data directory.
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

/// A request as sent: the subcommand on the first line, its argument after.
pub fn encode(request: &Request) -> String {
    match request {
        Request::Join(invite) => format!("join\n{invite}"),
        Request::Leave(map) => format!("leave\n{map}"),
        Request::List => "list\n".to_owned(),
        Request::Invite(map) => format!("invite\n{map}"),
    }
}

/// Reads back what [`encode`] wrote.
pub fn decode(text: &str) -> Option<Request> {
    let (command, arg) = text.split_once('\n')?;
    let arg = arg.to_owned();
    Some(match command {
        "join" => Request::Join(arg),
        "leave" => Request::Leave(arg),
        "list" => Request::List,
        "invite" => Request::Invite(arg),
        _ => return None,
    })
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
            Request::Join("pz1:abc".into()),
            Request::Leave("Home chain".into()),
            Request::List,
            Request::Invite("0123".into()),
        ] {
            assert_eq!(decode(&encode(&request)), Some(request));
        }
    }
}
