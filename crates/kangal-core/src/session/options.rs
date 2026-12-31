// SPDX-License-Identifier: AGPL-3.0-or-later
//! The options of the program and how numbers are written with them
//! (docs/design/options.md).

use super::Session;
use crate::command::FieldValue;
use crate::i18n::{tr, Lang};

const UNDO_STEPS_DEFAULT: i64 = crate::doc::UNDO_LIMIT as i64;

impl Session {
    // ---- options -------------------------------------------------------------------

    /// The user's options (Tools > Options).
    pub fn options(&self) -> &crate::options::Options {
        &self.cx.options
    }

    /// Takes the options loaded from the user's preferences at start and
    /// applies all of them (language, the defaults of the view and the grid).
    pub fn set_options(&mut self, options: crate::options::Options) {
        self.cx.options = options;
        self.follow_document_units();
        self.adopt_theme();
        self.apply_options(None);
        self.options_changed = false;
    }

    /// Gives the user `options` at once, as OK in the Options window does.
    pub fn change_options(&mut self, options: crate::options::Options) {
        self.sync_view();
        self.cx.options = options;
        self.follow_document_units();
        self.sync_options();
    }

    /// Applies what the Options dialog changed to the running session; the
    /// front end then stores the new options (`take_options_change`).
    pub(super) fn sync_options(&mut self) {
        self.sync_view();
        self.follow_document_units();
        if self.cx.options != self.options_applied {
            let previous = self.options_applied.clone();
            self.apply_options(Some(previous));
            self.options_changed = true;
        }
    }

    /// Applies `cx.options`: every value for `None`, else those that differ
    /// from `previous`. The view and grid values are defaults for a new
    /// session, so a change of them is applied to this one as well.
    pub(crate) fn apply_options(&mut self, previous: Option<crate::options::Options>) {
        let o = self.cx.options.clone();
        let changed = |f: fn(&crate::options::Options) -> bool| {
            previous.as_ref().is_none_or(|p| f(p) != f(&o))
        };
        if changed(|o| o.language == Lang::Tr) {
            self.lang = o.language;
        }
        if previous.as_ref().is_none_or(|p| p.log_level != o.log_level) {
            crate::diag::logger::set_level(o.log_level.filter());
        }
        if previous.as_ref().is_none_or(|p| p.view_mode != o.view_mode) {
            self.cx.display.mode = o.view_mode;
        }
        if changed(|o| o.perspective) {
            self.cx.display.perspective = o.perspective;
        }
        if previous
            .as_ref()
            .is_none_or(|p| p.grid_primary != o.grid_primary)
        {
            self.cx.grid.primary = o.grid_primary;
        }
        if previous
            .as_ref()
            .is_none_or(|p| p.grid_graduations != o.grid_graduations)
        {
            self.cx.grid.graduations = o.grid_graduations;
        }
        if changed(|o| o.snap_to_point) {
            self.cx.grid.snap = o.snap_to_point;
        }
        use crate::options::table::{
            DIMENSIONAL, GEOMETRICAL, GRID_DISPLAY, KEEP_GEOMETRY, SQUARE_VIEW, UNDO_STEPS,
        };
        for (row, now) in [
            (&GRID_DISPLAY, &mut self.cx.grid.display),
            (&GEOMETRICAL, &mut self.cx.grid.geometric),
            (&DIMENSIONAL, &mut self.cx.grid.dimensional),
            (&SQUARE_VIEW, &mut self.cx.memory.sketch_opening.turn_view),
        ] {
            let on = o.flag(row);
            if previous.as_ref().is_none_or(|p| p.flag(row) != on) {
                *now = on;
            }
        }
        let steps = o.whole(&UNDO_STEPS);
        if (previous.as_ref()).is_some_and(|p| p.whole(&UNDO_STEPS) != steps)
            || (previous.is_none() && steps != UNDO_STEPS_DEFAULT)
        {
            crate::doc::set_undo_steps(steps as usize);
        }
        use crate::options::computing;
        let default = crate::options::Options::default();
        if computing::handed_on(previous.as_ref().unwrap_or(&default)) != computing::handed_on(&o) {
            computing::apply(&o);
        }
        let keeps = |o: &crate::options::Options| o.flag(&KEEP_GEOMETRY);
        if previous.as_ref().is_some_and(keeps) && !keeps(&o) {
            self.drop_kept_geometry();
        }
        let trap = crate::selecting::settings::trap_mode;
        if previous.as_ref().is_none_or(|p| trap(p) != trap(&o)) {
            self.cx.trap = trap(&o);
        }
        let scope = crate::selecting::settings::scope;
        if previous.as_ref().is_none_or(|p| scope(p) != scope(&o)) {
            self.cx.selecting.scope = scope(&o);
        }
        if previous.as_ref().is_some_and(|p| p.theme != o.theme) {
            self.keep_theme(o.theme);
        }
        use crate::view_settings::ViewSettings;
        let view = |o| ViewSettings::of(o);
        if previous.as_ref().is_none_or(|p| view(p) != view(&o)) {
            self.show_view_settings();
        }
        if changed(|o| o.snap_3d) {
            self.cx.grid.snap_3d = o.snap_3d;
        }
        self.options_applied = o;
        // The labels of kept measures follow the decimals.
        self.refresh_kept_measures();
        // So does what the running command shows, and the background.
        self.sync_active();
        self.preview_due |= self.active.is_some();
        self.generation += 1;
    }

    /// Keeps what a command changed of the view in the options, for the
    /// front end to store; not while a dialog that may still be cancelled
    /// shows its values.
    pub fn sync_view(&mut self) {
        self.show_theme_in_options();
        if self.active.is_some() {
            return;
        }
        let now = self.cx.view.stored();
        if now == self.view_stored {
            return;
        }
        let clean = self.cx.options == self.options_applied;
        now.keep_in(&mut self.cx.options);
        // What the administrator locked goes back.
        self.show_view_settings();
        if clean {
            self.options_applied = self.cx.options.clone();
        }
        self.options_changed = true;
    }

    /// The view as the options have it; its section, magnifier and layout
    /// stay.
    fn show_view_settings(&mut self) {
        let v = &self.cx.view;
        self.cx.view = crate::view_settings::ViewSettings {
            section: v.section,
            magnifier: v.magnifier,
            layout: v.layout,
            full_screen: v.full_screen,
            ..crate::view_settings::ViewSettings::of(&self.cx.options)
        };
        self.view_stored = self.cx.view.stored();
    }

    /// The options to store, once, after the Options dialog changed them.
    pub fn take_options_change(&mut self) -> Option<crate::options::Options> {
        self.sync_view();
        std::mem::take(&mut self.options_changed).then(|| self.cx.options.clone())
    }

    /// The text of an editable or read-only value as the dialogs show it, in
    /// the decimals of the options: millimetres or degrees without the unit;
    /// `None` for rows that are not numbers.
    pub fn value_text(&self, value: &FieldValue) -> Option<String> {
        use crate::units::Quantity;
        let f = self.cx.options.number_format();
        match *value {
            FieldValue::Length(v) => Some(f.number(Quantity::Length, v)),
            FieldValue::Number(v) => Some(f.number(Quantity::Real, v)),
            FieldValue::Angle(r) => Some(f.number(Quantity::Angle, r)),
            _ => value.reading_text_in(&self.cx.options.reading_format()),
        }
    }

    /// The number format of the options: display units and decimals of
    /// editable values (units.rs). Every front end prints and reads
    /// lengths and angles through it.
    pub fn number_format(&self) -> crate::units::NumberFormat {
        self.cx.options.number_format()
    }

    /// The text of the read-only row `key` of the open dialog. A note of a
    /// result that is still to come says that ([`Self::verdict_waits`]).
    pub fn field_text(&self, key: &str) -> String {
        if self.verdict_waits() && self.is_text_row(key) {
            return tr(self.lang, "row_computing").to_owned();
        }
        self.active
            .as_ref()
            .map_or_else(String::new, |c| c.text(key, self.lang))
    }

    fn is_text_row(&self, key: &str) -> bool {
        let rows = self.dialog().unwrap_or_default();
        rows.iter()
            .any(|f| f.key == key && matches!(f.value, FieldValue::Text))
    }

    /// Whether text row `key` of the open dialog holds several lines.
    pub fn field_multiline(&self, key: &str) -> bool {
        self.active.as_ref().is_some_and(|c| c.multiline(key))
    }
}
