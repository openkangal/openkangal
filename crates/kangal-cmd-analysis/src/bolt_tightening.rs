// SPDX-License-Identifier: AGPL-3.0-or-later
//! How tight a bolt of an analysis is (docs/design/standard-parts.md
//! section 7): the preload of a connection by the property class that allows
//! it or by the torque that gives it. Only the force is kept
//! ([`BoltValues::preload`]); class and torque are read back from it.
//!
//! The relations are those of the library (`kangal_standard::tightening`), so a
//! screw shows the same numbers there and here.

use crate::analysis::{BoltValues, Connection};
use crate::analysis_bolts::USUAL_HEAD;
use crate::analysis_source::Source;
use crate::command::{Field, FieldValue};
use crate::standard_bolts;
use crate::standard_part::library::strength::{self, PropertyClass};
use crate::standard_part::library::thread::{ThreadSize, METRIC_COARSE};
use crate::standard_part::library::tightening::{tighten, Tightening};
use crate::units::Quantity;

const CLASS: &str = "f_ana_bolt_class";
const TORQUE: &str = "f_ana_bolt_torque";
const NOTE: &str = "f_ana_bolt_class_note";

/// The rows of the class list; the first: the force was typed.
const CLASSES: &[&str] = &[
    "ana_bolt_class_none",
    "4.6",
    "4.8",
    "5.6",
    "5.8",
    "8.8",
    "10.9",
    "12.9",
    "A2-70",
    "A4-80",
];

/// The class a thread is reckoned with; every other follows by its yield
/// strength.
const REFERENCE: &str = "8.8";

/// A thread under its head: tension and torque go with the yield strength.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Joint {
    diameter: f64,
    /// The tension allowed for each MPa of yield strength, N.
    per_yield: f64,
    /// The torque for each N of tension, N·m.
    arm: f64,
}

impl Joint {
    fn new(diameter: f64, class: &PropertyClass, tight: Tightening) -> Joint {
        Joint {
            diameter,
            per_yield: tight.preload / class.yielding,
            arm: tight.torque / tight.preload,
        }
    }

    /// A coarse thread of `diameter` whose head reaches out to `head`.
    fn coarse(diameter: f64, head: f64) -> Option<Joint> {
        let same = |s: &&ThreadSize| (s.diameter - diameter).abs() < 1e-3;
        let size = METRIC_COARSE.iter().find(same)?;
        let class = strength::class(REFERENCE, diameter)?;
        let ring = [1.1 * diameter, head];
        Some(Joint::new(diameter, &class, tighten(size, &class, ring)))
    }

    fn allowed(&self, class: &str) -> Option<f64> {
        let class = strength::class(class, self.diameter)?;
        Some(self.per_yield * class.yielding)
    }
}

/// What is known of the bolt of a connection.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct BoltTightening {
    /// Of a screw of the library.
    ordered: Option<Joint>,
    /// The diameters of shank and head found.
    found: [Option<f64>; 2],
}

impl BoltTightening {
    pub(crate) fn of(source: Option<&Source>, connection: Option<&Connection>) -> BoltTightening {
        let Some(bolt) = connection.and_then(|c| c.bolt.as_ref()) else {
            return BoltTightening::default();
        };
        let data = source.and_then(|s| standard_bolts::data(s, bolt));
        let ordered = data.and_then(|d| {
            let diameter = d.thread.as_ref()?.size.diameter;
            Some(Joint::new(diameter, d.class.as_ref()?, d.tightening?))
        });
        BoltTightening {
            ordered,
            found: [Some(bolt.diameter), bolt.bearing.map(|ring| 2.0 * ring[0])],
        }
    }

    /// The thread; none for a shank of no usual size.
    fn joint(&self, values: &BoltValues) -> Option<Joint> {
        let diameter = values.diameter.or(self.found[0])?;
        let ordered = self
            .ordered
            .filter(|j| (j.diameter - diameter).abs() < 1e-3);
        ordered.or_else(|| {
            let head = values.head.or(self.found[1]);
            Joint::coarse(diameter, head.unwrap_or(USUAL_HEAD * diameter))
        })
    }

    /// Class, torque and what they rest on, below the row of the force.
    pub(crate) fn rows(&self, values: &BoltValues) -> Vec<Field> {
        let Some(joint) = self.joint(values) else {
            return Vec::new();
        };
        let preload = values.preload.unwrap_or(0.0);
        let row = |key, value| Field { key, value };
        vec![
            row(
                CLASS,
                FieldValue::Choice {
                    options: CLASSES,
                    selected: class_of(&joint, preload),
                },
            ),
            row(TORQUE, FieldValue::Number(joint.arm * preload)),
            row(NOTE, FieldValue::Info("ana_bolt_class_note")),
        ]
    }

    /// Takes a row of [`Self::rows`]; false: not its own.
    pub(crate) fn set(&self, key: &str, value: &FieldValue, values: &mut BoltValues) -> bool {
        let joint = self.joint(values);
        match (key, value) {
            (CLASS, FieldValue::Choice { selected, .. }) => {
                // The first row leaves the force to be typed.
                let class = CLASSES.get(*selected).filter(|_| *selected > 0);
                if let Some(force) = joint.zip(class).and_then(|(j, c)| j.allowed(c)) {
                    values.preload = Some(force);
                }
            }
            (TORQUE, FieldValue::Number(torque)) => {
                if let Some(joint) = joint {
                    values.preload = (*torque != 0.0).then_some(torque / joint.arm);
                }
            }
            _ => return false,
        }
        true
    }

    /// The property class the force was chosen by; none when it was typed.
    pub(crate) fn class(&self, values: &BoltValues) -> Option<PropertyClass> {
        let joint = self.joint(values)?;
        let row = class_of(&joint, values.preload?);
        let name = CLASSES.get(row).filter(|_| row > 0)?;
        strength::class(name, joint.diameter)
    }

    pub(crate) fn quantity(key: &str) -> Option<Quantity> {
        (key == TORQUE).then_some(Quantity::Moment)
    }
}

/// The row of the class that allows just this force.
fn class_of(joint: &Joint, preload: f64) -> usize {
    let allows = |class: &&str| {
        let force = joint.allowed(class);
        force.is_some_and(|f| (f - preload).abs() <= 1e-6 * f)
    };
    let found = CLASSES[1..].iter().position(allows);
    found.map_or(0, |i| i + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(rows: &[Field], key: &str) -> FieldValue {
        rows.iter().find(|f| f.key == key).unwrap().value
    }

    fn m10() -> (BoltTightening, BoltValues) {
        let known = BoltTightening {
            ordered: None,
            found: [Some(10.0), Some(14.6)],
        };
        (known, BoltValues::default())
    }

    #[test]
    fn every_class_of_the_list_has_its_strength() {
        for class in &CLASSES[1..] {
            assert!(strength::class(class, 10.0).is_some(), "{class}");
        }
    }

    /// M10 of class 8.8 by hand: stress area 57.99 mm2, pull and twist
    /// together at 0.9 x 640 MPa, friction 0.12.
    #[test]
    fn a_class_gives_the_force_and_the_torque() {
        let (known, mut values) = m10();
        let choose = FieldValue::Choice {
            options: CLASSES,
            selected: 5,
        };
        assert!(known.set(CLASS, &choose, &mut values));
        let force = values.preload.unwrap();
        // Twist over pull: 2 d2 / ds (P / (pi d2) + mu / cos 30).
        let (d2, ds) = (9.026f64, 8.593f64);
        let slope = 1.5 / (std::f64::consts::PI * d2) + 0.12 / 30f64.to_radians().cos();
        let twist = 2.0 * d2 / ds * slope;
        let by_hand = 0.9 * 640.0 * 57.99 / (1.0 + 3.0 * twist * twist).sqrt();
        println!("{force} N, by hand {by_hand}");
        assert!((force - by_hand).abs() < 0.002 * by_hand);
        let rows = known.rows(&values);
        assert!(matches!(
            value(&rows, CLASS),
            FieldValue::Choice { selected: 5, .. }
        ));
        let FieldValue::Number(torque) = value(&rows, TORQUE) else {
            panic!("the torque is a number");
        };
        let arm = 0.5 * d2 * slope + 0.12 * 0.25 * (11.0 + 14.6);
        println!("{torque} N m, by hand {}", force * arm / 1000.0);
        assert!((torque - force * arm / 1000.0).abs() < 0.002 * torque);
    }

    #[test]
    fn a_torque_gives_the_force_and_no_class() {
        let (known, mut values) = m10();
        assert!(known.set(TORQUE, &FieldValue::Number(20.0), &mut values));
        let rows = known.rows(&values);
        let FieldValue::Number(torque) = value(&rows, TORQUE) else {
            panic!("the torque is a number");
        };
        assert!((torque - 20.0).abs() < 1e-9);
        assert!(matches!(
            value(&rows, CLASS),
            FieldValue::Choice { selected: 0, .. }
        ));
        assert!(known.set(TORQUE, &FieldValue::Number(0.0), &mut values));
        assert_eq!(values.preload, None);
    }

    /// A shank of 10.3 mm is no thread anybody buys: only the force is left.
    #[test]
    fn a_shank_of_no_usual_size_has_no_rows() {
        let (known, mut values) = m10();
        values.diameter = Some(10.3);
        assert!(known.rows(&values).is_empty());
    }
}
