//! A [`Member`]: one installation's place in one map, run by one actor task.

use polarized_core::{
    ConnectionId, EditError, GateGraph, Heads, Homes, LastHome, MapDocument, MapId, MapName,
    MapState, MassState, Signature, SignatureKey, System, SystemId, Timestamp, Wormhole,
    should_map_jump,
};
use polarized_store::{MapFiles, MapRecord, StoreError};
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::{broadcast, mpsc, oneshot};

use crate::MemberError;

/// How many commands may wait for a member's actor before senders wait.
const COMMAND_QUEUE: usize = 64;

/// How many status events a slow subscriber may fall behind before it sees
/// [`broadcast::error::RecvError::Lagged`].
const STATUS_QUEUE: usize = 256;

/// What a member reports on its status stream ([`Member::status`]).
///
/// M2 adds each peer's state, `Synced { at }` and refusals such as
/// `EpochMismatch`, so match with a wildcard arm.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Status {
    /// The map changed and the change is on disk. Carries no diff: read
    /// [`Member::state`] for the new state.
    Changed { heads: Heads },
}

/// One installation's place in one map (see `GLOSSARY.md`).
///
/// A cheap handle: clones talk to the same actor, which exclusively owns the
/// map's document and files. Every call is a message to that actor, handled
/// one at a time in the order sent.
///
/// Edits mirror [`MapDocument`]'s typed operations. Each returns once the
/// change is on disk, and a change that alters the map sends exactly one
/// [`Status::Changed`] before the call returns. An edit that changes nothing
/// writes nothing and sends nothing.
///
/// After [`crate::Installation::shutdown`] every call fails with
/// [`MemberError::Stopped`].
#[derive(Debug, Clone)]
pub struct Member {
    map_id: MapId,
    commands: mpsc::Sender<Command>,
    status: broadcast::Sender<Status>,
    /// The switches as last written to `map.json`, readable without the
    /// actor.
    switches: Arc<Mutex<Switches>>,
}

/// Which characters are switched on for one map (from its `map.json`).
#[derive(Debug, Clone)]
struct Switches {
    set: std::collections::BTreeMap<u64, bool>,
    default: bool,
}

impl Switches {
    fn of(record: &MapRecord) -> Self {
        Self {
            set: record.switches.clone(),
            default: record.switch_default,
        }
    }
}

/// Work for the actor. Sync sessions (M2) will reach the actor through this
/// same queue, so nothing else ever touches the document.
enum Command {
    /// Applies an edit and returns how to report its outcome once persisted.
    Edit(Box<dyn FnOnce(&mut MapDocument) -> Reply + Send>),
    Read(Box<dyn FnOnce(&mut MapDocument) + Send>),
    /// Works on the map's files (such as `map.json`) off the async workers.
    Files(Box<dyn FnOnce(&mut MapFiles) + Send>),
    /// Compact, then stop.
    Shutdown,
}

/// Sends an edit's result to its caller, given whether persisting worked.
type Reply = Box<dyn FnOnce(Result<(), MemberError>) + Send>;

impl Member {
    /// The ID of the map this member is in.
    pub fn map_id(&self) -> MapId {
        self.map_id
    }

    /// Subscribes to this member's status stream. Only events sent after the
    /// call are received. A subscriber that falls far behind gets `Lagged`
    /// and should read [`Member::state`] again.
    pub fn status(&self) -> broadcast::Receiver<Status> {
        self.status.subscribe()
    }

    /// Whether `character_id`'s jumps are auto-mapped into this map (and, in
    /// M2, its presence shared with the map's peers). Characters are switched
    /// on by default in a map created here.
    pub fn is_switched_on(&self, character_id: u64) -> bool {
        let switches = self.lock_switches();
        switches
            .set
            .get(&character_id)
            .copied()
            .unwrap_or(switches.default)
    }

    /// Switches `character_id` on or off for this map. The switch is in
    /// `map.json` when this returns, so it survives a restart.
    pub async fn set_switch(&self, character_id: u64, on: bool) -> Result<(), MemberError> {
        let (tx, rx) = oneshot::channel();
        let switches = self.switches.clone();
        let job = move |files: &mut MapFiles| {
            let result = files.update_record(|r| {
                r.switches.insert(character_id, on);
            });
            if result.is_ok() {
                *switches.lock().unwrap_or_else(|e| e.into_inner()) = Switches::of(files.record());
            }
            let _ = tx.send(result.map_err(MemberError::Store));
        };
        self.send(Command::Files(Box::new(job))).await?;
        rx.await.map_err(|_| MemberError::Stopped)?
    }

    fn lock_switches(&self) -> MutexGuard<'_, Switches> {
        self.switches.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The map's current state: a plain snapshot, not a live view.
    pub async fn state(&self) -> Result<MapState, MemberError> {
        self.read(|doc| doc.state().map_err(MemberError::Read))
            .await?
    }

    /// The map's current heads, as in the latest [`Status::Changed`].
    pub async fn heads(&self) -> Result<Heads, MemberError> {
        self.read(|doc| doc.heads()).await
    }

    /// Renames the map for every member.
    pub async fn rename(&self, name: MapName) -> Result<(), MemberError> {
        self.edit(move |doc| doc.rename(name)).await
    }

    pub async fn set_homes(&self, homes: Homes) -> Result<(), MemberError> {
        self.edit(move |doc| doc.set_homes(&homes)).await
    }

    /// Adds a system, or updates its label, notes and pin.
    pub async fn put_system(&self, system: System) -> Result<(), MemberError> {
        self.edit(move |doc| doc.put_system(&system)).await
    }

    pub async fn set_pinned(&self, system: SystemId, pinned: bool) -> Result<(), MemberError> {
        self.edit(move |doc| doc.set_pinned(system, pinned)).await
    }

    /// Adds the connection between two systems on the map (see
    /// [`MapDocument::add_connection`]).
    pub async fn add_connection(
        &self,
        a: SystemId,
        b: SystemId,
        first_seen: Timestamp,
    ) -> Result<ConnectionId, MemberError> {
        self.edit(move |doc| doc.add_connection(a, b, first_seen))
            .await
    }

    /// Connects two systems, first adding either one that isn't on the map
    /// yet (with `at` as its `added_at`). `at` is also the connection's
    /// `first_seen` if it is new. One edit: a single [`Status::Changed`].
    pub async fn connect(
        &self,
        a: SystemId,
        b: SystemId,
        at: Timestamp,
    ) -> Result<ConnectionId, MemberError> {
        self.edit(move |doc| {
            ConnectionId::new(a, b).map_err(EditError::SelfConnection)?;
            add_if_missing(doc, a, at)?;
            add_if_missing(doc, b, at)?;
            doc.add_connection(a, b, at)
        })
        .await
    }

    /// Auto-mapping: a character on this map moved from `from` to `to` at
    /// `at`. If `core`'s [`should_map_jump`] says the jump went through a
    /// wormhole (either end in J-space, or the systems aren't gate
    /// neighbours in `gates`), adds both systems and their connection, with
    /// `at` as first seen, and returns the connection. A gate jump adds
    /// nothing and returns `None`.
    ///
    /// Connection IDs don't depend on direction, so jumping back through the
    /// same wormhole changes nothing.
    pub async fn record_jump(
        &self,
        from: SystemId,
        to: SystemId,
        at: Timestamp,
        gates: &impl GateGraph,
    ) -> Result<Option<ConnectionId>, MemberError> {
        if !should_map_jump(from, to, gates) {
            return Ok(None);
        }
        self.connect(from, to, at).await.map(Some)
    }

    /// Adds `system` to the end of the home list, first adding it to the map
    /// if it isn't there. Does nothing if it is already a home.
    pub async fn add_home(&self, system: SystemId, at: Timestamp) -> Result<(), MemberError> {
        self.edit(move |doc| {
            add_if_missing(doc, system, at)?;
            let homes = match read(doc)?.homes {
                Some(mut homes) => {
                    homes.add(system);
                    homes
                }
                None => Homes::new(system),
            };
            doc.set_homes(&homes)
        })
        .await
    }

    /// Takes `system` off the home list. The system stays on the map. Does
    /// nothing if it isn't a home, and refuses to remove the only home.
    pub async fn remove_home(&self, system: SystemId) -> Result<Result<(), LastHome>, MemberError> {
        self.edit(move |doc| {
            let Some(mut homes) = read(doc)?.homes else {
                return Ok(Ok(()));
            };
            if let Err(last) = homes.remove(system) {
                return Ok(Err(last));
            }
            doc.set_homes(&homes).map(Ok)
        })
        .await
    }

    /// Pins `system`, first adding it to the map if it isn't there.
    pub async fn pin_system(&self, system: SystemId, at: Timestamp) -> Result<(), MemberError> {
        self.edit(move |doc| {
            add_if_missing(doc, system, at)?;
            doc.set_pinned(system, true)
        })
        .await
    }

    /// Sets the label and notes of a system on the map, keeping its pin.
    pub async fn set_label_and_notes(
        &self,
        system: SystemId,
        label: Option<String>,
        notes: Option<String>,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| {
            let mut current = read(doc)?
                .systems
                .remove(&system)
                .ok_or(EditError::UnknownSystem(system))?;
            current.label = label;
            current.notes = notes;
            doc.put_system(&current)
        })
        .await
    }

    pub async fn set_wormhole(
        &self,
        id: ConnectionId,
        system: SystemId,
        wormhole: Wormhole,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| doc.set_wormhole(id, system, &wormhole))
            .await
    }

    pub async fn set_first_seen(&self, id: ConnectionId, at: Timestamp) -> Result<(), MemberError> {
        self.edit(move |doc| doc.set_first_seen(id, at)).await
    }

    pub async fn report_eol(&self, id: ConnectionId, at: Timestamp) -> Result<(), MemberError> {
        self.edit(move |doc| doc.report_eol(id, at)).await
    }

    pub async fn report_mass(
        &self,
        id: ConnectionId,
        mass: MassState,
        at: Timestamp,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| doc.report_mass(id, mass, at)).await
    }

    pub async fn mark_collapsed(&self, id: ConnectionId, at: Timestamp) -> Result<(), MemberError> {
        self.edit(move |doc| doc.mark_collapsed(id, at)).await
    }

    pub async fn upsert_signature(&self, signature: Signature) -> Result<(), MemberError> {
        self.edit(move |doc| doc.upsert_signature(&signature)).await
    }

    /// Removes a signature; `false` if it wasn't there.
    pub async fn remove_signature(&self, key: SignatureKey) -> Result<bool, MemberError> {
        self.edit(move |doc| doc.remove_signature(&key)).await
    }

    async fn edit<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut MapDocument) -> Result<T, EditError> + Send + 'static,
    ) -> Result<T, MemberError> {
        let (tx, rx) = oneshot::channel();
        let job = move |doc: &mut MapDocument| -> Reply {
            let outcome = f(doc);
            Box::new(move |persisted: Result<(), MemberError>| {
                let result = persisted.and(outcome.map_err(MemberError::Edit));
                let _ = tx.send(result);
            })
        };
        self.send(Command::Edit(Box::new(job))).await?;
        rx.await.map_err(|_| MemberError::Stopped)?
    }

    async fn read<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut MapDocument) -> T + Send + 'static,
    ) -> Result<T, MemberError> {
        let (tx, rx) = oneshot::channel();
        let job = move |doc: &mut MapDocument| {
            let _ = tx.send(f(doc));
        };
        self.send(Command::Read(Box::new(job))).await?;
        rx.await.map_err(|_| MemberError::Stopped)
    }

    async fn send(&self, command: Command) -> Result<(), MemberError> {
        self.commands
            .send(command)
            .await
            .map_err(|_| MemberError::Stopped)
    }

    /// Asks the actor to compact and stop. Commands sent earlier are handled
    /// first.
    pub(crate) async fn stop(&self) {
        let _ = self.commands.send(Command::Shutdown).await;
    }
}

/// The document's state inside an edit. Only an uninitialised (joiner's)
/// document can't be read, and that can't be edited either.
fn read(doc: &MapDocument) -> Result<MapState, EditError> {
    doc.state().map_err(|_| EditError::NotInitialised)
}

/// Adds `system` to the map unless it is already there, leaving an existing
/// system's label, notes, pin and `added_at` alone.
fn add_if_missing(doc: &mut MapDocument, system: SystemId, at: Timestamp) -> Result<(), EditError> {
    if read(doc)?.systems.contains_key(&system) {
        return Ok(());
    }
    doc.put_system(&System::new(system, at))
}

/// Starts the actor for one map and returns its handle and task.
///
/// `doc` must hold everything in `files`.
pub(crate) fn spawn(
    doc: MapDocument,
    files: MapFiles,
) -> (Member, tokio::task::JoinHandle<Result<(), StoreError>>) {
    let (commands, rx) = mpsc::channel(COMMAND_QUEUE);
    let (status, _) = broadcast::channel(STATUS_QUEUE);
    let member = Member {
        map_id: doc.id().map_id,
        commands,
        status: status.clone(),
        switches: Arc::new(Mutex::new(Switches::of(files.record()))),
    };
    let actor = Actor {
        doc,
        files: Some(files),
        status,
        unsaved: false,
    };
    (member, tokio::spawn(actor.run(rx)))
}

struct Actor {
    doc: MapDocument,
    /// `None` only while a blocking file operation has it.
    files: Option<MapFiles>,
    status: broadcast::Sender<Status>,
    /// A change failed to reach disk, so only a full snapshot will do.
    unsaved: bool,
}

impl Actor {
    async fn run(mut self, mut commands: mpsc::Receiver<Command>) -> Result<(), StoreError> {
        if self.files().needs_compaction() {
            // Best effort: the change files are still there if this fails.
            let _ = self.compact().await;
        }
        while let Some(command) = commands.recv().await {
            match command {
                Command::Edit(job) => {
                    let before = self.doc.heads();
                    let reply = job(&mut self.doc);
                    let heads = self.doc.heads();
                    if heads == before {
                        reply(Ok(()));
                        continue;
                    }
                    match self.persist().await {
                        Ok(()) => {
                            let _ = self.status.send(Status::Changed { heads });
                            reply(Ok(()));
                        }
                        Err(e) => reply(Err(MemberError::Store(e))),
                    }
                }
                Command::Read(job) => job(&mut self.doc),
                Command::Files(job) => self.with_files(job).await,
                Command::Shutdown => break,
            }
        }
        // Clean shutdown (or every handle dropped): fold the changes into one
        // snapshot.
        if self.unsaved || self.files().change_files() > 0 {
            self.compact().await?;
        }
        Ok(())
    }

    /// Puts the latest change on disk, compacting when due.
    async fn persist(&mut self) -> Result<(), StoreError> {
        let change = self.doc.save_incremental();
        if self.unsaved {
            return self.compact().await;
        }
        if let Err(e) = self.with_files(move |f| f.append_change(&change)).await {
            // The change is no longer in `save_incremental`; only a snapshot
            // can still save it.
            self.unsaved = true;
            return self.compact().await.map_err(|_| e);
        }
        if self.files().needs_compaction() {
            // The change itself is safe; a failed compaction is retried after
            // the next change.
            let _ = self.compact().await;
        }
        Ok(())
    }

    async fn compact(&mut self) -> Result<(), StoreError> {
        let snapshot = self.doc.save();
        self.with_files(move |f| f.compact(&snapshot)).await?;
        self.unsaved = false;
        Ok(())
    }

    fn files(&self) -> &MapFiles {
        self.files.as_ref().expect("files are back after each use")
    }

    /// Runs blocking file I/O off the async workers.
    async fn with_files<T: Send + 'static>(
        &mut self,
        f: impl FnOnce(&mut MapFiles) -> T + Send + 'static,
    ) -> T {
        let mut files = self.files.take().expect("files are back after each use");
        let (files, out) = tokio::task::spawn_blocking(move || {
            let out = f(&mut files);
            (files, out)
        })
        .await
        .expect("a file operation panicked");
        self.files = Some(files);
        out
    }
}
