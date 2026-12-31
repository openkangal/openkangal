// SPDX-License-Identifier: AGPL-3.0-or-later
//! A running command parked while a sketch of its own is edited, as
//! the Positioning Sketch of the Hole dialog needs.
//!
//! A command asks for it by returning [`Flow::EditSketch`] (from a dialog
//! button, normally): it has written its feature and the sketch into the
//! document and goes on as a redefinition of it. The session then
//!
//! - parks the command with the formulas typed into its rows and enters the
//!   sketch; no dialog is shown while the Sketcher is open, and Undo stops
//!   at the step that made the sketch;
//! - on Finish Sketch puts the command back as the running command and
//!   updates, so `Command::sync` reads the sketch again (the hole's
//!   position from its point);
//! - on OK of the resumed dialog folds everything since the command started
//!   into one undo step; on its Cancel (Esc, or another command started)
//!   goes back to the document as it was before the command started.
//!
//! Leaving the sketch another way than Finish Sketch (another feature
//! opened for redefinition, another document) keeps what was made as it
//! stands, as one undo step, and ends the command.
//!
//! The journal needs no step of its own: the press, the sketch edits,
//! Finish Sketch, OK and Cancel are its steps, and replaying them does the
//! same.

use crate::command::{Command, Flow};
use crate::doc::FeatureId;
use crate::session::Session;
use crate::session_params::FieldFormulas;

/// A command waiting for the edit of its sketch to end.
struct Parked {
    cmd: Box<dyn Command>,
    /// The sketch being edited for it.
    sketch: FeatureId,
    /// The undo depth when the command started: its Cancel goes back there.
    base: usize,
    /// The undo depth when it was parked: Undo in the sketch stops there
    /// (one step more would take away the sketch being edited).
    floor: usize,
    /// The formulas typed into its rows.
    formulas: FieldFormulas,
}

/// What the session keeps for parking (`Session::park`).
#[derive(Default)]
pub(crate) struct ParkState {
    parked: Option<Parked>,
    /// The undo depth when the running command started.
    started: usize,
    /// The running command came back from its sketch: the undo depth when
    /// it started (its OK folds the steps since into one, its Cancel goes
    /// back there).
    resumed: Option<usize>,
}

impl Session {
    /// The command whose dialog waits for the sketch being edited to be
    /// finished (Hole during its Positioning Sketch), if any.
    pub fn parked_id(&self) -> Option<&'static str> {
        self.park.parked.as_ref().map(|p| p.cmd.id())
    }

    /// A command starts running: Cancel of it after a sketch of its own
    /// was edited goes back to the document as it is now.
    pub(crate) fn note_command_start(&mut self) {
        self.park.started = self.cx.doc.undo_depth();
        self.park.resumed = None;
        self.more_shown = None;
    }

    /// The lowest undo depth Undo may go back to now: while a command is
    /// parked, the step that made its sketch stays.
    pub(crate) fn undo_floor(&self) -> Option<usize> {
        self.park.parked.as_ref().map(|p| p.floor)
    }

    /// `cmd` asked to edit `sketch` (`Flow::EditSketch`): park it and enter
    /// the sketch. A sketch that cannot be entered (it has no plane) leaves
    /// the command running.
    pub(crate) fn park(&mut self, cmd: Box<dyn Command>, sketch: FeatureId) {
        let base = self.park.resumed.take().unwrap_or(self.park.started);
        self.cx.enter_sketch(sketch);
        if self.cx.active_sketch != Some(sketch) {
            self.active = Some(cmd);
            self.park.resumed = Some(base);
            return;
        }
        let formulas = std::mem::take(&mut self.field_formulas);
        self.preview = None;
        self.preview_gate = Default::default();
        self.cx.held.clear();
        self.park.parked = Some(Parked {
            cmd,
            sketch,
            base,
            floor: self.cx.doc.undo_depth(),
            formulas,
        });
    }

    /// Called by every update: once the parked command's sketch is no
    /// longer edited, Finish Sketch brings its dialog back; any other way
    /// out ends it, keeping what was made as one undo step.
    pub(crate) fn unpark_if_left(&mut self) {
        let left = self
            .park
            .parked
            .as_ref()
            .is_some_and(|p| self.cx.active_sketch != Some(p.sketch));
        if !left {
            return;
        }
        let Some(p) = self.park.parked.take() else {
            return;
        };
        let back = self.active.is_none()
            && self.cx.active_sketch.is_none()
            && p.cmd
                .editing()
                .is_none_or(|id| self.cx.doc.feature(id).is_some());
        if back {
            if let Some(id) = p.cmd.editing() {
                self.cx.select_only(id);
            }
            self.active = Some(p.cmd);
            self.field_formulas = p.formulas;
            self.park.resumed = Some(p.base);
        } else {
            self.cx.doc.fold_undo_since(p.base);
            // A command started meanwhile counts from the folded history.
            self.park.started = self.park.started.min(self.cx.doc.undo_depth());
        }
    }

    /// The running command ended: after a sketch of its own was edited, OK
    /// (`cancelled` false) makes all it did one undo step and Cancel takes
    /// it all back. Returns whether the document went back.
    pub(crate) fn note_command_end(&mut self, cancelled: bool) -> bool {
        let Some(base) = self.park.resumed.take() else {
            return false;
        };
        if cancelled {
            self.cx.doc.roll_back_to(base);
        } else {
            self.cx.doc.fold_undo_since(base);
        }
        cancelled
    }

    /// Forgets a parked command without touching the document (another
    /// document replaces this one).
    pub(crate) fn drop_parked(&mut self) {
        self.park = ParkState::default();
    }

    /// Where `flow` leaves `cmd`: running, parked on its sketch, or ended.
    /// Returns the command when it ended.
    pub(crate) fn place_command(
        &mut self,
        cmd: Box<dyn Command>,
        flow: Flow,
    ) -> Option<Box<dyn Command>> {
        match flow {
            Flow::Continue => {
                self.active = Some(cmd);
                None
            }
            Flow::EditSketch(sketch) => {
                self.park(cmd, sketch);
                None
            }
            Flow::Finish => Some(cmd),
        }
    }
}
