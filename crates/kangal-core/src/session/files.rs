// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files of a document: the save question, Save, Open and their answers.

use super::{Answer, Session};
use crate::command::{Command, FileRequest, Flow, ViewRequest};
use crate::doc::{Document, FeatureId};
use crate::workbench::WorkbenchId;

/// `C:\parts\bracket.kpart` -> `bracket`
fn stem(location: &str) -> &str {
    let file = location.rsplit(['/', '\\']).next().unwrap_or(location);
    file.rsplit_once('.').map_or(file, |(name, _)| name)
}

impl Session {
    // ---- documents and files ------------------------------------------------------

    /// Answers the save question raised by New or Open on a modified document.
    pub fn answer(&mut self, answer: Answer) {
        let Some(pending) = self.confirm.take() else {
            return;
        };
        match answer {
            Answer::Yes => {
                self.after_save = Some(pending);
                self.cx.file_request = Some(FileRequest::Save {
                    location: self.location.clone(),
                });
            }
            Answer::No => self.proceed(pending),
            Answer::Cancel | Answer::OtherName | Answer::Theirs => {}
        }
    }

    pub(super) fn proceed(&mut self, id: &'static str) {
        match id {
            "new" => {
                self.load_with_snapshot(Document::new(), None);
                self.location = None;
            }
            "open" => self.cx.file_request = Some(FileRequest::Open),
            "exit" => self.quit = true,
            _ => {}
        }
    }

    /// The front end stored the document at `location`.
    pub fn saved(&mut self, location: String) {
        // What was written.
        let text = self.document_text();
        self.identity_before_copy = None;
        // A read-only document saved under another name is a new, editable
        // file; saved where it was, it stays read-only.
        if self.location.as_deref() != Some(location.as_str()) {
            self.cx.read_only = None;
        }
        self.cx.doc.state.name = stem(&location).to_owned();
        self.cx.doc.mark_saved();
        self.cx.doc.meta.record_save(crate::platform::now_utc());
        self.location = Some(location);
        self.read_mark = Some(crate::workspace::file_mark(text.as_bytes()));
        // What is stored now is where the recovery record starts again.
        self.recovery_snapshot = Some(std::sync::Arc::new(self.cx.doc.to_json()));
        self.snapshot_epoch += 1;
        self.journal_rebase();
        let part = self.cx.doc.is_part();
        if let Some(location) = self.location.clone().filter(|_| part) {
            self.keep_geometry_saved(&text, &location);
        }
        if let Some(pending) = self.after_save.take() {
            self.proceed(pending);
        }
    }

    /// The front end read a document. Returns false, with a notice, if it is not valid.
    pub fn opened(&mut self, text: &str, location: Option<String>) -> bool {
        let parse = crate::diag::Stopwatch::start();
        match Document::read(text) {
            Ok(mut doc) => {
                let parse_ms = parse.ms();
                if let Some(location) = &location {
                    doc.state.name = stem(location).to_owned();
                    doc.mark_saved();
                }
                let load = crate::diag::Stopwatch::start();
                let read = (!doc.is_modified()).then(|| doc.state.clone());
                self.expect_kept_geometry(Some(text), location.as_deref());
                self.hold_opening(doc.is_part());
                self.load(doc);
                self.opening_shown();
                // Computed now, there at once the next time.
                self.keep_geometry();
                if let Some(read) = read {
                    self.forgive_moved(read);
                }
                let timing = crate::diag::OpenTiming {
                    parse_ms,
                    load_ms: load.ms(),
                    rebuild_ms: self.cx.build.timings.total_ms,
                };
                self.diag.open = Some(timing);
                let name = self.cx.doc.state.name.clone();
                let level = if timing.parse_ms + timing.load_ms >= crate::diag::SLOW_MS {
                    log::Level::Info
                } else {
                    log::Level::Debug
                };
                log::log!(
                    target: "kangal_core::open",
                    level,
                    parse_ms = timing.parse_ms.round() as u64,
                    load_ms = timing.load_ms.round() as u64,
                    rebuild_ms = timing.rebuild_ms.round() as u64,
                    features = self.cx.doc.state.features.len(),
                    failed = self.cx.build.failures();
                    "opened {name}: parse {:.1} ms, load {:.1} ms (update {:.1} ms)",
                    timing.parse_ms,
                    timing.load_ms,
                    timing.rebuild_ms
                );
                self.journal_restart(format!("opened the document {name}"));
                self.read_mark = location
                    .is_some()
                    .then(|| crate::workspace::file_mark(text.as_bytes()));
                self.location = location;
                self.tell_missing_plugins();
                true
            }
            Err(e) => {
                log::warn!(
                    target: "kangal_core::open",
                    error = e.key;
                    "a document was refused: {}",
                    e.text(crate::i18n::Lang::En)
                );
                self.give_notice(e.key, e.problem);
                false
            }
        }
    }

    /// Linked sketch elements the first update of a file recomputed (another
    /// machine rounds a last digit otherwise) are part of reading the file:
    /// opening is no modification. `read`: the document as it was read.
    fn forgive_moved(&mut self, read: crate::doc::DocState) {
        let updates = self.cx.build.sketch_updates.iter();
        let moved: Vec<FeatureId> = updates.map(|(id, _)| *id).collect();
        let mut was = read;
        for f in &mut was.features {
            if moved.contains(&f.id) {
                if let Some(now) = self.cx.doc.feature(f.id) {
                    f.kind = now.kind.clone();
                }
            }
        }
        if !moved.is_empty() && was == self.cx.doc.state {
            self.cx.doc.mark_saved();
        }
    }

    /// Runs `update`, which finishes the update of a file just read.
    pub(crate) fn while_reading(&mut self, update: impl FnOnce(&mut Session)) {
        let read = (!self.cx.doc.is_modified()).then(|| self.cx.doc.state.clone());
        update(self);
        if let Some(read) = read {
            self.forgive_moved(read);
        }
    }

    /// The front end could not read or write the file.
    pub fn file_failed(&mut self) {
        self.file_stopped();
        self.give_notice("err_file_io", None);
    }

    /// The front end could not write the file, which is as it was: `why`, in
    /// words.
    pub fn file_not_written(&mut self, why: &str) {
        self.file_stopped();
        self.give_notice_of("err_file_not_written", why.to_owned());
    }

    /// The user closed the file dialog without choosing.
    pub fn file_cancelled(&mut self) {
        self.file_stopped();
    }

    /// No file came: nothing waits for one any more.
    fn file_stopped(&mut self) {
        self.restore_identity();
        self.after_save = None;
        self.replace_solid = None;
        self.artisan_desk.awaits_file = false;
        // Whether a block reached the library is not known: it is read again.
        self.artisan_desk.for_library = None;
        self.cx.memory.block_library = Default::default();
        self.cx.constraints.insertion = None;
    }

    /// Replaces the document.
    pub fn load(&mut self, doc: Document) {
        let snapshot = std::sync::Arc::new(doc.to_json());
        self.load_with_snapshot(doc, Some(snapshot));
    }

    /// `load`, saying what the recovery record starts from (`None`: a new
    /// part).
    #[doc(hidden)]
    pub fn load_with_snapshot(&mut self, doc: Document, snapshot: Option<std::sync::Arc<String>>) {
        self.cancel();
        self.drop_parked();
        self.cx.read_only = None;
        self.identity_before_copy = None;
        self.read_mark = None;
        self.journal_restart("a document was loaded".into());
        self.recovery_snapshot = snapshot;
        self.snapshot_epoch += 1;
        self.cx.doc = doc;
        // Another document: the clipboard stays, and pastes into it as into
        // another document (docs/design/workspace.md).
        self.serial = crate::workspace::next_serial();
        self.cx.selection.clear();
        self.parents_children = None;
        self.cx.active_sketch = None;
        self.cx.workbench = if self.cx.doc.is_product() {
            WorkbenchId::Assembly
        } else if self.cx.doc.is_drawing() {
            WorkbenchId::Drafting
        } else if self.cx.doc.is_analysis() {
            WorkbenchId::Analysis
        } else if self.cx.doc.is_design_loop() {
            WorkbenchId::DesignGraph
        } else {
            WorkbenchId::PartDesign
        };
        self.assembly = Default::default();
        self.cx.analysis = Default::default();
        self.cx.knowledge = Default::default();
        self.cx.graph = Default::default();
        // The compass goes back to the corner of the view.
        self.moves = Default::default();
        self.cx.compass = None;
        self.cx.constraints = Default::default();
        // The no-show space is looked at per document.
        self.cx.display.swapped = false;
        self.cx.selecting.isolated = None;
        // Another document opens folded.
        self.unfolded = false;
        // Camera changes asked for the old document do not apply to this one.
        self.cx.view_requests.clear();
        self.cx.request_view(ViewRequest::FitAll);
        self.forget_failures();
        // Another document: its failures are all new to the log.
        self.diag.logged.clear();
        self.refresh();
    }

    pub(crate) fn settle(&mut self, cmd: Box<dyn Command>, flow: Flow) {
        self.error = None;
        let mut finished = false;
        if let Some(cmd) = self.place_command(cmd, flow) {
            // Finished: one undo step with what it did in its sketch.
            self.end_field_formulas();
            self.note_command_end(false);
            finished = true;
            if self.sticky == Some(cmd.id()) {
                self.restart(cmd.id());
            }
        }
        self.refresh();
        // Also of one a click or a button of its dialog ended.
        if finished {
            self.take_note();
            self.tell_warning_of_committed();
        }
    }
}
