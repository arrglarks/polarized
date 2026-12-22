//! `login`: logs in a gate character on the box (ADR 0001's amendment), a
//! gate login with no scopes, for gated maps.
//!
//! The box has no browser, so the EVE SSO URL is printed for the user to
//! open on their own machine. The login then completes with whichever
//! comes first:
//!
//! - the redirect reaching the box's own `localhost:52746`, which is what an
//!   SSH tunnel (`ssh -L 52746:localhost:52746 <box>`) gives;
//! - the redirect URL pasted on stdin, after the browser failed to load it.
//!
//! Both check `state` and use the PKCE verifier. The refresh token goes in
//! the data directory's 0600 token file, and the character (ID and name)
//! into installation data, through the running process if there is one.

use std::path::Path;
use std::sync::Arc;

use polarized_esi::{Browser, Characters};
use tokio::sync::mpsc;

use crate::Config;
use crate::client;
use crate::command::Request;
use crate::error::{CommandError, ErrorKind};
use crate::gate;

/// Logs a gate character in on the installation in `config`'s data
/// directory. `browser`
/// shows the SSO URL (the command line prints it); `pasted` is each line
/// the user pastes. The text to print, or the message to show.
pub async fn login(
    config: &Config,
    browser: Arc<dyn Browser>,
    pasted: mpsc::Receiver<String>,
) -> Result<String, CommandError> {
    create_data_dir(config.data_dir())?;
    let characters = Characters::new(
        config.eve.sso.clone(),
        Arc::new(gate::token_store(config.data_dir())),
        browser,
        Vec::new(),
    );
    let added = characters
        .add_gate_login(pasted)
        .await
        .map_err(|e| CommandError::new(ErrorKind::Login, format!("the login failed: {e}")))?;
    let request = Request::AddCharacter {
        id: added.id,
        name: added.name,
    };
    client::request(config, &request).await
}

/// The data directory, made (readable by its user only) if there is none.
fn create_data_dir(data_dir: &Path) -> Result<(), CommandError> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(data_dir)
        .map_err(|e| {
            CommandError::new(
                ErrorKind::Storage,
                format!("couldn't create {}: {e}", data_dir.display()),
            )
        })
}

/// Prints the SSO URL with what to do next: the box's "browser".
#[derive(Debug, Default, Clone, Copy)]
pub struct PrintUrl;

impl Browser for PrintUrl {
    fn open(&self, url: &url::Url) -> Result<(), String> {
        println!(
            "Open this URL in a browser and log in the character to use as the gate character \
             (a gate login asks for no scopes):\n\n  {url}\n\n\
             EVE SSO then sends the browser to http://localhost:52746/callback. Either:\n\
             - reach the box through an SSH tunnel made before opening the URL \
             (ssh -L 52746:localhost:52746 <box>), and the login completes by itself; or\n\
             - copy the whole address of the page that failed to load, paste it here and press Enter.\n"
        );
        Ok(())
    }
}
