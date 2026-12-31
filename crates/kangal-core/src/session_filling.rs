// SPDX-License-Identifier: AGPL-3.0-or-later
//! A document that was opened shows what was kept of it at once; what has to
//! be computed is computed beside the window (docs/design/kept-geometry.md,
//! "Opening shows what there is"). This is one document's side: what it
//! leaves to be computed, and taking the result. The threads are the
//! workspace's (workspace_filling.rs).

use crate::doc::Document;
use crate::kept_geometry::Results;
use crate::progress;
use crate::session::Session;
use crate::update::UpdateCache;

/// What a session leaves to be computed beside it.
#[derive(Default)]
pub(crate) struct State {
    /// The next document read is shown with what there is.
    beside: bool,
    /// The update shown lacks features that are, or are to be, computed
    /// beside.
    waiting: bool,
    /// The update now under way takes only what there is, whoever asks.
    holding: bool,
    /// What is to be computed and nobody has taken yet.
    work: Option<Box<Work>>,
    /// The document was saved meanwhile: its results go beside it once they
    /// are whole.
    owed: bool,
}

/// A document to update, with the results it has so far.
pub struct Work {
    serial: u64,
    doc: Document,
    cache: UpdateCache,
}

/// What became of a [`Work`].
pub struct Filled {
    pub(crate) serial: u64,
    results: Results,
    runs: u64,
    /// It was cancelled before it was done.
    stopped: bool,
}

impl Work {
    /// The name of the document.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn name(&self) -> &str {
        &self.doc.state.name
    }

    /// How many features it has.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn size(&self) -> usize {
        self.doc.state.features.len()
    }

    pub(crate) fn serial(&self) -> u64 {
        self.serial
    }

    /// Computes the features without a result, on the thread and under the
    /// progress of the caller.
    pub fn run(mut self) -> Filled {
        let build = crate::build::build_cached(&self.doc, &mut self.cache);
        Filled {
            serial: self.serial,
            results: self.cache.latest(),
            runs: self.cache.runs(),
            stopped: build.interrupted,
        }
    }
}

impl Session {
    /// Whether features of what is shown are being computed beside it.
    pub fn waits_for_geometry(&self) -> bool {
        self.fill.waiting
    }

    /// Whether the document read next is shown with what there is.
    pub(crate) fn compute_beside(&mut self, on: bool) {
        self.fill.beside = on;
    }

    /// While `on`, every update takes only what there is, if some is being
    /// computed beside: for the bookkeeping between documents.
    pub(crate) fn hold_while_waiting(&mut self, on: bool) {
        self.fill.holding = on && self.fill.waiting;
    }

    /// What was to be computed beside is not coming: it waits for Update.
    pub(crate) fn give_up_waiting(&mut self) {
        self.fill.waiting = false;
        self.fill.work = None;
    }

    /// Before the update that shows a document just read.
    pub(crate) fn hold_opening(&mut self, part: bool) {
        self.fill = State {
            beside: self.fill.beside,
            holding: self.fill.beside && part,
            ..State::default()
        };
    }

    /// After it.
    pub(crate) fn opening_shown(&mut self) {
        self.fill.holding = false;
    }

    /// Whether an update now takes only the results there are: while others
    /// are computed beside, those a click asks for in the window's thread. A
    /// long operation, which has a thread and a progress of its own, computes
    /// what lacks itself.
    pub(crate) fn holds_update(&self) -> bool {
        self.fill.holding || (self.fill.waiting && progress::current().is_none())
    }

    /// After an update, held or not: what it lacks is left to be computed.
    pub(crate) fn leave_work(&mut self, held: bool, lacks: bool) {
        self.fill.waiting = held && lacks;
        self.fill.work = None;
        if self.fill.waiting {
            self.fill.work = Some(Box::new(Work {
                serial: self.serial,
                doc: self.cx.doc.without_history(),
                cache: self.update.cache.fork(),
            }));
        } else if held {
            // They stood for the document as it was read.
            self.update.cache.forget_saved();
        }
    }

    /// The work left, for a thread to run.
    pub(crate) fn take_work(&mut self) -> Option<Work> {
        self.fill.work.take().map(|w| *w)
    }

    /// The document was saved before its results were whole. True when they
    /// are to come.
    pub(crate) fn results_owed(&mut self) -> bool {
        self.fill.owed |= self.fill.waiting;
        self.fill.waiting
    }

    /// Shows what was computed beside. What still lacks (the document was
    /// changed meanwhile) is left to be computed again; after a Cancel it
    /// waits for Update.
    pub(crate) fn take_filled(&mut self, filled: Filled) {
        self.update.cache.put_back(filled.results);
        self.update.cache.count_runs(filled.runs);
        // Computed by a long operation since, or changes wait for Update
        // (manual update), which then takes these results.
        if !self.fill.waiting || !self.update.pending.is_empty() {
            self.give_up_waiting();
            return;
        }
        // A dialog's preview follows, as after an event.
        let later = std::mem::replace(&mut self.previews_later, true);
        self.fill.holding = true;
        self.update.force = true;
        self.while_reading(Session::refresh);
        self.fill.holding = false;
        self.previews_later = later;
        if self.fill.waiting && filled.stopped {
            self.give_up_waiting();
        }
        if !self.fill.waiting && !filled.stopped {
            self.keep_filled();
        }
    }

    /// The results are whole: they are kept as after an opening, or as after
    /// the save that came before them.
    fn keep_filled(&mut self) {
        let location = self.location.clone();
        match (std::mem::take(&mut self.fill.owed), location) {
            (true, Some(at)) if !self.cx.doc.is_modified() => self.keep_geometry_at(at),
            _ => self.keep_geometry(),
        }
    }
}
