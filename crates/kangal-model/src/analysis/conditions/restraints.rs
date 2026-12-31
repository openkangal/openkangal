// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds the part (docs/design/analysis-options.md, "Restraints").

use super::PointHold;
use crate::analysis::Motion;
use serde::{Deserialize, Serialize};

/// The directions the values of a restraint are along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SupportAxes {
    /// X, Y and Z of the part.
    #[default]
    Part,
    /// Those of the first face: radial, tangential and axial of a cylinder
    /// or a cone; of a plane two directions in it and the one out of it.
    Face,
}

impl SupportAxes {
    pub const ALL: [SupportAxes; 2] = [SupportAxes::Part, SupportAxes::Face];
    pub const KEYS: &'static [&'static str] = &["ana_axes_part", "ana_axes_face"];
}

/// What a restraint does to its faces.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Restraint {
    /// No point moves.
    Clamp,
    /// Points slide along the face, not off it.
    SurfaceSlider,
    /// Every point gets the displacement given along each direction, mm: 0
    /// holds it, none leaves it free.
    Directions {
        axes: SupportAxes,
        values: [Option<f64>; 3],
    },
    /// The faces rest on something soft: the pressure that moves them by
    /// 1 mm, N/mm³, square to them and along them.
    Elastic { across: f64, along: f64 },
    /// The faces lie on something that presses but does not pull: `across`
    /// and `along` as in `Elastic`, and without `across` it does not give
    /// way.
    Resting { across: Option<f64>, along: f64 },
    /// A round seat turns in a bearing: `stiffness` in N/mm and `damping` in
    /// N·s/mm square to the axis, whichever way.
    ShaftBearing {
        stiffness: f64,
        damping: f64,
        /// Other values at a higher speed: up to it they change evenly from
        /// those at rest, beyond it they stay.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        faster: Option<BearingAt>,
        /// Other values down than across; `stiffness` and `damping` are then
        /// those across. Not together with `faster`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        uneven: Option<Uneven>,
    },
    /// The bodies of its faces turn along as rigid wheels.
    Wheel,
    /// The faces are held at one point, on them or away from them.
    Point(PointHold),
    /// The faces are a cut through a larger body: each point moves as in the
    /// coarse study that goes in as [`crate::analysis::CUT_FROM`].
    AsInStudy,
}

impl Restraint {
    /// The base name of a restraint of this kind: `Clamp.1`.
    #[doc(hidden)]
    pub fn base(self) -> &'static str {
        match self {
            Restraint::Clamp => "Clamp",
            Restraint::SurfaceSlider => "Surface Slider",
            Restraint::Directions { .. } | Restraint::Point(_) => "Displacement",
            Restraint::Resting { across: None, .. } => "Surface Slider",
            Restraint::Elastic { .. } | Restraint::Resting { .. } => "Elastic Support",
            Restraint::ShaftBearing { .. } => "Shaft Bearing",
            Restraint::Wheel => "Wheel",
            Restraint::AsInStudy => "Cut Face",
        }
    }

    /// The command that makes it, which is also its icon.
    #[doc(hidden)]
    pub fn command(self) -> &'static str {
        match self {
            Restraint::Clamp => "ana_clamp",
            Restraint::SurfaceSlider => "ana_slider",
            Restraint::Directions { .. } | Restraint::Point(_) => "ana_displacement",
            Restraint::Resting { across: None, .. } => "ana_slider",
            Restraint::Elastic { .. } | Restraint::Resting { .. } => "ana_elastic",
            Restraint::ShaftBearing { .. } => "ana_shaft_bearing",
            Restraint::Wheel => "ana_wheel",
            Restraint::AsInStudy => "ana_cut_held",
        }
    }

    /// Is it one of a rotor case?
    pub fn is_of_rotor(&self) -> bool {
        matches!(self, Restraint::ShaftBearing { .. } | Restraint::Wheel)
    }

    /// Does it let go of faces that are pulled off it? `None`: it cannot be
    /// chosen.
    pub fn only_presses(&self) -> Option<bool> {
        match self {
            Restraint::SurfaceSlider | Restraint::Elastic { .. } => Some(false),
            Restraint::Resting { .. } => Some(true),
            _ => None,
        }
    }

    /// The same one that only presses, or that pulls too.
    pub fn pressing_only(self, only: bool) -> Self {
        match (self, only) {
            (Restraint::SurfaceSlider, true) => Restraint::Resting {
                across: None,
                along: 0.0,
            },
            (Restraint::Elastic { across, along }, true) => Restraint::Resting {
                across: Some(across),
                along,
            },
            (Restraint::Resting { across: None, .. }, false) => Restraint::SurfaceSlider,
            (
                Restraint::Resting {
                    across: Some(across),
                    along,
                },
                false,
            ) => Restraint::Elastic { across, along },
            (other, _) => other,
        }
    }

    /// Can it stand in a study that is solved at once: does what it holds not
    /// depend on the loads, and is it none of a rotor?
    pub fn holds_both_ways(&self) -> bool {
        let special = self.is_of_rotor() || self.is_of_point() || self.is_of_a_cut();
        !special && self.only_presses() != Some(true)
    }

    /// Does it move its faces as another study says? Only a static study
    /// knows it.
    pub fn is_of_a_cut(&self) -> bool {
        *self == Restraint::AsInStudy
    }

    /// The same for studies that also know faces held at a point.
    pub fn holds_or_leads(&self) -> bool {
        self.is_of_point() || self.holds_both_ways()
    }

    /// Does it hold its faces at one point?
    pub fn is_of_point(&self) -> bool {
        matches!(self, Restraint::Point(_))
    }

    /// The same directions held at a point of the faces, or at each point of
    /// them. What is about a direction, or gives way, a face does not know.
    pub fn from_point(self, on: bool) -> Self {
        match (self, on) {
            (Restraint::Directions { axes, values }, true) => {
                let mut motions = [Motion::Free; 6];
                for (motion, value) in motions.iter_mut().zip(values) {
                    *motion = match value {
                        None => Motion::Free,
                        Some(0.0) => Motion::Held,
                        Some(by) => Motion::Driven(by),
                    };
                }
                Restraint::Point(PointHold {
                    axes: match axes {
                        SupportAxes::Part => super::PointAxes::Part,
                        SupportAxes::Face => super::PointAxes::Face,
                    },
                    motions,
                    ..PointHold::default()
                })
            }
            (Restraint::Point(own), false) => {
                let value = |k: usize| match own.motions[k] {
                    Motion::Held => Some(0.0),
                    Motion::Driven(by) => Some(by),
                    Motion::Free | Motion::Elastic(_) => None,
                };
                Restraint::Directions {
                    axes: match own.axes {
                        super::PointAxes::Face => SupportAxes::Face,
                        _ => SupportAxes::Part,
                    },
                    values: [value(0), value(1), value(2)],
                }
            }
            (other, _) => other,
        }
    }

    /// Does it hold nothing at all?
    pub fn is_idle(&self) -> bool {
        match self {
            Restraint::Clamp
            | Restraint::SurfaceSlider
            | Restraint::Wheel
            | Restraint::AsInStudy => false,
            Restraint::ShaftBearing {
                stiffness,
                faster,
                uneven,
                ..
            } => {
                let soft = faster.is_none_or(|f| f.stiffness == 0.0);
                *stiffness == 0.0 && soft && uneven.is_none_or(|u| u.stiffness == 0.0)
            }
            Restraint::Directions { values, .. } => values.iter().all(Option::is_none),
            Restraint::Point(own) => own.is_idle(),
            Restraint::Elastic { across, along } => *across == 0.0 && *along == 0.0,
            Restraint::Resting { across, along } => *across == Some(0.0) && *along == 0.0,
        }
    }

    pub(in crate::analysis) fn is_usable(&self) -> bool {
        match self {
            Restraint::Clamp
            | Restraint::SurfaceSlider
            | Restraint::Wheel
            | Restraint::AsInStudy => true,
            Restraint::ShaftBearing {
                stiffness,
                damping,
                faster,
                uneven,
            } => {
                let at_rest = [stiffness, damping];
                at_rest.iter().all(|v| v.is_finite() && **v >= 0.0)
                    && faster.is_none_or(|f| f.is_usable())
                    && uneven.is_none_or(|u| u.is_usable() && faster.is_none())
            }
            Restraint::Directions { values, .. } => values.iter().flatten().all(|v| v.is_finite()),
            Restraint::Point(own) => own.is_usable(),
            Restraint::Resting { across, along } => {
                let given = across.iter().chain([along]);
                given.into_iter().all(|v| v.is_finite() && *v >= 0.0)
            }
            Restraint::Elastic { across, along } => {
                [across, along].iter().all(|v| v.is_finite() && **v >= 0.0)
            }
        }
    }
}

/// The axis of the part or product that goes down across a shaft.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownAxis {
    X,
    Y,
    #[default]
    Z,
}

impl DownAxis {
    pub const ALL: [DownAxis; 3] = [DownAxis::X, DownAxis::Y, DownAxis::Z];
    pub const KEYS: &'static [&'static str] = &["ana_down_x", "ana_down_y", "ana_down_z"];

    pub fn direction(self) -> [f64; 3] {
        match self {
            DownAxis::X => [1.0, 0.0, 0.0],
            DownAxis::Y => [0.0, 1.0, 0.0],
            DownAxis::Z => [0.0, 0.0, 1.0],
        }
    }
}

/// What a bearing does down when that is not what it does across. Across is
/// a quarter turn on from down, the way the shaft turns.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Uneven {
    pub down: DownAxis,
    /// N/mm and N·s/mm, down.
    pub stiffness: f64,
    pub damping: f64,
    /// The force down for a way across and the force across for a way down,
    /// N/mm; of an oil film they have unlike signs.
    #[serde(default, skip_serializing_if = "is_none")]
    pub coupled_stiffness: [f64; 2],
    /// The same for speeds, N·s/mm.
    #[serde(default, skip_serializing_if = "is_none")]
    pub coupled_damping: [f64; 2],
}

fn is_none(coupled: &[f64; 2]) -> bool {
    *coupled == [0.0; 2]
}

impl Uneven {
    fn is_usable(&self) -> bool {
        let own = [self.stiffness, self.damping];
        let mut coupled = self.coupled_stiffness.iter().chain(&self.coupled_damping);
        own.iter().all(|v| v.is_finite() && *v >= 0.0) && coupled.all(|v| v.is_finite())
    }
}

/// What a bearing does at a speed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BearingAt {
    /// 1/min.
    pub speed: f64,
    /// N/mm and N·s/mm.
    pub stiffness: f64,
    pub damping: f64,
}

impl BearingAt {
    fn is_usable(&self) -> bool {
        let all = [self.speed, self.stiffness, self.damping];
        all.iter().all(|v| v.is_finite() && *v >= 0.0) && self.speed > 0.0
    }
}
