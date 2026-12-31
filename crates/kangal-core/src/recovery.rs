// SPDX-License-Identifier: AGPL-3.0-or-later
//! Recovery after a crash (docs/design/recovery.md).
//!
//! For every open document with unsaved changes the program keeps a
//! **recovery record** outside the document's own file. For a part: the
//! document as last stored / opened / created (the `.kpart` text, or "a
//! new part") plus the journal steps recorded since; after a crash the
//! document is rebuilt by loading the snapshot and replaying the steps with
//! `Session::replay`. For a product or a drawing: the whole document as it
//! is now, written again on each change (much of their editing happens in
//! the workspace, outside the journal).
//!
//! This module owns the record format and the logic as plain data and pure
//! functions. A front end only stores blobs through [`RecoveryStore`] (a
//! directory of files on the desktop, local storage in a browser, memory in
//! tests) and calls [`Recovery::sync`] after each frame / tool call.
//!
//! Record text, JSON lines: a header line with the snapshot, then one line per
//! step. A line that cannot be read ends the record (a crash can cut the
//! last line): what came before it is kept.
//!
//! ```text
//! {"openkangal_recovery":1,"kind":"part","document":"<uuid>","name":"Part1","location":null,"snapshot":null}
//! {"t":1700000000,"s":{"step":"run","command":"sketch"}}
//! ```

#[path = "recovery_others.rs"]
mod others;

use crate::doc::{DocState, Document};
use crate::held::Shared;
use crate::journal::{Journal, Step};
use crate::recovery_view;
use crate::session::Session;
use crate::workspace::{DocumentId, Workspace};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// The record form this program writes and reads.
pub const VERSION: u32 = 1;

const HEADER_KEY: &str = crate::name::key::RECOVERY;

/// A browser keeps one record up to this many bytes (local storage holds a few
/// MB for all of a site). A document whose snapshot is larger keeps none.
pub const WEB_LIMIT: usize = 1_000_000;

/// Why a store did not take a record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// The record would not fit (browser storage).
    TooLarge,
    /// Anything else, in words.
    Failed(String),
}

/// Where recovery records are kept: one blob per document, named by a key
/// (letters, digits, `-` and `_`). `Send`: a document is recovered on a
/// worker (docs/design/long-operations.md).
pub trait RecoveryStore: Send {
    /// The keys of all records.
    fn list(&self) -> Vec<String>;
    /// The text of record `key`.
    fn read(&self, key: &str) -> Option<String>;
    /// Replaces record `key` as a whole: all or nothing (a desktop writes a
    /// temp file and renames it).
    fn write(&mut self, key: &str, text: &str) -> Result<(), StoreError>;
    /// Adds `text` to the end of record `key`.
    fn append(&mut self, key: &str, text: &str) -> Result<(), StoreError>;
    /// Removes record `key` (no error when it is not there).
    fn remove(&mut self, key: &str);

    /// Whether more than one program run can use this store at once (the
    /// desktop's folder): each run then marks the records it keeps, and a
    /// run never offers the records of another one that is still running
    /// (see [`Keeper`]). A browser's store keeps its behaviour.
    fn tracks_runs(&self) -> bool {
        false
    }
    /// When record `key` was last written (seconds since 1970, UTC), when the
    /// store can tell.
    fn written_at(&self, _key: &str) -> Option<u64> {
        None
    }
    /// Takes away what runs that ended in the middle of a write left behind
    /// beside the records.
    fn remove_leftovers(&mut self) {}

    /// This program run, `run`, holds the store while it runs (a desktop:
    /// a lock the operating system lets go of when the process ends).
    fn hold_run(&mut self, _run: &str) {}
    /// The run ends normally: its hold goes.
    fn release_run(&mut self, _run: &str) {}
    /// Whether another run `run` still holds the store, when the store can
    /// tell (`None`: it cannot; the run's heartbeat decides).
    fn run_held(&self, _run: &str) -> Option<bool> {
        None
    }
}

/// A run's mark in a store that tracks runs (`RecoveryStore::tracks_runs`),
/// stored under the key `run-<id>`: when it last said it was alive and the
/// records it keeps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunMark {
    #[serde(rename = "openkangal_run")]
    pub version: u32,
    /// Seconds since 1970 of its last heartbeat, if it has a clock.
    pub beat: Option<u64>,
    /// The keys of the records it keeps.
    pub records: Vec<String>,
}

/// The key prefix of run marks.
pub(crate) const RUN_PREFIX: &str = "run-";
/// A running program says it is alive this often (seconds), while it runs
/// (front ends wake up for it).
pub const HEARTBEAT: u64 = 30;
/// A run whose last heartbeat is older than this (seconds) has ended, when
/// the store cannot tell by itself (`RecoveryStore::run_held`).
pub const RUN_TIMEOUT: u64 = 4 * HEARTBEAT;

/// A store in memory (tests); clones share what they hold, as a restart
/// would find the files again.
#[derive(Clone, Debug, Default)]
pub struct MemoryRecoveryStore(pub Shared<BTreeMap<String, String>>);

impl RecoveryStore for MemoryRecoveryStore {
    fn list(&self) -> Vec<String> {
        self.0.borrow().keys().cloned().collect()
    }

    fn read(&self, key: &str) -> Option<String> {
        self.0.borrow().get(key).cloned()
    }

    fn write(&mut self, key: &str, text: &str) -> Result<(), StoreError> {
        self.0.borrow_mut().insert(key.to_owned(), text.to_owned());
        Ok(())
    }

    fn append(&mut self, key: &str, text: &str) -> Result<(), StoreError> {
        self.0
            .borrow_mut()
            .entry(key.to_owned())
            .or_default()
            .push_str(text);
        Ok(())
    }

    fn remove(&mut self, key: &str) {
        self.0.borrow_mut().remove(key);
    }
}

/// What kind of document a record holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DocKind {
    /// A part: a snapshot (or a new part) and the journal steps since.
    #[default]
    Part,
    /// A product: the whole document, no steps.
    Product,
    /// A drawing: the whole document, no steps.
    Drawing,
    /// An analysis: the whole document, no steps.
    Analysis,
    /// A design graph: the whole document, no steps.
    Graph,
}

impl DocKind {
    pub fn of(doc: &Document) -> DocKind {
        if doc.is_product() {
            DocKind::Product
        } else if doc.is_drawing() {
            DocKind::Drawing
        } else if doc.is_analysis() {
            DocKind::Analysis
        } else if doc.is_design_loop() {
            DocKind::Graph
        } else {
            DocKind::Part
        }
    }

    /// Is the record of this kind the whole document, written again on
    /// each change, rather than a snapshot and steps?
    pub fn whole(self) -> bool {
        self != DocKind::Part
    }

    /// A new, empty document of this kind named `name` (a record without
    /// a snapshot).
    pub fn new_document(self, name: &str) -> Document {
        match self {
            DocKind::Part => Document::new(),
            DocKind::Product => Document::new_product(name.to_owned()),
            DocKind::Drawing => Document::new_drawing(name.to_owned()),
            DocKind::Analysis => Document::new_analysis(name.to_owned()),
            DocKind::Graph => Document::new_design_loop(name.to_owned()),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Header {
    #[serde(rename = "openkangal_recovery")]
    version: u32,
    kind: DocKind,
    /// The permanent id of the document (`FileMeta::id`).
    document: String,
    name: String,
    location: Option<String>,
    /// [`Record::file`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<u64>,
    /// When the document last changed, of a record without steps, which
    /// have the time otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    changed: Option<u64>,
    /// The `.kpart` text the steps start from; `None`: a new part.
    snapshot: Option<String>,
}

#[derive(Serialize)]
struct LineOut<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    t: Option<u64>,
    s: &'a Step,
}

#[derive(Deserialize)]
struct LineIn {
    #[serde(default)]
    t: Option<u64>,
    s: Step,
}

/// Why a record cannot be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordError {
    /// Not a recovery record (or its header is cut).
    Unreadable,
    /// Written by a newer program.
    Newer(u64),
}

/// What a recovery record holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// The key it is stored under (set by [`records`]; not part of the text).
    pub key: String,
    /// The permanent id of the document.
    pub document: String,
    pub name: String,
    pub location: Option<String>,
    /// The mark of what the file held when it was last read or saved here: a
    /// save after the recovery asks when somebody else has changed it since.
    pub file: Option<u64>,
    /// What kind of document it is.
    pub kind: DocKind,
    /// The text of the document as last stored (a part) or as it is (a
    /// product, a drawing); `None`: a new document of `kind`.
    pub snapshot: Option<String>,
    /// The steps since, oldest first.
    pub steps: Vec<Step>,
    /// When the document last changed (seconds since 1970, UTC): the time of
    /// the last step, that of the header without steps, else when the record
    /// was written, if the store can tell.
    pub last_at: Option<u64>,
    /// A line that could not be read (a cut last line) ended the steps early.
    pub damaged: bool,
}

impl Record {
    /// The header line, ending in a newline.
    pub fn header_text(&self) -> String {
        let header = Header {
            version: VERSION,
            kind: self.kind,
            document: self.document.clone(),
            name: self.name.clone(),
            location: self.location.clone(),
            file: self.file,
            changed: self.last_at.filter(|_| self.steps.is_empty()),
            snapshot: self.snapshot.clone(),
        };
        let mut text = serde_json::to_string(&header).unwrap_or_default();
        text.push('\n');
        text
    }

    /// The line of one step, ending in a newline.
    pub fn step_text(step: &Step, at: Option<u64>) -> String {
        let mut text = serde_json::to_string(&LineOut { t: at, s: step }).unwrap_or_default();
        text.push('\n');
        text
    }

    /// The whole record as text.
    pub fn text(&self) -> String {
        let mut text = self.header_text();
        for step in &self.steps {
            text.push_str(&Record::step_text(step, self.last_at));
        }
        text
    }

    /// Reads a record. A step line that cannot be read ends the steps (and
    /// sets `damaged`); an unreadable header is an error.
    pub fn parse(text: &str) -> Result<Record, RecordError> {
        let mut lines = crate::format::without_bom(text)
            .lines()
            .filter(|l| !l.trim().is_empty());
        let first = lines.next().ok_or(RecordError::Unreadable)?;
        let value: serde_json::Value =
            serde_json::from_str(first).map_err(|_| RecordError::Unreadable)?;
        let version = value
            .get(HEADER_KEY)
            .and_then(serde_json::Value::as_u64)
            .ok_or(RecordError::Unreadable)?;
        if version > u64::from(VERSION) {
            return Err(RecordError::Newer(version));
        }
        // Versions start at 1: a version 0 was never written.
        if version == 0 {
            return Err(RecordError::Unreadable);
        }
        let header: Header = serde_json::from_value(value).map_err(|_| RecordError::Unreadable)?;
        let mut record = Record {
            key: String::new(),
            document: header.document,
            name: header.name,
            location: header.location,
            file: header.file,
            kind: header.kind,
            snapshot: header.snapshot,
            steps: Vec::new(),
            last_at: header.changed,
            damaged: false,
        };
        for line in lines {
            match serde_json::from_str::<LineIn>(line) {
                Ok(l) => {
                    record.steps.push(l.s);
                    if l.t.is_some() {
                        record.last_at = l.t;
                    }
                }
                Err(_) => {
                    record.damaged = true;
                    break;
                }
            }
        }
        Ok(record)
    }

    /// The steps as a journal (what `Session::replay` takes).
    pub fn journal(&self) -> Journal {
        Journal {
            start: None,
            steps: self.steps.clone(),
        }
    }

    /// When the document last changed, as `2026-11-18T09:30:00Z`.
    pub fn last_at_text(&self) -> Option<String> {
        self.last_at.map(crate::platform::rfc3339)
    }
}

/// A key a store may use: letters, digits, `-` and `_` (a document id is a
/// UUID; anything else in a file's id is replaced).
pub fn key_of(document_id: &str) -> String {
    let key: String = document_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    if key.is_empty() {
        "document".into()
    } else {
        key
    }
}

/// The readable records of `store`, the most recently written first (records
/// without a time last, by key). The others are
/// [`crate::recovery_unreadable::unreadable`].
pub fn records(store: &dyn RecoveryStore) -> Vec<Record> {
    let mut all: Vec<Record> = store
        .list()
        .into_iter()
        .filter_map(|key| {
            let mut record = Record::parse(&store.read(&key)?).ok()?;
            record.last_at = record.last_at.or_else(|| store.written_at(&key));
            record.key = key;
            Some(record)
        })
        .collect();
    all.sort_by(|a, b| {
        b.last_at
            .cmp(&a.last_at)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.key.cmp(&b.key))
    });
    all
}

/// What `Workspace::restore_document` did.
#[derive(Clone, Debug, PartialEq)]
pub struct Restored {
    pub document: DocumentId,
    /// The replay of the steps; a failure keeps what was rebuilt up to it.
    pub replay: crate::ReplayResult,
}

impl Restored {
    /// `Some(message)` when the replay stopped part way, in `lang`.
    pub fn stopped_text(&self, name: &str, lang: crate::i18n::Lang) -> Option<String> {
        let f = self.replay.failure.as_ref()?;
        Some(
            crate::i18n::tr(lang, "recovery_stopped")
                .replace("{name}", name)
                .replace("{step}", &f.step.to_string())
                .replace("{reason}", &f.reason),
        )
    }
}

/// Something the store could not do, for the status line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// A document is too large for the store: it has no record.
    TooLarge { name: String },
    /// The store failed.
    Failed { name: String, reason: String },
}

/// What one `sync` found worth telling.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub problems: Vec<Problem>,
}

struct Written {
    /// The key the record is stored under.
    key: String,
    /// `(serial, epoch, name, location)` of what the header says.
    header: Option<(u64, u64, String, Option<String>)>,
    /// What the session looked like at the last look: nothing to do when
    /// it is the same.
    seen: Option<(u64, u64, u64)>,
    /// Steps stored, and the last of them (to see a changed one).
    steps: usize,
    last: Option<Step>,
    /// The steps before this one are in the record's snapshot (it was
    /// written whole after [`STEP_LIMIT`] steps); the record holds those
    /// from here on.
    first: usize,
    /// An Undo or Redo since the record was written whole: it may reach a
    /// state from before the snapshot, which has no history.
    undone: bool,
    /// The store said "too large" for this snapshot: no more attempts.
    skipped: bool,
    /// A product or a drawing: the state its record holds, and when it was
    /// written (seconds).
    whole: Option<(DocState, Option<u64>)>,
    /// The view stored beside the record.
    view: recovery_view::Seen,
    /// The store may hold a record under the key.
    stored: bool,
}

/// What a front end keeps to write recovery records: which document has which
/// record and how far it is written. One per workspace.
#[derive(Default)]
pub struct Recovery {
    written: HashMap<DocumentId, Written>,
    reported: bool,
}

/// A part record holds at most about this many steps: beyond, the next
/// time the part is at rest (no command, no sketch open), its record is
/// written again as the part is now with no steps, so neither the record
/// nor a replay of it grows without end in a long session.
pub const STEP_LIMIT: usize = 1000;

/// Steps still being folded (a drag) are written when the next step comes.
fn pending(step: &Step) -> bool {
    matches!(step, Step::Drag { .. } | Step::DragLabel { .. })
}

impl Recovery {
    pub fn new() -> Recovery {
        Recovery::default()
    }

    /// Brings the records in `store` in line with the documents of `ws`:
    /// a record for each document with unsaved changes (written whole when
    /// its snapshot changed, else extended by the new steps), none for a
    /// document that is saved, unchanged or closed. With `enabled` false
    /// nothing is written and the records this program wrote are removed.
    pub fn sync(
        &mut self,
        ws: &Workspace,
        store: &mut dyn RecoveryStore,
        enabled: bool,
    ) -> SyncReport {
        let mut report = SyncReport::default();
        if !enabled {
            self.clear(store);
            return report;
        }
        let open: Vec<DocumentId> = ws.documents().iter().map(|d| d.id).collect();
        let gone: Vec<DocumentId> = self
            .written
            .keys()
            .filter(|id| !open.contains(id))
            .copied()
            .collect();
        for id in gone {
            if let Some(w) = self.written.remove(&id) {
                recovery_view::remove(store, &w.key);
            }
        }
        for id in open {
            let Some(session) = ws.document(id) else {
                continue;
            };
            self.sync_document(id, session, store, &mut report);
            let kept = |w: &&mut Written| w.stored && w.header.is_some();
            if let Some(w) = self.written.get_mut(&id).filter(kept) {
                let now = crate::platform::now_secs();
                recovery_view::write(store, &w.key, session, &mut w.view, now);
            }
        }
        report
    }

    fn sync_document(
        &mut self,
        id: DocumentId,
        s: &Session,
        store: &mut dyn RecoveryStore,
        report: &mut SyncReport,
    ) {
        if !self.written.contains_key(&id) {
            let key = self.free_key(&key_of(&s.cx.doc.meta.id), store);
            self.written.insert(
                id,
                Written {
                    key,
                    header: None,
                    seen: None,
                    steps: 0,
                    first: 0,
                    last: None,
                    undone: false,
                    skipped: false,
                    whole: None,
                    view: None,
                    stored: false,
                },
            );
        }
        if DocKind::of(&s.cx.doc).whole() {
            self.sync_whole(id, s, store, report);
            return;
        }
        let seen = (s.serial, s.snapshot_epoch, s.journal_rev());
        if self.written.get(&id).is_some_and(|w| w.seen == Some(seen)) {
            return;
        }
        if !s.cx.doc.is_modified() {
            // Saved, or changed back to what is stored: no record.
            if let Some(w) = self.written.get_mut(&id) {
                recovery_view::remove(store, &w.key);
                w.header = None;
                w.steps = 0;
                w.first = 0;
                w.last = None;
                w.view = None;
                w.undone = false;
                w.skipped = false;
                w.stored = false;
                w.seen = Some(seen);
            }
            return;
        }
        let name = s.cx.doc.state.name.clone();
        let header = (s.serial, s.snapshot_epoch, name.clone(), s.location.clone());
        let mut count = s.recovery_step_count();
        // A drag still being folded is not written yet.
        while count > 0
            && s.recovery_steps(count - 1, count)
                .first()
                .is_some_and(pending)
        {
            count -= 1;
        }
        let w = self.written.get_mut(&id).expect("inserted above");
        w.seen = Some(seen);
        if w.header.as_ref() != Some(&header) {
            w.skipped = false;
        }
        if w.skipped {
            return;
        }
        let at = crate::platform::now_secs();
        let append = w.header.as_ref() == Some(&header)
            && count >= w.steps
            && (w.steps == 0 || s.recovery_steps(w.steps - 1, w.steps).first() == w.last.as_ref());
        // Too many steps, and a replay could start from the part as it is
        // now (nothing open, nothing being folded): written whole again.
        let at_rest = s.active_id().is_none()
            && s.cx.active_sketch.is_none()
            && s.parked_id().is_none()
            && s.context.is_none()
            && count == s.recovery_step_count();
        let (from, new) = if append { (w.first, w.steps) } else { (0, 0) };
        w.undone = (w.undone && append)
            || s.recovery_steps(new, count)
                .iter()
                .any(|st| matches!(st, Step::Run { command, .. } if command == "undo" || command == "redo"));
        let whole = at_rest && (w.undone || (append && count - from > STEP_LIMIT));
        let first = if whole { count } else { from };
        let result = if first > from {
            let record = Record {
                key: w.key.clone(),
                document: s.cx.doc.meta.id.clone(),
                name,
                location: s.location.clone(),
                file: s.read_mark,
                kind: DocKind::Part,
                snapshot: Some(s.cx.doc.to_json()),
                steps: Vec::new(),
                last_at: at,
                damaged: false,
            };
            store.write(&w.key, &record.text())
        } else if append {
            let new = s.recovery_steps(w.steps, count);
            if new.is_empty() {
                return;
            }
            let text: String = new.iter().map(|st| Record::step_text(st, at)).collect();
            store.append(&w.key, &text)
        } else {
            let record = Record {
                key: w.key.clone(),
                document: s.cx.doc.meta.id.clone(),
                name,
                location: s.location.clone(),
                file: s.read_mark,
                kind: DocKind::Part,
                snapshot: s.recovery_snapshot.as_ref().map(|t| (**t).clone()),
                steps: s.recovery_steps(0, count),
                last_at: at,
                damaged: false,
            };
            store.write(&w.key, &record.text())
        };
        w.stored = true;
        match result {
            Ok(()) => {
                w.header = Some(header);
                w.first = first;
                w.undone &= !whole;
                w.steps = count;
                w.last = if count == 0 {
                    None
                } else {
                    s.recovery_steps(count - 1, count).into_iter().next()
                };
            }
            Err(e) => {
                // Not written: whatever is stored is out of date, so write
                // the next time (or never, for a document too large).
                w.header = None;
                w.steps = 0;
                w.first = 0;
                w.last = None;
                let name = s.cx.doc.state.name.clone();
                match e {
                    StoreError::TooLarge => {
                        w.skipped = true;
                        w.stored = false;
                        recovery_view::remove(store, &w.key);
                        report.problems.push(Problem::TooLarge { name });
                    }
                    StoreError::Failed(reason) => {
                        if !self.reported {
                            self.reported = true;
                            report.problems.push(Problem::Failed { name, reason });
                        }
                    }
                }
            }
        }
    }

    /// The record of a product or a drawing: the whole document, written
    /// again when its state changed, at most once a second (a drag on the
    /// sheet changes it on every frame; the last state is written at the
    /// first look a second later, and a window looks at least every
    /// [`HEARTBEAT`] seconds). A new name or location writes at once.
    fn sync_whole(
        &mut self,
        id: DocumentId,
        s: &Session,
        store: &mut dyn RecoveryStore,
        report: &mut SyncReport,
    ) {
        let w = self.written.get_mut(&id).expect("inserted by the caller");
        if !s.cx.doc.is_modified() {
            // Also what stayed there when a later write failed.
            if std::mem::take(&mut w.stored) {
                recovery_view::remove(store, &w.key);
            }
            w.whole = None;
            w.header = None;
            w.view = None;
            w.skipped = false;
            return;
        }
        let state = &s.cx.doc.state;
        let header = (
            s.serial,
            s.snapshot_epoch,
            state.name.clone(),
            s.location.clone(),
        );
        if w.header.as_ref() != Some(&header) {
            w.skipped = false;
        }
        let now = crate::platform::now_secs();
        let same = w.header.as_ref() == Some(&header);
        let written = w.whole.as_ref().filter(|_| same);
        if w.skipped || written.is_some_and(|(st, at)| st == state || (now.is_some() && *at == now))
        {
            return;
        }
        let record = Record {
            key: w.key.clone(),
            document: s.cx.doc.meta.id.clone(),
            name: state.name.clone(),
            location: s.location.clone(),
            file: s.read_mark,
            kind: DocKind::of(&s.cx.doc),
            snapshot: Some(s.cx.doc.to_json()),
            steps: Vec::new(),
            last_at: now,
            damaged: false,
        };
        w.stored = true;
        match store.write(&w.key, &record.text()) {
            Ok(()) => {
                w.header = Some(header);
                w.whole = Some((state.clone(), now));
            }
            Err(e) => {
                w.header = None;
                w.whole = None;
                let name = state.name.clone();
                match e {
                    StoreError::TooLarge => {
                        w.skipped = true;
                        w.header = Some(header);
                        w.stored = false;
                        recovery_view::remove(store, &w.key);
                        report.problems.push(Problem::TooLarge { name });
                    }
                    StoreError::Failed(reason) => {
                        if !self.reported {
                            self.reported = true;
                            report.problems.push(Problem::Failed { name, reason });
                        }
                    }
                }
            }
        }
    }

    /// `key`, or `key-2`, `key-3` ... if another record (one this program
    /// did not write, such as one waiting for the user's decision) has it.
    fn free_key(&self, key: &str, store: &dyn RecoveryStore) -> String {
        let taken = store.list();
        let mine = |k: &str| self.written.values().any(|w| w.key == k);
        let mut candidate = key.to_owned();
        let mut n = 1;
        while taken.contains(&candidate) || mine(&candidate) {
            n += 1;
            candidate = format!("{key}-{n}");
        }
        candidate
    }

    /// The next `sync` waits for nothing and names every failure again.
    fn write_at_once(&mut self) {
        self.reported = false;
        for w in self.written.values_mut() {
            if let Some((_, at)) = &mut w.whole {
                *at = None;
            }
        }
    }

    /// The program ends normally (or the option was turned off): the records
    /// this program wrote are not needed.
    pub fn clear(&mut self, store: &mut dyn RecoveryStore) {
        for (_, w) in self.written.drain() {
            recovery_view::remove(store, &w.key);
        }
    }

    /// Opens the document of `record` in `ws` (see
    /// [`Workspace::restore_document`]) and takes over its record: the next
    /// `sync` writes the document's record under the same key, so a crash
    /// during recovery loses nothing.
    pub fn recover(&mut self, ws: &mut Workspace, record: &Record) -> Result<Restored, String> {
        let restored = ws.restore_document(record)?;
        self.written.insert(
            restored.document,
            Written {
                key: record.key.clone(),
                header: None,
                seen: None,
                steps: 0,
                first: 0,
                last: None,
                undone: false,
                skipped: false,
                whole: None,
                view: None,
                stored: true,
            },
        );
        Ok(restored)
    }
}

impl Recovery {
    /// Is `key` the record of a document of this program run (written by it
    /// or taken over by a recovery)?
    pub fn owns(&self, key: &str) -> bool {
        self.written.values().any(|w| w.key == key)
    }

    /// The keys of the records of this program run.
    fn keys(&self) -> Vec<String> {
        self.written.values().map(|w| w.key.clone()).collect()
    }
}

/// A front end's recovery: the store and what is written to it. Shared
/// (`SharedKeeper`) between the window and the MCP handler, which lists,
/// recovers and discards records.
///
/// In a store several program runs share (`RecoveryStore::tracks_runs`) the
/// keeper marks its run (`RunMark`): the records it keeps and a heartbeat.
/// Another run does not offer, recover or discard those records while this one
/// is alive: the store holds it (a lock the operating system drops with the
/// process) or, where the store cannot tell, its heartbeat is younger than
/// [`RUN_TIMEOUT`]. The records of a run that ended without removing them (a
/// crash) are offered as before.
pub struct Keeper {
    store: Box<dyn RecoveryStore>,
    recovery: Recovery,
    /// This run, in a store that tracks runs.
    run: Option<Run>,
    /// When the records were last looked at, seconds (`Keeper::sync`).
    synced: Option<f64>,
    /// The question at start while it is open (recovery_question.rs).
    pub(crate) question: Option<Vec<crate::recovery_question::Asked>>,
    /// The records it can only offer to delete (recovery_unreadable.rs).
    pub(crate) damaged: Vec<crate::recovery_unreadable::Unreadable>,
}

struct Run {
    /// `run-<id>`, the key of its mark.
    key: String,
    /// The mark as last written.
    mark: Option<RunMark>,
}

/// A [`Keeper`] more than one piece of the front end holds.
pub type SharedKeeper = Shared<Keeper>;

impl Keeper {
    pub fn new(store: Box<dyn RecoveryStore>) -> Keeper {
        let mut keeper = Keeper {
            store,
            recovery: Recovery::new(),
            run: None,
            synced: None,
            question: None,
            damaged: Vec::new(),
        };
        keeper.store.remove_leftovers();
        recovery_view::sweep(&mut *keeper.store);
        if keeper.store.tracks_runs() {
            let key = format!("{RUN_PREFIX}{}", crate::platform::new_uuid());
            keeper.store.hold_run(&key);
            keeper.run = Some(Run { key, mark: None });
            keeper.beat(crate::platform::now_secs());
        }
        keeper
    }

    /// Writes this run's mark when its records changed or a heartbeat is
    /// due (`now`: seconds since 1970).
    fn beat(&mut self, now: Option<u64>) {
        let Some(run) = &mut self.run else {
            return;
        };
        let mut records: Vec<String> = self.recovery.keys();
        records.sort();
        let due = match (&run.mark, now) {
            (None, _) => true,
            (Some(mark), _) if mark.records != records => true,
            (Some(mark), Some(now)) => mark.beat.is_none_or(|b| now >= b + HEARTBEAT),
            (Some(_), None) => false,
        };
        if !due {
            return;
        }
        let mark = RunMark {
            version: 1,
            beat: now,
            records,
        };
        if let Ok(text) = serde_json::to_string(&mark) {
            if self.store.write(&run.key, &text).is_ok() {
                run.mark = Some(mark);
            }
        }
    }

    pub fn shared(store: Box<dyn RecoveryStore>) -> SharedKeeper {
        Shared::new(Keeper::new(store))
    }

    /// Brings the records in line with the documents of `ws`, if the option
    /// "Write recovery data" is on (`Recovery::sync`).
    pub fn sync(&mut self, ws: &Workspace) -> SyncReport {
        // Options > Files: write at most every so many seconds.
        let every = ws
            .cx
            .options
            .whole(&crate::options::table::RECOVERY_INTERVAL);
        if every > 1 {
            let now = crate::platform::now_ms().map(|ms| ms / 1000.0);
            let waited = now.zip(self.synced).map(|(now, last)| now - last);
            if waited.is_some_and(|s| s < every as f64) {
                return SyncReport::default();
            }
            self.synced = now;
        }
        let report = self
            .recovery
            .sync(ws, &mut *self.store, ws.cx.options.recovery);
        self.beat(crate::platform::now_secs());
        report
    }

    /// The records of an earlier run waiting for a decision, most recent
    /// first (not those of the documents open now, nor those another run
    /// that is still running keeps).
    pub fn pending(&mut self) -> Vec<Record> {
        self.pending_at(crate::platform::now_secs())
    }

    /// [`Self::pending`] at the time `now` (seconds since 1970).
    pub fn pending_at(&mut self, now: Option<u64>) -> Vec<Record> {
        let others = self.kept_by_others(now);
        let mut all = records(&*self.store);
        all.retain(|r| !self.recovery.owns(&r.key) && !others.contains(&r.key));
        all
    }

    /// Says this run is alive at `now` (a heartbeat; `sync` does it with
    /// the clock).
    pub fn beat_at(&mut self, now: Option<u64>) {
        self.beat(now);
    }

    /// Opens the document of pending record `key`. Err: no such record, or
    /// its snapshot cannot be read.
    pub fn recover(&mut self, ws: &mut Workspace, key: &str) -> Result<Restored, String> {
        let record = self
            .pending()
            .into_iter()
            .find(|r| r.key == key)
            .ok_or_else(|| format!("no recovery record {key}"))?;
        let restored = self.recovery.recover(ws, &record)?;
        recovery_view::restore(&*self.store, key, ws);
        self.decided(key);
        Ok(restored)
    }

    pub(crate) fn store(&self) -> &dyn RecoveryStore {
        &*self.store
    }

    pub(crate) fn store_mut(&mut self) -> &mut dyn RecoveryStore {
        &mut *self.store
    }

    pub(crate) fn remove_record(&mut self, key: &str) {
        recovery_view::remove(&mut *self.store, key);
    }

    /// Removes pending record `key`; false when there is none.
    pub fn discard(&mut self, key: &str) -> bool {
        let there = self.pending().iter().any(|r| r.key == key);
        if there {
            recovery_view::remove(&mut *self.store, key);
            self.decided(key);
        }
        there
    }

    /// The program ends and another one takes its place: writes the record of
    /// every document of `ws` with unsaved changes now, whatever the option
    /// and the interval say, and gives them up, so that the next run offers
    /// them at once. `None`: the records stay as they were last written.
    pub fn leave_for_next(&mut self, ws: Option<&Workspace>) -> Vec<Problem> {
        let mut problems = Vec::new();
        if let Some(ws) = ws {
            self.recovery.write_at_once();
            problems = self.recovery.sync(ws, &mut *self.store, true).problems;
        }
        self.recovery = Recovery::new();
        self.end_run();
        problems
    }

    /// The program ends normally: the records of its documents are removed,
    /// and its mark.
    pub fn exit(&mut self) {
        self.recovery.clear(&mut *self.store);
        self.end_run();
    }

    fn end_run(&mut self) {
        if let Some(run) = self.run.take() {
            self.store.remove(&run.key);
            self.store.release_run(&run.key);
        }
    }
}

impl Workspace {
    /// Opens the document a recovery record describes, as another document
    /// of the workspace, active, modified and with its original location:
    /// the snapshot is loaded and the steps replayed. A replay that fails part
    /// way keeps what was rebuilt up to the failing step (the result says
    /// which). The undo history starts at the recovered state. Err: the
    /// snapshot cannot be read.
    pub fn restore_document(&mut self, record: &Record) -> Result<Restored, String> {
        let lang = self.lang;
        let mut doc = match &record.snapshot {
            None => record.kind.new_document(&record.name),
            Some(text) => Document::read(text).map_err(|e| e.text(lang))?,
        };
        doc.meta.id = record.document.clone();
        doc.state.name = record.name.clone();
        doc.mark_saved();
        let snapshot = record.snapshot.clone().map(std::sync::Arc::new);
        Ok(self.insert_restored(doc, snapshot, record))
    }
}

impl Session {
    /// The part of `Workspace::restore_document` that is the session's.
    pub(crate) fn restore(
        &mut self,
        doc: Document,
        snapshot: Option<std::sync::Arc<String>>,
        record: &Record,
    ) -> crate::ReplayResult {
        self.expect_kept_geometry(record.snapshot.as_deref(), record.location.as_deref());
        self.load_with_snapshot(doc, snapshot);
        self.location = record.location.clone();
        self.read_mark = record.file;
        let result = self.replay_own(&record.journal());
        // The crash came in the middle of a macro: its group ends here.
        self.undo_group = None;
        self.group_from = None;
        self.cx.doc.clear_history();
        self.cx.doc.force_modified();
        // Whatever the replay left open (a dialog, a sketch) stays as it was.
        result
    }
}
