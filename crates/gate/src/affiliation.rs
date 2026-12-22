//! ESI's `/characters/affiliation` as the runtime's [`AffiliationLookup`].
//!
//! The runtime holds no ESI code (ADR 0007), so its affiliation cache asks
//! whatever lookup it is handed. In the app and the always-on member that
//! is [`EsiAffiliations`], over the [`Poller`]'s client: the same user
//! agent, compatibility date and error-limit pause as polling, over the
//! clear net.

use std::borrow::Borrow;
use std::time::SystemTime;

use polarized_esi::Poller;
use polarized_runtime::{
    AffiliationLookup, BoxFuture, CharacterAffiliation, LookedUp, LookupUnreachable,
};

/// Looks characters up with [`Poller::affiliations`]. `P` is a `&Poller` for
/// a lookup made on the spot, or an `Arc<Poller>` for one kept by a
/// long-lived task.
pub struct EsiAffiliations<P>(pub P);

impl<P: Borrow<Poller> + Send + Sync> AffiliationLookup for EsiAffiliations<P> {
    fn look_up<'a>(
        &'a self,
        character_ids: &'a [u64],
        now: SystemTime,
    ) -> BoxFuture<'a, Result<LookedUp, LookupUnreachable>> {
        Box::pin(async move {
            let answer = self
                .0
                .borrow()
                .affiliations(character_ids, now)
                .await
                // Refused can't happen here: invalid IDs are reported in
                // `invalid`. Either way, nothing was learned.
                .map_err(|_| LookupUnreachable)?;
            Ok(LookedUp {
                found: answer
                    .found
                    .into_iter()
                    .map(|a| CharacterAffiliation {
                        character_id: a.character_id,
                        corporation_id: a.corporation_id,
                        alliance_id: a.alliance_id,
                    })
                    .collect(),
                invalid: answer.invalid,
                expires: answer.expires,
            })
        })
    }
}
