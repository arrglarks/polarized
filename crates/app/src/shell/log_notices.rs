//! The two notices about EVE's logs, in the `installation` topic (N4 of
//! #541). Who doesn't use the logs gets no other.
//!
//! - The chosen folder can't be read or is gone. It shows once, and not again
//!   until the folder has worked, restarts included: that it was shown is in
//!   the installation's settings. A folder on a network share can be gone for
//!   a moment, or answer now and then, so neither trouble nor working counts
//!   until it has lasted a while ([`LOG_NOTICE_AFTER`]).
//! - On a Mac, where nothing is read until a folder is chosen, there is
//!   something to choose. It shows from when a character is first seen online,
//!   at every start until it is dismissed.

use super::*;

use crate::topic::LogNotice;

/// How long the chosen folder must have been unreadable without a break to
/// be told about, and readable without one to have worked again. As long as
/// it takes for ESI to become the jump source, which is what the notice says.
pub const LOG_NOTICE_AFTER: Duration = Duration::from_secs(10);

/// What the notices about EVE's logs depend on besides the settings.
#[derive(Debug, Default)]
pub(super) struct LogNotices {
    /// Whether the chosen folder can be read, and since when that is so.
    /// `None` while it isn't known.
    folder: Option<(bool, SystemTime)>,
    /// The notice that it can't be read is showing.
    unreadable: bool,
    /// One of our characters has been online since Polarized started.
    was_online: bool,
}

impl LogNotices {
    /// Whether the logs are read, or where, was chosen anew: what was found
    /// out about the folder so far doesn't count any more.
    pub(super) fn start_over(&mut self) {
        self.folder = None;
        self.unreadable = false;
    }

    /// Notes what reading the logs came to at `at`. Returns whether the
    /// folder can be read, once that has been so for `lasting`.
    fn folder_is(
        &mut self,
        status: Option<&LogStatus>,
        at: SystemTime,
        lasting: Duration,
    ) -> Option<bool> {
        let readable = match status {
            Some(LogStatus::Reading(_)) => true,
            Some(LogStatus::CantRead(_)) => false,
            Some(LogStatus::Looking | LogStatus::NotFound) | None => {
                self.folder = None;
                return None;
            }
        };
        let since = match self.folder {
            // The clock may have been set back.
            Some((was, since)) if was == readable && since <= at => since,
            _ => at,
        };
        self.folder = Some((readable, since));
        (at >= since + lasting).then_some(readable)
    }
}

impl<S: Sink> Shell<S> {
    /// Takes the notice about EVE's logs away: the hint for a Mac for good,
    /// and the one about the chosen folder until that has worked again.
    pub async fn dismiss_log_notice(&self) -> Result<(), CommandError> {
        let shared = &self.shared;
        let shown = shared.log_notice(&shared.model());
        if shown == Some(LogNotice::MacHint) {
            (shared.installation)
                .update_settings(|s| s.mac_log_hint_dismissed = true)
                .await?;
        }
        let mut model = shared.model();
        model.log_notices.unreadable = false;
        shared.push_eve_logs(&mut model);
        Ok(())
    }
}

impl<S: Sink> Shared<S> {
    /// Has the notice about the chosen folder come up, or go and be due
    /// again, by what the logs' last read came to at `at`.
    pub(super) async fn follow_chosen_folder(&self, at: SystemTime) {
        let settings = self.installation.settings();
        let Some(folder) = settings.eve_logs_folder else {
            return;
        };
        let readable = {
            let mut model = self.model();
            let model = &mut *model;
            let status = model.log_status.as_ref();
            (model.log_notices).folder_is(status, at, self.log_notice_after)
        };
        let unreadable = match readable {
            Some(readable) if readable == settings.log_folder_trouble_told => !readable,
            // Too early to tell, or told already, or nothing to tell.
            _ => return,
        };
        // Stored first: it never shows twice, even if Polarized is killed.
        // Unless the user has chosen anew meanwhile.
        let chosen = folder.clone();
        let stored = (self.installation)
            .update_settings(move |s| {
                if s.eve_logs_folder == Some(chosen) {
                    s.log_folder_trouble_told = unreadable;
                }
            })
            .await;
        let mut model = self.model();
        if let Err(e) = stored {
            eprintln!("couldn't store whether EVE's logs can be read: {e}");
            // Tried again after as long.
            model.log_notices.folder = None;
            return;
        }
        let settings = self.installation.settings();
        if settings.eve_logs_folder == Some(folder)
            && settings.log_folder_trouble_told == unreadable
        {
            model.log_notices.unreadable = unreadable;
            self.push_eve_logs(&mut model);
        }
    }

    /// Notes whether one of our characters is online, as last polled.
    pub(super) fn note_who_is_online(&self, model: &mut Model) {
        let is_online = |id| (model.heard.get(&id)).is_some_and(|h| h.presence.online);
        let mut characters = self.characters.list().into_iter();
        // Nothing is heard any more of one whose login has expired.
        let seen = characters.any(|c| c.status == CharacterStatus::Ok && is_online(c.id));
        model.log_notices.was_online |= seen;
    }

    /// The notice about EVE's logs that shows, if one does.
    pub(super) fn log_notice(&self, model: &Model) -> Option<LogNotice> {
        let notices = &model.log_notices;
        let settings = self.installation.settings();
        match settings.eve_logs_folder {
            Some(path) => (notices.unreadable).then_some(LogNotice::CantRead { path }),
            None => (self.log_places.os == Os::MacOs
                && notices.was_online
                && !settings.mac_log_hint_dismissed)
                .then_some(LogNotice::MacHint),
        }
    }
}
