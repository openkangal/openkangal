// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces held at one point, on them or away from them, and the directions of
//! what acts at a point (docs/design/analysis-options.md, "From a point").

use crate::analysis::Motion;
use serde::{Deserialize, Serialize};

/// The directions what acts at a point is given in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum PointAxes {
    /// X, Y and Z of the part.
    #[default]
    Part,
    /// Those of the first face: two directions square to the axis of a
    /// cylinder or a cone and the axis; two in a plane and the one off it.
    Face,
    /// Those of the part turned about its X, then its Y, then its Z, rad.
    Turned([f64; 3]),
}

impl PointAxes {
    pub const KEYS: &'static [&'static str] =
        &["ana_axes_part", "ana_axes_face", "ana_axes_turned"];

    pub fn index(self) -> usize {
        match self {
            PointAxes::Part => 0,
            PointAxes::Face => 1,
            PointAxes::Turned(_) => 2,
        }
    }

    pub fn of_index(index: usize) -> PointAxes {
        match index {
            1 => PointAxes::Face,
            2 => PointAxes::Turned([0.0; 3]),
            _ => PointAxes::Part,
        }
    }

    pub fn is_part(&self) -> bool {
        *self == PointAxes::Part
    }

    /// The three directions; `None` where a face has to say them.
    pub fn directions(self) -> Option<[[f64; 3]; 3]> {
        let [x, y, z] = match self {
            PointAxes::Part => [0.0; 3],
            PointAxes::Turned(angles) => angles,
            PointAxes::Face => return None,
        };
        let turned = |[a, b, c]: [f64; 3]| {
            let (s, k) = x.sin_cos();
            let [a, b, c] = [a, k * b - s * c, s * b + k * c];
            let (s, k) = y.sin_cos();
            let [a, b, c] = [k * a + s * c, b, k * c - s * a];
            let (s, k) = z.sin_cos();
            [k * a - s * b, s * a + k * b, c]
        };
        Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(turned))
    }

    pub(in crate::analysis) fn is_usable(&self) -> bool {
        match self {
            PointAxes::Turned(angles) => angles.iter().all(|a| a.is_finite()),
            _ => true,
        }
    }
}

/// How a point holds the faces.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointHold {
    /// mm; absent: the middle of the faces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "PointAxes::is_part")]
    pub axes: PointAxes,
    /// Along the three directions, then about them. What is driven moves the
    /// faces by so much, mm or rad.
    pub motions: [Motion; 6],
    /// The faces move with the point as one stiff piece; else they stay free
    /// to deform and only their mean motion is held.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stiff: bool,
    /// Only what lies this near to the line through the point along the third
    /// direction is held, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<f64>,
}

impl Default for PointHold {
    /// A ball joint in the middle of the faces.
    fn default() -> Self {
        let (held, free) = (Motion::Held, Motion::Free);
        PointHold {
            at: None,
            axes: PointAxes::Part,
            motions: [held, held, held, free, free, free],
            stiff: false,
            within: None,
        }
    }
}

impl PointHold {
    /// Does it leave every motion free?
    pub fn is_idle(&self) -> bool {
        let free = |m: &Motion| matches!(m, Motion::Free | Motion::Elastic(0.0));
        self.motions.iter().all(free)
    }

    pub(in crate::analysis) fn is_usable(&self) -> bool {
        let motion = |m: &Motion| match m {
            Motion::Free | Motion::Held => true,
            Motion::Driven(by) => by.is_finite(),
            Motion::Elastic(k) => k.is_finite() && *k >= 0.0,
        };
        self.at.iter().flatten().all(|v| v.is_finite())
            && self.axes.is_usable()
            && self.motions.iter().all(motion)
            && self.within.is_none_or(|r| r.is_finite() && r > 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// About X a quarter turn takes Y to Z; about Z after it X to Y.
    #[test]
    fn the_part_is_turned_about_its_own_axes_one_after_the_other() {
        let quarter = std::f64::consts::FRAC_PI_2;
        let own = PointAxes::Turned([quarter, 0.0, quarter]).directions();
        let wanted = [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]];
        for (own, wanted) in own.unwrap().iter().zip(wanted) {
            for (a, b) in own.iter().zip(wanted) {
                assert!((a - b).abs() < 1e-15, "{own:?} {wanted:?}");
            }
        }
        assert_eq!(PointAxes::Face.directions(), None);
    }

    /// What is not said keeps its usual meaning.
    #[test]
    fn a_short_text_is_enough() {
        let text = r#"{"motions":["Held","Free","Free",{"Driven":0.01},"Free",{"Elastic":5.0}]}"#;
        let own: PointHold = serde_json::from_str(text).unwrap();
        assert_eq!(own.at, None);
        assert!(own.axes.is_part() && !own.stiff && own.is_usable() && !own.is_idle());
        assert_eq!(serde_json::to_string(&own).unwrap(), text);
        assert!(!PointHold {
            within: Some(0.0),
            ..own
        }
        .is_usable());
    }
}
