// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a zone of a flow (docs/design/flow-case.md, "Zones").

use crate::analysis::{FlowZone, Toward};
use crate::command::{Field, FieldValue};
use crate::units::Quantity;

const DOES: &str = "f_ana_zone_does";
const LINEAR: &str = "f_ana_zone_linear";
const SQUARE: &str = "f_ana_zone_square";
const RISE: &str = "f_ana_zone_rise";
const TOWARD: &str = "f_ana_zone_toward";
const TURNS: &str = "f_ana_zone_turns";
const HEAT: &str = "f_ana_zone_heat";
const GRAIN: &str = "f_ana_zone_grain";
const OPEN: &str = "f_ana_zone_open";
const ACROSS: &str = "f_ana_zone_across";
const MOST: &str = "f_ana_zone_most";
const SHARE: &str = "f_ana_zone_share";
const POSITIONS: &str = "f_ana_zone_positions";
const BLADES: &str = "f_ana_zone_blades";

/// What the number in row `key` measures.
pub(super) fn quantity_of(key: &str) -> Option<Quantity> {
    Some(match key {
        TURNS => Quantity::AngularVelocity,
        HEAT => Quantity::Power,
        GRAIN => Quantity::Length,
        _ => return None,
    })
}

pub(super) fn rows(zone: FlowZone, out: &mut Vec<Field>) {
    let mut row = |key, value| out.push(Field { key, value });
    let (options, selected) = (FlowZone::KEYS, zone.index());
    row(DOES, FieldValue::Choice { options, selected });
    let way = |toward: Toward| FieldValue::Choice {
        options: Toward::KEYS,
        selected: toward.index(),
    };
    match zone {
        FlowZone::Bed { grain, open } => {
            row(GRAIN, FieldValue::Number(grain));
            row(OPEN, FieldValue::Number(100.0 * open));
        }
        FlowZone::Plate { open, toward } => {
            row(OPEN, FieldValue::Number(100.0 * open));
            row(TOWARD, way(toward));
        }
        FlowZone::Honeycomb {
            linear,
            square,
            across,
            toward,
        } => {
            row(LINEAR, FieldValue::Number(linear));
            row(SQUARE, FieldValue::Number(square));
            row(ACROSS, FieldValue::Number(across));
            row(TOWARD, way(toward));
        }
        FlowZone::Curve {
            rise,
            most,
            turns,
            toward,
        } => {
            row(RISE, FieldValue::Number(rise));
            row(MOST, FieldValue::Number(most));
            row(SHARE, FieldValue::Number(100.0 * turns));
            row(TOWARD, way(toward));
        }
        FlowZone::Filter { linear, square } => {
            row(LINEAR, FieldValue::Number(linear));
            row(SQUARE, FieldValue::Number(square));
        }
        FlowZone::Fan { rise, toward } => {
            row(RISE, FieldValue::Number(rise));
            row(TOWARD, way(toward));
        }
        FlowZone::Rotor {
            turns,
            positions,
            blades,
        } => {
            row(TURNS, FieldValue::Number(turns));
            let count = |value: u32, max: u32| FieldValue::Integer {
                value: value.into(),
                min: 1,
                max: max.into(),
            };
            row(POSITIONS, count(positions, FlowZone::POSITIONS));
            if positions > 1 {
                row(BLADES, count(blades, FlowZone::BLADES));
            }
        }
        FlowZone::Heater(heat) => row(HEAT, FieldValue::Number(heat)),
    }
}

/// Puts `value` of row `key` into `zone`.
pub(super) fn set(zone: &mut FlowZone, key: &str, value: FieldValue) {
    if let (DOES, FieldValue::Choice { selected, .. }) = (key, value) {
        if selected != zone.index() {
            *zone = FlowZone::of_index(selected);
        }
        return;
    }
    match (zone, key, value) {
        (
            FlowZone::Fan { toward, .. }
            | FlowZone::Plate { toward, .. }
            | FlowZone::Honeycomb { toward, .. }
            | FlowZone::Curve { toward, .. },
            TOWARD,
            FieldValue::Choice { selected, .. },
        ) => {
            *toward = Toward::ALL.get(selected).copied().unwrap_or(*toward);
        }
        (
            FlowZone::Rotor {
                positions, blades, ..
            },
            key,
            FieldValue::Integer { value, .. },
        ) => {
            let (own, most) = match key {
                POSITIONS => (positions, FlowZone::POSITIONS),
                BLADES => (blades, FlowZone::BLADES),
                _ => return,
            };
            if let Some(v) = u32::try_from(value).ok().filter(|v| (1..=most).contains(v)) {
                *own = v;
            }
        }
        (own, key, FieldValue::Number(v)) if v.is_finite() => match (own, key) {
            (FlowZone::Filter { linear, .. }, LINEAR) if v >= 0.0 => *linear = v,
            (FlowZone::Filter { square, .. }, SQUARE) if v >= 0.0 => *square = v,
            (FlowZone::Honeycomb { linear, .. }, LINEAR) if v >= 0.0 => *linear = v,
            (FlowZone::Honeycomb { square, .. }, SQUARE) if v >= 0.0 => *square = v,
            (FlowZone::Honeycomb { across, .. }, ACROSS) if v >= 1.0 => *across = v,
            (FlowZone::Bed { grain, .. }, GRAIN) if v >= 0.0 => *grain = v,
            (FlowZone::Bed { open, .. }, OPEN) if v > 0.0 && v < 100.0 => *open = v / 100.0,
            (FlowZone::Plate { open, .. }, OPEN) => {
                let [least, most] = FlowZone::PLATE_OPEN;
                if (least..=most).contains(&(v / 100.0)) || v == 100.0 {
                    *open = v / 100.0;
                }
            }
            (FlowZone::Curve { rise, .. }, RISE) if v >= 0.0 => *rise = v,
            (FlowZone::Curve { most, .. }, MOST) if v >= 0.0 => *most = v,
            (FlowZone::Curve { turns, .. }, SHARE) if v > 0.0 => *turns = v / 100.0,
            (FlowZone::Fan { rise, .. }, RISE) => *rise = v,
            (FlowZone::Rotor { turns, .. }, TURNS) => *turns = v,
            (FlowZone::Heater(heat), HEAT) => *heat = v,
            _ => {}
        },
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The blades are asked for once there is more than one position.
    #[test]
    fn positions_ask_for_the_blades() {
        let mut zone = FlowZone::of_index(2);
        let typed = |value| FieldValue::Integer {
            value,
            min: 1,
            max: 200,
        };
        set(&mut zone, POSITIONS, typed(4));
        set(&mut zone, BLADES, typed(7));
        set(&mut zone, POSITIONS, typed(99));
        let mut now = Vec::new();
        rows(zone, &mut now);
        assert_eq!(now.len(), 4);
        let FlowZone::Rotor {
            positions, blades, ..
        } = zone
        else {
            panic!("{zone:?}");
        };
        assert_eq!((positions, blades), (4, 7));
    }

    #[test]
    fn a_row_shows_what_was_typed_into_it() {
        for i in 0..FlowZone::KEYS.len() {
            let mut before = Vec::new();
            rows(FlowZone::of_index(i), &mut before);
            assert!(before.len() > 1);
            for f in before {
                let typed = match f.value {
                    FieldValue::Number(_) => FieldValue::Number(12.0),
                    FieldValue::Choice { options, .. } => FieldValue::Choice {
                        options,
                        selected: 2,
                    },
                    FieldValue::Integer { min, max, .. } => {
                        FieldValue::Integer { value: 6, min, max }
                    }
                    other => panic!("{other:?}"),
                };
                let mut zone = FlowZone::of_index(i);
                set(&mut zone, f.key, typed);
                let mut now = Vec::new();
                rows(zone, &mut now);
                let own = now.iter().find(|r| r.key == f.key).map(|r| r.value);
                assert_eq!(own, Some(typed), "{}", f.key);
            }
        }
    }
}
