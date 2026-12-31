// SPDX-License-Identifier: AGPL-3.0-or-later
//! The unit of an angle on a port. A wire carries plain numbers: a block
//! says in the description of its port what they are, "..., in radians", and
//! everything that shows or reads the port goes by that. An angle can be
//! typed with a unit, `360 deg`; it is kept in that of the port.

use crate::value::{convert, Value, ValueType};

/// What the number of an angle counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AngleUnit {
    Radians,
    Degrees,
}

impl AngleUnit {
    /// The unit the description of a port or setting of type `ty` names;
    /// none: it is no angle.
    pub fn said(ty: ValueType, summary: &str) -> Option<AngleUnit> {
        if ty != ValueType::Number {
            None
        } else if summary.contains("in radians") {
            Some(AngleUnit::Radians)
        } else if summary.contains("in degrees") {
            Some(AngleUnit::Degrees)
        } else {
            None
        }
    }

    /// The unit as it is written beside a name.
    pub fn short(self) -> &'static str {
        match self {
            AngleUnit::Radians => "rad",
            AngleUnit::Degrees => "deg",
        }
    }

    /// The angle `v` in degrees.
    pub fn in_degrees(self, v: f64) -> f64 {
        match self {
            AngleUnit::Radians => v.to_degrees(),
            AngleUnit::Degrees => v,
        }
    }

    /// The angle `text` in this unit when it is written with one: `360 deg`,
    /// `360°`, `1.5 rad`.
    pub fn read(self, text: &str) -> Option<f64> {
        let text = text.trim().to_lowercase();
        let units = [
            ("degrees", AngleUnit::Degrees),
            ("degree", AngleUnit::Degrees),
            ("deg", AngleUnit::Degrees),
            ("\u{b0}", AngleUnit::Degrees),
            ("radians", AngleUnit::Radians),
            ("rad", AngleUnit::Radians),
        ];
        let (number, given) = units
            .iter()
            .find_map(|(word, unit)| Some((text.strip_suffix(word)?, *unit)))?;
        let v: f64 = number.trim().parse().ok()?;
        let v = match (given, self) {
            (AngleUnit::Degrees, AngleUnit::Radians) => v.to_radians(),
            (AngleUnit::Radians, AngleUnit::Degrees) => v.to_degrees(),
            _ => v,
        };
        v.is_finite().then_some(v)
    }
}

/// `v` as a value of type `ty` for the port or setting with this
/// description: an angle may be a text with its unit.
pub fn read(v: &Value, ty: ValueType, summary: &str) -> Result<Value, String> {
    if let Value::Text(t) = v {
        if let Some(angle) = AngleUnit::said(ty, summary).and_then(|unit| unit.read(t)) {
            return Ok(Value::Number(angle));
        }
    }
    convert(v, ty)
}

/// As it is kept in a graph: an angle typed with a unit as its number, so
/// that a file holds what it always held; anything else unchanged.
pub(crate) fn kept(v: Value, ty: ValueType, summary: &str) -> Value {
    match &v {
        Value::Text(t) => AngleUnit::said(ty, summary)
            .and_then(|unit| unit.read(t))
            .map_or(v, Value::Number),
        _ => v,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Graph, Registry};
    use std::f64::consts::{PI, TAU};

    const IN_RADIANS: &str = "The angle, in radians.";

    #[test]
    fn an_angle_is_read_with_its_unit() {
        let rad = |t: &str| read(&Value::Text(t.into()), ValueType::Number, IN_RADIANS);
        for text in [
            "360 deg",
            "360deg",
            " 360 \u{b0}",
            "360\u{b0}",
            "360 Degrees",
        ] {
            assert_eq!(rad(text), Ok(Value::Number(TAU)), "{text}");
        }
        assert_eq!(rad("1.5 rad"), Ok(Value::Number(1.5)));
        assert_eq!(rad("-90 deg"), Ok(Value::Number(-PI / 2.0)));
        // A bare number is what the port takes.
        assert_eq!(rad("360"), Ok(Value::Number(360.0)));
        for text in ["deg", "x deg", "1 mm", "inf deg"] {
            assert!(rad(text).is_err(), "{text}");
        }
        assert_eq!(AngleUnit::Degrees.read("90 deg"), Some(90.0));
        // A length has no such unit.
        let length = read(
            &Value::Text("360 deg".into()),
            ValueType::Number,
            "The length.",
        );
        assert!(length.is_err());
    }

    #[test]
    fn a_typed_angle_is_kept_as_its_number() {
        let reg = Registry::standard();
        let mut g = Graph::default();
        let sine = g.add_node(&reg, "math.sin@1").unwrap();
        let text = vec![Value::Text("90 deg".into())];
        g.set_constant(&reg, sine, "angle", text).unwrap();
        let kept = &g.node(sine).unwrap().constants["angle"];
        assert_eq!(kept, &[Value::Number(PI / 2.0)]);
    }
}
