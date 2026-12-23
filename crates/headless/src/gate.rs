//! Gated maps' gate characters (ADR 0001's amendment, ADR 0014): the
//! installation opened with the shared gate services ([`EsiGate`]), the
//! characters logged in on the box with gate logins only, and their
//! refresh tokens in a 0600 file in the data directory ([`FileKeychain`]).

use std::path::Path;
use std::sync::Arc;

use polarized_esi::{Browser, Characters, EsiConfig, FileKeychain, Poller, SsoConfig};
use polarized_gate::{EsiAffiliations, EsiGate};
use polarized_runtime::{
    AffiliationLookup, BoxFuture, Character, GateServices, GateTokenCheck, Installation, OpenError,
    OwnToken, RecheckTiming, Transport,
};

use crate::{Config, info, warn};

/// The gate logins' token file in the data directory.
pub const TOKEN_FILE: &str = "gate-logins.json";

/// Where EVE SSO and ESI are.
#[derive(Debug, Clone)]
pub struct Eve {
    pub sso: SsoConfig,
    pub esi: EsiConfig,
}

impl Eve {
    /// The real EVE SSO and ESI, with the client ID from
    /// `POLARIZED_SSO_CLIENT_ID` if set ([`SsoConfig::from_env`]).
    pub fn from_env() -> Self {
        Self {
            sso: SsoConfig::from_env(),
            esi: EsiConfig::eve(),
        }
    }
}

/// The gate logins' token store of the installation in `data_dir`.
pub fn token_store(data_dir: &Path) -> FileKeychain {
    FileKeychain::new(data_dir.join(TOKEN_FILE))
}

/// What the subcommands need besides the installation: the characters with
/// their gate logins, and ESI for checking them against a map's access
/// policy.
#[derive(Clone)]
pub struct Gate {
    pub characters: Arc<Characters>,
    pub poller: Arc<Poller>,
}

impl Gate {
    /// The characters `known` in the installation of `config`, with their
    /// gate logins, without opening it: for checks made before anything
    /// is written. Their tokens are only read.
    pub fn unopened(config: &Config, known: &[Character]) -> Self {
        let characters = Characters::new(
            config.eve.sso.clone(),
            Arc::new(token_store(&config.data_dir)),
            Arc::new(NoBrowser),
            known.iter().map(|c| (c.id, c.name.clone())),
        );
        Self {
            characters: Arc::new(characters),
            poller: Arc::new(Poller::new(config.eve.esi.clone())),
        }
    }

    /// ESI's `/characters/affiliation`, for checking characters now.
    pub fn affiliations(&self) -> EsiAffiliations<&Poller> {
        EsiAffiliations(&*self.poller)
    }
}

/// Opens the installation in `data_dir` with the shared gate services,
/// as the app does: its characters come from installation data, their
/// gate logins from [`TOKEN_FILE`].
pub async fn open(
    config: &Config,
    transport: impl Transport,
) -> Result<(Installation, Gate), OpenError> {
    let Config {
        data_dir,
        eve,
        recheck,
    } = config;
    let poller = Arc::new(Poller::new(eve.esi.clone()));
    let (services, slot) = EsiGate::new(&eve.sso, poller.clone(), *recheck);
    let installation = Installation::open_with_gate(data_dir, transport, Logged(services)).await?;
    let characters = slot.fill(
        eve.sso.clone(),
        Arc::new(token_store(data_dir)),
        Arc::new(NoBrowser),
        &installation,
    );
    Ok((installation, Gate { characters, poller }))
}

/// The box opens no browser: only `login` shows a URL, with its own.
struct NoBrowser;

impl Browser for NoBrowser {
    fn open(&self, _: &url::Url) -> Result<(), String> {
        Err("polarized-headless opens no browser; log in with `polarized-headless login`".into())
    }
}

/// [`EsiGate`], logging each gate token it shows to a peer, or fails to.
struct Logged(EsiGate);

impl GateServices for Logged {
    fn own_token(&self, character_id: u64) -> BoxFuture<'_, Option<OwnToken>> {
        Box::pin(async move {
            let token = self.0.own_token(character_id).await;
            match &token {
                Some(_) => info!("sending character {character_id}'s gate token to peers"),
                None => warn!(
                    "character {character_id} has no gate token: its gate login is gone or EVE SSO \
                     can't be reached; log it in again with `polarized-headless login` if this lasts"
                ),
            }
            token
        })
    }

    fn token_checker(&self) -> Box<dyn GateTokenCheck> {
        self.0.token_checker()
    }

    fn affiliations(&self) -> &dyn AffiliationLookup {
        self.0.affiliations()
    }

    fn recheck_timing(&self) -> RecheckTiming {
        self.0.recheck_timing()
    }
}
