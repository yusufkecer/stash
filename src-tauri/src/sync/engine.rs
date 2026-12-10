//! One sync cycle between this computer's notes and the repo.
//!
//! For every note, this computer's copy and the repo's are each compared with the note
//! as it was at the last sync (its *base*): a side that differs from the base changed it.
//! Only one side changed: that change is taken over. Both changed: the two are merged
//! (`merge.rs`). This also covers deletions, with nothing left behind to mark them: a
//! note gone from one side but still matching its base elsewhere was deleted there.
//!
//! The repo and the local notes are behind two traits, so a whole cycle can be tested
//! with two simulated computers and an in-memory repo.

use std::collections::{BTreeSet, HashMap};

use super::merge::merge_note;
use super::mirror;
use super::model::{is_safe_id, SyncNote};

pub const FORMAT_FILE: &str = "stash-sync.json";
pub const FORMAT_VERSION: u64 = 1;
pub const NOTES_DIR: &str = "notes/";
pub const ATTACHMENTS_DIR: &str = "attachments/";
/// Larger images are not uploaded (they stay on the computer they were added on).
pub const MAX_ATTACHMENT_BYTES: usize = 20 * 1024 * 1024;
/// Someone else committed while this cycle was building its commit: start over.
const MAX_ATTEMPTS: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub enum SyncError {
    /// The branch moved on since it was read.
    Moved,
    /// The sign-in is no longer valid.
    Unauthorized,
    /// The repo was written by a newer Stash.
    NewerFormat,
    /// No connection, or GitHub did not answer.
    Network(String),
    Other(String),
}

impl std::fmt::Display for SyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SyncError::Moved => write!(f, "The repo changed during the sync"),
            SyncError::Unauthorized => write!(f, "GitHub sign-in is no longer valid"),
            SyncError::NewerFormat => write!(f, "The repo was written by a newer Stash"),
            SyncError::Network(msg) => write!(f, "No connection to GitHub: {msg}"),
            SyncError::Other(msg) => write!(f, "{msg}"),
        }
    }
}

/// The repo's latest commit and the blob id of every file in it.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteHead {
    pub commit: String,
    pub files: HashMap<String, String>,
}

#[derive(Debug, Clone)]
pub enum FileChange {
    Put { path: String, bytes: Vec<u8> },
    Delete { path: String },
}

impl FileChange {
    pub fn path(&self) -> &str {
        match self {
            FileChange::Put { path, .. } | FileChange::Delete { path } => path,
        }
    }
}

pub trait RemoteStore {
    /// The latest commit, or none while the repo is still empty.
    fn head(&mut self) -> Result<Option<RemoteHead>, SyncError>;
    fn read_blob(&mut self, sha: &str) -> Result<Vec<u8>, SyncError>;
    /// Commits `changes` on top of `parent` (none: the first commit). `Moved` if the
    /// branch is no longer at `parent`. Returns the new head.
    fn commit(
        &mut self,
        parent: Option<&RemoteHead>,
        changes: &[FileChange],
        message: &str,
    ) -> Result<RemoteHead, SyncError>;
}

/// A note as it was at the last sync: its repo JSON and that file's blob id.
#[derive(Debug, Clone, PartialEq)]
pub struct Base {
    pub json: String,
    pub blob_sha: String,
}

pub trait LocalStore {
    /// Every note on this computer, trashed and archived ones included.
    fn notes(&mut self) -> Result<Vec<SyncNote>, String>;
    fn bases(&mut self) -> Result<HashMap<String, Base>, String>;
    fn set_base(&mut self, id: &str, base: Option<&Base>) -> Result<(), String>;
    /// Being typed in right now: changes to it wait for the next cycle.
    fn is_busy(&mut self, id: &str) -> bool;
    /// Called right before this note is deleted here or replaced by a merge: a copy of it
    /// is kept (in a backup). A plain pull is not backed up: the version it replaces was
    /// synced, so the repo's history has it.
    /// If the copy cannot be kept, the cycle stops before the change.
    fn back_up(&mut self, id: &str) -> Result<(), String>;
    /// Writes a note from the repo, unless the note here changed since this cycle read it
    /// (`expected`: its repo JSON then, none if it did not exist) or is being typed in.
    /// `Ok(false)`: left as it is, for the next cycle.
    fn apply(&mut self, note: &SyncNote, expected: Option<&str>) -> Result<bool, String>;
    /// Deleted in the repo: deleted here too (the safety backup still has it), unless it
    /// changed since this cycle read it. `Ok(false)`: kept, for the next cycle.
    fn remove(&mut self, id: &str, expected: &str) -> Result<bool, String>;
    fn read_attachment(&mut self, name: &str) -> Option<Vec<u8>>;
    fn has_attachment(&mut self, name: &str) -> bool;
    fn write_attachment(&mut self, name: &str, bytes: &[u8]) -> Result<(), String>;
    fn last_head(&mut self) -> Option<String>;
    fn set_last_head(&mut self, commit: &str);
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CycleReport {
    /// Notes written to the repo (added, changed or deleted there).
    pub pushed: usize,
    /// Notes taken from the repo (added or changed here).
    pub pulled: usize,
    /// Notes deleted here because they were deleted in the repo.
    pub removed_here: usize,
    pub conflicts: usize,
    /// Notes left for the next cycle: being typed in, or changed while the cycle ran.
    pub deferred: usize,
    /// Images too large to upload.
    pub skipped_large: Vec<String>,
    /// Notes whose file in the repo could not be read (left out until it is fixed there).
    pub unreadable: Vec<String>,
    /// Notes changed or added here (their windows need the new text).
    pub changed_here: Vec<String>,
    pub removed_ids: Vec<String>,
}

impl CycleReport {
    pub fn changed_anything(&self) -> bool {
        self.pushed + self.pulled + self.removed_here + self.conflicts > 0
    }
}

fn note_path(id: &str) -> String {
    format!("{NOTES_DIR}{id}.json")
}

fn attachment_path(name: &str) -> String {
    format!("{ATTACHMENTS_DIR}{name}")
}

fn local_err(message: String) -> SyncError {
    SyncError::Other(message)
}

/// A note file's contents as a note; `Err` means the file itself is damaged.
fn parse_note(id: &str, bytes: Vec<u8>) -> Result<SyncNote, String> {
    let text = String::from_utf8(bytes).map_err(|_| format!("notes/{id}.json is not text"))?;
    let note = SyncNote::from_json(&text)?;
    if note.id != id {
        return Err(format!("notes/{id}.json holds another note"));
    }
    Ok(note)
}

/// A note from the repo: `Ok(None)` if its file is damaged. Failing to download it is an
/// error of the cycle (never taken as damage, which would let this computer's version
/// replace the repo's).
fn read_note(
    remote: &mut dyn RemoteStore,
    id: &str,
    sha: &str,
) -> Result<Option<SyncNote>, SyncError> {
    let bytes = remote.read_blob(sha)?;
    Ok(parse_note(id, bytes).ok())
}

/// A note from the repo, or none if its file cannot be read (it is noted in the report and
/// left out, so one damaged file does not stop every other note from syncing).
fn fetch_note(
    remote: &mut dyn RemoteStore,
    id: &str,
    sha: &str,
    report: &mut CycleReport,
) -> Result<Option<SyncNote>, SyncError> {
    let note = read_note(remote, id, sha)?;
    if note.is_none() && !report.unreadable.iter().any(|known| known == id) {
        report.unreadable.push(id.to_string());
    }
    Ok(note)
}

/// Runs one cycle, starting over (up to a few times) when another computer commits in
/// the middle of it. Notes changed here by an attempt that had to start over stay in the
/// report, so their windows are still refreshed.
pub fn run_cycle(
    local: &mut dyn LocalStore,
    remote: &mut dyn RemoteStore,
    device_name: &str,
    now: &str,
    new_id: &mut dyn FnMut() -> String,
) -> Result<CycleReport, SyncError> {
    let mut report = CycleReport::default();
    for _ in 0..MAX_ATTEMPTS {
        // What only the last attempt can say
        report.deferred = 0;
        report.skipped_large.clear();
        report.unreadable.clear();
        match try_cycle(&mut *local, &mut *remote, device_name, now, &mut *new_id, &mut report) {
            Ok(()) => return Ok(report),
            Err(SyncError::Moved) => continue,
            Err(other) => return Err(other),
        }
    }
    Err(SyncError::Moved)
}

/// Whether anything synced changed here since the last sync (a note added, changed or
/// deleted), read from this computer alone, without asking the repo.
pub fn has_local_changes(local: &mut dyn LocalStore) -> Result<bool, String> {
    let notes: HashMap<String, String> = local
        .notes()?
        .into_iter()
        .map(|note| {
            let json = note.to_canonical_json();
            (note.id, json)
        })
        .collect();
    let bases = local.bases()?;
    Ok(differs_from_bases(notes.iter(), &bases, |id| notes.contains_key(id)))
}

/// Some note (id, repo JSON) is new or changed since its base, or a base has no note.
fn differs_from_bases<'a>(
    mut notes: impl Iterator<Item = (&'a String, &'a String)>,
    bases: &HashMap<String, Base>,
    has_note: impl Fn(&str) -> bool,
) -> bool {
    notes.any(|(id, json)| bases.get(id).map_or(true, |base| &base.json != json))
        || bases.keys().any(|id| !has_note(id))
}

struct Changes<'a> {
    local: &'a mut dyn LocalStore,
}

impl Changes<'_> {
    fn apply(&mut self, note: &SyncNote, expected: Option<&str>) -> Result<bool, SyncError> {
        self.local.apply(note, expected).map_err(local_err)
    }

    /// Backed up first, then replaced by its merged version.
    fn apply_merged(&mut self, note: &SyncNote, expected: &str) -> Result<bool, SyncError> {
        self.local.back_up(&note.id).map_err(local_err)?;
        self.local.apply(note, Some(expected)).map_err(local_err)
    }

    /// Backed up first, then deleted.
    fn remove(&mut self, id: &str, expected: &str) -> Result<bool, SyncError> {
        self.local.back_up(id).map_err(local_err)?;
        self.local.remove(id, expected).map_err(local_err)
    }

    fn set_base(&mut self, id: &str, base: Option<&Base>) -> Result<(), SyncError> {
        self.local.set_base(id, base).map_err(local_err)
    }
}

fn try_cycle(
    local: &mut dyn LocalStore,
    remote: &mut dyn RemoteStore,
    device_name: &str,
    now: &str,
    new_id: &mut dyn FnMut() -> String,
    report: &mut CycleReport,
) -> Result<(), SyncError> {
    let head = remote.head()?;
    let remote_files: HashMap<String, String> =
        head.as_ref().map(|h| h.files.clone()).unwrap_or_default();

    let local_map: HashMap<String, (SyncNote, String)> = local
        .notes()
        .map_err(local_err)?
        .into_iter()
        .map(|note| {
            let json = note.to_canonical_json();
            (note.id.clone(), (note, json))
        })
        .collect();
    let bases = local.bases().map_err(local_err)?;

    // Nothing to do: the repo is where the last cycle left it and nothing changed here
    let local_dirty = differs_from_bases(
        local_map.iter().map(|(id, (_, json))| (id, json)),
        &bases,
        |id| local_map.contains_key(id),
    );
    let head_commit = head.as_ref().map(|h| h.commit.clone());
    if !local_dirty && (head_commit.is_none() || head_commit == local.last_head()) {
        return Ok(());
    }

    if let Some(sha) = remote_files.get(FORMAT_FILE) {
        let bytes = remote.read_blob(sha)?;
        let format = serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|value| value.get("format").and_then(|f| f.as_u64()))
            .unwrap_or(FORMAT_VERSION);
        if format > FORMAT_VERSION {
            return Err(SyncError::NewerFormat);
        }
    }

    let mut remote_notes: HashMap<String, String> = HashMap::new();
    for (path, sha) in &remote_files {
        let id = path
            .strip_prefix(NOTES_DIR)
            .and_then(|rest| rest.strip_suffix(".json"));
        if let Some(id) = id.filter(|id| is_safe_id(id)) {
            remote_notes.insert(id.to_string(), sha.clone());
        }
    }

    // The repo was wiped (not even its format file is left) though notes were synced with
    // it before. Its notes are not taken as deleted (that would delete every note here):
    // this computer's notes are written to it again instead. A repo that still has its
    // format file but no notes had its last notes deleted on another computer, and that
    // deletion is carried over like any other.
    let wiped = remote_notes.is_empty() && !remote_files.contains_key(FORMAT_FILE);
    let bases = if wiped { HashMap::new() } else { bases };

    let ids: BTreeSet<String> = local_map
        .keys()
        .chain(bases.keys())
        .chain(remote_notes.keys())
        .cloned()
        .collect();

    let mut to_push: Vec<SyncNote> = Vec::new();
    let mut to_delete: Vec<String> = Vec::new();
    let mut applied: Vec<SyncNote> = Vec::new();
    let mut changes = Changes { local };

    for id in &ids {
        let here = local_map.get(id);
        let base = bases.get(id);
        let there = remote_notes.get(id);
        let changed_here = match (here, base) {
            (Some((_, json)), Some(base)) => json != &base.json,
            (None, None) => false,
            _ => true,
        };
        let changed_there = match (there, base) {
            (Some(sha), Some(base)) => sha != &base.blob_sha,
            (None, None) => false,
            _ => true,
        };

        match (changed_here, changed_there) {
            (false, false) => {}
            (true, false) => match here {
                Some((note, _)) => to_push.push(note.clone()),
                None if there.is_some() => to_delete.push(id.clone()),
                None => changes.set_base(id, None)?,
            },
            (false, true) => match there {
                Some(sha) => {
                    if changes.local.is_busy(id) {
                        report.deferred += 1;
                        continue;
                    }
                    let Some(note) = fetch_note(remote, id, sha, report)? else {
                        continue;
                    };
                    if !changes.apply(&note, here.map(|(_, json)| json.as_str()))? {
                        report.deferred += 1;
                        continue;
                    }
                    changes.set_base(
                        id,
                        Some(&Base { json: note.to_canonical_json(), blob_sha: sha.clone() }),
                    )?;
                    report.pulled += 1;
                    report.changed_here.push(id.clone());
                    applied.push(note);
                }
                None => {
                    // Unchanged here, so it is here (as it was at the last sync)
                    let Some((_, json)) = here else {
                        changes.set_base(id, None)?;
                        continue;
                    };
                    if changes.local.is_busy(id) || !changes.remove(id, json)? {
                        report.deferred += 1;
                        continue;
                    }
                    changes.set_base(id, None)?;
                    report.removed_here += 1;
                    report.removed_ids.push(id.clone());
                }
            },
            (true, true) => match (here, there) {
                (Some((local_note, local_json)), Some(sha)) => {
                    let Some(remote_note) = read_note(remote, id, sha)? else {
                        // The repo's file is damaged: this computer's version replaces it
                        to_push.push(local_note.clone());
                        continue;
                    };
                    let remote_json = remote_note.to_canonical_json();
                    let remote_base = Base { json: remote_json.clone(), blob_sha: sha.clone() };
                    if &remote_json == local_json {
                        // Both made the same change
                        changes.set_base(id, Some(&remote_base))?;
                        continue;
                    }
                    if changes.local.is_busy(id) {
                        report.deferred += 1;
                        continue;
                    }
                    let base_note = base.and_then(|b| SyncNote::from_json(&b.json).ok());
                    let merged =
                        merge_note(base_note.as_ref(), local_note, &remote_note, &mut *new_id, now);
                    let merged_json = merged.note.to_canonical_json();
                    if &merged_json != local_json {
                        // Changed here meanwhile: merged again next cycle (with no copy made yet)
                        if !changes.apply_merged(&merged.note, local_json)? {
                            report.deferred += 1;
                            continue;
                        }
                        report.changed_here.push(id.clone());
                        applied.push(merged.note.clone());
                    }
                    if let Some(copy) = merged.conflict_copy {
                        changes.apply(&copy, None)?;
                        report.conflicts += 1;
                        report.changed_here.push(copy.id.clone());
                        applied.push(copy.clone());
                        to_push.push(copy);
                    }
                    // The repo's version is now part of this note: if this cycle has to
                    // start over, it is not merged (and copied) a second time
                    changes.set_base(id, Some(&remote_base))?;
                    if merged_json != remote_json {
                        to_push.push(merged.note);
                    }
                }
                // Deleted in the repo but changed here: it comes back
                (Some((local_note, _)), None) => to_push.push(local_note.clone()),
                // Deleted here but changed in the repo: it comes back here
                (None, Some(sha)) => {
                    let Some(note) = fetch_note(remote, id, sha, report)? else {
                        continue;
                    };
                    if !changes.apply(&note, None)? {
                        report.deferred += 1;
                        continue;
                    }
                    changes.set_base(
                        id,
                        Some(&Base { json: note.to_canonical_json(), blob_sha: sha.clone() }),
                    )?;
                    report.pulled += 1;
                    report.changed_here.push(id.clone());
                    applied.push(note);
                }
                (None, None) => changes.set_base(id, None)?,
            },
        }
    }

    // Images of the notes taken from the repo that this computer does not have yet
    for note in &applied {
        for name in note.attachment_names() {
            if changes.local.has_attachment(&name) {
                continue;
            }
            if let Some(sha) = remote_files.get(&attachment_path(&name)) {
                let bytes = remote.read_blob(sha)?;
                changes
                    .local
                    .write_attachment(&name, &bytes)
                    .map_err(local_err)?;
            }
        }
    }

    // Build the commit: notes, their images, their Markdown copies, the index
    let mut file_changes: Vec<FileChange> = Vec::new();
    let mut queued: BTreeSet<String> = BTreeSet::new();
    let mut put = |file_changes: &mut Vec<FileChange>, path: String, bytes: Vec<u8>| {
        if queued.insert(path.clone()) {
            file_changes.push(FileChange::Put { path, bytes });
        }
    };
    if !remote_files.contains_key(FORMAT_FILE) && (!to_push.is_empty() || !to_delete.is_empty()) {
        put(
            &mut file_changes,
            FORMAT_FILE.to_string(),
            format!("{{\n  \"format\": {FORMAT_VERSION}\n}}\n").into_bytes(),
        );
    }
    for note in &to_push {
        put(&mut file_changes, note_path(&note.id), note.to_canonical_json().into_bytes());
        for name in note.attachment_names() {
            let path = attachment_path(&name);
            if remote_files.contains_key(&path) {
                continue;
            }
            match changes.local.read_attachment(&name) {
                Some(bytes) if bytes.len() > MAX_ATTACHMENT_BYTES => {
                    if !report.skipped_large.contains(&name) {
                        report.skipped_large.push(name);
                    }
                }
                Some(bytes) => put(&mut file_changes, path, bytes),
                None => {}
            }
        }
        let mirror_path = mirror::mirror_path(note);
        for old in remote_files.keys() {
            if mirror::is_mirror_of(old, &note.id) && *old != mirror_path {
                file_changes.push(FileChange::Delete { path: old.clone() });
            }
        }
        if note.deleted_at.is_none() {
            put(&mut file_changes, mirror_path, mirror::note_markdown(note).into_bytes());
        } else if remote_files.contains_key(&mirror_path) {
            file_changes.push(FileChange::Delete { path: mirror_path });
        }
    }
    for id in &to_delete {
        file_changes.push(FileChange::Delete { path: note_path(id) });
        for old in remote_files.keys() {
            if mirror::is_mirror_of(old, id) {
                file_changes.push(FileChange::Delete { path: old.clone() });
            }
        }
    }
    if !to_push.is_empty() || !to_delete.is_empty() {
        let notes = changes.local.notes().map_err(local_err)?;
        put(
            &mut file_changes,
            mirror::INDEX_PATH.to_string(),
            mirror::index_markdown(&notes).into_bytes(),
        );
    }

    // A note left for later, or a file that could not be read, keeps the next cycle from
    // stopping early at "nothing new" (and the warning in the status)
    let caught_up = report.deferred == 0 && report.unreadable.is_empty();
    if file_changes.is_empty() {
        if let (Some(commit), true) = (&head_commit, caught_up) {
            changes.local.set_last_head(commit);
        }
        return Ok(());
    }

    let count = to_push.len() + to_delete.len();
    let message = format!("sync: {device_name} — {count} not");
    let new_head = remote.commit(head.as_ref(), &file_changes, &message)?;
    for note in &to_push {
        if let Some(sha) = new_head.files.get(&note_path(&note.id)) {
            changes.set_base(
                &note.id,
                Some(&Base { json: note.to_canonical_json(), blob_sha: sha.clone() }),
            )?;
        }
    }
    for id in &to_delete {
        changes.set_base(id, None)?;
    }
    if caught_up {
        changes.local.set_last_head(&new_head.commit);
    }
    report.pushed += count;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::merge::CONFLICT_TAG;
    use crate::sync::model::SyncTab;
    use std::cell::RefCell;
    use std::collections::hash_map::DefaultHasher;
    use std::collections::{BTreeMap, HashSet};
    use std::hash::{Hash, Hasher};
    use std::rc::Rc;

    fn sha_of(bytes: &[u8]) -> String {
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        format!("{:016x}", hasher.finish())
    }

    #[derive(Default)]
    struct Repo {
        commits: usize,
        files: BTreeMap<String, Vec<u8>>,
    }

    impl Repo {
        fn head(&self) -> Option<RemoteHead> {
            (self.commits > 0).then(|| RemoteHead {
                commit: format!("c{}", self.commits),
                files: self
                    .files
                    .iter()
                    .map(|(path, bytes)| (path.clone(), sha_of(bytes)))
                    .collect(),
            })
        }

        fn write(&mut self, changes: &[FileChange]) {
            for change in changes {
                match change {
                    FileChange::Put { path, bytes } => {
                        self.files.insert(path.clone(), bytes.clone());
                    }
                    FileChange::Delete { path } => {
                        self.files.remove(path);
                    }
                }
            }
            self.commits += 1;
        }

        fn text(&self, path: &str) -> Option<String> {
            self.files.get(path).map(|b| String::from_utf8(b.clone()).unwrap())
        }
    }

    /// One computer's connection to the shared in-memory repo.
    struct FakeRemote {
        repo: Rc<RefCell<Repo>>,
        /// Another computer commits this just before this one's next commit.
        race: Option<Vec<FileChange>>,
    }

    impl RemoteStore for FakeRemote {
        fn head(&mut self) -> Result<Option<RemoteHead>, SyncError> {
            Ok(self.repo.borrow().head())
        }

        fn read_blob(&mut self, sha: &str) -> Result<Vec<u8>, SyncError> {
            self.repo
                .borrow()
                .files
                .values()
                .find(|bytes| sha_of(bytes) == sha)
                .cloned()
                .ok_or_else(|| SyncError::Other("no such blob".to_string()))
        }

        fn commit(
            &mut self,
            parent: Option<&RemoteHead>,
            changes: &[FileChange],
            _message: &str,
        ) -> Result<RemoteHead, SyncError> {
            if let Some(race) = self.race.take() {
                self.repo.borrow_mut().write(&race);
            }
            let mut repo = self.repo.borrow_mut();
            if parent.map(|p| p.commit.clone()) != repo.head().map(|h| h.commit) {
                return Err(SyncError::Moved);
            }
            repo.write(changes);
            Ok(repo.head().unwrap())
        }
    }

    #[derive(Default)]
    struct Computer {
        notes: BTreeMap<String, SyncNote>,
        bases: HashMap<String, Base>,
        busy: HashSet<String>,
        attachments: HashMap<String, Vec<u8>>,
        last_head: Option<String>,
        /// Notes backed up before a deletion or merge, in order
        backed_up: Vec<String>,
        /// Saved by the user while the next cycle is running (just before it writes)
        typed_mid_cycle: Option<SyncNote>,
    }

    impl LocalStore for Computer {
        fn notes(&mut self) -> Result<Vec<SyncNote>, String> {
            Ok(self.notes.values().cloned().collect())
        }
        fn bases(&mut self) -> Result<HashMap<String, Base>, String> {
            Ok(self.bases.clone())
        }
        fn set_base(&mut self, id: &str, base: Option<&Base>) -> Result<(), String> {
            match base {
                Some(base) => self.bases.insert(id.to_string(), base.clone()),
                None => self.bases.remove(id),
            };
            Ok(())
        }
        fn is_busy(&mut self, id: &str) -> bool {
            self.busy.contains(id)
        }
        fn back_up(&mut self, id: &str) -> Result<(), String> {
            self.backed_up.push(id.to_string());
            Ok(())
        }
        fn apply(&mut self, note: &SyncNote, expected: Option<&str>) -> Result<bool, String> {
            if let Some(typed) = self.typed_mid_cycle.take() {
                self.notes.insert(typed.id.clone(), typed);
            }
            let current = self.notes.get(&note.id).map(|n| n.to_canonical_json());
            if self.busy.contains(&note.id) || current.as_deref() != expected {
                return Ok(false);
            }
            self.notes.insert(note.id.clone(), note.clone());
            Ok(true)
        }
        fn remove(&mut self, id: &str, expected: &str) -> Result<bool, String> {
            let current = self.notes.get(id).map(|n| n.to_canonical_json());
            if current.as_deref() != Some(expected) {
                return Ok(false);
            }
            self.notes.remove(id);
            Ok(true)
        }
        fn read_attachment(&mut self, name: &str) -> Option<Vec<u8>> {
            self.attachments.get(name).cloned()
        }
        fn has_attachment(&mut self, name: &str) -> bool {
            self.attachments.contains_key(name)
        }
        fn write_attachment(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
            self.attachments.insert(name.to_string(), bytes.to_vec());
            Ok(())
        }
        fn last_head(&mut self) -> Option<String> {
            self.last_head.clone()
        }
        fn set_last_head(&mut self, commit: &str) {
            self.last_head = Some(commit.to_string());
        }
    }

    struct World {
        repo: Rc<RefCell<Repo>>,
        a: Computer,
        b: Computer,
        ids: usize,
    }

    impl World {
        fn new() -> World {
            World { repo: Rc::new(RefCell::new(Repo::default())), a: Computer::default(), b: Computer::default(), ids: 0 }
        }

        fn sync(&mut self, which: char) -> CycleReport {
            self.sync_racing(which, None)
        }

        fn sync_racing(&mut self, which: char, race: Option<Vec<FileChange>>) -> CycleReport {
            let mut remote = FakeRemote { repo: self.repo.clone(), race };
            let ids = &mut self.ids;
            let mut new_id = move || {
                *ids += 1;
                format!("copy-{}", *ids)
            };
            let computer = if which == 'a' { &mut self.a } else { &mut self.b };
            run_cycle(computer, &mut remote, "PC", "2026-12-10T13:00:00.000Z", &mut new_id)
                .expect("sync cycle")
        }
    }

    fn note(id: &str, text: &str) -> SyncNote {
        SyncNote {
            id: id.to_string(),
            title: "Yemek".to_string(),
            title_color: None,
            color: "amber".to_string(),
            tags: vec![],
            is_archived: false,
            deleted_at: None,
            reminder_at: None,
            is_locked: false,
            is_obscured: false,
            created_at: "2026-12-01T10:00:00.000Z".to_string(),
            updated_at: "2026-12-10T10:00:00.000Z".to_string(),
            tabs: vec![
                SyncTab { id: format!("{id}-t1"), title: "Sayfa 1".to_string(), content: text.to_string(), position: 0 },
                SyncTab { id: format!("{id}-t2"), title: "Sayfa 2".to_string(), content: "<p>İki</p>".to_string(), position: 1 },
            ],
        }
    }

    fn edit(computer: &mut Computer, id: &str, tab: usize, text: &str, at: &str) {
        let note = computer.notes.get_mut(id).unwrap();
        note.tabs[tab].content = text.to_string();
        note.updated_at = at.to_string();
    }

    /// Both computers synced with each other: A, then B, then A again.
    fn settle(world: &mut World) {
        world.sync('a');
        world.sync('b');
        world.sync('a');
    }

    #[test]
    fn a_note_written_on_one_computer_appears_on_the_other() {
        let mut world = World::new();
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));

        let first = world.sync('a');
        assert_eq!(first.pushed, 1);
        {
            let repo = world.repo.borrow();
            assert!(repo.files.contains_key("notes/n1.json"));
            assert!(repo.files.contains_key(FORMAT_FILE));
            assert!(repo.files.contains_key("read/yemek-n1.md"));
            assert!(repo.files.contains_key(mirror::INDEX_PATH));
        }

        let second = world.sync('b');
        assert_eq!(second.pulled, 1);
        assert_eq!(world.b.notes.get("n1"), world.a.notes.get("n1"));
        assert_eq!(second.changed_here, vec!["n1".to_string()]);
    }

    #[test]
    fn nothing_changed_makes_no_commit() {
        let mut world = World::new();
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));
        settle(&mut world);
        let commits = world.repo.borrow().commits;
        let report = world.sync('a');
        assert!(!report.changed_anything());
        world.sync('b');
        assert_eq!(world.repo.borrow().commits, commits);
    }

    #[test]
    fn edits_to_different_tabs_on_both_computers_merge() {
        let mut world = World::new();
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));
        settle(&mut world);

        edit(&mut world.a, "n1", 0, "<p>Süt, yumurta</p>", "2026-12-10T11:00:00.000Z");
        edit(&mut world.b, "n1", 1, "<p>İki, üç</p>", "2026-12-10T12:00:00.000Z");
        settle(&mut world);

        let a = world.a.notes.get("n1").unwrap();
        assert_eq!(a.tabs[0].content, "<p>Süt, yumurta</p>");
        assert_eq!(a.tabs[1].content, "<p>İki, üç</p>");
        assert_eq!(world.a.notes, world.b.notes);
        assert_eq!(world.a.notes.len(), 1);
        // B's own version was backed up before the merge replaced it
        assert_eq!(world.b.backed_up, vec!["n1".to_string()]);
    }

    #[test]
    fn local_changes_are_found_without_asking_the_repo() {
        let mut world = World::new();
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));
        assert!(has_local_changes(&mut world.a).unwrap());
        settle(&mut world);
        assert!(!has_local_changes(&mut world.a).unwrap());
        assert!(!has_local_changes(&mut world.b).unwrap());

        edit(&mut world.a, "n1", 0, "<p>Çay</p>", "2026-12-10T11:00:00.000Z");
        assert!(has_local_changes(&mut world.a).unwrap());
        world.sync('a');
        assert!(!has_local_changes(&mut world.a).unwrap());

        world.b.notes.remove("n1");
        assert!(has_local_changes(&mut world.b).unwrap());
    }

    #[test]
    fn the_same_tab_edited_on_both_keeps_both_texts_everywhere() {
        let mut world = World::new();
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));
        settle(&mut world);

        edit(&mut world.a, "n1", 0, "<p>A yazdı</p>", "2026-12-10T11:00:00.000Z");
        edit(&mut world.b, "n1", 0, "<p>B yazdı</p>", "2026-12-10T12:00:00.000Z");
        world.sync('a');
        let report = world.sync('b');
        assert_eq!(report.conflicts, 1);
        world.sync('a');

        assert_eq!(world.a.notes, world.b.notes);
        assert_eq!(world.a.notes.len(), 2);
        let texts: Vec<&str> = world
            .a
            .notes
            .values()
            .map(|n| n.tabs[0].content.as_str())
            .collect();
        assert!(texts.contains(&"<p>A yazdı</p>"));
        assert!(texts.contains(&"<p>B yazdı</p>"));
        let copies = world
            .a
            .notes
            .values()
            .filter(|n| n.tags.iter().any(|t| t == CONFLICT_TAG))
            .count();
        assert_eq!(copies, 1);

        // Settled: no further conflict copies
        settle(&mut world);
        assert_eq!(world.a.notes.len(), 2);
    }

    #[test]
    fn trash_and_permanent_delete_carry_over() {
        let mut world = World::new();
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));
        world.a.notes.insert("n2".to_string(), note("n2", "<p>Çay</p>"));
        settle(&mut world);

        let trashed = world.a.notes.get_mut("n1").unwrap();
        trashed.deleted_at = Some("2026-12-10T11:00:00.000Z".to_string());
        trashed.updated_at = "2026-12-10T11:00:00.000Z".to_string();
        world.a.notes.remove("n2");
        world.sync('a');
        {
            let repo = world.repo.borrow();
            assert!(!repo.files.contains_key("notes/n2.json"));
            assert!(!repo.files.keys().any(|p| mirror::is_mirror_of(p, "n2")));
            // A trashed note has no Markdown copy
            assert!(!repo.files.keys().any(|p| mirror::is_mirror_of(p, "n1")));
        }

        world.b.backed_up.clear();
        let report = world.sync('b');
        assert_eq!(report.removed_ids, vec!["n2".to_string()]);
        assert!(world.b.notes.get("n1").unwrap().deleted_at.is_some());
        assert!(!world.b.notes.contains_key("n2"));
        // Only the deleted note was backed up: the trashed one just took the repo's version
        assert_eq!(world.b.backed_up, vec!["n2".to_string()]);

        // And it does not come back
        settle(&mut world);
        assert!(!world.a.notes.contains_key("n2"));
        assert!(!world.b.notes.contains_key("n2"));
    }

    #[test]
    fn a_note_deleted_on_one_computer_but_edited_on_the_other_comes_back() {
        let mut world = World::new();
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));
        settle(&mut world);

        world.a.notes.remove("n1");
        world.sync('a');
        edit(&mut world.b, "n1", 0, "<p>Hâlâ lazım</p>", "2026-12-10T12:00:00.000Z");
        world.sync('b');
        world.sync('a');
        assert_eq!(world.a.notes.get("n1").unwrap().tabs[0].content, "<p>Hâlâ lazım</p>");
    }

    #[test]
    fn a_note_being_typed_in_waits_for_the_next_cycle() {
        let mut world = World::new();
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));
        settle(&mut world);

        edit(&mut world.a, "n1", 0, "<p>Yeni</p>", "2026-12-10T11:00:00.000Z");
        world.sync('a');
        world.b.busy.insert("n1".to_string());
        let report = world.sync('b');
        assert_eq!(report.deferred, 1);
        assert_eq!(world.b.notes.get("n1").unwrap().tabs[0].content, "<p>Süt</p>");

        world.b.busy.clear();
        world.sync('b');
        assert_eq!(world.b.notes.get("n1").unwrap().tabs[0].content, "<p>Yeni</p>");
    }

    #[test]
    fn text_saved_while_a_cycle_runs_is_never_overwritten() {
        let mut world = World::new();
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));
        settle(&mut world);

        edit(&mut world.a, "n1", 0, "<p>A</p>", "2026-12-10T11:00:00.000Z");
        world.sync('a');
        // B saves new text in the other tab while its cycle is fetching A's version
        let mut typed = world.b.notes.get("n1").unwrap().clone();
        typed.tabs[1].content = "<p>B</p>".to_string();
        typed.updated_at = "2026-12-10T12:00:00.000Z".to_string();
        world.b.typed_mid_cycle = Some(typed);

        let report = world.sync('b');
        assert_eq!(report.deferred, 1);
        let b = world.b.notes.get("n1").unwrap();
        assert_eq!(b.tabs[1].content, "<p>B</p>");
        assert_eq!(b.tabs[0].content, "<p>Süt</p>");

        // The next cycle merges both
        settle(&mut world);
        let b = world.b.notes.get("n1").unwrap();
        assert_eq!(b.tabs[0].content, "<p>A</p>");
        assert_eq!(b.tabs[1].content, "<p>B</p>");
        assert_eq!(world.a.notes, world.b.notes);
    }

    #[test]
    fn one_unreadable_note_file_does_not_stop_the_others() {
        let mut world = World::new();
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));
        world.sync('a');
        world.repo.borrow_mut().write(&[FileChange::Put {
            path: note_path("bad"),
            bytes: b"{ \"id\": \"bad\", oops".to_vec(),
        }]);

        let report = world.sync('b');
        assert_eq!(report.unreadable, vec!["bad".to_string()]);
        assert!(world.b.notes.contains_key("n1"));
        assert!(!world.b.notes.contains_key("bad"));
        // Still reported on the next cycle, though nothing changed
        assert_eq!(world.sync('b').unreadable, vec!["bad".to_string()]);

        // A note whose file was damaged after it synced: an edit here repairs the file
        let good = world.repo.borrow().files.get(&note_path("n1")).cloned().unwrap();
        world.repo.borrow_mut().write(&[FileChange::Put {
            path: note_path("n1"),
            bytes: b"not json".to_vec(),
        }]);
        edit(&mut world.a, "n1", 0, "<p>Onarıldı</p>", "2026-12-10T13:00:00.000Z");
        world.sync('a');
        assert_ne!(world.repo.borrow().files.get(&note_path("n1")), Some(&good));
        world.sync('b');
        assert_eq!(world.b.notes.get("n1").unwrap().tabs[0].content, "<p>Onarıldı</p>");
    }

    #[test]
    fn notes_changed_before_a_retry_are_still_reported() {
        let mut world = World::new();
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));
        settle(&mut world);

        // A pulls B's new note, then its own commit races with another one
        world.b.notes.insert("n2".to_string(), note("n2", "<p>Çay</p>"));
        world.sync('b');
        edit(&mut world.a, "n1", 0, "<p>A</p>", "2026-12-10T11:00:00.000Z");
        let other = note("n9", "<p>Başka</p>");
        let race = vec![FileChange::Put {
            path: note_path("n9"),
            bytes: other.to_canonical_json().into_bytes(),
        }];
        let report = world.sync_racing('a', Some(race));
        assert!(report.changed_here.contains(&"n2".to_string()));
        assert!(report.changed_here.contains(&"n9".to_string()));
    }

    #[test]
    fn a_commit_from_another_computer_mid_cycle_is_retried() {
        let mut world = World::new();
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));
        settle(&mut world);

        // B commits a new note while A is building its commit
        let other = note("n9", "<p>B'den</p>");
        let race = vec![FileChange::Put {
            path: note_path("n9"),
            bytes: other.to_canonical_json().into_bytes(),
        }];
        edit(&mut world.a, "n1", 0, "<p>A</p>", "2026-12-10T11:00:00.000Z");
        let report = world.sync_racing('a', Some(race));
        assert_eq!(report.pushed, 1);
        assert!(world.a.notes.contains_key("n9"));
        let repo = world.repo.borrow();
        assert!(repo.text("notes/n1.json").unwrap().contains("<p>A</p>"));
        assert!(repo.files.contains_key("notes/n9.json"));
    }

    #[test]
    fn images_travel_with_their_note_and_huge_ones_are_skipped() {
        let mut world = World::new();
        let mut n1 = note("n1", "<p><img src=\"stash-sync://attachments/small.png\"></p>");
        n1.tabs[1].content = "<p><img src=\"stash-sync://attachments/huge.png\"></p>".to_string();
        world.a.notes.insert("n1".to_string(), n1);
        world.a.attachments.insert("small.png".to_string(), vec![1, 2, 3]);
        world.a.attachments.insert("huge.png".to_string(), vec![0; MAX_ATTACHMENT_BYTES + 1]);

        let report = world.sync('a');
        assert_eq!(report.skipped_large, vec!["huge.png".to_string()]);
        assert!(world.repo.borrow().files.contains_key("attachments/small.png"));
        assert!(!world.repo.borrow().files.contains_key("attachments/huge.png"));

        world.sync('b');
        assert_eq!(world.b.attachments.get("small.png"), Some(&vec![1, 2, 3]));
        assert!(!world.b.attachments.contains_key("huge.png"));
    }

    #[test]
    fn a_renamed_note_replaces_its_markdown_copy() {
        let mut world = World::new();
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));
        world.sync('a');
        let renamed = world.a.notes.get_mut("n1").unwrap();
        renamed.title = "Market".to_string();
        world.sync('a');
        let repo = world.repo.borrow();
        assert!(repo.files.contains_key("read/market-n1.md"));
        assert!(!repo.files.contains_key("read/yemek-n1.md"));
    }

    #[test]
    fn deleting_the_last_notes_on_one_computer_deletes_them_on_the_other() {
        let mut world = World::new();
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));
        world.a.notes.insert("n2".to_string(), note("n2", "<p>Çay</p>"));
        settle(&mut world);

        world.a.notes.clear();
        world.sync('a');
        assert!(world.repo.borrow().files.keys().all(|path| !path.starts_with(NOTES_DIR)));

        let report = world.sync('b');
        assert_eq!(report.removed_here, 2);
        assert!(world.b.notes.is_empty());
        // And nothing comes back on either side
        settle(&mut world);
        assert!(world.a.notes.is_empty() && world.b.notes.is_empty());
    }

    #[test]
    fn an_emptied_repo_gets_the_notes_again_instead_of_deleting_them_here() {
        let mut world = World::new();
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));
        settle(&mut world);
        let wiped: Vec<FileChange> = world
            .repo
            .borrow()
            .files
            .keys()
            .map(|path| FileChange::Delete { path: path.clone() })
            .collect();
        world.repo.borrow_mut().write(&wiped);

        world.sync('b');
        assert!(world.b.notes.contains_key("n1"));
        assert!(world.repo.borrow().files.contains_key("notes/n1.json"));
    }

    #[test]
    fn a_repo_from_a_newer_stash_is_left_alone() {
        let mut world = World::new();
        world.repo.borrow_mut().write(&[FileChange::Put {
            path: FORMAT_FILE.to_string(),
            bytes: b"{\"format\": 2}".to_vec(),
        }]);
        world.a.notes.insert("n1".to_string(), note("n1", "<p>Süt</p>"));
        let mut remote = FakeRemote { repo: world.repo.clone(), race: None };
        let mut new_id = || "x".to_string();
        let result = run_cycle(&mut world.a, &mut remote, "PC", "now", &mut new_id);
        assert_eq!(result, Err(SyncError::NewerFormat));
    }
}
