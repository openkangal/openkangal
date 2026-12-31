// SPDX-License-Identifier: AGPL-3.0-or-later
//! A single value of a study, load or restraint in words
//! (docs/design/study-projects.md): what it is called, how it is shown and
//! how what is typed over it is read. A kind made later needs nothing here.

use crate::analysis::{leaves, load_forms, measured, AskedValue, LeafValue, STUDIES};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};
use serde::Serialize;

const YES: &str = "ana_yes";
const NO: &str = "ana_no";
/// The one value of something that has no other.
const VALUE: &str = "ana_leaf_value";
const SETTINGS: &str = "Form.settings.";
const FORM: &str = "Form.form";
const AXES: [&str; 3] = ["x", "y", "z"];

/// What the value at `path` of `of` is called: the row of its dialog where it
/// has one, else its name in files with spaces.
pub(crate) fn name(of: &impl Serialize, path: &str, lang: Lang) -> String {
    if let Some((_, setting)) = path.split_once(SETTINGS) {
        if let Some(key) = key_of(of, setting) {
            return tr(lang, key).to_owned();
        }
    }
    let mut parts = path.rsplit('.');
    let last = parts.next().unwrap_or_default();
    let Ok(at) = last.parse::<usize>() else {
        return match is_sort(last) {
            true => tr(lang, VALUE).to_owned(),
            false => last.replace('_', " "),
        };
    };
    let axis = AXES
        .get(at)
        .map_or_else(|| (at + 1).to_string(), |a| (*a).to_owned());
    let owner = parts.find(|p| p.parse::<usize>().is_err());
    match owner.filter(|p| !is_sort(p)) {
        Some(owner) => format!("{} {axis}", owner.replace('_', " ")),
        None => axis,
    }
}

/// Is it the sort of thing a value belongs to (`Pressure`), which files write
/// with a capital, not a value of it?
fn is_sort(part: &str) -> bool {
    part.starts_with(|c: char| c.is_ascii_uppercase())
}

/// The text key of `setting` of the form `of` is of.
fn key_of(of: &impl Serialize, setting: &str) -> Option<&'static str> {
    let form = leaves(of).into_iter().find(|l| l.path.ends_with(FORM))?;
    let LeafValue::Name(form) = form.value else {
        return None;
    };
    let studies = STUDIES.iter().filter(|s| s.id == form);
    let loads = load_forms().filter(|l| l.id == form);
    let mut all = (studies.flat_map(|s| s.settings)).chain(loads.flat_map(|l| l.settings));
    all.find(|s| s.id == setting).map(|s| s.key)
}

/// The value at `path` as a dialog shows it.
pub(crate) fn value(of: &impl Serialize, path: &str, v: &LeafValue, f: &Words) -> String {
    let now = AskedValue {
        value: v.clone(),
        measures: measured(of, path),
    };
    f.text(&now)
}

/// The units and the language the words are in.
pub(crate) struct Words<'a> {
    pub(crate) f: &'a NumberFormat,
    pub(crate) lang: Lang,
}

fn number(v: &LeafValue) -> Option<f64> {
    match v {
        LeafValue::Number(v) => Some(*v),
        LeafValue::Count(n) => Some(*n as f64),
        _ => None,
    }
}

impl Words<'_> {
    pub(crate) fn yes_or_no(&self, on: bool) -> &'static str {
        tr(self.lang, if on { YES } else { NO })
    }

    /// With the decimals of the user, or all of them where those would show
    /// another value.
    fn number(&self, q: Quantity, v: f64) -> String {
        let text = self.f.text(q, v);
        let read = self.f.parse_quantity(q, &text).unwrap_or(v);
        match (read - v).abs() <= 1e-3 * v.abs() {
            true => text,
            false => format!("{}{}", self.f.to_display(q, v), self.f.suffix(q)),
        }
    }

    pub(crate) fn text(&self, v: &AskedValue) -> String {
        match (&v.value, v.measures) {
            (LeafValue::Switch(on), _) => self.yes_or_no(*on).to_owned(),
            (LeafValue::Name(name), _) => name.replace('_', " "),
            (value, Some((q, more))) => self.number(q, number(value).unwrap_or_default() + more),
            (LeafValue::Count(n), None) => n.to_string(),
            (LeafValue::Number(v), None) => self.number(Quantity::Real, *v),
        }
    }

    /// `v`, a limit of `of`, as it is shown.
    pub(crate) fn limit(&self, of: &AskedValue, v: f64) -> String {
        self.text(&AskedValue {
            value: LeafValue::Number(v),
            measures: of.measures,
        })
    }

    /// A limit typed for `of`, as the value is kept.
    pub(crate) fn read_limit(&self, text: &str, of: &AskedValue) -> Option<f64> {
        let (q, more) = of.measures.unwrap_or((Quantity::Real, 0.0));
        let v = self.f.parse_quantity(q, text.trim()).ok()? - more;
        v.is_finite().then_some(v)
    }

    /// What `text`, typed over `now`, stands for; none: it is no such value.
    /// A text left as it was is the value as it was, not the rounded one.
    pub(crate) fn read(&self, text: &str, now: &AskedValue) -> Option<LeafValue> {
        let text = text.trim();
        if text == self.text(now) {
            return Some(now.value.clone());
        }
        match (&now.value, now.measures) {
            (LeafValue::Switch(_), _) => [true, false]
                .into_iter()
                .find(|on| text.eq_ignore_ascii_case(self.yes_or_no(*on)))
                .map(LeafValue::Switch),
            (LeafValue::Name(_), _) => Some(LeafValue::Name(text.to_owned())),
            (LeafValue::Count(_), None) => text.parse().ok().map(LeafValue::Count),
            (_, measures) => {
                let (q, more) = measures.unwrap_or((Quantity::Real, 0.0));
                let v = self.f.parse_quantity(q, text).ok()? - more;
                Some(LeafValue::Number(v))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, Load, StudyKind, WEIGH};

    fn asked(of: &impl Serialize, path: &str) -> AskedValue {
        let found = leaves(of).into_iter().find(|l| l.path == path).unwrap();
        AskedValue {
            value: found.value,
            measures: measured(of, path),
        }
    }

    #[test]
    fn a_value_is_shown_and_read_in_its_unit() {
        let f = NumberFormat::metric(3);
        let words = Words {
            f: &f,
            lang: Lang::default(),
        };
        let warm = Load::FixedTemperature(20.0);
        let now = asked(&warm, "FixedTemperature");
        assert_eq!(words.read(&words.text(&now), &now), Some(now.value.clone()));
        let Some(LeafValue::Number(v)) = words.read("80", &now) else {
            panic!("a number");
        };
        assert!((v - 80.0).abs() < 1e-9, "{v}: °C, as it is kept");
        assert_eq!(words.read("warm", &now), None);
        let modes = StudyKind::Frequency { modes: 6 };
        let now = asked(&modes, "Frequency.modes");
        assert_eq!(words.read("8", &now), Some(LeafValue::Count(8)));
        assert_eq!(words.read("8.5", &now), None);
    }

    #[test]
    fn every_value_has_a_name() {
        let turning = Load::Acceleration([0.0, 0.0, -9.81]);
        let lang = Lang::default();
        assert_eq!(name(&turning, "Acceleration.2", lang), "z");
        let weigh = StudyKind::Form(Filled::usual(&WEIGH));
        for leaf in leaves(&weigh) {
            assert!(!name(&weigh, &leaf.path, lang).is_empty(), "{}", leaf.path);
        }
    }
}
