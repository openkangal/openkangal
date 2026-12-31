// SPDX-License-Identifier: AGPL-3.0-or-later
//! The page of the single values in the material window: every property with
//! its value, unit, how far it can be trusted and where it comes from.

use super::curves::CurveOf;
use crate::command::{Cell, Sheet, SheetRow};
use kangal_matdata::{
    is_to_check, Data, Material, Property, Quality, Slot, SlotError, Unit, Value,
};
use std::collections::BTreeMap;

/// A group of the sheet: its name, what it holds, and whether it stays folded
/// until something in it is given.
struct Group {
    name: &'static str,
    curves: &'static [CurveOf],
    properties: &'static [Property],
    folds: bool,
}

const fn group(name: &'static str, properties: &'static [Property]) -> Group {
    Group {
        name,
        curves: &[],
        properties,
        folds: false,
    }
}

const fn folding(name: &'static str, properties: &'static [Property]) -> Group {
    Group {
        folds: true,
        ..group(name, properties)
    }
}

static GROUPS: [Group; 17] = [
    group("Physical", &[Property::Density]),
    group("Elastic", &[Property::Elasticity]),
    group(
        "Strength",
        &[
            Property::YieldStrength,
            Property::TensileStrength,
            Property::CompressiveStrength,
        ],
    ),
    folding("Strength by direction", &[Property::StrengthByDirection]),
    group(
        "Thermal",
        &[
            Property::Expansion,
            Property::Conductivity,
            Property::HeatCapacity,
        ],
    ),
    group("Damping", &[Property::Damping]),
    Group {
        curves: &[CurveOf::Sn(0), CurveOf::StressStrain],
        ..group("Curves", &[])
    },
    folding(
        "Plasticity and rubber",
        &[
            Property::BreakingStrain,
            Property::KinematicShare,
            Property::FastFlow,
            Property::Rubber,
            Property::Relaxation,
        ],
    ),
    folding(
        "Fatigue",
        &[
            Property::MeanSensitivity,
            Property::StrainLife,
            Property::CyclicCurve,
        ],
    ),
    Group {
        curves: &[CurveOf::Rupture, CurveOf::Master],
        ..folding("Creep", &[Property::CreepRate])
    },
    folding(
        "Heat limits and radiation",
        &[
            Property::Emissivity,
            Property::MeltingTemperature,
            Property::LatentHeat,
            Property::ServiceTemperature,
        ],
    ),
    folding(
        "Electricity",
        &[
            Property::Resistivity,
            Property::Permittivity,
            Property::LossTangent,
            Property::DielectricStrength,
        ],
    ),
    Group {
        curves: &[CurveOf::Flux, CurveOf::FluxAcross],
        ..folding(
            "Magnetism",
            &[
                Property::Permeability,
                Property::Remanence,
                Property::Coercivity,
            ],
        )
    },
    folding("Flow", &[Property::GasConstant, Property::Viscosity]),
    folding("Moulding", &[Property::MeltFlow, Property::MeltVolume]),
    folding(
        "Cracks and hardness",
        &[
            Property::FractureToughness,
            Property::CrackGrowth,
            Property::Hardness,
        ],
    ),
    folding("Making", &[Property::Machinability, Property::LeastBend]),
];

const QUALITIES: [(Quality, &str); 6] = [
    (Quality::User, "Entered"),
    (Quality::Standard, "Of the standard"),
    (Quality::Measured, "Measured"),
    (Quality::Typical, "Typical"),
    (Quality::Estimated, "Estimated"),
    (Quality::Example, "Example, to be checked"),
];
pub(super) const QUALITY_TEXTS: [&str; 6] = {
    let mut out = [""; 6];
    let mut i = 0;
    while i < 6 {
        out[i] = QUALITIES[i].1;
        i += 1;
    }
    out
};

/// What a row of the sheet, or of the table editor, is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Subject {
    Slot(Slot),
    Curve(CurveOf),
}

impl Subject {
    /// The same for another material, which may have fewer stress ratios.
    pub fn of_any(self) -> Subject {
        match self {
            Subject::Curve(CurveOf::Sn(_)) => Subject::Curve(CurveOf::Sn(0)),
            same => same,
        }
    }
}

impl Group {
    fn slots(&self, m: &Material) -> Vec<Slot> {
        let here = |s: &Slot| self.properties.contains(&s.property());
        let mut slots: Vec<Slot> = m.slots().into_iter().filter(here).collect();
        // In the order of the group.
        slots.sort_by_key(|s| self.properties.iter().position(|p| *p == s.property()));
        slots
    }

    fn subjects(&self, m: &Material) -> Vec<Subject> {
        let curves = self.curves.iter().copied().map(Subject::Curve);
        curves
            .chain(self.slots(m).into_iter().map(Subject::Slot))
            .collect()
    }

    fn is_given(&self, m: &Material) -> bool {
        let curve = |c: &CurveOf| !c.by_temperature(m).is_empty() || !c.points(m, 0).is_empty();
        self.curves.iter().any(curve) || self.properties.iter().any(|p| m.has(*p))
    }
}

/// The groups the user opened or closed; the others are open while they hold
/// something.
#[derive(Clone, Debug, Default)]
pub(super) struct Folds(BTreeMap<&'static str, bool>);

impl Folds {
    fn is_open(&self, m: &Material, group: &Group) -> bool {
        let chosen = self.0.get(group.name).copied();
        !group.folds || chosen.unwrap_or_else(|| group.is_given(m))
    }

    /// Row `at` was clicked; true when it is a heading that folds.
    pub fn click(&mut self, m: &Material, at: usize) -> bool {
        let Some(Row::Heading(group)) = rows(m).into_iter().nth(at) else {
            return false;
        };
        let open = self.is_open(m, group);
        self.0.insert(group.name, !open);
        true
    }
}

enum Row {
    Heading(&'static Group),
    Of(Subject),
}

fn rows(m: &Material) -> Vec<Row> {
    let of = |g: &'static Group| {
        let subjects = g.subjects(m).into_iter().map(Row::Of);
        std::iter::once(Row::Heading(g)).chain(subjects)
    };
    GROUPS.iter().flat_map(of).collect()
}

/// How many rows the sheet has, folded ones too.
pub(super) fn count(m: &Material) -> usize {
    rows(m).len()
}

/// What row `at` is about.
pub(super) fn subject_of(m: &Material, at: usize) -> Option<Subject> {
    match rows(m).get(at)? {
        Row::Of(s) => Some(*s),
        Row::Heading(_) => None,
    }
}

/// A number as it was typed; very small and large ones as powers of ten.
pub(super) fn number_text(v: f64) -> String {
    let size = v.abs();
    if size != 0.0 && !(1e-4..1e9).contains(&size) {
        format!("{v:e}")
    } else {
        v.to_string()
    }
}

/// Reads a number, with a comma or a point.
pub(super) fn number_of(text: &str) -> Result<f64, &'static str> {
    let v = text.trim().replace(',', ".").parse::<f64>();
    v.ok().filter(|v| v.is_finite()).ok_or("err_matw_number")
}

pub(super) fn quality_of(text: &str) -> Result<Quality, &'static str> {
    if text == TYPICAL_OPEN {
        return Ok(Quality::Typical);
    }
    let found = QUALITIES.iter().find(|q| q.1.eq_ignore_ascii_case(text));
    Ok(found.ok_or("err_matw_quality")?.0)
}

/// How a typical value is shown while its source says that it is still to be
/// checked.
const TYPICAL_OPEN: &str = "Typical, to be checked";

/// The quality of a value with this source, as the sheets show it.
pub(super) fn quality_text(q: Quality, source: &str) -> &'static str {
    match q {
        Quality::Typical if is_to_check(q, source) => TYPICAL_OPEN,
        _ => QUALITIES.iter().find(|x| x.0 == q).map_or("", |x| x.1),
    }
}

fn value_text(v: &Value) -> String {
    match &v.data {
        Data::Constant(v) => number_text(*v),
        Data::Table(t) => {
            let ends = t.temperatures.first().zip(t.temperatures.last());
            let (from, to) = ends.map_or((0.0, 0.0), |(a, b)| (*a, *b));
            let unit = match t.temperature_unit {
                kangal_matdata::TemperatureUnit::Kelvin => "K",
                kangal_matdata::TemperatureUnit::Celsius => "\u{b0}C",
                kangal_matdata::TemperatureUnit::Fahrenheit => "\u{b0}F",
            };
            let (from, to) = (number_text(from), number_text(to));
            format!("{} values, {from} to {to} {unit}", t.values.len())
        }
    }
}

/// The columns of the sheet.
pub(super) const VALUE: usize = 1;
const UNIT: usize = 2;
const QUALITY: usize = 3;
const SOURCE: usize = 4;

/// The sheet of `m`; its cells take text while `edit`.
pub(super) fn sheet(m: &Material, edit: bool, folds: &Folds) -> Sheet {
    let mut open = true;
    let row = |r: Row| match r {
        Row::Heading(group) => {
            open = folds.is_open(m, group);
            match group.folds {
                true => SheetRow::folding(group.name, open),
                false => SheetRow::heading(group.name),
            }
        }
        Row::Of(subject) => SheetRow {
            hidden: !open,
            ..match subject {
                Subject::Slot(s) => slot_row(m, s, edit),
                Subject::Curve(c) => curve_row(m, c, edit),
            }
        },
    };
    Sheet {
        columns: ["Property", "Value", "Unit", "Quality", "Source"]
            .map(String::from)
            .to_vec(),
        rows: rows(m).into_iter().map(row).collect(),
    }
}

fn slot_row(m: &Material, slot: Slot, edit: bool) -> SheetRow {
    let value = m.slot(slot);
    let given = edit && value.is_some();
    let unit = value.map_or(slot.usual_unit(), |v| v.unit);
    let units = slot.dimension().units().map(Unit::text);
    let quality = value.map_or("", |v| quality_text(v.quality, &v.source));
    let source = value.map_or("", |v| v.source.as_str());
    let source = match value.map(|v| v.note.as_str()) {
        Some(note) if !note.is_empty() && !edit => format!("{source}. {note}"),
        _ => source.to_owned(),
    };
    SheetRow::of(vec![
        Cell::text(slot.label()),
        Cell::typed(value.map_or_else(String::new, value_text), edit),
        Cell::chosen(unit.text(), units, given),
        Cell::chosen(quality, QUALITY_TEXTS, given),
        Cell::typed(source, given),
    ])
}

fn curve_row(m: &Material, curve: CurveOf, edit: bool) -> SheetRow {
    let points = match curve {
        CurveOf::Master => curve.points(m, 0).len(),
        _ => (curve.by_temperature(m).iter())
            .map(|c| c.points.len())
            .sum(),
    };
    let text = match points {
        0 => String::new(),
        n => format!("{n} points"),
    };
    let mut copy = m.clone();
    let mark = curve.mark(&mut copy);
    let given = edit && mark.is_some();
    let (quality, source) = mark.map_or(("", String::new()), |mark| {
        (
            quality_text(*mark.quality, mark.source),
            mark.source.clone(),
        )
    });
    SheetRow::of(vec![
        Cell::text(curve.label()),
        Cell::text(text),
        Cell::text(""),
        Cell::chosen(quality, QUALITY_TEXTS, given),
        Cell::typed(source, given),
    ])
}

/// The user typed `text` into the quality or source of a curve.
pub(super) fn set_mark(
    m: &mut Material,
    curve: CurveOf,
    column: usize,
    text: &str,
) -> Result<(), &'static str> {
    let mark = curve.mark(m).ok_or("err_field_disabled")?;
    match column {
        QUALITY => *mark.quality = quality_of(text)?,
        SOURCE => text.trim().clone_into(mark.source),
        _ => return Err("err_field_disabled"),
    }
    Ok(())
}

/// Splits `210 GPa` into its number and unit; `unit` where none is typed.
fn typed_value(text: &str, unit: Unit) -> Result<(f64, Unit), &'static str> {
    if let Ok(v) = number_of(text) {
        return Ok((v, unit));
    }
    // The unit starts at a space or the first letter that is no exponent.
    let text = text.trim();
    let at = (1..text.len())
        .filter(|i| text.is_char_boundary(*i))
        .find(|i| number_of(&text[..*i]).is_ok() && Unit::parse(&text[*i..]).is_some());
    let at = at.ok_or("err_matw_number")?;
    let unit = Unit::parse(&text[at..]).ok_or("err_matw_unit")?;
    Ok((number_of(&text[..at])?, unit))
}

fn refusal(e: SlotError) -> &'static str {
    match e {
        SlotError::WrongUnit => "err_matw_unit",
        SlotError::NeedsYoung => "err_matw_needs_young",
        SlotError::BelongsTogether => "err_matw_together",
    }
}

/// The value with its numbers in `unit`.
fn in_unit(v: &Value, unit: Unit) -> Result<Value, &'static str> {
    let convert = |x: f64| v.unit.convert_to_show(x, unit).map_err(|_| "err_matw_unit");
    let data = match &v.data {
        Data::Constant(x) => Data::Constant(convert(*x)?),
        Data::Table(t) => {
            let values = t.values.iter().map(|x| convert(*x));
            Data::Table(kangal_matdata::Table {
                values: values.collect::<Result<_, _>>()?,
                ..t.clone()
            })
        }
    };
    Ok(Value {
        data,
        unit,
        ..v.clone()
    })
}

/// The user typed `text` into the cell of a row about a single value.
pub(super) fn set(
    m: &mut Material,
    slot: Slot,
    column: usize,
    text: &str,
) -> Result<(), &'static str> {
    let old = m.slot(slot).cloned();
    if column == VALUE {
        if text.trim().is_empty() {
            return m.set_slot(slot, None).map_err(refusal);
        }
        let unit = old.map_or(slot.usual_unit(), |v| v.unit);
        let (v, unit) = typed_value(text, unit)?;
        let value = Some(Value::constant(v, unit));
        return m.set_slot(slot, value).map_err(refusal);
    }
    let old = old.ok_or("err_field_disabled")?;
    let new = match column {
        UNIT => in_unit(&old, Unit::parse(text).ok_or("err_matw_unit")?)?,
        QUALITY => Value {
            quality: quality_of(text)?,
            ..old
        },
        SOURCE => Value {
            source: text.trim().to_owned(),
            ..old
        },
        _ => return Err("err_field_disabled"),
    };
    m.set_slot(slot, Some(new)).map_err(refusal)
}

/// The doubts and errors of `m`, one line each.
pub(super) fn remarks(m: &Material) -> String {
    let lines: Vec<String> = m.check().iter().map(ToString::to_string).collect();
    lines.join("\n")
}
