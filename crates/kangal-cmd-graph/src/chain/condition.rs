// SPDX-License-Identifier: AGPL-3.0-or-later
//! The blocks Condition Value and Condition Over Time: a value of a support
//! or load of a study, worked out in the graph (docs/design/design-loop.md,
//! "Chains"). Which one stands in an option; the wire to the study carries
//! its name and the value.

use super::ports::CONDITION;
use super::quantities::in_document;
use crate::analysis::{leaves, measured, Analysis, ItemId, Leaf, LeafValue, Load, Study};
use crate::design_loop::StudyRef;
use crate::units::Quantity;
use kangal_artisan::node::OptionSpec;
use kangal_artisan::{Access, Call, Group, NodeDef, PortSpec, Value, ValueType};
use kangal_loop::Blocks;
use std::fmt;

pub(crate) const VALUE: &str = "design.condition@1";
pub(crate) const OVER_TIME: &str = "design.condition_over_time@1";
/// The option that says which one.
pub(crate) const OF: &str = "of";
/// The place of a load's table.
const TABLE: &str = "over_time";

/// A value of a condition: `<document>|<study>|<item>|<place>`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ConditionRef {
    pub study: StudyRef,
    pub item: ItemId,
    pub path: String,
}

impl ConditionRef {
    pub fn parse(text: &str) -> Option<ConditionRef> {
        let mut parts = text.rsplitn(3, '|');
        let (path, item) = (parts.next()?, parts.next()?);
        Some(ConditionRef {
            study: StudyRef::parse(parts.next()?)?,
            item: item.parse().ok()?,
            path: path.to_owned(),
        })
    }
}

impl fmt::Display for ConditionRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}|{}|{}", self.study, self.item, self.path)
    }
}

pub(crate) fn add(blocks: &mut Blocks) {
    let which = |summary| OptionSpec {
        name: OF,
        default: Value::Text(String::new()),
        summary,
    };
    let condition = PortSpec::new(
        "condition",
        ValueType::Text,
        Access::Item,
        "For the input 'conditions' of the block of its study",
    );
    blocks.registry_mut().add(NodeDef {
        id: VALUE,
        title: "Condition Value",
        summary: "Gives a support or load of a study a value for this round",
        group: Group::Input,
        inputs: vec![PortSpec::new(
            "value",
            ValueType::Any,
            Access::Item,
            "A number, or yes or no",
        )],
        outputs: vec![condition.clone()],
        options: vec![which("The value of a support or load")],
        run: |c| {
            let text = match c.value(0)? {
                Value::Bool(on) => on.to_string(),
                _ => written(c.num(0)?)?,
            };
            give(c, &text)
        },
    });
    blocks.registry_mut().add(NodeDef {
        id: OVER_TIME,
        title: "Condition Over Time",
        summary: "Lets a value of a support or load follow a table over time",
        group: Group::Input,
        inputs: vec![
            PortSpec::new("time", ValueType::Number, Access::List, "s, rising"),
            PortSpec::new("value", ValueType::Number, Access::List, "The load then"),
        ],
        outputs: vec![condition],
        options: vec![which("The load, or the value of a support or load")],
        run: |c| {
            let (times, values) = (numbers(c, 0)?, numbers(c, 1)?);
            if times.len() != values.len() || times.is_empty() {
                return Err(format!("{} times for {} values", times.len(), values.len()));
            }
            let rows: Vec<String> = (times.iter().zip(&values))
                .map(|(t, v)| format!("{t} {v}"))
                .collect();
            give(c, &rows.join(";"))
        },
    });
    for block in [VALUE, OVER_TIME] {
        blocks.gives(block, "condition", CONDITION);
    }
}

fn numbers(c: &Call, port: usize) -> Result<Vec<f64>, String> {
    let all = c.list(port).into_iter();
    let read = |v: Value| v.as_number().filter(|v| v.is_finite());
    let all: Option<Vec<f64>> = all.map(read).collect();
    all.ok_or_else(|| "a value is no number".into())
}

fn written(v: f64) -> Result<String, String> {
    match v.is_finite() {
        true => Ok(v.to_string()),
        false => Err("no number yet".into()),
    }
}

fn give(c: &mut Call, value: &str) -> Result<(), String> {
    let of = c.option(OF).to_string();
    if of.is_empty() {
        return Err("no support or load is chosen".into());
    }
    c.set(0, Value::Text(format!("{of}={value}")));
    Ok(())
}

/// What a wire to a study says.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Told {
    Value(ConditionRef, LeafValue),
    /// The table of a load itself.
    OverTime(ItemId, StudyRef, Vec<[f64; 2]>),
    /// A value the study has only one of: one state for each time.
    Follows(ConditionRef, Vec<[f64; 2]>),
}

impl Told {
    pub fn study(&self) -> &StudyRef {
        match self {
            Told::Value(of, _) | Told::Follows(of, _) => &of.study,
            Told::OverTime(_, study, _) => study,
        }
    }
}

/// `0 1;2.5 4` as rows.
fn rows(text: &str) -> Option<Vec<[f64; 2]>> {
    let row = |r: &str| {
        let (t, v) = r.split_once(' ')?;
        Some([t.parse().ok()?, v.parse().ok()?])
    };
    text.split(';').map(row).collect()
}

/// Reads what [`give`] wrote, for a value of `study` in the units of the
/// document.
pub(crate) fn told(text: &str, study: &Study) -> Result<Told, String> {
    let bad = || format!("'{text}' is no value of a support or load");
    let (of, value) = text.rsplit_once('=').ok_or_else(bad)?;
    let of = ConditionRef::parse(of).ok_or_else(bad)?;
    if of.path == TABLE {
        let rows = rows(value).ok_or_else(bad)?;
        return Ok(Told::OverTime(of.item, of.study, rows));
    }
    let measure = measure(study, &of);
    if value.contains(' ') {
        let mut rows = rows(value).ok_or_else(bad)?;
        rows.iter_mut().for_each(|r| r[1] = held(measure, r[1]));
        return Ok(Told::Follows(of, rows));
    }
    let value = match value {
        "true" => LeafValue::Switch(true),
        "false" => LeafValue::Switch(false),
        number => LeafValue::Number(held(measure, number.parse().map_err(|_| bad())?)),
    };
    Ok(Told::Value(of, value))
}

/// What a value measures, with what is added to it (`analysis::measured`).
type Measure = Option<(Quantity, f64)>;

/// That of value `of` of `study`.
fn measure(study: &Study, of: &ConditionRef) -> Measure {
    if let Some(r) = study.restraints.iter().find(|r| r.id == of.item) {
        return measured(&r.what, &of.path);
    }
    let own = study.loads.iter().find(|l| l.id == of.item)?;
    measured(&own.what, &of.path)
}

/// `v` of a wire as the document holds it.
fn held(measure: Measure, v: f64) -> f64 {
    match measure {
        Some((q, more)) => in_document(q, v) - more,
        None => v,
    }
}

/// `rows` of a wire as the table of `load` has them: its main value over
/// time.
pub(crate) fn table_held(load: &Load, rows: &[[f64; 2]]) -> Vec<[f64; 2]> {
    // The main value is the one `with_value` changes.
    let before = leaves(load);
    let other = |v: f64| leaves(&load.with_value(v));
    let changed = [1.5, 2.5].into_iter().flat_map(other);
    let mut changed = changed.filter(|l| !before.contains(l));
    let path = changed.next().map(|l| l.path);
    let measure = path.and_then(|p| measured(load, &p));
    rows.iter().map(|[t, v]| [*t, held(measure, *v)]).collect()
}

/// A value of a condition that can be chosen.
pub(crate) struct Offered {
    pub of: ConditionRef,
    /// `Pressure.1 speed`.
    pub name: String,
}

/// Everything of the supports and loads of `study` a block can give; of one
/// `over_time` the tables of loads first.
pub(crate) fn offered(document: &str, study: &Study, over_time: bool) -> Vec<Offered> {
    let mut out = Vec::new();
    let mut add = |item: ItemId, name: String, path: String| {
        let study = StudyRef {
            document: document.to_owned(),
            study: study.id,
        };
        let of = ConditionRef { study, item, path };
        out.push(Offered { of, name });
    };
    if over_time {
        for l in study.loads.iter().filter(|l| l.what.changes_over_time()) {
            add(l.id, format!("{} over time", l.name), TABLE.to_owned());
        }
    }
    let restraints = study.restraints.iter();
    let restraints = restraints.map(|r| (r.id, &r.name, leaves(&r.what)));
    let loads = study.loads.iter().map(|l| (l.id, &l.name, leaves(&l.what)));
    for (item, name, all) in restraints.chain(loads) {
        let own = all.into_iter();
        let fits = |v: &LeafValue| match v {
            LeafValue::Name(_) => false,
            LeafValue::Switch(_) => !over_time,
            _ => true,
        };
        for leaf in own.filter(|l| fits(&l.value)) {
            add(item, format!("{name} {}", place(&leaf)), leaf.path);
        }
    }
    out
}

/// `Rotation.speed` as `speed`, `Rotation.direction.2` as `direction Z`,
/// `Pressure` as `value`.
fn place(leaf: &Leaf) -> String {
    let Some((_, inside)) = leaf.path.split_once('.') else {
        return "value".into();
    };
    let part = |p: &str| match p {
        "0" => "X".to_owned(),
        "1" => "Y".to_owned(),
        "2" => "Z".to_owned(),
        p => p.replace('_', " "),
    };
    let parts: Vec<String> = inside.split('.').map(part).collect();
    parts.join(" ")
}

/// Between a study and a condition of it.
pub(crate) const BETWEEN: &str = " \u{b7} ";

/// What `of` is called in analysis `a`, after its study and [`BETWEEN`];
/// none when it is gone.
pub(crate) fn name(a: &Analysis, of: &ConditionRef) -> Option<String> {
    let study = a.study(of.study.study)?;
    let all = offered(&of.study.document, study, of.path == TABLE);
    let own = all.into_iter().find(|o| o.of == *of)?;
    Some(format!("{}{BETWEEN}{}", study.name, own.name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::StudyKind;

    fn with_pressure() -> (Analysis, ConditionRef) {
        let mut a = Analysis::with_static_case();
        let id = a.studies[0].id;
        assert_eq!(a.studies[0].kind, StudyKind::Static);
        let (item, name) = a.name_new("Pressure");
        a.studies[0].loads.push(crate::analysis::Item {
            id: item,
            name,
            supports: Vec::new(),
            groups: Vec::new(),
            what: Load::Pressure(1.0),
            over_time: Vec::new(),
            rows: Vec::new(),
            varies: None,
        });
        let study = StudyRef {
            document: "doc".into(),
            study: id,
        };
        let path = "Pressure".to_owned();
        (a, ConditionRef { study, item, path })
    }

    #[test]
    fn a_value_comes_through_the_wire() {
        let (a, of) = with_pressure();
        assert_eq!(ConditionRef::parse(&of.to_string()), Some(of.clone()));
        let told = told(&format!("{of}=2.5"), &a.studies[0]).unwrap();
        assert_eq!(told, Told::Value(of.clone(), LeafValue::Number(2.5)));
        let name = name(&a, &of).unwrap();
        assert!(
            name.contains("Pressure.1") && name.contains("Static"),
            "{name}"
        );
        assert!(super::told("2.5", &a.studies[0]).is_err());
    }

    #[test]
    fn temperatures_are_kelvins_on_a_wire() {
        let warm = Load::FixedTemperature(20.0);
        let measure = measured(&warm, "FixedTemperature");
        assert!((held(measure, 300.0) - 26.85).abs() < 1e-9);
        let pressed = measured(&Load::Pressure(1.0), "Pressure");
        assert_eq!(held(pressed, 3.0), 3.0);
    }

    #[test]
    fn a_table_comes_through_the_wire() {
        let (a, own) = with_pressure();
        let of = ConditionRef {
            path: TABLE.into(),
            ..own.clone()
        };
        let told = told(&format!("{of}=0 1;2.5 4"), &a.studies[0]).unwrap();
        let rows = vec![[0.0, 1.0], [2.5, 4.0]];
        assert_eq!(table_held(&Load::HeatFlow(9.0), &rows), rows);
        let warm = table_held(&Load::FixedTemperature(20.0), &[[1.0, 300.0]]);
        assert!((warm[0][1] - 26.85).abs() < 1e-9);
        assert_eq!(told, Told::OverTime(of.item, of.study, rows));
        // A value without a table of its own has a state for each time.
        let told = super::told(&format!("{own}=0 1;2.5 4"), &a.studies[0]).unwrap();
        assert_eq!(told, Told::Follows(own, vec![[0.0, 1.0], [2.5, 4.0]]));
    }
}
