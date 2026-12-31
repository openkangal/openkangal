// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dialog of the running command: fields, live values, OK and Cancel.

use super::tool_settings::mode_row;
use super::{Session, MODE_ROW};
use crate::command::{Command, Cx, FieldValue};
use crate::i18n::tr;
use crate::journal::Step;

impl Session {
    /// Whether row `key` of the open dialog takes input (front ends grey
    /// out the others).
    pub fn field_enabled(&self, key: &str) -> bool {
        self.active.as_ref().is_none_or(|c| c.field_enabled(key))
    }

    /// What the value row `field` of the open dialog measures, `None` for
    /// rows that are not numbers.
    pub fn field_quantity(&self, field: &crate::command::Field) -> Option<crate::units::Quantity> {
        let kind = crate::params::ParamKind::of_field(&field.value)?;
        let own = self
            .active
            .as_ref()
            .and_then(|c| c.field_quantity(field.key));
        Some(own.unwrap_or(kind.quantity()))
    }

    /// A row of the open dialog or of the tool's settings window changed.
    pub fn set_field(&mut self, key: &str, value: FieldValue) {
        self.catch_up();
        // A row the dialog greys out takes nothing.
        if !self.field_enabled(key) {
            self.error = Some("err_field_disabled");
            return;
        }
        let rec = self.rec(|s| s.set_step(key, &value));
        // A row driven by a formula keeps the formula's value until the
        // formula is removed (parameters.md §4).
        if self.field_is_driven(key) && crate::params::ParamKind::of_field(&value).is_some() {
            self.error = Some("err_field_driven");
            rec.discard();
            return;
        }
        self.set_field_unlocked(key, value);
    }

    /// [`Self::set_field`] without the journal and without the formula
    /// lock: a formula's value going into its row.
    pub(crate) fn set_field_unlocked(&mut self, key: &str, value: FieldValue) {
        if key == MODE_ROW
            && self
                .active
                .as_ref()
                .is_some_and(|c| mode_row(c.id()).is_some())
        {
            return self.set_setting(key, value);
        }
        if matches!(value, FieldValue::Button { .. }) {
            return self.press(key);
        }
        if self
            .tool_settings()
            .is_some_and(|settings| settings.field(key).is_some())
        {
            return self.set_setting(key, value);
        }
        match value {
            FieldValue::List { selected, .. } | FieldValue::Table { selected, .. } => {
                if let Some(cmd) = &mut self.active {
                    cmd.select_row(&mut self.cx, key, selected);
                    self.error = None;
                }
            }
            value => {
                if let Some(cmd) = &mut self.active {
                    cmd.set_field_in(&mut self.cx, key, value);
                    self.error = None;
                }
            }
        }
        self.refresh();
    }

    /// `seconds` have passed: a dialog that plays goes on. Front ends call
    /// it once a frame; true while there is more to come.
    pub fn tick(&mut self, seconds: f64) -> bool {
        let Some((key, value)) = self.active.as_ref().and_then(|c| c.play(seconds)) else {
            return false;
        };
        self.set_field(key, value);
        true
    }

    /// The running command, for the session's own modules.
    #[doc(hidden)]
    pub fn active_command(&self) -> Option<&dyn Command> {
        self.active.as_deref()
    }

    /// Runs `f` on the running command with the context, for the session's
    /// own modules.
    pub(crate) fn with_command<T>(
        &mut self,
        f: impl FnOnce(&mut dyn Command, &mut Cx) -> T,
    ) -> Option<T> {
        let cmd = self.active.as_deref_mut()?;
        Some(f(cmd, &mut self.cx))
    }

    /// The user typed `text` into the editable row `key` of the open dialog
    /// (a name). A refused text sets `error` and the row keeps its value.
    pub fn set_field_text(&mut self, key: &str, text: &str) {
        self.catch_up();
        let typed = text;
        let number = self.typed_number(key, typed);
        let text = number.as_deref().unwrap_or(typed);
        let _rec = self.rec(|s| s.set_text_step(key, text));
        if let Some((table, cell)) = crate::command::cell_name(key) {
            if !self.chart_handles(table).is_empty() {
                self.move_handle(table, cell, text);
            } else if !self.chart_dots(table).is_empty() {
                self.pick_dot(table, cell);
            } else {
                self.set_cell(table, cell, text);
            }
        } else if let Some(cmd) = &mut self.active {
            self.error = cmd.set_text(&mut self.cx, key, text).err();
        }
        self.refresh();
        if number.is_some() && self.error.is_none() {
            self.tell_typed(typed);
        }
    }

    /// The dialog button `key` of the running command was pressed.
    pub fn press(&mut self, key: &str) {
        self.follow_before_acting();
        let rec = self.rec(|s| {
            (s.active.is_some() && !s.journal_quiet()).then(|| Step::Press {
                key: key.to_owned(),
            })
        });
        let Some(mut cmd) = self.active.take() else {
            return;
        };
        match cmd.press(&mut self.cx, key) {
            Ok(flow) => self.settle(cmd, flow),
            Err(e) => {
                self.error = Some(e);
                self.active = Some(cmd);
                self.refresh();
                rec.discard();
            }
        }
        self.run_follow_up();
    }

    /// The rows of list `key` of the open dialog.
    pub fn list_rows(&self, key: &str) -> Vec<crate::command::ListRow> {
        self.active.as_ref().map_or_else(Vec::new, |c| c.rows(key))
    }

    /// The pictures of the rows of list `key`; none: a list without.
    pub fn list_pictures(&self, key: &str) -> Vec<std::sync::Arc<crate::command::Picture>> {
        let active = self.active.as_ref();
        active.map_or_else(Vec::new, |c| c.pictures(key))
    }

    /// The heads of the columns of list `key`; none: a plain list. The cells
    /// of a row are parted by tabs in its text.
    pub fn list_columns(&self, key: &str) -> Vec<String> {
        let active = self.active.as_ref();
        active.map_or_else(Vec::new, |c| c.list_columns(key, self.lang))
    }

    /// The sign before row `row` of list `key`, if it has one.
    pub fn list_sign(&self, key: &str, row: usize) -> Option<crate::command::RowSign> {
        self.active.as_ref()?.list_sign(key, row)
    }

    /// A row of a dialog list written out: its label and the names of its
    /// items (`Open profile: Line.1, Line.2`), or these in the place the
    /// label leaves for them.
    pub fn list_row_text(&self, row: &crate::command::ListRow) -> String {
        let label = tr(self.lang, row.key);
        if let Some(text) = &row.text {
            return if row.key.is_empty() {
                text.clone()
            } else {
                format!("{label}: {text}")
            };
        }
        let shown = row.items.len().min(4);
        let mut names: Vec<String> = row.items[..shown]
            .iter()
            .map(|p| self.pick_name(p))
            .collect();
        if row.items.len() > shown {
            names.push("...".into());
        }
        // A label may say where the names stand (Search: nothing but them).
        if label.contains("{}") {
            label.replacen("{}", &names.join(", "), 1)
        } else if names.is_empty() {
            label.to_owned()
        } else {
            format!("{label}: {}", names.join(", "))
        }
    }

    /// Runs the command the last one asked for (`Cx::follow_up`): Compute
    /// opens Results.
    pub(super) fn run_follow_up(&mut self) {
        if let Some(id) = self.cx.follow_up.take() {
            self.run(id);
        }
    }

    /// Shows the note the finished command left (`Cx::note`) in the status
    /// bar.
    pub(crate) fn take_note(&mut self) {
        if let Some((key, detail)) = self.cx.note.take() {
            self.status_text = Some(crate::i18n::tr(self.lang, key).replacen("{}", &detail, 1));
        }
    }

    /// The user typed `value` into live field `key` of the running command
    /// (locking it), or emptied the field (`None`, unlocking it). The command
    /// creates its point once the locked values determine it.
    pub fn set_live(&mut self, key: &str, value: Option<FieldValue>) {
        self.live(key, value, false);
    }

    /// Like `set_live`, for Tab: the value locks and the user goes on to the
    /// next field, so the point is not placed even when the locked values
    /// determine it. Enter (`set_live` with the locked value) places it.
    pub fn set_live_held(&mut self, key: &str, value: Option<FieldValue>) {
        self.live(key, value, true);
    }

    pub(crate) fn live(&mut self, key: &str, value: Option<FieldValue>, hold: bool) {
        self.catch_up();
        let _rec = self.rec(|s| s.live_step(key, &value, hold));
        self.cx.live_hold = hold;
        if let Some(mut cmd) = self.active.take() {
            let flow = cmd.set_live(&mut self.cx, key, value);
            self.cx.live_hold = false;
            self.settle(cmd, flow);
        }
        self.cx.live_hold = false;
    }

    /// Esc: ends the running command and the sticky mode. Its preview and
    /// held items go, so the view must draw again (`generation`).
    pub fn cancel(&mut self) {
        self.preview_due = false;
        self.free_snap();
        let _rec = self.rec(|s| {
            ((s.active.is_some() || s.sticky.is_some()) && !s.journal_quiet())
                .then_some(Step::Cancel)
        });
        self.sticky = None;
        // A pick the command was holding is not the user's selection.
        if self.active.as_ref().is_some_and(|c| c.holds_pick()) {
            self.cx.selection.clear();
        }
        // A command that changed the document for its preview puts it back.
        let undone = self.active.as_mut().is_some_and(|c| c.cancel(&mut self.cx));
        // A command back from a sketch of its own takes all it made back.
        let rolled_back = self.active.take().is_some() && self.note_command_end(true);
        self.end_field_formulas();
        self.error = None;
        self.preview = None;
        self.preview_gate = Default::default();
        self.cx.held.clear();
        self.generation += 1;
        if rolled_back || undone {
            self.refresh();
        } else {
            // The check whose dialog this was is drawn as it is kept.
            self.follow_standing(false);
        }
    }

    /// The front end's drawing failed in a way the user should know of
    /// (`key`: an i18n note the status bar keeps showing).
    pub fn display_failed(&mut self, key: &'static str) {
        self.display_note = Some(key);
    }
}
