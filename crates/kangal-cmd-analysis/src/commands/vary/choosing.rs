// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a parameter study that choose what is varied: everything of
//! the design and the analysis that can be, found by its name, and the values
//! each chosen one gets: a range, a list, materials, or what a formula makes
//! of the others.

use crate::analysis::{is_material, Analysis, Formula, ParameterStudy, Varied, VariedValues};
use crate::analysis_source::Source;
use crate::command::{Cx, Field, FieldValue, ListRow};
use crate::commands::material::MaterialList;
use crate::i18n::{tr, Lang};
use crate::material::{Library, Material};
use crate::parameter_study::inputs::{self, short_name, Input, Now};
use crate::parameter_study::results::{input_read, read_name};
use crate::parameter_study::Setting;
use crate::params::ParamKind;
use crate::table::text_row;
use crate::units::{NumberFormat, Quantity};

pub(super) const FIND: &str = "f_ana_vary_find";
pub(super) const OFFERED: &str = "f_ana_vary_offered";
pub(super) const VARIED: &str = "f_ana_varied";
const HOW: &str = "f_ana_vary_how";
const FROM: &str = "f_ana_vary_from";
const TO: &str = "f_ana_vary_to";
pub(super) const COUNT: &str = "f_ana_vary_count";
pub(super) const LIST: &str = "f_ana_vary_list";
pub(super) const FORMULA: &str = "f_ana_vary_formula";
pub(super) const FORMULA_WHY: &str = "f_ana_vary_formula_why";
pub(super) const REMOVE: &str = "f_ana_vary_remove";
const HOW_AS: &[&str] = &["ana_vary_range", "ana_vary_values", "ana_vary_follows"];
/// The place of a formula among them.
const FOLLOWS: usize = 2;
/// The list of materials and the row that searches them.
const MATERIALS: &str = "f_mat_list";
pub(super) const MATERIAL_SEARCH: &str = "f_mat_search";
/// The values a new range has.
const USUAL_COUNT: u32 = 5;
/// It begins and ends this part of the value beside it.
const USUAL_PART: f64 = 0.2;
/// Of a temperature, K: a part of it says nothing.
const USUAL_WARMER: f64 = 20.0;

/// What is offered and the one whose values are shown.
#[derive(Default)]
pub(super) struct Choosing {
    all: Vec<Input>,
    pub(super) find: String,
    /// Which of the chosen ones is changed below.
    pub(super) at: usize,
    /// What each chosen one is in the design, in words, and what it measures.
    now: Vec<(String, Quantity)>,
    /// The library, while the values are materials.
    library: Option<MaterialList>,
    /// A formula is asked for that is not typed yet.
    follows: bool,
    /// Why the formula typed last cannot be, in words.
    pub(super) why: String,
}

/// The range proposed for a parameter that is `now`.
fn proposed(kind: ParamKind, quantity: Quantity, now: f64) -> VariedValues {
    let apart = match kind {
        ParamKind::Integer => 2.0,
        _ if quantity == Quantity::Temperature => USUAL_WARMER,
        _ if now == 0.0 => 1.0,
        _ => USUAL_PART * now.abs(),
    };
    let from = match kind {
        // A count of nothing makes no design.
        ParamKind::Integer if now > 0.0 => (now - apart).max(1.0),
        _ => now - apart,
    };
    VariedValues::Range {
        from,
        to: now + apart,
        count: USUAL_COUNT,
    }
}

fn number(kind: ParamKind, value: f64) -> FieldValue {
    match kind {
        ParamKind::Length => FieldValue::Length(value),
        ParamKind::Angle => FieldValue::Angle(value),
        ParamKind::Integer => FieldValue::Integer {
            value: value.round() as i64,
            min: -1_000_000,
            max: 1_000_000,
        },
        _ => FieldValue::Number(value),
    }
}

fn value_of(value: FieldValue) -> Option<f64> {
    match value {
        FieldValue::Length(v) | FieldValue::Angle(v) | FieldValue::Number(v) => Some(v),
        FieldValue::Integer { value, .. } => Some(value as f64),
        _ => None,
    }
    .filter(|v| v.is_finite())
}

impl Choosing {
    /// Lists what can be varied as the design and the analysis are now.
    pub(super) fn read(
        &mut self,
        a: &Analysis,
        source: Option<&Source>,
        varied: &[Varied],
        f: &NumberFormat,
    ) {
        self.all = inputs::all(a, source);
        let now = |v: &Varied| {
            let text = source.map(|s| inputs::now_text(a, s, v, f));
            let quantity = a.quantity_of(v);
            (text.unwrap_or_else(|| "-".to_owned()), quantity)
        };
        self.now = varied.iter().map(now).collect();
    }

    /// The library is at hand while the values below are materials.
    pub(super) fn open_library(&mut self, cx: &Cx, varied: &[Varied]) {
        let own = varied.get(self.at);
        let wanted = own.is_some_and(|v| matches!(v.values, VariedValues::Materials(_)));
        match (wanted, self.library.is_some()) {
            (true, false) => self.library = Some(MaterialList::new(cx, None, "mat_none")),
            (false, true) => self.library = None,
            _ => {}
        }
    }

    /// The parameters whose names have every word that is looked for.
    fn found(&self) -> impl Iterator<Item = &Input> {
        let words: Vec<String> = self
            .find
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        self.all.iter().filter(move |o| {
            let name = o.name.to_lowercase();
            words.iter().all(|w| name.contains(w.as_str()))
        })
    }

    /// Row `row` of the chosen ones is changed below from now on.
    pub(super) fn go_to(&mut self, row: usize) {
        self.at = row;
        self.follows = false;
        self.why.clear();
    }

    /// Row `row` of what is offered was clicked: it is varied from now on.
    /// False when it was chosen already.
    pub(super) fn choose(
        &mut self,
        varied: &mut Vec<Varied>,
        row: usize,
        library: &Library,
    ) -> bool {
        let Some(o) = self.found().nth(row) else {
            return false;
        };
        if let Some(at) = varied.iter().position(|v| o.is(v)) {
            self.go_to(at);
            return false;
        }
        varied.push(Varied {
            document: o.document.clone(),
            parameter: o.parameter.clone(),
            name: o.name.clone(),
            kind: o.kind,
            values: match &o.now {
                Now::Value(now) => proposed(o.kind, o.quantity, *now),
                Now::Material(name) => {
                    VariedValues::Materials(library.find(name).into_iter().collect())
                }
            },
        });
        self.go_to(varied.len() - 1);
        true
    }

    pub(super) fn push_rows(&self, varied: &[Varied], out: &mut Vec<Field>) {
        let mut push = |key, value| out.push(Field { key, value });
        push(FIND, FieldValue::Edit);
        let own = varied.get(self.at);
        let rows = self.found().count();
        let selected = self.found().position(|o| own.is_some_and(|v| o.is(v)));
        push(OFFERED, FieldValue::List { rows, selected });
        let Some(v) = own else {
            return;
        };
        let (rows, selected) = (varied.len(), Some(self.at));
        push(VARIED, FieldValue::List { rows, selected });
        if is_material(&v.parameter) && v.document.is_empty() {
            push(LIST, FieldValue::Edit);
            push(REMOVE, FieldValue::Button { enabled: true });
            let mut own = Vec::new();
            if let Some(library) = &self.library {
                library.push_fields(&mut own);
            }
            // The window of the materials would close this dialog.
            own.retain(|f| !matches!(f.value, FieldValue::Button { .. }));
            out.append(&mut own);
            return;
        }
        let selected = match &v.values {
            _ if self.follows => FOLLOWS,
            VariedValues::Formula(_) => FOLLOWS,
            VariedValues::Range { .. } => 0,
            VariedValues::List(_) | VariedValues::Materials(_) => 1,
        };
        let options = HOW_AS;
        push(HOW, FieldValue::Choice { options, selected });
        match &v.values {
            _ if selected == FOLLOWS => push(FORMULA, FieldValue::Edit),
            VariedValues::Range { from, to, count } => {
                push(FROM, number(v.kind, *from));
                push(TO, number(v.kind, *to));
                let [min, max] = VariedValues::COUNT.map(i64::from);
                let value = (*count).into();
                push(COUNT, FieldValue::Integer { value, min, max });
            }
            _ => push(LIST, FieldValue::Edit),
        }
        if !self.why.is_empty() {
            push(FORMULA_WHY, FieldValue::Text);
        }
        push(REMOVE, FieldValue::Button { enabled: true });
    }

    /// What the numbers of the ends measure.
    pub(super) fn quantity(&self, key: &str) -> Option<Quantity> {
        let own = self.now.get(self.at).map(|n| n.1);
        own.filter(|_| matches!(key, FROM | TO))
    }

    fn quantity_now(&self) -> Quantity {
        self.now.get(self.at).map_or(Quantity::Real, |n| n.1)
    }

    /// The value of the chosen one in the design, or the first it has.
    fn value_now(&self, v: &Varied) -> f64 {
        let own = self.all.iter().find(|o| o.is(v)).map(|o| &o.now);
        match own {
            Some(Now::Value(now)) => *now,
            _ => v.values.all(v.kind).first().copied().unwrap_or(0.0),
        }
    }

    /// False when `key` is no row of these.
    pub(super) fn set(
        &mut self,
        varied: &mut [Varied],
        library: &Library,
        key: &str,
        value: FieldValue,
    ) -> bool {
        if let Some(list) = self.library.as_mut().filter(|_| key.starts_with("f_mat_")) {
            list.set_family(library, key, &value);
            return true;
        }
        let quantity = self.quantity_now();
        let Some(now) = varied.get(self.at).map(|v| self.value_now(v)) else {
            return false;
        };
        let Some(v) = varied.get_mut(self.at) else {
            return false;
        };
        let kind = v.kind;
        match (key, value, &mut v.values) {
            (HOW, FieldValue::Choice { selected, .. }, _) if selected == FOLLOWS => {
                self.follows = true;
            }
            (HOW, FieldValue::Choice { selected, .. }, values) => {
                (self.follows, self.why) = (false, String::new());
                let old = values.all(kind);
                *values = match (selected, &old[..]) {
                    (_, []) if selected == 1 => VariedValues::List(vec![now]),
                    (1, _) => VariedValues::List(old),
                    (_, [from, .., to]) => VariedValues::Range {
                        from: *from,
                        to: *to,
                        count: old.len() as u32,
                    },
                    _ => proposed(kind, quantity, old.first().copied().unwrap_or(now)),
                };
            }
            (FROM, value, VariedValues::Range { from, .. }) => {
                *from = value_of(value).unwrap_or(*from);
            }
            (TO, value, VariedValues::Range { to, .. }) => *to = value_of(value).unwrap_or(*to),
            (COUNT, FieldValue::Integer { value, .. }, VariedValues::Range { count, .. }) => {
                let [least, most] = VariedValues::COUNT.map(i64::from);
                *count = value.clamp(least, most) as u32;
            }
            _ => return false,
        }
        true
    }

    /// The values typed for the chosen one.
    pub(super) fn set_list(
        &self,
        varied: &mut [Varied],
        library: &Library,
        text: &str,
        f: &NumberFormat,
    ) -> Result<(), &'static str> {
        let quantity = self.quantity_now();
        let Some(v) = varied.get_mut(self.at) else {
            return Ok(());
        };
        v.values = match &v.values {
            VariedValues::Materials(own) => {
                VariedValues::Materials(typed_materials(own, library, text)?)
            }
            _ => VariedValues::List(typed_values(v.kind, quantity, text, f)?),
        };
        Ok(())
    }

    /// The formula typed for the chosen one: it may read the others by name.
    pub(super) fn set_formula(
        &mut self,
        study: &mut ParameterStudy,
        text: &str,
        lang: Lang,
    ) -> Result<(), &'static str> {
        self.why.clear();
        match Formula::read(text, &|name| input_read(study, name)) {
            Ok(formula) => {
                self.follows = false;
                if let Some(v) = study.varied.get_mut(self.at) {
                    v.values = VariedValues::Formula(formula);
                }
                Ok(())
            }
            Err(why) => {
                self.why = why.text(lang);
                Err("err_ana_vary_formula")
            }
        }
    }

    /// Row `row` of the library was clicked: that material is one of the
    /// values, or no longer.
    pub(super) fn click_material(
        &mut self,
        varied: &mut [Varied],
        key: &str,
        row: Option<usize>,
    ) -> bool {
        let Some(list) = self.library.as_mut().filter(|_| key == MATERIALS) else {
            return false;
        };
        list.select_row(key, row);
        let own = list.row().flatten().cloned();
        let values = varied.get_mut(self.at).map(|v| &mut v.values);
        if let (Some(m), Some(VariedValues::Materials(all))) = (own, values) {
            match all.iter().position(|o| o.name == m.name) {
                Some(i) => {
                    all.remove(i);
                }
                None => all.push(m),
            }
        }
        true
    }

    /// The Search row of the library was typed into.
    pub(super) fn search(&mut self, library: &Library, text: &str) {
        if let Some(list) = &mut self.library {
            list.set_text(library, MATERIAL_SEARCH, text);
        }
    }

    /// The text of row `key`, when it is one of these.
    pub(super) fn text(
        &self,
        setting: &Setting,
        study: &ParameterStudy,
        key: &str,
    ) -> Option<String> {
        Some(match key {
            FIND => self.find.clone(),
            FORMULA_WHY => self.why.clone(),
            LIST | FORMULA => {
                let own = study.varied.get(self.at);
                own.map_or_else(String::new, |v| self.values_text(setting, study, v))
            }
            key if key.starts_with("f_mat_") => self.library.as_ref()?.text(key),
            _ => return None,
        })
    }

    /// The values of `v` as they are typed.
    fn values_text(&self, setting: &Setting, study: &ParameterStudy, v: &Varied) -> String {
        match &v.values {
            VariedValues::Formula(f) => f.shown(&|r| read_name(setting, study, r)),
            VariedValues::Materials(all) => {
                let names: Vec<&str> = all.iter().map(|m| m.name.as_str()).collect();
                names.join("; ")
            }
            values => {
                let (q, f) = (setting.analysis.quantity_of(v), setting.format);
                let all: Vec<String> = (values.in_order(v.kind).iter())
                    .map(|value| f.number(q, *value))
                    .collect();
                all.join("; ")
            }
        }
    }

    /// What is offered, or the chosen ones with what they are now and their
    /// values.
    pub(super) fn rows(
        &self,
        setting: &Setting,
        study: &ParameterStudy,
        key: &str,
    ) -> Option<Vec<ListRow>> {
        match key {
            OFFERED => {
                let row = |o: &Input| {
                    let now = match &o.now {
                        Now::Value(v) => setting.format.text(o.quantity, *v),
                        Now::Material(name) => name.clone(),
                    };
                    text_row(format!("{}\t{now}", o.name))
                };
                Some(self.found().map(row).collect())
            }
            VARIED => {
                let row = |(i, v): (usize, &Varied)| {
                    let now = self.now.get(i).map_or("-", |n| n.0.as_str());
                    let values = self.values_text(setting, study, v);
                    text_row(format!("{}\t{now}\t{values}", short_name(v)))
                };
                Some(study.varied.iter().enumerate().map(row).collect())
            }
            key => Some(self.library.as_ref()?.list_rows(key)),
        }
    }

    /// Is the material in row `row` of the library one of the values?
    pub(super) fn is_taken(&self, varied: &[Varied], key: &str, row: usize) -> bool {
        let Some(list) = self.library.as_ref().filter(|_| key == MATERIALS) else {
            return false;
        };
        let rows = list.list_rows(key);
        let name = rows.get(row).and_then(|r| r.text.as_deref());
        let own = varied.get(self.at).map(|v| &v.values);
        match (own, name) {
            (Some(VariedValues::Materials(all)), Some(name)) => all.iter().any(|m| m.name == name),
            _ => false,
        }
    }

    pub(super) fn columns(key: &str, lang: Lang) -> Vec<String> {
        let heads: &[&str] = match key {
            OFFERED => &["ana_col_parameter", "ana_col_now"],
            VARIED => &["ana_col_parameter", "ana_col_now", "ana_col_values"],
            _ => &[],
        };
        heads.iter().map(|h| tr(lang, h).to_owned()).collect()
    }
}

/// The materials of these names, with `;` between: of the library, or one of
/// `own`, which another installation may have had.
fn typed_materials(
    own: &[Material],
    library: &Library,
    text: &str,
) -> Result<Vec<Material>, &'static str> {
    let names = text.split(';').map(str::trim).filter(|n| !n.is_empty());
    let find = |name: &str| {
        let known = own.iter().find(|m| m.name.eq_ignore_ascii_case(name));
        known.cloned().or_else(|| library.find(name))
    };
    let all: Option<Vec<Material>> = names.map(find).collect();
    all.ok_or("err_ana_vary_material")
}

/// The values typed as they are shown: with `;` between, or with spaces when
/// none has a unit of its own behind one.
fn typed_values(
    kind: ParamKind,
    quantity: Quantity,
    text: &str,
    f: &NumberFormat,
) -> Result<Vec<f64>, &'static str> {
    let one = |p: &str| match kind {
        ParamKind::Real => f.parse_quantity(quantity, p),
        kind => f.parse(kind, p),
    };
    let parts: Vec<&str> = match text.contains(';') {
        true => text.split(';').map(str::trim).collect(),
        false => text.split_whitespace().collect(),
    };
    let parts = parts.into_iter().filter(|p| !p.is_empty());
    let values = parts.map(one).collect::<Result<Vec<f64>, _>>();
    // `5 kN` alone: one value, and not a number and a word.
    let values = values.or_else(|_| one(text.trim()).map(|v| vec![v]));
    let values = values.map_err(|_| "err_ana_vary_values")?;
    if values.is_empty() || !values.iter().all(|v| v.is_finite()) {
        return Err("err_ana_vary_values");
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_is_proposed_around_the_value() {
        let of = |kind, now| proposed(kind, Quantity::Real, now).all(kind);
        assert_eq!(of(ParamKind::Length, 10.0), [8.0, 9.0, 10.0, 11.0, 12.0]);
        assert_eq!(of(ParamKind::Integer, 2.0), [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(of(ParamKind::Real, 0.0).len(), 5);
        let warm = proposed(ParamKind::Real, Quantity::Temperature, 300.0);
        assert_eq!(warm.all(ParamKind::Real)[0], 280.0);
    }

    #[test]
    fn values_are_typed_as_they_are_shown() {
        let f = NumberFormat::default();
        let typed = |text| typed_values(ParamKind::Length, Quantity::Length, text, &f);
        assert_eq!(typed("2; 3;4.5"), Ok(vec![2.0, 3.0, 4.5]));
        assert_eq!(typed("2 3 1cm"), Ok(vec![2.0, 3.0, 10.0]));
        assert!(typed("").is_err() && typed("2; x").is_err());
        let force = |text| typed_values(ParamKind::Real, Quantity::Force, text, &f);
        assert_eq!(force("100; 2 kN"), Ok(vec![100.0, 2000.0]));
        assert_eq!(force("2 kN"), Ok(vec![2000.0]));
        assert!(force("2 mm; 3").is_err());
    }

    #[test]
    fn materials_are_typed_by_name() {
        let library = Library::default();
        let typed = |text| typed_materials(&[], &library, text);
        let all = typed("Steel; Aluminium 6061-T6").unwrap();
        assert_eq!(all.len(), 2);
        assert!(typed("Steel; No such thing").is_err());
    }
}
