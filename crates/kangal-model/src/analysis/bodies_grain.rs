// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the material of a body points: its grain, its fibres, the layers of
//! a print (docs/design/directions.md, "Axes of a body").

use serde::{Deserialize, Serialize};

/// The directions it is counted from, in the axes of the analysed document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum GrainFrom {
    /// Those of the analysed document.
    #[default]
    Part,
    /// Those of an axis system: three unit vectors square to each other.
    System([[f64; 3]; 3]),
    /// Outwards, round and along a line, as a winding.
    Round {
        /// mm.
        through: [f64; 3],
        /// Any length above 0.
        along: [f64; 3],
    },
}

/// The material axes of a body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Grain {
    pub from: GrainFrom,
    /// Which of these the material's x axis lies along, 0 to 2.
    pub first: u8,
    /// Turned about the material's z axis, x towards y, degrees.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angle: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Grain {
    pub fn is_usable(&self) -> bool {
        let all = |v: &[f64; 3]| v.iter().all(|x| x.is_finite());
        let dot = |a: &[f64; 3], b: &[f64; 3]| (0..3).map(|i| a[i] * b[i]).sum::<f64>();
        let from = match &self.from {
            GrainFrom::Part => true,
            GrainFrom::System(axes) => (0..3).all(|i| {
                (0..3).all(|k| {
                    let want = f64::from(u8::from(i == k));
                    (dot(&axes[i], &axes[k]) - want).abs() < 1e-6
                })
            }),
            GrainFrom::Round { through, along } => {
                all(through) && all(along) && dot(along, along) > 1e-18
            }
        };
        from && self.first < 3 && self.angle.is_finite()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_that_give_no_directions_are_not_usable() {
        assert!(Grain::default().is_usable());
        let round = |along| Grain {
            from: GrainFrom::Round {
                through: [0.0; 3],
                along,
            },
            ..Grain::default()
        };
        assert!(round([0.0, 0.0, 2.0]).is_usable());
        assert!(!round([0.0; 3]).is_usable());
        let skew = GrainFrom::System([[1.0, 0.0, 0.0], [0.6, 0.8, 0.0], [0.0, 0.0, 1.0]]);
        assert!(!Grain {
            from: skew,
            ..Grain::default()
        }
        .is_usable());
        assert!(!Grain {
            first: 3,
            ..Grain::default()
        }
        .is_usable());
    }
}
