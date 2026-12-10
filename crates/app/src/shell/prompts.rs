//! Signature prompts (spec #100 §4.3, §6.5): after a jump or a paste on
//! this installation, a non-blocking question about which signature is the
//! hole of a connection end with no sig claimed. They live in the model,
//! never in the map, so only the installation that jumped or pasted asks.

use polarized_runtime::{ConnectionId, MappedJump, claim_suggestions, end_candidates};

use super::*;
use crate::topic::PromptQuestion;

/// A prompt waiting for an answer: which signature in `system` is the hole
/// of `connection`'s end there.
#[derive(Debug)]
pub(super) struct Prompt {
    question: PromptQuestion,
    connection: ConnectionId,
    system: SystemId,
    /// When it was asked: its candidates are those not expired then.
    at: Timestamp,
}

impl<S: Sink> Shell<S> {
    /// Dismisses the signature prompt about `connection`'s end in `system`
    /// in map `map_id`, claiming nothing. Dismissing one that isn't shown
    /// does nothing.
    pub async fn dismiss_signature_prompt(
        &self,
        map_id: UiMapId,
        connection: String,
        system: u32,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let connection = args::connection_id(&connection)?;
        let system = args::known_system(system)?;
        let id = member.map_id();
        let mut model = self.model();
        if let Some(prompts) = model.prompts.get_mut(&id) {
            prompts.retain(|p| (p.connection, p.system) != (connection, system));
        }
        if model.active == Some(id) {
            self.shared.view_changed.notify_one();
        }
        Ok(())
    }
}

impl<S: Sink> Shared<S> {
    /// A jump from `from` to `to` at `at` was just mapped in `member`'s map
    /// as `mapped`. Asks which signature it went through if it mapped a new
    /// plain connection with candidates left (§4.3); if the two were already
    /// connected, asks about each end with no sig claimed (§6.5).
    pub(super) async fn ask_after_jump(
        &self,
        member: &Member,
        from: SystemId,
        to: SystemId,
        at: Timestamp,
        mapped: MappedJump,
    ) -> Result<(), MemberError> {
        let (question, ends) = if mapped.was_connected {
            (PromptQuestion::HoleTo, vec![from, to])
        } else {
            (PromptQuestion::JumpedThrough, vec![from])
        };
        let state = member.state().await?;
        let asked = ends
            .into_iter()
            .filter(|end| {
                !end_candidates(&state, &mapped.connection, *end, at, Sde::embedded()).is_empty()
            })
            .map(|system| Prompt {
                question,
                connection: mapped.connection,
                system,
                at,
            });
        self.ask(member.map_id(), asked);
        Ok(())
    }

    /// Signatures were just pasted into `system` of `member`'s map at `at`:
    /// asks about each connection end there with no sig claimed and at
    /// least one candidate (§6.5).
    pub(super) async fn ask_after_paste(
        &self,
        member: &Member,
        system: SystemId,
        at: Timestamp,
    ) -> Result<(), MemberError> {
        let state = member.state().await?;
        let asked = claim_suggestions(&state, system, at, Sde::embedded())
            .into_iter()
            .map(|(connection, _)| Prompt {
                question: PromptQuestion::HoleTo,
                connection,
                system,
                at,
            });
        self.ask(member.map_id(), asked);
        Ok(())
    }

    /// Adds `asked` to map `map`'s prompts, each replacing any earlier one
    /// about the same end.
    fn ask(&self, map: MapId, asked: impl IntoIterator<Item = Prompt>) {
        let mut model = self.model();
        let prompts = model.prompts.entry(map).or_default();
        let mut any = false;
        for prompt in asked {
            prompts.retain(|p| (p.connection, p.system) != (prompt.connection, prompt.system));
            prompts.push(prompt);
            any = true;
        }
        if any && model.active == Some(map) {
            self.view_changed.notify_one();
        }
    }
}

/// Map `map`'s prompts as the view shows them, read from `state`: a prompt
/// whose end got a sig claimed, whose connection isn't shown, or with no
/// candidate left is dropped for good.
pub(super) fn current(
    model: &mut Model,
    map: MapId,
    state: &MapState,
) -> Vec<topic::SignaturePrompt> {
    let Some(prompts) = model.prompts.get_mut(&map) else {
        return Vec::new();
    };
    let mut shown = Vec::new();
    prompts.retain(|p| {
        let candidates = end_candidates(state, &p.connection, p.system, p.at, Sde::embedded());
        let Some(far) = state
            .connections
            .get(&p.connection)
            .and_then(|c| c.other_end(p.system))
        else {
            return false;
        };
        if candidates.is_empty() {
            return false;
        }
        shown.push(topic::SignaturePrompt {
            question: p.question,
            connection: p.connection.to_string(),
            system_id: p.system.0,
            far_system_id: far.0,
            far_system_name: map_view::system_name(far),
            candidates: candidates.iter().map(|k| k.sig_id.to_string()).collect(),
        });
        true
    });
    shown
}
