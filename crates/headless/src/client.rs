//! The subcommands from the command line: through the running process if
//! there is one, else on the data directory directly.

use std::io;

use polarized_net_arti::ArtiTransport;
use polarized_runtime::OpenError;

use crate::Config;
use crate::command::{self, Mode, Request};
use crate::control;
use crate::error::{CommandError, ErrorKind};
use crate::gate;

/// Carries out `request` on the installation in `config`'s data
/// directory: the text to print, or why it failed.
///
/// While `run` holds the data directory, the request goes to it over the
/// control socket. Otherwise the installation is opened here, with Tor
/// left off (an onion address needs no network), and closed again.
pub async fn request(config: &Config, request: &Request) -> Result<String, CommandError> {
    let data_dir = config.data_dir();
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
    let (installation, gate) = match gate::open(config, transport).await {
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
