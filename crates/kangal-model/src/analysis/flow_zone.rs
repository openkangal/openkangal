// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that are no walls of a flow but mark a part of its room
//! (docs/design/flow-case.md, "Zones").

use super::Toward;
use serde::{Deserialize, Serialize};

/// What a flow meets in a zone.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum FlowZone {
    /// A filter or packing: it takes `linear` v + `square` v² of pressure on
    /// each metre, Pa/m with v in m/s.
    Filter { linear: f64, square: f64 },
    /// A fan without blades: it raises the pressure by so much, Pa.
    Fan { rise: f64, toward: Toward },
    /// The walls in it turn about the axis of its round face, turns per minute.
    /// With `positions` above 1 the flow is computed with the wheel in so many, spread over the
    /// way from one of its `blades` to the next.
    Rotor {
        turns: f64,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        positions: u32,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        blades: u32,
    },
    /// It makes so much heat, W.
    Heater(f64),
    /// A bed of grains of the size `grain`, mm; `open` of it, 0 to 1, is empty.
    Bed { grain: f64, open: f64 },
    /// A thin plate with holes across the way of the flow; `open` of its area,
    /// 0 to 1, are holes.
    Plate { open: f64, toward: Toward },
    /// Narrow passages along one way: the loss of [`FlowZone::Filter`] along
    /// them, and `across` times as much square to them.
    Honeycomb {
        linear: f64,
        square: f64,
        across: f64,
        toward: Toward,
    },
    /// A fan by its curve: `rise` Pa when nothing passes, `most` l/min when
    /// nothing holds the flow back, a parabola between. It runs at `turns` times the
    /// speed the two were measured at.
    Curve {
        rise: f64,
        most: f64,
        turns: f64,
        toward: Toward,
    },
}

fn one() -> u32 {
    1
}

fn is_one(n: &u32) -> bool {
    *n == 1
}

impl FlowZone {
    /// The most positions of a wheel, and blades.
    pub const POSITIONS: u32 = 12;
    pub const BLADES: u32 = 200;
    pub const KEYS: &'static [&'static str] = &[
        "ana_zone_filter",
        "ana_zone_fan",
        "ana_zone_rotor",
        "ana_zone_heater",
        "ana_zone_bed",
        "ana_zone_plate",
        "ana_zone_honeycomb",
        "ana_zone_curve",
    ];
    pub const USUAL: FlowZone = FlowZone::Filter {
        linear: 0.0,
        square: 0.0,
    };

    /// The formula of a plate holds for so much of it open.
    pub const PLATE_OPEN: [f64; 2] = [0.02, 0.95];

    pub fn index(self) -> usize {
        match self {
            FlowZone::Filter { .. } => 0,
            FlowZone::Fan { .. } => 1,
            FlowZone::Rotor { .. } => 2,
            FlowZone::Heater(_) => 3,
            FlowZone::Bed { .. } => 4,
            FlowZone::Plate { .. } => 5,
            FlowZone::Honeycomb { .. } => 6,
            FlowZone::Curve { .. } => 7,
        }
    }

    /// The kind of zone at `i`, which does nothing yet.
    pub fn of_index(i: usize) -> FlowZone {
        match i {
            0 => FlowZone::USUAL,
            1 => FlowZone::Fan {
                rise: 0.0,
                toward: Toward::X,
            },
            2 => FlowZone::Rotor {
                turns: 0.0,
                positions: 1,
                blades: 1,
            },
            3 => FlowZone::Heater(0.0),
            4 => FlowZone::Bed {
                grain: 0.0,
                open: 0.4,
            },
            5 => FlowZone::Plate {
                open: 1.0,
                toward: Toward::X,
            },
            6 => FlowZone::Honeycomb {
                linear: 0.0,
                square: 0.0,
                across: 100.0,
                toward: Toward::X,
            },
            _ => FlowZone::Curve {
                rise: 0.0,
                most: 0.0,
                turns: 1.0,
                toward: Toward::X,
            },
        }
    }

    pub(super) fn is_zero(self) -> bool {
        match self {
            FlowZone::Filter { linear, square } | FlowZone::Honeycomb { linear, square, .. } => {
                linear == 0.0 && square == 0.0
            }
            FlowZone::Bed { grain, .. } => grain == 0.0,
            FlowZone::Plate { open, .. } => open == 1.0,
            FlowZone::Curve { rise, most, .. } => rise == 0.0 || most == 0.0,
            FlowZone::Fan { rise: v, .. }
            | FlowZone::Rotor { turns: v, .. }
            | FlowZone::Heater(v) => v == 0.0,
        }
    }

    pub(super) fn is_usable(self) -> bool {
        let good = |v: f64| v.is_finite() && v >= 0.0;
        match self {
            FlowZone::Bed { grain, open } => good(grain) && open > 0.0 && open < 1.0,
            FlowZone::Plate { open, .. } => {
                let [least, most] = FlowZone::PLATE_OPEN;
                open == 1.0 || (least..=most).contains(&open)
            }
            FlowZone::Honeycomb {
                linear,
                square,
                across,
                ..
            } => good(linear) && good(square) && across >= 1.0 && across.is_finite(),
            FlowZone::Curve {
                rise, most, turns, ..
            } => good(rise) && good(most) && turns > 0.0 && turns.is_finite(),
            FlowZone::Filter { linear, square } => good(linear) && good(square),
            FlowZone::Rotor {
                turns,
                positions,
                blades,
            } => {
                turns.is_finite()
                    && (1..=FlowZone::POSITIONS).contains(&positions)
                    && (1..=FlowZone::BLADES).contains(&blades)
            }
            FlowZone::Fan { rise: v, .. } | FlowZone::Heater(v) => v.is_finite(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_of_zone_comes_back_from_its_row() {
        for i in 0..FlowZone::KEYS.len() {
            let zone = FlowZone::of_index(i);
            assert_eq!(zone.index(), i);
            assert!(zone.is_zero() && zone.is_usable());
        }
        let pushes = FlowZone::Filter {
            linear: -1.0,
            square: 0.0,
        };
        assert!(!pushes.is_usable());
    }
}
