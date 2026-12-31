// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a dialog that shows two shapes over each other
//! (docs/design/shape-compare.md, "The dialogs"): what to show, how much of
//! either, the bodies with what became of them. Compare of the vault and
//! Compare Open Documents have them in common.

use super::compare_sheets::CompareSheets;
use crate::command::{Cx, Field, FieldValue, ListRow, Scene, Unit, ViewRequest};
use crate::i18n::{tr, Lang};
use crate::shape_compare::{picture, Comparison, FacesOnly, Picture, Row, View, VIEWS};
use crate::units::{NumberFormat, Quantity};
use kangal_kernel::draw2d::Sheet;
use std::sync::Arc;

/// The slider from the older to the newer runs over this.
const WHOLE: f64 = 100.0;

#[derive(Default)]
pub struct CompareView {
    /// Two drawings instead of two shapes.
    sheets: CompareSheets,
    found: Option<Result<Arc<Comparison>, String>>,
    how: Picture,
    scene: Option<Scene>,
    format: NumberFormat,
    /// Nothing is seen of the scene: a drawing is in front, or no document.
    unseen: bool,
}

impl CompareView {
    /// Takes what the workspace found, if it did.
    pub fn sync(&mut self, cx: &mut Cx) {
        self.format = cx.options.number_format();
        if self.sheets.sync(cx) {
            self.found = None;
            self.scene = None;
        }
        let Some(found) = cx.compare.result.take() else {
            return;
        };
        self.sheets.clear();
        self.unseen = !cx.compare.has_view();
        self.found = Some(found);
        self.how.only = None;
        self.draw();
        if self.scene.is_some() {
            cx.request_view(ViewRequest::FitAll);
        }
    }

    /// Something else is to be compared: the view shows the document again.
    pub fn clear(&mut self) {
        self.sheets.clear();
        self.found = None;
        self.scene = None;
        self.how.only = None;
    }

    /// The sheet shown in place of the drawing's own.
    pub fn sheet(&self) -> Option<&Sheet> {
        self.sheets.sheet()
    }

    /// A button of these rows.
    pub fn press(&self, cx: &mut Cx, key: &str) {
        self.sheets.press(cx, key);
    }

    pub fn scene(&self) -> Option<&Scene> {
        self.scene.as_ref()
    }

    fn comparison(&self) -> Option<&Comparison> {
        self.found.as_ref()?.as_ref().ok().map(|c| &**c)
    }

    fn draw(&mut self) {
        let how = self.how;
        self.scene = self.comparison().map(|c| picture(c, &how));
    }

    /// The rows; none before something was compared.
    pub fn fields(&self) -> Vec<Field> {
        if self.sheets.is_shown() {
            return self.sheets.fields();
        }
        let field = |key, value| Field { key, value };
        if self.found.is_none() {
            return Vec::new();
        }
        let mut out = vec![field("f_shc_state", FieldValue::Text)];
        let Some(c) = self.comparison() else {
            return out;
        };
        let view = View::ALL.iter().position(|v| *v == self.how.view);
        out.push(field(
            "f_shc_view",
            FieldValue::Choice {
                options: &VIEWS,
                selected: view.unwrap_or(0),
            },
        ));
        if self.how.view == View::Both {
            out.push(field(
                "f_shc_blend",
                FieldValue::Slider {
                    value: self.how.blend * WHOLE,
                    min: 0.0,
                    max: WHOLE,
                    unit: Unit::Of(Quantity::Real),
                },
            ));
            out.push(field("f_shc_through", FieldValue::Bool(self.how.through)));
        }
        out.push(field("f_shc_colours", FieldValue::Info("shc_colours")));
        out.push(field(
            "f_shc_bodies",
            FieldValue::List {
                rows: c.rows.len() + 1,
                selected: Some(self.how.only.map_or(0, |k| k + 1)),
            },
        ));
        if !c.notes.is_empty() {
            out.push(field(
                "f_shc_notes",
                FieldValue::List {
                    rows: c.notes.len(),
                    selected: None,
                },
            ));
        }
        out
    }

    pub fn text(&self, key: &str, lang: Lang) -> Option<String> {
        if self.sheets.is_shown() {
            return self.sheets.text(key, lang);
        }
        if key != "f_shc_state" {
            return None;
        }
        let c = match self.found.as_ref()? {
            Ok(c) => c,
            Err(why) => return Some(why.clone()),
        };
        let mut text = match c.differing() {
            0 => tr(lang, "shc_nothing").to_owned(),
            n => (tr(lang, "shc_count").replace("{n}", &n.to_string()))
                .replace("{all}", &c.rows.len().to_string()),
        };
        text = (text.replace("{old}", &c.old_title)).replace("{new}", &c.new_title);
        if c.hidden > 0 {
            text.push(' ');
            text.push_str(&tr(lang, "shc_hidden").replace("{n}", &c.hidden.to_string()));
        }
        if self.unseen {
            text.push(' ');
            text.push_str(tr(lang, "shc_unseen"));
        }
        Some(text)
    }

    /// The rows of list `key`, if it is one of these.
    pub fn rows(&self, key: &str) -> Option<Vec<ListRow>> {
        if self.sheets.is_shown() {
            return self.sheets.rows(key);
        }
        let text = |t: String| ListRow {
            key: "",
            items: Vec::new(),
            text: Some(t),
        };
        let c = self.comparison();
        match key {
            "f_shc_bodies" => {
                let all = text(tr(Lang::En, "shc_all").to_owned());
                let rows = c.map_or(&[][..], |c| &c.rows).iter();
                let rows = rows.map(|r| text(self.row_text(r)));
                Some(std::iter::once(all).chain(rows).collect())
            }
            "f_shc_notes" => {
                let notes = c.map_or(&[][..], |c| &c.notes).iter();
                Some(notes.map(|n| text(n.clone())).collect())
            }
            _ => None,
        }
    }

    /// Name, what became of it, faces that changed, material taken away and
    /// added, how far it moved.
    fn row_text(&self, r: &Row) -> String {
        let en = |key| tr(Lang::En, key);
        let mut what = en(r.status.key()).to_owned();
        if let Some(why) = r.faces_only.map(FacesOnly::key) {
            what = format!("{what} ({})", en(why));
        }
        let none = || "-".to_owned();
        let faces = match (&r.old, &r.new, r.changed_faces()) {
            (Some(_), Some(_), (new, old)) if new + old > 0 => new.max(old).to_string(),
            _ => none(),
        };
        let volume = |v: f64| self.format.text(Quantity::Volume, v);
        let (removed, added) = match &r.pieces {
            Some(p) => (volume(p.removed), volume(p.added)),
            None => (none(), none()),
        };
        let shift = if r.status.is_moved() {
            self.format.text(Quantity::Length, r.shift)
        } else {
            none()
        };
        [r.name.clone(), what, faces, removed, added, shift].join("\t")
    }

    pub fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        let heads = [
            "shc_body",
            "shc_what",
            "shc_faces",
            "shc_removed",
            "shc_material_added",
            "shc_shift",
        ];
        match key {
            "f_shc_bodies" => heads.iter().map(|k| tr(lang, k).to_owned()).collect(),
            _ => Vec::new(),
        }
    }

    pub fn set_field(&mut self, key: &str, value: FieldValue) {
        if self.sheets.is_shown() {
            return self.sheets.set_field(key, value);
        }
        match (key, value) {
            ("f_shc_view", FieldValue::Choice { selected, .. }) => {
                self.how.view = View::ALL[selected.min(View::ALL.len() - 1)];
            }
            ("f_shc_blend", FieldValue::Slider { value, .. }) if value.is_finite() => {
                self.how.blend = (value / WHOLE).clamp(0.0, 1.0);
            }
            ("f_shc_through", FieldValue::Bool(on)) => self.how.through = on,
            _ => return,
        }
        self.draw();
    }

    /// Row 0 is all bodies.
    pub fn select_row(&mut self, key: &str, row: Option<usize>) {
        self.sheets.select_row(key, row);
        if key == "f_shc_bodies" {
            let rows = self.comparison().map_or(0, |c| c.rows.len());
            self.how.only = row.and_then(|r| r.checked_sub(1)).filter(|&k| k < rows);
            self.draw();
        }
    }
}
