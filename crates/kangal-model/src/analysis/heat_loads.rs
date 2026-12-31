// SPDX-License-Identifier: AGPL-3.0-or-later
//! Details of the loads of a study of heat (docs/design/heat.md, "In the
//! window"): what radiating faces see, a spot of heat that moves, and
//! values that change over time.

use super::{Load, Restraint};
use serde::{Deserialize, Serialize};

/// What faces radiate to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sees {
    /// Large surroundings only.
    #[default]
    Surroundings,
    /// Each other and all faces of the study with this setting, and the
    /// surroundings past them.
    EachOther,
    /// Each other only: together they close a space.
    Closed,
}

impl Sees {
    pub const ALL: [Sees; 3] = [Sees::Surroundings, Sees::EachOther, Sees::Closed];
    pub const KEYS: &'static [&'static str] = &[
        "ana_sees_surroundings",
        "ana_sees_each_other",
        "ana_sees_closed",
    ];

    #[doc(hidden)]
    pub fn is_usual(&self) -> bool {
        *self == Sees::Surroundings
    }
}

/// A spot of heat that runs over its faces, as of a torch, a beam or an arc.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moving {
    /// What the part takes in, W.
    pub power: f64,
    /// 86 % of it lies within this radius, mm.
    pub radius: f64,
    /// mm/s.
    pub speed: f64,
    /// When it sets off, s. Before, and after its end, it gives no heat.
    pub begins: f64,
    /// Its way, mm, when no edges are picked for it.
    pub from: [f64; 3],
    pub to: [f64; 3],
}

impl Moving {
    /// A slow small arc.
    pub const USUAL: Moving = Moving {
        power: 0.0,
        radius: 3.0,
        speed: 5.0,
        begins: 0.0,
        from: [0.0; 3],
        to: [0.0; 3],
    };

    pub(super) fn is_usable(&self) -> bool {
        let above = |v: f64| v.is_finite() && v > 0.0;
        let places = self.from.iter().chain(&self.to);
        above(self.radius)
            && above(self.speed)
            && self.power.is_finite()
            && self.power >= 0.0
            && self.begins.is_finite()
            && self.begins >= 0.0
            && places.into_iter().all(|v| v.is_finite())
    }
}

impl Load {
    /// Is it one of a study of heat that only makes sense while time runs?
    pub fn is_of_heating(&self) -> bool {
        matches!(self, Load::MovingHeat(_))
    }

    /// Does it drive an electric current?
    pub fn is_electric(&self) -> bool {
        matches!(self, Load::Voltage(_) | Load::Current { .. })
    }

    /// Can its main value change over time? It is the only one, or the
    /// temperature around; of a convection that or its film.
    pub fn changes_over_time(&self) -> bool {
        self.is_heat() && !self.is_of_heating() && *self != Load::HeatSymmetry
    }

    /// Can it come over the time of a blow by a table of factors?
    pub fn scales_over_time(&self) -> bool {
        self.is_of_structure() && !matches!(self, Load::Temperature(_) | Load::Rotation { .. })
    }

    /// The load with `value` for its main value.
    #[must_use]
    pub fn with_value(self, value: f64) -> Load {
        let mut out = self;
        match &mut out {
            Load::Convection {
                film: v,
                film_over_time: true,
                ..
            }
            | Load::FixedTemperature(v)
            | Load::HeatFlow(v)
            | Load::HeatFlux(v)
            | Load::HeatSource(v)
            | Load::FrictionHeat(v)
            | Load::Voltage(v)
            | Load::Current { amps: v, .. }
            | Load::Convection { around: v, .. }
            | Load::StillAir { around: v, .. }
            | Load::Radiation { around: v, .. } => *v = value,
            _ => {}
        }
        out
    }
}

/// Factors by times, s, that do not fall.
pub(super) fn are_factors(table: &[[f64; 2]]) -> bool {
    let good = |p: &[f64; 2]| p[0].is_finite() && p[0] >= 0.0 && p[1].is_finite();
    table.iter().all(good) && table.windows(2).all(|w| w[0][0] <= w[1][0])
}

impl Restraint {
    /// Can it move its faces by `table`, factors on its displacements by times, s?
    /// None can be somewhere else at once. Every restraint can go without one.
    pub fn takes_table(&self, table: &[[f64; 2]]) -> bool {
        let moves = matches!(self, Restraint::Directions { .. });
        table.is_empty()
            || (moves && are_factors(table) && table.windows(2).all(|w| w[0][0] < w[1][0]))
    }
}

impl Load {
    /// Can its main value follow `table`: times, s, that do not fall, and
    /// values it can have? Every load can go without one.
    pub fn takes_table(&self, table: &[[f64; 2]]) -> bool {
        let good = |p: &[f64; 2]| {
            let own = self.with_value(p[1]);
            p[0].is_finite() && p[0] >= 0.0 && own.is_usable()
        };
        table.is_empty()
            || (self.changes_over_time()
                && table.iter().all(good)
                && table.windows(2).all(|w| w[0][0] <= w[1][0]))
            || (self.scales_over_time() && are_factors(table))
    }
}
