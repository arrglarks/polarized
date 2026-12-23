//! The runtime's gate services over ESI and EVE SSO (ADR 0014), shared by
//! the app and the always-on member (`polarized-headless`, ADR 0001):
//!
//! - [`EsiGate`]: the [`GateServices`](polarized_runtime::GateServices) a
//!   gated map's handshake needs.
//! - [`EsiAffiliations`]: ESI's `/characters/affiliation` as the runtime's
//!   [`AffiliationLookup`](polarized_runtime::AffiliationLookup).

mod affiliation;
mod esi_gate;

pub use affiliation::EsiAffiliations;
pub use esi_gate::{CharactersSlot, EsiGate};
