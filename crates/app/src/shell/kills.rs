//! zKillboard's kills on the active map (spec #382 §7, §11): the `kills`
//! topic, reading the feed for every map, and the tick that drops kills as
//! they get too old. With kills switched off (§9.2) nothing is read or
//! shown, and only the tick goes on: what this installation hears it still
//! passes on. What is read when, and what each map holds, is the
//! runtime's to decide ([`KillReader`]).

use super::*;
use crate::topic::{KillFeedState, KillSettings, KillsChoice, UtcMillis};

use polarized_runtime::kill_feed::FeedState;
use polarized_runtime::{Kill, KillSource, Kills};

/// How often kills are checked for having got too old.
const AGE_TICK: Duration = Duration::from_secs(1);

/// How many of a system's kills are listed: the newest.
const LISTED: usize = 10;

impl<S: Sink> Shell<S> {
    /// The `kills` topic's current value.
    pub fn get_kills(&self) -> topic::Kills {
        self.shared.kills_topic(&self.model())
    }

    /// Makes the next request to zKillboard's feed if one is due at `at`:
    /// one at most. [`start_kills`](Self::start_kills) does this for as
    /// long as the app runs.
    pub async fn read_kills_at(&self, at: SystemTime) {
        self.shared.read_kills(at).await
    }

    /// Chooses what this installation does with zKillboard's kills. Reading
    /// stops or starts with the next [`read_kills_at`](Self::read_kills_at).
    pub async fn set_kills(&self, choice: KillsChoice) -> Result<(), CommandError> {
        self.shared
            .installation
            .update_settings(move |s| s.kills = Some(choice.into()))
            .await?;
        let mut model = self.model();
        // Read with the model locked, so that the last push always says what
        // the settings do.
        model.kill_settings = self.shared.kill_settings();
        self.shared.changed(&model, Change::KillSettings);
        Ok(())
    }

    /// Drops the kills that aren't recent any more at `at`.
    /// [`start_kills`](Self::start_kills) does this every second.
    pub fn age_kills_at(&self, at: SystemTime) {
        self.shared.age_kills(at)
    }

    /// Reads zKillboard's feed, and drops kills as they get too old, until
    /// shutdown. Two tasks, as a request can take a while.
    pub fn start_kills(&self) {
        let shared = self.shared.clone();
        self.tasks().push(tokio::spawn(async move {
            loop {
                shared.age_kills(SystemTime::now());
                tokio::time::sleep(AGE_TICK).await;
            }
        }));
        let shared = self.shared.clone();
        self.tasks().push(tokio::spawn(async move {
            while let Some(reader) = &shared.kill_reader {
                shared.read_kills(SystemTime::now()).await;
                tokio::time::sleep(reader.wait(SystemTime::now())).await;
            }
        }));
    }
}

impl<S: Sink> Shared<S> {
    async fn read_kills(&self, at: SystemTime) {
        self.model().kills_at = Some(timestamp(at));
        if let Some(reader) = &self.kill_reader {
            // What it reads wakes the pusher through the maps' watchers. Who
            // reads can also change just because time passes.
            if self.kills_off() {
                reader.rest(&self.installation, at);
            } else {
                reader.step(&self.installation, at).await;
            }
            let model = self.model();
            let feed = self.kill_feed(&model);
            if model.pushed_kills.as_ref().map(|kills| &kills.feed) != Some(&feed) {
                self.changed(&model, Change::KillFeed);
            }
        }
    }

    fn age_kills(&self, at: SystemTime) {
        self.model().kills_at = Some(timestamp(at));
        // So does what it drops.
        self.installation.age_out_kills(at);
    }

    /// The settings for kills as they are now.
    pub(super) fn kill_settings(&self) -> KillSettings {
        let settings = self.installation.settings();
        KillSettings {
            choice: settings.kills.unwrap_or_default().into(),
        }
    }

    fn kills_off(&self) -> bool {
        self.kill_settings().choice == KillsChoice::Off
    }

    /// The `kills` topic for `model`'s active map.
    pub(super) fn kills_topic(&self, model: &Model) -> topic::Kills {
        let member = model.active.and_then(|id| self.installation.member(id));
        let state = model.active.and_then(|id| model.maps.get(&id));
        topic::Kills {
            map_id: model.active.map(UiMapId::from),
            feed: self.kill_feed(model),
            systems: match (member, state) {
                (Some(member), Some(state)) if !self.kills_off() => {
                    systems_kills(&member.kills().borrow(), state, model.kills_at)
                }
                // Left, not arrived yet, or switched off.
                _ => Vec::new(),
            },
        }
    }

    /// How `model`'s active map gets its kills.
    fn kill_feed(&self, model: &Model) -> topic::KillFeed {
        let member = model.active.and_then(|id| self.installation.member(id));
        let state = match member {
            None => KillFeedState::NoMap,
            Some(_) if self.kills_off() => KillFeedState::Off,
            Some(member) => self.kill_feed_state(&member, model.kills_at),
        };
        state.into()
    }

    /// How `member`'s map gets its kills.
    fn kill_feed_state(&self, member: &Member, at: Option<Timestamp>) -> KillFeedState {
        if member.is_disconnected() {
            return KillFeedState::Paused;
        }
        let latest_at = (member.kills().borrow().iter())
            .find(|kill| at.is_none_or(|at| kill.is_recent_at(at)))
            .map(|kill| kill.killed_at.into());
        let source = self
            .kill_reader
            .as_ref()
            .map(|reader| reader.source(member));
        match source.unwrap_or(KillSource::ThisInstallation(FeedState::Stopped)) {
            KillSource::AnotherMember => KillFeedState::FromAnotherMember { latest_at },
            KillSource::NoNews { since, reads_at } => KillFeedState::NoNews {
                since: since.map(UtcMillis::from),
                reads_at: reads_at.into(),
            },
            KillSource::ThisInstallation(state) => reading_state(&state, latest_at),
        }
    }
}

/// What the Network menu says of this installation's own reading, `state`,
/// on a map whose latest recent kill was at `latest_at`.
fn reading_state(state: &FeedState, latest_at: Option<UtcMillis>) -> KillFeedState {
    match state {
        // Stopped: what to do about a new map is decided within a second.
        FeedState::Stopped | FeedState::Starting => KillFeedState::CatchingUp {
            minutes_to_go: None,
        },
        // In minutes, or it would change with every file read.
        FeedState::CatchingUp { to_go } => KillFeedState::CatchingUp {
            minutes_to_go: Some(to_go.as_secs().div_ceil(60).try_into().unwrap_or(u32::MAX)),
        },
        FeedState::Reading => KillFeedState::Reading { latest_at },
        FeedState::Failing { failure, retry_at } => KillFeedState::NotReached {
            latest_at,
            failure: failure.clone().into(),
            retry_at: (*retry_at).into(),
        },
        FeedState::Blocked { until, asked } => KillFeedState::Blocked {
            latest_at,
            until: (*until).into(),
            asked: *asked,
        },
    }
}

/// The recent ones at `at` of `kills`, by system, for the systems the view
/// of `state` draws. With no `at`, nothing has aged yet.
fn systems_kills(
    kills: &Kills,
    state: &MapState,
    at: Option<Timestamp>,
) -> Vec<topic::SystemKills> {
    let mut systems: BTreeMap<SystemId, topic::SystemKills> = BTreeMap::new();
    let drawn: BTreeSet<SystemId> = (state.systems.keys().copied())
        .filter(|id| map_view::on_view(state, *id))
        .collect();
    // The latest first. A kill can be too old and still held, until the
    // next tick.
    let recent = |kill: &Kill| at.is_none_or(|at| kill.is_recent_at(at));
    for kill in kills.iter().filter(|kill| recent(kill)) {
        if !drawn.contains(&kill.system) {
            continue;
        }
        let system = systems.entry(kill.system).or_insert(topic::SystemKills {
            system_id: kill.system.0,
            count: 0,
            latest_at: kill.killed_at.into(),
            newest: Vec::new(),
        });
        system.count += 1;
        if system.newest.len() < LISTED {
            system.newest.push(kill_line(kill));
        }
    }
    systems.into_values().collect()
}

fn kill_line(kill: &Kill) -> topic::KillLine {
    let type_name = Sde::embedded().type_name(kill.ship_type);
    topic::KillLine {
        killmail_id: topic::KillmailId(kill.id.0),
        type_name: type_name.map(str::to_owned),
        npc_only: kill.npc_only,
        isk: kill.isk.map(topic::Isk),
        killed_at: kill.killed_at.into(),
    }
}

/// Pushes `kills` whenever it differs from the last push. The first change
/// is pushed at once; changes in the `window` after a push are combined into
/// one push at its end.
pub(super) async fn push_kills<S: Sink>(shared: Arc<Shared<S>>, window: Duration) {
    loop {
        shared.wakes.kills_changed().await;
        let pushed = {
            let mut model = shared.model();
            let kills = shared.kills_topic(&model);
            let changed = model.pushed_kills.as_ref() != Some(&kills);
            if changed {
                shared.sink.emit(&kills);
                model.pushed_kills = Some(kills);
            }
            changed
        };
        if pushed {
            // A change during the sleep leaves a permit, so the next
            // `kills_changed()` returns at once.
            tokio::time::sleep(window).await;
        }
    }
}
