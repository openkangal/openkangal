// SPDX-License-Identifier: AGPL-3.0-or-later
//! The single values a kind of study, a load or a restraint is made of, by
//! their places (docs/design/design-loop.md, "Chains"): read from the way
//! it is written in a file, so that a kind or load made later has them
//! without anything here. Whoever sets values from outside, such as a graph,
//! reads and changes them here.

use crate::units::Quantity;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

/// Parts of a place stand apart by this: `Rotation.speed`.
const DOT: char = '.';

#[derive(Clone, Debug, PartialEq)]
pub enum LeafValue {
    Number(f64),
    /// A whole number.
    Count(i64),
    Switch(bool),
    /// One of several names, as a file has it.
    Name(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Leaf {
    pub path: String,
    pub value: LeafValue,
}

/// Every single value of `of`, in the order it is written in.
pub fn leaves(of: &impl Serialize) -> Vec<Leaf> {
    let mut out = Vec::new();
    if let Ok(v) = serde_json::to_value(of) {
        gather(&v, &mut String::new(), &mut out);
    }
    out
}

fn gather(v: &Value, path: &mut String, out: &mut Vec<Leaf>) {
    let mut inside = |name: &str, v: &Value| {
        let before = path.len();
        if before > 0 {
            path.push(DOT);
        }
        path.push_str(name);
        gather(v, path, out);
        path.truncate(before);
    };
    match v {
        Value::Object(all) => all.iter().for_each(|(name, v)| inside(name, v)),
        Value::Array(all) => {
            let numbered = all.iter().enumerate();
            numbered.for_each(|(i, v)| inside(&i.to_string(), v));
        }
        v => {
            // One without values of its own is only a name.
            if let Some(value) = read(v).filter(|_| !path.is_empty()) {
                let path = path.clone();
                out.push(Leaf { path, value });
            }
        }
    }
}

fn read(v: &Value) -> Option<LeafValue> {
    Some(match v {
        Value::Bool(on) => LeafValue::Switch(*on),
        Value::String(name) => LeafValue::Name(name.clone()),
        Value::Number(n) => match n.as_i64() {
            Some(n) => LeafValue::Count(n),
            None => LeafValue::Number(n.as_f64()?),
        },
        _ => return None,
    })
}

/// `of` with `value` at `path`; else in words why it cannot be.
pub fn with_leaf<T: Serialize + DeserializeOwned>(
    of: &T,
    path: &str,
    value: &LeafValue,
) -> Result<T, String> {
    let mut all = serde_json::to_value(of).map_err(|e| e.to_string())?;
    let place = find(&mut all, path).ok_or_else(|| format!("it has no value '{path}' now"))?;
    *place = written(place, value).map_err(|why| format!("'{path}' {why}"))?;
    serde_json::from_value(all).map_err(|e| format!("'{path}': {e}"))
}

fn find<'v>(all: &'v mut Value, path: &str) -> Option<&'v mut Value> {
    path.split(DOT).try_fold(all, |v, part| match v {
        Value::Object(own) => own.get_mut(part),
        Value::Array(own) => own.get_mut(part.parse::<usize>().ok()?),
        _ => None,
    })
}

/// `value` as it stands where `old` was.
fn written(old: &Value, value: &LeafValue) -> Result<Value, &'static str> {
    let number = match value {
        LeafValue::Number(v) => Some(*v),
        LeafValue::Count(n) => Some(*n as f64),
        _ => None,
    };
    match (old, value) {
        (Value::Bool(_), LeafValue::Switch(on)) => Ok((*on).into()),
        (Value::String(_), LeafValue::Name(name)) => Ok(name.clone().into()),
        (Value::Number(old), _) => {
            let v = number.filter(|v| v.is_finite()).ok_or("takes a number")?;
            if !(old.is_i64() || old.is_u64()) {
                return Ok(v.into());
            }
            match v.fract() == 0.0 && v.abs() < 9.0e15 {
                true => Ok((v as i64).into()),
                false => Err("takes a whole number"),
            }
        }
        (Value::Bool(_), _) => Err("takes yes or no"),
        _ => Err("takes a name"),
    }
}

/// What the number at `path` of `of`, a kind, load or restraint, measures,
/// and how much is added to it for the unit the quantity is held in: some
/// temperatures of the document are °C. None: it is only a number.
pub fn measured(of: &impl Serialize, path: &str) -> Option<(Quantity, f64)> {
    match path.split_once(SETTINGS_OF_FORM) {
        Some((before, setting)) => Some((of_form(of, before, setting)?, 0.0)),
        None => of_own(path),
    }
}

/// Where the settings of a described kind or load stand.
const SETTINGS_OF_FORM: &str = "Form.settings.";

/// What `setting` measures in the form `of` names behind `before`: another
/// form can have a setting of the same name for something else.
fn of_form(of: &impl Serialize, before: &str, setting: &str) -> Option<Quantity> {
    let mut all = serde_json::to_value(of).ok()?;
    let form = find(&mut all, &format!("{before}Form.form"))?;
    let form = form.as_str()?;
    let studies = super::STUDIES.iter().filter(|f| f.id == form);
    let loads = super::load_forms().filter(|l| l.id == form);
    let mut settings = (studies.flat_map(|f| f.settings)).chain(loads.flat_map(|l| l.settings));
    settings.find(|s| s.id == setting)?.quantity()
}

/// What stands at `path` of a kind, load or restraint with code of its own.
fn of_own(path: &str) -> Option<(Quantity, f64)> {
    use Quantity as Q;
    let plain = |q| Some((q, 0.0));
    let celsius = Some((Q::Temperature, super::ZERO_CELSIUS));
    let mut parts = path.rsplit(DOT).filter(|p| p.parse::<usize>().is_err());
    let last = parts.next()?;
    let owner = path.split(DOT).next().unwrap_or_default();
    match (owner, last) {
        (_, "Pressure") => plain(Q::Pressure),
        (_, "DistributedForce" | "NormalForce" | "Bearing" | "force") => plain(Q::Force),
        (_, "moment") => plain(Q::Moment),
        (_, "density") => plain(Q::Density),
        (_, "Turned") => plain(Q::Angle),
        // Along the directions it is a length, about them an angle.
        ("Point", "Driven") => match path.split(DOT).find_map(|p| p.parse::<usize>().ok())? {
            0..=2 => plain(Q::Length),
            _ => plain(Q::Angle),
        },
        (_, "at" | "point" | "level" | "height" | "values" | "by" | "within") => plain(Q::Length),
        (_, "Acceleration") => plain(Q::Acceleration),
        ("Impact", "speed") => None,
        ("Rotation" | "ShaftBearing", "speed") | ("Rotor", "most" | "running") => {
            plain(Q::AngularVelocity)
        }
        (_, "spin_up") => plain(Q::AngularAcceleration),
        (_, "Temperature") => plain(Q::TemperatureDifference),
        (_, "FixedTemperature" | "around") | ("HeatOverTime", "start" | "until") => celsius,
        ("HeatOverTime", "accuracy" | "settles") => plain(Q::TemperatureDifference),
        (_, "HeatFlow" | "HeatSource" | "FrictionHeat") => plain(Q::Power),
        (_, "HeatFlux") => plain(Q::HeatFlux),
        (_, "film") => plain(Q::HeatTransfer),
        ("Harmonic", "from" | "to") => plain(Q::Frequency),
        ("HeatOverTime" | "MotionOverTime", "end") => plain(Q::Time),
        (_, "across" | "along") => plain(Q::Stiffness),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Load, Restraint, StudyKind};

    #[test]
    fn every_kind_and_its_values_come_back_as_they_were() {
        for kind in StudyKind::all_new() {
            for leaf in leaves(&kind) {
                let same = with_leaf(&kind, &leaf.path, &leaf.value);
                assert_eq!(same.as_ref(), Ok(&kind), "{}", leaf.path);
            }
        }
    }

    #[test]
    fn a_value_is_found_and_changed_by_its_place() {
        let turning = Load::Rotation {
            speed: 3000.0,
            spin_up: 0.0,
            point: [0.0; 3],
            direction: [0.0, 0.0, 1.0],
        };
        let all = leaves(&turning);
        assert!(all.iter().any(|l| l.path == "Rotation.direction.2"));
        let faster = with_leaf(&turning, "Rotation.speed", &LeafValue::Number(9000.0)).unwrap();
        assert!(matches!(faster, Load::Rotation { speed, .. } if speed == 9000.0));
        let (q, more) = measured(&turning, "Rotation.speed").unwrap();
        assert_eq!((q, more), (Quantity::AngularVelocity, 0.0));
        let warm = Load::FixedTemperature(20.0);
        assert_eq!(measured(&warm, "FixedTemperature").unwrap().1, 273.15);
        // A pressure alone is a number after its name.
        let more = with_leaf(&Load::Pressure(1.0), "Pressure", &LeafValue::Count(2));
        assert_eq!(more, Ok(Load::Pressure(2.0)));
    }

    /// Names of settings repeat among the forms, with other meanings.
    #[test]
    fn a_setting_measures_what_its_own_form_says() {
        for form in super::super::STUDIES {
            let kind = StudyKind::Form(super::super::Filled::usual(form));
            for s in form.settings {
                let path = format!("Form.settings.{}", s.id);
                let own = measured(&kind, &path).map(|m| m.0);
                assert_eq!(own, s.quantity(), "{} {}", form.id, s.id);
            }
        }
    }

    #[test]
    fn a_value_that_does_not_fit_says_why() {
        let modes = StudyKind::Frequency { modes: 6 };
        let set = |path: &str, v: LeafValue| with_leaf(&modes, path, &v).unwrap_err();
        assert!(set("Frequency.modes", LeafValue::Number(2.5)).contains("whole"));
        assert!(set("Frequency.modes", LeafValue::Name("six".into())).contains("number"));
        assert!(set("Frequency.speed", LeafValue::Count(1)).contains("no value"));
        assert!(leaves(&Restraint::Clamp).is_empty());
    }
}
