// SPDX-License-Identifier: AGPL-3.0-or-later
//! The options as declared rows and as three layers (docs/design/options.md):
//! the built-in defaults, the administrator's values, the user's own. What
//! is stored is the user's layer alone.

use super::table::THEME;
use super::{Admin, Options, Row, RowValue, OPTIONS_VERSION};
use serde_json::{json, Map, Value};
use std::sync::{Arc, OnceLock};

/// The values of a new installation that have a field in [`Options`].
fn built_in() -> &'static Map<String, Value> {
    static MAP: OnceLock<Map<String, Value>> = OnceLock::new();
    MAP.get_or_init(|| Options::default().to_map())
}

/// The same value, however its number is written (`100` and `100.0`).
fn same(a: &Value, b: &Value) -> bool {
    a == b || a.as_f64().is_some_and(|a| b.as_f64() == Some(a))
}

/// Why a value was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The administrator set the row.
    Locked,
    /// Only the person at the window gives it a value ([`Row::is_closed`]).
    Person,
    /// Another kind of value, or out of the row's range.
    Value,
}

impl Refused {
    /// The text key of the message.
    pub fn key(self) -> &'static str {
        match self {
            Refused::Locked => "err_opt_locked",
            Refused::Person => "err_opt_person",
            Refused::Value => "err_opt_value",
        }
    }
}

impl Options {
    /// Reads stored options; anything unreadable is the default.
    pub fn from_json(text: &str) -> Self {
        Options::from_layers(text, Arc::default())
    }

    /// Reads the user's stored options over the administrator's values.
    pub fn from_layers(text: &str, admin: Arc<Admin>) -> Self {
        let mut user = match serde_json::from_str::<Value>(crate::format::without_bom(text)) {
            Ok(Value::Object(m)) => m,
            _ => Map::new(),
        };
        user.remove("version");
        let mut map = admin.values.clone();
        let mut shadowed = Map::new();
        for (k, v) in user {
            if admin.is_locked(&k) {
                shadowed.insert(k, v);
            } else {
                map.insert(k, v);
            }
        }
        Options {
            admin,
            shadowed,
            ..Options::from_map(map)
        }
    }

    /// The user's layer as text: what differs from the defaults and the
    /// administrator's values, and what this version does not know.
    pub fn to_json(&self) -> String {
        let mut map = self.to_map();
        map.retain(|k, v| self.base(k).is_none_or(|b| !same(b, v)));
        map.retain(|k, _| !self.admin.is_locked(k));
        map.extend(self.shadowed.clone());
        map.insert("version".into(), json!(OPTIONS_VERSION));
        Value::Object(map).to_string()
    }

    /// Every value as it counts now, the administrator's too: for another
    /// process, which reads it with [`Options::from_json`].
    pub fn to_whole_json(&self) -> String {
        let mut map = self.to_map();
        map.insert("version".into(), json!(OPTIONS_VERSION));
        Value::Object(map).to_string()
    }

    /// The value of `stored` without the user's choice, if one is given.
    fn base(&self, stored: &str) -> Option<&Value> {
        self.admin
            .values
            .get(stored)
            .or_else(|| built_in().get(stored))
    }

    /// The defaults (with the administrator's values) of the options that
    /// have a field, keeping every other stored value: the rows of the
    /// modules are reset one by one ([`Options::reset_row`]).
    pub fn reset(&mut self) {
        let mut map = std::mem::take(&mut self.extra);
        for (k, v) in &self.admin.values {
            if built_in().contains_key(k) {
                map.insert(k.clone(), v.clone());
            }
        }
        *self = Options {
            admin: self.admin.clone(),
            shadowed: std::mem::take(&mut self.shadowed),
            ..Options::from_map(map)
        };
    }

    /// Puts the administrator's locked values back, should anything have
    /// written over them.
    pub fn enforce(&mut self) {
        if self.admin.locked.is_empty() {
            return;
        }
        let now = self.to_map();
        let mut map = now.clone();
        for k in &self.admin.locked {
            match self.base(k).cloned() {
                Some(v) => map.insert(k.clone(), v),
                None => map.remove(k),
            };
        }
        if map != now {
            *self = Options {
                admin: self.admin.clone(),
                shadowed: std::mem::take(&mut self.shadowed),
                theme: self.theme,
                ..Options::from_map(map)
            };
        }
    }

    /// The administrator's layer.
    pub fn admin(&self) -> &Arc<Admin> {
        &self.admin
    }

    // ---- by row ----------------------------------------------------------

    /// The value of `row`.
    pub fn value(&self, row: &Row) -> RowValue {
        if let Some((read, _)) = row.over {
            return read(self);
        }
        if built_in().contains_key(row.stored) {
            return row.in_map(&self.to_map());
        }
        row.in_map(&self.extra)
    }

    /// The values of `rows`, the options read once.
    pub fn values(&self, rows: &[&Row]) -> Vec<RowValue> {
        let map = self.to_map();
        rows.iter()
            .map(|r| r.over.map_or_else(|| r.in_map(&map), |o| (o.0)(self)))
            .collect()
    }

    pub fn is_locked(&self, row: &Row) -> bool {
        self.admin.is_locked(row.stored)
    }

    /// Gives `row` a value of the user's. The one way to do it, so that what is
    /// closed to agents and macros is closed in every dialog and tool.
    pub fn set(&mut self, row: &Row, value: &RowValue) -> Result<(), Refused> {
        if self.is_locked(row) {
            return Err(Refused::Locked);
        }
        if row.is_closed() {
            return Err(Refused::Person);
        }
        let stored = row.write(value).ok_or(Refused::Value)?;
        if let Some((_, write)) = row.over {
            write(self, value);
            self.enforce();
            return Ok(());
        }
        if built_in().contains_key(row.stored) {
            let mut map = self.to_map();
            map.insert(row.stored.into(), stored);
            *self = Options {
                admin: self.admin.clone(),
                shadowed: std::mem::take(&mut self.shadowed),
                theme: self.theme,
                ..Options::from_map(map)
            };
        } else if *value == row.default_value() && !self.admin.values.contains_key(row.stored) {
            self.extra.remove(row.stored);
        } else {
            self.extra.insert(row.stored.into(), stored);
        }
        Ok(())
    }

    /// The value `row` has without the user's choice.
    pub fn default_of(&self, row: &Row) -> RowValue {
        if let Some((read, _)) = row.over {
            return read(&Options::from_map(self.admin.values.clone()));
        }
        self.admin
            .values
            .get(row.stored)
            .and_then(|v| row.read(v))
            .unwrap_or_else(|| row.default_value())
    }

    /// `row` back to its default.
    pub fn reset_row(&mut self, row: &Row) {
        // A locked row has it already.
        let _ = self.set(row, &self.default_of(row));
    }

    // ---- for the code a row acts on ---------------------------------------

    /// The value of an on / off row.
    /// The colours of the background, top and bottom.
    pub fn background_colors(&self) -> ([u8; 3], [u8; 3]) {
        self.background.colors(self.own_background())
    }

    /// Is the background light enough for dark lines and texts?
    pub fn background_is_light(&self) -> bool {
        self.background.is_light(self.own_background())
    }

    fn own_background(&self) -> [[u8; 3]; 2] {
        let top = match self.value(&super::table::BACKGROUND_TOP) {
            RowValue::Colour(rgb) => rgb,
            _ => self.background_color,
        };
        [top, self.background_color]
    }

    pub fn flag(&self, row: &Row) -> bool {
        matches!(self.value(row), RowValue::Flag(true))
    }

    /// The value of a whole number row.
    pub fn whole(&self, row: &Row) -> i64 {
        match self.value(row) {
            RowValue::Whole(v) => v,
            _ => 0,
        }
    }

    /// The number of a row of kind `Number` or `Angle` (degrees).
    pub fn number(&self, row: &Row) -> f64 {
        self.length(row)
    }

    /// The value of a length row, mm.
    pub fn length(&self, row: &Row) -> f64 {
        match self.value(row) {
            RowValue::Number(v) => v,
            _ => 0.0,
        }
    }

    /// Which of its names a choice row holds.
    pub fn choice(&self, row: &Row) -> usize {
        match self.value(row) {
            RowValue::Choice(i) => i,
            _ => 0,
        }
    }

    /// The text of a text row.
    pub fn text(&self, row: &Row) -> String {
        match self.value(row) {
            RowValue::Text(t) => t,
            _ => String::new(),
        }
    }

    // ---- a settings file ----------------------------------------------------

    /// The settings to take to another computer: the user's layer.
    pub fn export(&self) -> String {
        let mut user: Value = serde_json::from_str(&self.to_json()).unwrap_or_default();
        if let Some(map) = user.as_object_mut() {
            // The interface stores it; the window of the settings shows it.
            map.insert(THEME.stored.into(), json!(self.theme));
        }
        let file = json!({ crate::name::key::SETTINGS: 1, "options": user });
        serde_json::to_string_pretty(&file).unwrap_or_default()
    }

    /// The options with those of a settings file instead of the user's own;
    /// `None` when `text` is no settings file. Locked rows stay, and those
    /// closed to whoever acts now.
    pub fn import(&self, text: &str) -> Option<Options> {
        let v: Value = serde_json::from_str(crate::format::without_bom(text)).ok()?;
        v.get(crate::name::key::SETTINGS)?;
        let user = v.get("options").filter(|o| o.is_object())?;
        let mut out = Options::from_layers(&user.to_string(), self.admin.clone());
        // A file without a theme leaves the one there is.
        out.theme = self.theme;
        let theme = out.extra.remove(THEME.stored);
        if let Some(theme) = theme.and_then(|v| THEME.read(&v)) {
            crate::interface::theme::write(&mut out, &theme);
        }
        // For the person every row is open, and the table is not asked for.
        let rows = crate::acting::is_other().then(super::table::all);
        for row in rows.into_iter().flatten().filter(|r| r.is_closed()) {
            match self.extra.get(row.stored) {
                Some(v) => out.extra.insert(row.stored.into(), v.clone()),
                None => out.extra.remove(row.stored),
            };
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::super::table::{BACKUPS, ROWS, SQUARE_VIEW, UNDO_STEPS};
    use super::super::RowKind;
    use super::*;

    fn row(key: &str) -> &'static Row {
        ROWS.iter().find(|r| r.key == key).expect("a row")
    }

    fn admin(text: &str) -> Arc<Admin> {
        Arc::new(Admin::from_json(text).expect("an administrator's file"))
    }

    #[test]
    fn the_declared_defaults_are_the_built_in_ones() {
        let o = Options::default();
        for r in ROWS.iter().chain(crate::units::settings::ROWS) {
            assert_eq!(o.value(r), r.default_value(), "{}", r.key);
        }
    }

    #[test]
    fn every_row_takes_a_value_and_gives_it_back() {
        for r in ROWS.iter().filter(|r| r.over.is_none()) {
            let value = match r.kind {
                RowKind::Flag(v) | RowKind::Pair { default: v, .. } => RowValue::Flag(!v),
                RowKind::Whole { default, max, .. } => RowValue::Whole((default + 1).min(max)),
                RowKind::Length { default, .. }
                | RowKind::Angle { default, .. }
                | RowKind::Number { default, .. } => RowValue::Number(default / 2.0),
                RowKind::OwnColour(_) => RowValue::Colour([1, 2, 3]),
                RowKind::Choice { names, default, .. } => {
                    RowValue::Choice((default + 1) % names.len())
                }
                RowKind::Colour(_) => RowValue::Colour([1, 2, 3]),
                RowKind::Text => RowValue::Text("x".into()),
            };
            let mut o = Options::default();
            o.set(r, &value).unwrap();
            assert_eq!(o.value(r), value, "{}", r.key);
            assert_eq!(Options::from_json(&o.to_json()), o, "{}", r.key);
            o.reset_row(r);
            assert_eq!(o, Options::default(), "{}", r.key);
        }
    }

    #[test]
    fn values_of_another_kind_or_out_of_range_are_refused() {
        let mut o = Options::default();
        for v in [RowValue::Whole(0), RowValue::Flag(true)] {
            assert_eq!(o.set(&UNDO_STEPS, &v), Err(Refused::Value));
        }
        assert_eq!(o, Options::default());
        // A stored number out of range is moved into it.
        assert_eq!(
            Options::from_json(r#"{"backups": 500}"#).whole(&BACKUPS),
            20
        );
    }

    #[test]
    fn a_choice_of_the_built_in_default_counts_against_the_administrators() {
        let a = admin(r#"{"options": {"length_unit": "in"}}"#);
        let text = r#"{"version": 1, "length_unit": "mm"}"#;
        let o = Options::from_layers(text, a);
        assert_eq!(o.length_unit, crate::units::LengthUnit::Mm);
        assert!(o.to_json().contains("length_unit"));
    }

    #[test]
    fn a_locked_row_keeps_the_administrators_value_and_the_users_choice() {
        let a = admin(
            r#"{"options": {"update": "manual"}, "locked": ["update", "sketch_square_view"]}"#,
        );
        let text = r#"{"version": 1, "update": "automatic", "sketch_square_view": false}"#;
        let mut o = Options::from_layers(text, a);
        assert!(o.manual_update && o.flag(&SQUARE_VIEW));
        let update = row("o_update");
        assert_eq!(o.set(update, &RowValue::Choice(0)), Err(Refused::Locked));
        // Even code that writes the field is put right.
        o.manual_update = false;
        o.enforce();
        assert!(o.manual_update);
        // Without the lock the user's choice is there again.
        let free = Options::from_json(&o.to_json());
        assert!(!free.manual_update && !free.flag(&SQUARE_VIEW));
    }

    #[test]
    fn a_settings_file_moves_the_users_own_values() {
        let mut o = Options::default();
        o.set(&BACKUPS, &RowValue::Whole(5)).unwrap();
        o.length_unit = crate::units::LengthUnit::Inch;
        let there = Options::default().import(&o.export()).unwrap();
        assert_eq!(there, o);
        // The theme travels too, and a file without one leaves the one there is.
        o.theme = "light";
        let there = Options::default().import(&o.export()).unwrap();
        assert_eq!(there, o);
        assert!(!o.to_json().contains("theme"), "the interface stores it");
        let without = r#"{"openkangal_settings": 1, "options": {"version": 1}}"#;
        assert_eq!(o.import(without).unwrap().theme, "light");
        for wrong in ["", "[]", "{}", r#"{"options": {}}"#] {
            assert!(Options::default().import(wrong).is_none(), "{wrong}");
        }
    }
}
