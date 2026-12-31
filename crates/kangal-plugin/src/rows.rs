// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a plugin's dialog, ready for the program: texts and keys
//! that last, first values, and what a script gets of each.

use crate::describe::{options, quantity};
use crate::keep;
use crate::loaded::Files;
use crate::manifest::{Row, RowKind, Takes};
use kangal_core::command::{Cx, FieldValue, Pick, SelFilter, SelItem};
use kangal_core::plugin_result::{Picked, RowValue};
use kangal_core::units::Quantity;
use kangal_script::number_text;
use serde_json::{json, Value};

/// A row as it is described; lives as long as the program.
pub(crate) struct Described {
    /// The key of the row and of its text.
    pub key: &'static str,
    /// What the script calls it.
    pub name: String,
    pub row: Row,
    /// What its number measures.
    pub quantity: Option<Quantity>,
    /// The text keys of a choice's options, and the options.
    pub options: &'static [&'static str],
    pub choices: Vec<String>,
    /// The text key of what is wrong with the row when it is.
    pub wrong: &'static str,
    /// The key of the row that says which file was read.
    pub file: &'static str,
    pub endings: &'static [&'static str],
}

impl Described {
    pub fn new(command: &str, row: &Row, files: &Files) -> Described {
        let key = format!("{command}__{}", row.key);
        let choices = options(row, files).unwrap_or_default();
        let options: Vec<&'static str> = (0..choices.len())
            .map(|i| keep(format!("{key}__{i}")))
            .collect();
        let endings: Vec<&'static str> = match row.endings.is_empty() {
            true => vec!["txt", "csv"],
            false => row.endings.iter().map(keep).collect(),
        };
        Described {
            name: row.key.clone(),
            row: row.clone(),
            quantity: quantity(row).unwrap_or_default(),
            options: Box::leak(options.into_boxed_slice()),
            choices,
            wrong: keep(format!("{key}__wrong")),
            file: keep(format!("{key}__file")),
            endings: Box::leak(endings.into_boxed_slice()),
            key: keep(key),
        }
    }

    /// Its texts: key and English.
    pub fn texts(&self) -> Vec<(&'static str, &'static str, &'static str)> {
        let label = &self.row.label;
        let mut out = vec![(self.key, keep(label), "")];
        for (key, text) in self.options.iter().zip(&self.choices) {
            let text = if text.is_empty() { "-" } else { text };
            out.push((key, keep(text), ""));
        }
        out.push((self.wrong, keep(format!("{label}: {}", self.wants())), ""));
        if self.row.kind == RowKind::File {
            out.push((self.file, "File", ""));
        }
        out
    }

    fn wants(&self) -> String {
        match (self.row.kind, self.row.least, self.row.most) {
            (RowKind::Pick, ..) => match self.row.takes {
                Some(Takes::Plane) => "select a plane".into(),
                Some(Takes::Face) => "select a face".into(),
                Some(Takes::Edge) => "select an edge".into(),
                Some(Takes::Sketch) => "select a sketch".into(),
                Some(Takes::Line) => "select a line".into(),
                Some(Takes::Body) => "select a body".into(),
                Some(Takes::Feature) | None => "select a feature".into(),
            },
            (RowKind::File, ..) => "choose a file".into(),
            (_, Some(least), Some(most)) => format!(
                "from {} to {}{}",
                number_text(least),
                number_text(most),
                self.unit()
            ),
            (_, Some(least), None) => format!("at least {}{}", number_text(least), self.unit()),
            (_, None, Some(most)) => format!("at most {}{}", number_text(most), self.unit()),
            _ => "this value cannot be used".into(),
        }
    }

    /// The unit of its limits, after a space.
    fn unit(&self) -> String {
        match self.quantity.map_or("", Quantity::held_in) {
            "" => String::new(),
            unit => format!(" {unit}"),
        }
    }

    /// Can its value be varied over a range?
    pub fn is_number(&self) -> bool {
        use RowKind::{Angle, Length, Number, Whole};
        matches!(self.row.kind, Length | Angle | Number | Whole)
    }

    /// The number `n` of it, in the units of the description, as a row.
    pub fn number_field(&self, n: f64) -> FieldValue {
        match self.row.kind {
            RowKind::Length => FieldValue::Length(n),
            RowKind::Angle => FieldValue::Angle(n.to_radians()),
            RowKind::Whole => FieldValue::Integer {
                value: n as i64,
                min: self.row.least.map_or(i64::MIN, |l| l.ceil() as i64),
                max: self.row.most.map_or(i64::MAX, |m| m.floor() as i64),
            },
            _ => FieldValue::Number(n),
        }
    }

    pub fn filter(&self) -> Option<SelFilter> {
        Some(match self.row.takes? {
            Takes::Plane => SelFilter::Plane,
            Takes::Face => SelFilter::Face,
            Takes::Edge => SelFilter::Edge,
            Takes::Sketch => SelFilter::Sketch,
            Takes::Line => SelFilter::SketchLine,
            Takes::Body => SelFilter::Body,
            Takes::Feature => SelFilter::TreeNode,
        })
    }
}

/// The number of a row, in the units of the description.
pub(crate) fn number_of(value: &FieldValue) -> Option<f64> {
    match value {
        FieldValue::Length(v) | FieldValue::Number(v) => Some(*v),
        // Written as people write it, not as the turn into radians and back
        // leaves it.
        FieldValue::Angle(v) => Some((v.to_degrees() * 1e9).round() / 1e9),
        FieldValue::Integer { value, .. } => Some(*value as f64),
        _ => None,
    }
}

/// What a row holds while its dialog is open.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Held {
    /// In the units of the description: mm, degrees.
    Number(f64),
    Check(bool),
    Choice(usize),
    Text(String),
    /// At most one, but for a row that takes many.
    Pick(Vec<SelItem>),
    /// The name of the file and its text.
    File(Option<(String, String)>),
    Nothing,
}

impl Held {
    pub fn first(d: &Described) -> Held {
        let value = &d.row.value;
        match d.row.kind {
            RowKind::Length | RowKind::Angle | RowKind::Number | RowKind::Whole => {
                let least = d.row.least.unwrap_or(0.0);
                Held::Number(value.as_f64().unwrap_or(least))
            }
            RowKind::Check => Held::Check(value.as_bool().unwrap_or(false)),
            RowKind::Choice => {
                let at = value.as_str().and_then(|v| {
                    let mut all = d.choices.iter();
                    all.position(|c| c == v)
                });
                Held::Choice(at.unwrap_or(0))
            }
            RowKind::Text => Held::Text(value.as_str().unwrap_or_default().to_owned()),
            RowKind::Pick => Held::Pick(Vec::new()),
            RowKind::File => Held::File(None),
            RowKind::Heading => Held::Nothing,
        }
    }

    /// The row as the dialog shows it; `shown` is what a pick box draws.
    pub fn field(&self, d: &Described, shown: Option<Pick>, active: bool) -> FieldValue {
        match self {
            Held::Number(n) => d.number_field(*n),
            Held::Check(on) => FieldValue::Bool(*on),
            Held::Choice(selected) => FieldValue::Choice {
                options: d.options,
                selected: *selected,
            },
            Held::Text(_) => FieldValue::Edit,
            Held::Pick(_) => FieldValue::Slot {
                filled: shown,
                active,
            },
            Held::File(_) => FieldValue::Button { enabled: true },
            Held::Nothing => FieldValue::Heading,
        }
    }

    /// Takes a value of the dialog; one of another kind changes nothing.
    pub fn take(&mut self, d: &Described, value: &FieldValue) {
        match (self, value) {
            (Held::Number(n), value) => *n = number_of(value).unwrap_or(*n),
            (Held::Check(on), FieldValue::Bool(v)) => *on = *v,
            (Held::Choice(at), FieldValue::Choice { selected, .. })
                if *selected < d.choices.len() =>
            {
                *at = *selected;
            }
            _ => {}
        }
    }

    /// Can the script be started with it?
    pub fn is_good(&self, d: &Described) -> bool {
        match self {
            Held::Number(n) => {
                n.is_finite()
                    && d.row.least.is_none_or(|l| *n >= l)
                    && d.row.most.is_none_or(|m| *n <= m)
            }
            Held::Choice(at) => *at < d.choices.len(),
            Held::Pick(p) => d.row.optional || !p.is_empty(),
            Held::File(f) => d.row.optional || f.is_some(),
            Held::Check(_) | Held::Text(_) | Held::Nothing => true,
        }
    }

    /// What the script gets for `value("...")`.
    pub fn value(&self, d: &Described) -> Value {
        match self {
            Held::Number(n) => json!(n),
            Held::Check(on) => json!(on),
            Held::Choice(at) => json!(d.choices.get(*at)),
            Held::Text(t) => json!(t),
            Held::Pick(items) if d.row.many => items.iter().map(picked).collect(),
            Held::Pick(items) => items.first().map_or(Value::Null, picked),
            Held::File(f) => json!(f.as_ref().map(|f| &f.1)),
            Held::Nothing => Value::Null,
        }
    }

    /// What the part remembers of the row; `None`: nothing to remember.
    pub fn kept(&self, d: &Described) -> Option<RowValue> {
        let mut row = RowValue {
            row: d.name.clone(),
            ..RowValue::default()
        };
        match self {
            Held::Nothing | Held::File(None) => return None,
            Held::Pick(items) if d.row.many => {
                row.picks = items.iter().filter_map(Picked::of).collect();
                if row.picks.is_empty() {
                    return None;
                }
            }
            Held::Pick(items) => row.pick = Some(Picked::of(items.first()?)?),
            Held::File(Some((name, _))) => {
                row.file = Some(name.clone());
                row.value = Some(self.value(d));
            }
            _ => row.value = Some(self.value(d)),
        }
        Some(row)
    }

    /// Takes what the part remembers. A value the row does not take (of
    /// another version, or no number) leaves it as it is.
    pub fn remember(&mut self, d: &Described, row: &RowValue) {
        let value = row.value.as_ref();
        match self {
            Held::Number(n) => {
                *n = value.and_then(Value::as_f64).unwrap_or(*n);
            }
            Held::Check(on) => {
                *on = value.and_then(Value::as_bool).unwrap_or(*on);
            }
            Held::Choice(at) => {
                let text = value.and_then(Value::as_str);
                let found = d.choices.iter().position(|c| Some(c.as_str()) == text);
                *at = found.unwrap_or(*at);
            }
            Held::Text(t) => {
                if let Some(text) = value.and_then(Value::as_str) {
                    text.clone_into(t);
                }
            }
            Held::Pick(items) => {
                let all = row.pick.iter().chain(&row.picks).map(Picked::item);
                *items = all.take(if d.row.many { usize::MAX } else { 1 }).collect();
            }
            Held::File(file) => {
                let text = value.and_then(Value::as_str);
                *file = row.file.clone().zip(text.map(str::to_owned));
            }
            Held::Nothing => {}
        }
    }
}

/// A pick by lasting names, always a map: `#{feature}` for `click`, a face
/// or edge as `#{feature, name}` for `click_sub`, a line of a sketch as
/// `#{sketch, element}` for `click_element`.
fn picked(item: &SelItem) -> Value {
    match item {
        SelItem::Feature(f) => json!({"feature": f}),
        SelItem::Sub { feature, name } => json!({"feature": feature, "name": name}),
        SelItem::Element { sketch, id } => json!({"sketch": sketch, "element": id}),
        SelItem::Frame(frame) => json!({"frame": frame}),
        _ => Value::Null,
    }
}

/// How a pick box draws `items`; those that are there no more are taken out.
pub(crate) fn drawn(cx: &Cx, items: &mut Vec<SelItem>) -> Option<Pick> {
    items.retain(|i| shown(cx, i).is_some());
    match items.as_slice() {
        [one] => shown(cx, one),
        [] => None,
        many => Some(Pick::Several(many.len())),
    }
}

/// How a pick box draws `item`; `None` when it is there no more.
pub(crate) fn shown(cx: &Cx, item: &SelItem) -> Option<Pick> {
    match item {
        SelItem::Feature(f) => cx.doc.feature(*f).map(|_| Pick::Feature(*f)),
        SelItem::Sub { feature, name } => {
            let sub = cx.build.shape(*feature)?.resolve(name).ok()?;
            Some(Pick::Sub(*feature, sub))
        }
        SelItem::Element { sketch, id } => {
            cx.doc.sketch(*sketch)?.element(*id)?;
            Some(Pick::Element(*sketch, *id))
        }
        SelItem::Frame(frame) => Some(Pick::Frame(*frame)),
        _ => None,
    }
}
