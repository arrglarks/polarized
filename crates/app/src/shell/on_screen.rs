//! What the UI has on screen in each map that keeps a chain on this member's
//! view: an open panel (D8 of #745).
//!
//! It is this installation's own, in memory only, and decides nothing that is
//! written. What the UI said last of a map stays while another map is active.
//!
//! To have something else on screen keep chains: add it to [`topic::OnScreen`]
//! and [`OnScreen`], and give [`Kept`] what it keeps.

use super::*;

use polarized_runtime::{ConnectionId, OpenPanel};

/// [`topic::OnScreen`], checked.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct OnScreen {
    pub(super) panel: Option<OpenPanel>,
}

impl<S: Sink> Shell<S> {
    /// The UI has `on_screen` in map `map_id` now, in place of what it said
    /// before. A chain that only that kept hides, and with it the selected
    /// system.
    pub fn set_on_screen(
        &self,
        map_id: UiMapId,
        on_screen: topic::OnScreen,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let on_screen = OnScreen {
            panel: on_screen.panel.map(args::open_panel).transpose()?,
        };
        let id = member.map_id();
        let mut model = self.model();
        let chains = |model: &Model| {
            let map = model.maps.get(&id);
            map.map(|map| self.shared.chains(model, &member, map))
        };
        let before = chains(&model);
        model.on_screen.insert(id, on_screen);
        // It changes nothing in a chain with an anchor. An edit that isn't
        // read yet says itself what it changes.
        if let Some(before) = before
            && chains(&model).as_ref() != Some(&before)
        {
            let went = |system| before.is_showing(system);
            if let Some(map) = model.maps.get(&id).cloned() {
                (self.shared).deselect_hidden(&mut model, &member, &map, went);
            }
            self.shared.changed(&model, Change::OnScreen(id));
        }
        Ok(())
    }
}

impl Model {
    /// Connection `new` has taken the place of `old` in map `map`: a panel
    /// open for `old` is `new`'s now. The UI says so only once it has seen
    /// that, and the chain mustn't hide until then.
    pub(super) fn panel_follows(&mut self, map: MapId, old: ConnectionId, new: ConnectionId) {
        if let Some(on_screen) = self.on_screen.get_mut(&map)
            && on_screen.panel == Some(OpenPanel::Connection(old))
        {
            on_screen.panel = Some(OpenPanel::Connection(new));
        }
    }
}
