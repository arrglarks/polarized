//! `join`, `leave`, `list` and `invite` from the command line: through the
//! running process if there is one, else on the data directory directly.

use std::io;
use std::path::Path;

use polarized_net_arti::ArtiTransport;
use polarized_runtime::{Installation, OpenError};

use crate::command::{self, Mode, Request};
use crate::control;

/// Carries out `request` on the installation in `data_dir`: the text to
/// print, or the message to show.
///
/// While `run` holds the data directory, the request goes to it over the
/// control socket. Otherwise the installation is opened here, with Tor
/// left off (an onion address needs no network), and closed again.
pub async fn request(data_dir: &Path, request: &Request) -> Result<String, String> {
    // Before anything touches the data directory.
    if let Request::Join(text) = request {
        command::ungated_invite(text)?;
    }
    match control::send(data_dir, request).await {
        Ok(reply) if reply.ok => return Ok(reply.text),
        Ok(reply) => return Err(reply.text.trim_end().to_owned()),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) => {}
        Err(e) => {
            return Err(format!(
                "couldn't reach the running polarized-headless: {e}"
            ));
        }
    }
    let transport = ArtiTransport::open(&data_dir.join("tor"));
    let installation = match Installation::open(data_dir, transport).await {
        Ok(installation) => installation,
        Err(OpenError::Locked) => {
            return Err(format!(
                "another process has {} open and isn't answering on its control socket; stop it first",
                data_dir.display()
            ));
        }
        Err(e) => return Err(format!("couldn't open {}: {e}", data_dir.display())),
    };
    let result = command::execute(&installation, request, Mode::Stopped, |_| {}).await;
    if let Err(e) = installation.shutdown().await {
        return Err(format!("the installation didn't close cleanly: {e}"));
    }
    result
}
