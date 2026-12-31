// SPDX-License-Identifier: AGPL-3.0-or-later
//! Find Sizes (docs/design/find-sizes.md): sizes of a part within limits, for
//! the least mass or surface or for a wished volume. The part changes only by
//! Use These Sizes.

mod seeking;
mod trying;

use super::{change, text_rows};
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};
use crate::params::{ParamKind, ParamRef, ParamRow};
use crate::units::Quantity;
use seeking::{best, Found, Least, Range, Weighed, Wish};
use trying::Trial;

/// More sizes than this want more designs than anybody waits for.
const MOST_SIZES: usize = 4;
const MOST_DESIGNS: usize = 600;

const LEAST: &[&str] = &["size_least_mass", "size_least_area"];

/// A size that is searched.
struct Size {
    target: ParamRef,
    kind: ParamKind,
    now: f64,
    from: f64,
    to: f64,
}

impl Size {
    /// Half and twice what it is now, until the user says otherwise.
    fn of(row: &ParamRow) -> Size {
        let v = row.value;
        let (a, b) = match (v == 0.0, row.kind) {
            (true, ParamKind::Length) => (0.0, 10.0),
            (true, _) => (0.0, 1.0),
            (false, _) => (0.5 * v, 2.0 * v),
        };
        Size {
            target: row.target.clone(),
            kind: row.kind,
            now: v,
            from: a.min(b),
            to: a.max(b),
        }
    }

    fn range(&self) -> Range {
        // A thousandth of a millimetre or of a degree; finer where the
        // limits are close to each other.
        let unit = match self.kind {
            ParamKind::Angle => 0.001_f64.to_radians(),
            _ => 0.001,
        };
        Range {
            from: self.from,
            to: self.to,
            now: self.now,
            step: unit.min(0.001 * (self.to - self.from)),
        }
    }
}

#[derive(Default)]
pub struct SizesCommand {
    sizes: Vec<Size>,
    selected: Option<usize>,
    filter: String,
    least: usize,
    holds_volume: bool,
    volume: f64,
    /// What was found, for the sizes as they stand in the dialog.
    found: Option<Found>,
    /// The part as it is.
    now: Option<Weighed>,
    message: String,
    lang: Lang,
    // As of the last sync.
    shown: Vec<ParamRow>,
    shown_texts: Vec<String>,
    size_texts: Vec<String>,
    found_texts: Vec<String>,
}

impl SizesCommand {
    pub fn new() -> SizesCommand {
        SizesCommand::default()
    }

    /// Something was asked otherwise: what was found is no answer to it.
    fn forget(&mut self) {
        self.found = None;
        self.message.clear();
    }

    fn volume_now(cx: &Cx) -> f64 {
        let shown = |id| {
            let f = cx.doc.feature(id);
            f.is_some_and(|f| !f.hidden && !f.deactivated)
        };
        crate::mass::of_part(&cx.doc, &cx.build, &[], None, shown)
            .sum
            .volume
    }

    fn search(&mut self, cx: &Cx) -> Result<(), &'static str> {
        self.forget();
        if self.sizes.is_empty() {
            return Err("err_size_none");
        }
        if self.sizes.iter().any(|s| s.from >= s.to) {
            return Err("err_size_limits");
        }
        if self.holds_volume && self.volume <= 0.0 {
            return Err("err_size_volume");
        }
        crate::progress::computing(&cx.doc.state.name, tr(self.lang, "know_sizes_title"));
        let ranges: Vec<Range> = self.sizes.iter().map(Size::range).collect();
        let targets: Vec<ParamRef> = self.sizes.iter().map(|s| s.target.clone()).collect();
        let wish = Wish {
            sizes: &ranges,
            least: if self.least == 1 {
                Least::Area
            } else {
                Least::Mass
            },
            volume: self.holds_volume.then_some(self.volume),
            most: MOST_DESIGNS,
        };
        let mut trial = Trial::of(&cx.doc, self.lang);
        let values: Vec<f64> = self.sizes.iter().map(|s| s.now).collect();
        self.now = trial.with(&targets, &values);
        (trial.why, trial.has_made) = (None, false);
        let found = best(&wish, |values| trial.with(&targets, values));
        if trial.is_stopped {
            return Err("err_size_stopped");
        }
        let lang = self.lang;
        match found {
            None => {
                // Designs were made, and none had the wished volume.
                self.message = match &trial.why {
                    Some(why) if !trial.has_made => {
                        tr(lang, "size_none_made").replacen("{}", why, 1)
                    }
                    _ => tr(lang, "size_no_volume").to_owned(),
                };
            }
            Some(found) => {
                let mut told =
                    vec![tr(lang, "size_tried").replacen("{}", &found.tried.to_string(), 1)];
                if found.all_alike {
                    told.push(tr(lang, "size_all_alike").to_owned());
                }
                if found.cut_short {
                    told.push(tr(lang, "size_cut_short").to_owned());
                }
                self.message = told.join(" ");
                self.found = Some(found);
            }
        }
        Ok(())
    }

    fn use_found(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        let found = self.found.as_ref().ok_or("err_size_not_found")?;
        let set = change(cx, |doc| {
            let mut all = self.sizes.iter().zip(&found.values);
            all.try_for_each(|(s, v)| doc.set_param_value(&s.target, *v))
        });
        if let Err(e) = set {
            self.message = e.text(self.lang);
            return Err("err_knowledge");
        }
        self.forget();
        Ok(())
    }
}

impl Command for SizesCommand {
    fn id(&self) -> &'static str {
        "know_sizes"
    }

    fn prompt(&self) -> &'static str {
        "prompt_sizes"
    }

    fn enter_closes(&self) -> bool {
        false
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let doc = &cx.doc;
        if doc.is_product() || doc.is_drawing() || doc.is_analysis() || doc.is_design_loop() {
            return Err("err_size_part_only");
        }
        self.volume = SizesCommand::volume_now(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let list = |rows, selected| FieldValue::List { rows, selected };
        let mut rows = vec![row("f_size_sizes", list(self.sizes.len(), self.selected))];
        if let Some(s) = self.selected.and_then(|i| self.sizes.get(i)) {
            rows.push(row("f_size_from", s.kind.row(s.from)));
            rows.push(row("f_size_to", s.kind.row(s.to)));
            rows.push(row("f_size_drop", FieldValue::Button { enabled: true }));
        }
        rows.push(row("f_fx_filter", FieldValue::Edit));
        rows.push(row("f_know_params", list(self.shown.len(), None)));
        rows.push(row(
            "f_size_least",
            FieldValue::Choice {
                options: LEAST,
                selected: self.least,
            },
        ));
        rows.push(row("f_size_holds", FieldValue::Bool(self.holds_volume)));
        if self.holds_volume {
            rows.push(row("f_size_volume", FieldValue::Number(self.volume)));
        }
        let enabled = !self.sizes.is_empty();
        rows.push(row("f_size_search", FieldValue::Button { enabled }));
        if self.found.is_some() {
            rows.push(row("f_size_found", list(self.found_texts.len(), None)));
        }
        if !self.message.is_empty() {
            rows.push(row("f_size_message", FieldValue::Text));
        }
        if self.found.is_some() {
            rows.push(row("f_size_use", FieldValue::Button { enabled: true }));
        }
        rows
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            "f_fx_filter" => self.filter.clone(),
            "f_size_message" => self.message.clone(),
            _ => String::new(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            "f_size_sizes" => text_rows(&self.size_texts),
            "f_know_params" => text_rows(&self.shown_texts),
            "f_size_found" => text_rows(&self.found_texts),
            _ => Vec::new(),
        }
    }

    /// A click on a parameter takes it in; one on a size shows its limits.
    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            "f_size_sizes" => self.selected = row.filter(|i| *i < self.sizes.len()),
            "f_know_params" => {
                let Some(r) = row.and_then(|i| self.shown.get(i)) else {
                    return;
                };
                let size = Size::of(r);
                self.forget();
                if self.sizes.len() < MOST_SIZES {
                    self.sizes.push(size);
                    self.selected = Some(self.sizes.len() - 1);
                } else {
                    self.message = tr(self.lang, "size_too_many").to_owned();
                }
            }
            _ => {}
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        let f = cx.options.number_format();
        let doc = &cx.doc;
        self.lang = cx.options.language;
        // Counts are left out: the search needs sizes with a place between
        // any two.
        let is_size = |r: &ParamRow| {
            matches!(
                r.kind,
                ParamKind::Length | ParamKind::Angle | ParamKind::Real
            )
        };
        let all: Vec<ParamRow> = doc.param_rows().into_iter().filter(is_size).collect();
        // What something drives or locks cannot be searched.
        let is_free = |r: &ParamRow| {
            r.relation.is_none()
                && doc.driver_of(&r.target).is_none()
                && doc.check_param_value(&r.target, r.value).is_ok()
        };
        let before = self.sizes.len();
        self.sizes
            .retain(|s| all.iter().any(|r| r.target == s.target && is_free(r)));
        if self.sizes.len() != before {
            self.selected = None;
            self.forget();
        }
        let name = |t: &ParamRef| all.iter().find(|r| &r.target == t);
        for s in &mut self.sizes {
            s.now = name(&s.target).map_or(s.now, |r| r.value);
        }
        self.size_texts = (self.sizes.iter())
            .map(|s| {
                let [from, to] = [s.from, s.to].map(|v| f.param_text(s.kind, v));
                let name = name(&s.target).map_or("", |r| r.name.as_str());
                format!("{name}    {from} ... {to}")
            })
            .collect();
        self.found_texts.clear();
        if let Some(found) = &self.found {
            for (s, v) in self.sizes.iter().zip(&found.values) {
                let [now, then] = [s.now, *v].map(|v| f.param_text(s.kind, v));
                let name = name(&s.target).map_or("", |r| r.name.as_str());
                (self.found_texts).push(format!("{name}    {now}  ->  {then}"));
            }
            let exact = cx.options.reading_format();
            let of: [(_, _, fn(&Weighed) -> f64); 3] = [
                ("f_mi_mass", Quantity::Mass, |w| w.mass),
                ("f_mi_area", Quantity::Area, |w| w.area),
                ("f_mi_volume", Quantity::Volume, |w| w.volume),
            ];
            for (key, quantity, value) in of {
                let then = exact.text(quantity, value(&found.is));
                // A part that cannot be made as it is weighs nothing yet.
                let now =
                    (self.now.as_ref()).map_or("-".to_owned(), |w| exact.text(quantity, value(w)));
                let name = tr(self.lang, key);
                (self.found_texts).push(format!("{name}    {now}  ->  {then}"));
            }
        }
        let filter = self.filter.trim().to_lowercase();
        let sizes = &self.sizes;
        let is_shown = |r: &&ParamRow| {
            is_free(r)
                && sizes.iter().all(|s| s.target != r.target)
                && (filter.is_empty() || r.name.to_lowercase().contains(&filter))
        };
        self.shown = all.iter().filter(is_shown).cloned().collect();
        self.shown_texts = (self.shown.iter())
            .map(|r| format!("{}    {}", r.name, f.row_text(r)))
            .collect();
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let size = self.selected.and_then(|i| self.sizes.get_mut(i));
        let number = match value {
            FieldValue::Length(v) | FieldValue::Angle(v) | FieldValue::Number(v) => Some(v),
            _ => None,
        };
        match (key, value, number, size) {
            ("f_size_from", _, Some(v), Some(s)) => s.from = v,
            ("f_size_to", _, Some(v), Some(s)) => s.to = v,
            ("f_size_volume", _, Some(v), _) => self.volume = v,
            ("f_size_holds", FieldValue::Bool(on), ..) => self.holds_volume = on,
            ("f_size_least", FieldValue::Choice { selected, .. }, ..) => {
                self.least = selected.min(LEAST.len() - 1);
            }
            _ => return,
        }
        self.forget();
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "f_fx_filter" {
            self.filter = text.to_owned();
        }
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "f_size_drop" => {
                if let Some(i) = self.selected.take().filter(|i| *i < self.sizes.len()) {
                    self.sizes.remove(i);
                    self.forget();
                }
            }
            "f_size_search" => self.search(cx)?,
            "f_size_use" => self.use_found(cx)?,
            _ => {}
        }
        Ok(Flow::Continue)
    }

    /// Only looks: closing it keeps what Use These Sizes set.
    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
