//! The subcommands from the command line: through the running process if
//! there is one, else on the data directory directly.

use std::io;
use std::path::Path;

use polarized_net_arti::ArtiTransport;
use polarized_runtime::OpenError;

use crate::command::{self, Mode, Request};
use crate::control;
use crate::error::{CommandError, ErrorKind};
use crate::gate::{self, Eve};

/// Carries out `request` on the installation in `data_dir`: the text to
/// print, or the message to show.
///
/// While `run` holds the data directory, the request goes to it over the
/// control socket. Otherwise the installation is opened here, with Tor
/// left off (an onion address needs no network), and closed again.
///
/// `eve` is where EVE SSO and ESI are, for gate characters when nothing
/// runs.
pub async fn request(
    data_dir: &Path,
    eve: &Eve,
    request: &Request,
) -> Result<String, CommandError> {
    // Before anything touches the data directory.
    if let Request::Join { invite, character } = request {
        command::check_join(invite, character.as_deref())?;
        if let Some(character) = character
            && !data_dir.exists()
        {
            return Err(CommandError::new(
                ErrorKind::UnknownCharacter,
                format!(
                    "no character {character:?} is logged in here; log it in with \
                     `polarized-headless login`"
                ),
            ));
        }
    }
    match control::send(data_dir, request).await {
        Ok(answer) => return answer,
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) => {}
        Err(e) => {
            return Err(CommandError::new(
                ErrorKind::ControlSocket,
                format!("couldn't reach the running polarized-headless: {e}"),
            ));
        }
    }
    let transport = ArtiTransport::open(&data_dir.join("tor"));
    let (installation, gate) = match gate::open(data_dir, transport, eve).await {
        Ok(opened) => opened,
        Err(OpenError::Locked) => {
            return Err(CommandError::new(
                ErrorKind::Locked,
                format!(
                    "another process has {} open and isn't answering on its control socket; \
                     stop it first",
                    data_dir.display()
                ),
            ));
        }
        Err(e) => {
            return Err(CommandError::new(
                ErrorKind::Storage,
                format!("couldn't open {}: {e}", data_dir.display()),
            ));
        }
    };
    let result = command::execute(&installation, &gate, request, Mode::Stopped, |_| {}).await;
    if let Err(e) = installation.shutdown().await {
        return Err(CommandError::new(
            ErrorKind::Storage,
            format!("the installation didn't close cleanly: {e}"),
        ));
    }
    result
}
