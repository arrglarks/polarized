//! The subcommands from the command line: through the running process if
//! there is one, else on the data directory directly.

use std::io;

use polarized_net_arti::ArtiTransport;
use polarized_runtime::{Installation, OpenError};

use crate::Config;
use crate::command::{self, Mode, Request};
use crate::control;
use crate::daemon;
use crate::error::{CommandError, ErrorKind};
use crate::gate;
use crate::login;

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
    // Nothing runs: the gate character for a new map is checked before the
    // installation is opened, so a refused one leaves it as it was.
    if let Request::Join { invite, character } = request {
        let character = character.as_deref();
        let invite = command::check_join(invite, character)?;
        let unreadable = |e: &dyn std::fmt::Display| {
            CommandError::new(
                ErrorKind::Storage,
                format!("couldn't read {}: {e}", data_dir.display()),
            )
        };
        let already_in = Installation::is_in_map_at(data_dir, invite.map_id());
        if !already_in.map_err(|e| unreadable(&e))? {
            command::needs_character(&invite, character)?;
            if let (Some(policy), Some(query)) = (invite.policy(), character) {
                let known = Installation::characters_at(data_dir).map_err(|e| unreadable(&e))?;
                let services = gate::unopened(config, &known);
                command::check_join_character(&known, &services, policy, query).await?;
            }
        }
    }
    login::create_data_dir(data_dir)?;
    let transport = ArtiTransport::open(&data_dir.join("tor"));
    let (installation, characters) = match gate::open(config, transport).await {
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
    let result = command::execute(&installation, &characters, request, Mode::Stopped, |_| {}).await;
    // One may have been switched off as its map started, which `run` won't
    // hear of any more.
    for member in installation.members() {
        let mut status = member.status();
        while let Ok(status) = status.try_recv() {
            daemon::log_switched_off(member.map_id(), &status);
        }
    }
    if let Err(e) = installation.shutdown().await {
        return Err(CommandError::new(
            ErrorKind::Storage,
            format!("the installation didn't close cleanly: {e}"),
        ));
    }
    result
}
