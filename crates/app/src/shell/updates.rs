//! The check for new versions (#474): GitHub's latest release against the
//! version that runs, in the `installation` topic, whose UI shows a newer
//! one as a notice. The setting that switches it off and the version the
//! user last dismissed are in the installation's settings.

use std::time::SystemTime;

use polarized_releases::{Checked, POLL_TICK, Version};

use super::{Model, Shared, Shell, Sink};
use crate::args;
use crate::error::CommandError;
use crate::topic::{NewVersion, Updates};

impl<S: Sink> Shell<S> {
    /// Checks for a new version as at `at`, if a check is due and the
    /// setting is on, and pushes the `installation` topic if that changed
    /// what is announced. [`start_update_checks`](Self::start_update_checks)
    /// does this every [`POLL_TICK`].
    pub async fn check_for_updates_at(&self, at: SystemTime) {
        self.shared.check_for_updates(at).await
    }

    /// Checks for new versions, when due, until shutdown.
    pub fn start_update_checks(&self) {
        let shared = self.shared.clone();
        self.tasks().push(tokio::spawn(async move {
            loop {
                shared.check_for_updates(SystemTime::now()).await;
                tokio::time::sleep(POLL_TICK).await;
            }
        }));
    }

    /// Switches the check for new versions on or off. On makes a check due
    /// at once; off asks GitHub nothing more and announces nothing.
    pub async fn set_update_check(&self, on: bool) -> Result<(), CommandError> {
        self.shared
            .installation
            .update_settings(move |s| s.update_check_off = !on)
            .await?;
        if on {
            self.shared.releases.check_now();
        }
        self.shared.push_updates(|_| {});
        Ok(())
    }

    /// Never announces `version`, or one before it, again.
    pub async fn dismiss_new_version(&self, version: String) -> Result<(), CommandError> {
        let version = args::version(&version)?;
        self.shared
            .installation
            .update_settings(move |s| s.dismissed_version = Some(version.to_string()))
            .await?;
        self.shared.push_updates(|_| {});
        Ok(())
    }
}

impl<S: Sink> Shared<S> {
    async fn check_for_updates(&self, at: SystemTime) {
        if self.installation.settings().update_check_off {
            return;
        }
        let newer = match self.releases.poll(at).await {
            Checked::NotDue => return,
            Checked::UpToDate => None,
            Checked::Newer(version) => Some(version),
            Checked::Failed(failure) => {
                // Silent: it is tried again later.
                eprintln!("couldn't check for a new version: {failure}");
                return;
            }
        };
        self.push_updates(|model| model.newer = newer);
    }

    /// Applies `change`, then pushes the `installation` topic if what it
    /// says of updates changed.
    fn push_updates(&self, change: impl FnOnce(&mut Model)) {
        let mut model = self.model();
        change(&mut model);
        let updates = self.updates_topic(&model);
        if model.updates != updates {
            model.updates = updates;
            self.sink.emit(&model.installation());
        }
    }

    /// The settings are read here, with the model locked, so that the last
    /// push always says what the settings do.
    pub(super) fn updates_topic(&self, model: &Model) -> Updates {
        let settings = self.installation.settings();
        let check = !settings.update_check_off;
        let dismissed = settings
            .dismissed_version
            .and_then(|version| Version::parse(&version).ok());
        let new_version = model
            .newer
            .as_ref()
            .filter(|_| check)
            .filter(|newer| dismissed.is_none_or(|d| newer.cmp_precedence(&d).is_gt()))
            .map(|newer| NewVersion {
                version: newer.to_string(),
                running: self.releases.running().to_string(),
            });
        Updates { check, new_version }
    }
}
