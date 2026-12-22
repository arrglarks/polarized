//! The control socket: how the subcommands reach the installation while
//! `run` holds its data directory.
//!
//! `run` listens on `<data_dir>/control.sock`, a Unix socket only its user
//! (and root) can open. A client connects, writes one request as a JSON
//! document and closes its side; `run` answers with one JSON document, the
//! text to print or the message to show, and closes. One request per
//! connection.

use std::io;
use std::path::{Path, PathBuf};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

pub use crate::command::Request;
use crate::error::CommandError;

/// The socket's file name in the data directory.
pub const SOCKET: &str = "control.sock";

/// The largest request `run` reads: an invite is well under this.
pub const MAX_REQUEST: u64 = 64 * 1024;

/// The control socket of the installation in `data_dir`.
pub fn socket_path(data_dir: &Path) -> PathBuf {
    data_dir.join(SOCKET)
}

/// Sends `request` to the `run` process on `data_dir`, for its answer: the
/// text to print, or why the request failed. Fails with
/// [`io::ErrorKind::NotFound`] or [`io::ErrorKind::ConnectionRefused`] when
/// none is running.
pub async fn send(data_dir: &Path, request: &Request) -> io::Result<Result<String, CommandError>> {
    let mut stream = UnixStream::connect(socket_path(data_dir)).await?;
    stream.write_all(encode(request).as_bytes()).await?;
    stream.shutdown().await?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await?;
    serde_json::from_str(&answer).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "the running polarized-headless gave an answer this version doesn't understand",
        )
    })
}

/// A request as sent: one JSON document, so any argument (a line break in
/// a name included) arrives whole.
pub fn encode(request: &Request) -> String {
    serde_json::to_string(request).expect("a request always serialises")
}

/// Reads back what [`encode`] wrote.
pub fn decode(text: &str) -> Option<Request> {
    serde_json::from_str(text).ok()
}

/// The answer to a request, as `run` writes it: one JSON document.
pub fn answer(result: &Result<String, CommandError>) -> String {
    serde_json::to_string(result).expect("an answer always serialises")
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

    #[test]
    fn arguments_with_line_breaks_arrive_whole() {
        for request in [
            Request::Join {
                invite: "pz1:abc\nlist".into(),
                character: Some("Arr\nGlarks".into()),
            },
            Request::Switch {
                map: "Home\nchain".into(),
                character: "Arr Glarks\n".into(),
                on: true,
            },
            Request::AddCharacter {
                id: 2112625428,
                name: "Arr\n\nGlarks".into(),
            },
        ] {
            assert_eq!(decode(&encode(&request)), Some(request));
        }
    }

    #[test]
    fn a_refusal_crosses_the_wire_with_its_kind() {
        use crate::error::ErrorKind;
        let refused: Result<String, CommandError> = Err(CommandError::new(
            ErrorKind::NotAllowed,
            "Scout (2112000002) isn't in a corporation or alliance\nthis map allows",
        ));
        let read: Result<String, CommandError> = serde_json::from_str(&answer(&refused)).unwrap();
        assert_eq!(read, refused);
    }
}
