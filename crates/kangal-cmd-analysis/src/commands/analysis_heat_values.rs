// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the loads of a study of heat (docs/design/heat.md): which
//! value stands in which row, for making and for editing. The dialog itself
//! is that of the other loads (analysis_supports.rs). Temperatures are held
//! in °C and shown on the absolute scale of the dialog's quantity.

use super::analysis_values::{choice, direction, direction_index, lengths, put, DIRECTIONS};
use crate::analysis::{Load, Moving, Sees, Support};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::command::{Field, FieldValue};
use crate::units::Quantity;

const DEGREES: &str = "f_ana_degrees";
const AROUND: &str = "f_ana_around";
const FLOW: &str = "f_ana_heat_flow";
const FLUX: &str = "f_ana_heat_flux";
const FLOW_AS: &str = "f_ana_heat_as";
const FILM_FROM: &str = "f_ana_film_from";
const FILM: &str = "f_ana_film";
const UP: &str = "f_ana_up";
const EMISSIVITY: &str = "f_ana_emissivity";
const SEES: &str = "f_ana_sees";
const SOURCE: &str = "f_ana_heat_made";
const FRICTION: &str = "f_ana_heat_rubbed";
const VOLTS: &str = "f_ana_volts";
const AMPS: &str = "f_ana_amps";
const AMPS_AS: &str = "f_ana_amps_as";
const POWER: &str = "f_ana_spot_power";
const RADIUS: &str = "f_ana_spot_radius";
const SPEED: &str = "f_ana_spot_speed";
const BEGINS: &str = "f_ana_spot_begins";
const FROM: [&str; 3] = [
    "f_ana_spot_from_x",
    "f_ana_spot_from_y",
    "f_ana_spot_from_z",
];
const TO: [&str; 3] = ["f_ana_spot_to_x", "f_ana_spot_to_y", "f_ana_spot_to_z"];

const FLOW_WAYS: &[&str] = &["ana_as_flow", "ana_as_flux"];
const FILM_WAYS: &[&str] = &["ana_film_given", "ana_film_still_air"];
const AMPS_WAYS: &[&str] = &["ana_amps_one_voltage", "ana_amps_even"];

/// Which value of a convection its table over time is for.
pub(super) const TABLE_OF: &str = "f_ana_table_of";
pub(super) const TABLE_OF_WAYS: &[&str] = &["f_ana_around", "f_ana_film"];

/// The film a convection goes back to: still air on an upright wall.
const USUAL_FILM: f64 = 10.0;

fn number(key: &'static str, value: f64) -> Field {
    Field {
        key,
        value: FieldValue::Number(value),
    }
}

fn degrees(key: &'static str, celsius: f64) -> Field {
    number(key, celsius + ZERO_CELSIUS)
}

/// What the number in row `key` measures.
pub(super) fn quantity_of(key: &str) -> Option<Quantity> {
    Some(match key {
        DEGREES | AROUND => Quantity::Temperature,
        FLOW | SOURCE | FRICTION | POWER => Quantity::Power,
        FLUX => Quantity::HeatFlux,
        FILM => Quantity::HeatTransfer,
        SPEED => Quantity::Velocity,
        BEGINS => Quantity::Time,
        _ => return None,
    })
}

/// The rows of `l` on `supports`; none when it is no load of heat.
pub(super) fn rows(l: Load, supports: &[Support], out: &mut Vec<Field>) {
    match l {
        Load::HeatFlow(v) => out.extend([number(FLOW, v), choice(FLOW_AS, FLOW_WAYS, 0)]),
        Load::HeatFlux(v) => out.extend([number(FLUX, v), choice(FLOW_AS, FLOW_WAYS, 1)]),
        Load::FixedTemperature(t) => out.push(degrees(DEGREES, t)),
        Load::Convection { film, around, .. } => out.extend([
            choice(FILM_FROM, FILM_WAYS, 0),
            number(FILM, film),
            degrees(AROUND, around),
        ]),
        Load::StillAir { around, up } => out.extend([
            choice(FILM_FROM, FILM_WAYS, 1),
            choice(UP, DIRECTIONS, direction_index(up)),
            degrees(AROUND, around),
        ]),
        Load::Radiation {
            emissivity,
            around,
            sees,
        } => {
            let own = Sees::ALL.iter().position(|s| *s == sees);
            out.push(number(EMISSIVITY, emissivity));
            out.push(choice(SEES, Sees::KEYS, own.unwrap_or(0)));
            if sees != Sees::Closed {
                out.push(degrees(AROUND, around));
            }
        }
        Load::HeatSource(v) => out.push(number(SOURCE, v)),
        Load::FrictionHeat(v) => out.push(number(FRICTION, v)),
        Load::Voltage(v) => out.push(number(VOLTS, v)),
        Load::Current { amps, one_voltage } => {
            let own = usize::from(!one_voltage);
            out.extend([number(AMPS, amps), choice(AMPS_AS, AMPS_WAYS, own)]);
        }
        Load::MovingHeat(m) => moving_rows(m, supports, out),
        _ => {}
    }
}

fn moving_rows(m: Moving, supports: &[Support], out: &mut Vec<Field>) {
    out.push(number(POWER, m.power));
    out.push(Field {
        key: RADIUS,
        value: FieldValue::Length(m.radius),
    });
    out.extend([number(SPEED, m.speed), number(BEGINS, m.begins)]);
    // The edges say where it goes when there are any.
    if supports.iter().all(|s| s.edge.is_none()) {
        lengths(FROM, m.from, out);
        lengths(TO, m.to, out);
    }
}

/// Puts `value` of row `key` into `l`; false when it is no load of heat.
pub(super) fn set(l: &mut Load, key: &str, value: FieldValue) -> bool {
    if !l.is_heat() {
        return false;
    }
    match value {
        FieldValue::Choice { selected, .. } => choose(l, key, selected),
        FieldValue::Number(v) if v.is_finite() => type_in(l, key, v),
        FieldValue::Length(v) if v.is_finite() => {
            if let Load::MovingHeat(m) = l {
                match key {
                    RADIUS if v > 0.0 => m.radius = v,
                    _ => {
                        let _ =
                            put(FROM, key, value, &mut m.from) || put(TO, key, value, &mut m.to);
                    }
                }
            }
        }
        _ => {}
    }
    true
}

fn choose(l: &mut Load, key: &str, selected: usize) {
    let next = match (key, *l) {
        (FLOW_AS, Load::HeatFlow(v) | Load::HeatFlux(v)) => match selected {
            0 => Load::HeatFlow(v),
            _ => Load::HeatFlux(v),
        },
        (FILM_FROM, Load::StillAir { around, .. }) if selected == 0 => Load::Convection {
            film: USUAL_FILM,
            around,
            film_over_time: false,
        },
        (TABLE_OF, Load::Convection { film, around, .. }) => Load::Convection {
            film,
            around,
            film_over_time: selected == 1,
        },
        (FILM_FROM, Load::Convection { around, .. }) if selected == 1 => Load::StillAir {
            around,
            up: [0.0, 0.0, 1.0],
        },
        (UP, Load::StillAir { around, .. }) if selected < DIRECTIONS.len() => Load::StillAir {
            around,
            up: direction(selected),
        },
        (
            SEES,
            Load::Radiation {
                emissivity,
                around,
                sees,
            },
        ) => Load::Radiation {
            emissivity,
            around,
            sees: Sees::ALL.get(selected).copied().unwrap_or(sees),
        },
        (AMPS_AS, Load::Current { amps, .. }) => Load::Current {
            amps,
            one_voltage: selected == 0,
        },
        _ => return,
    };
    *l = next;
}

fn type_in(l: &mut Load, key: &str, v: f64) {
    let celsius = v - ZERO_CELSIUS;
    let warm = v > 0.0;
    match (l, key) {
        (Load::FixedTemperature(t), DEGREES) if warm => *t = celsius,
        (
            Load::Convection { around, .. }
            | Load::StillAir { around, .. }
            | Load::Radiation { around, .. },
            AROUND,
        ) if warm => *around = celsius,
        (Load::Convection { film, .. }, FILM) if v >= 0.0 => *film = v,
        (Load::Radiation { emissivity, .. }, EMISSIVITY) if (0.0..=1.0).contains(&v) => {
            *emissivity = v;
        }
        (Load::HeatFlow(q), FLOW)
        | (Load::HeatFlux(q), FLUX)
        | (Load::HeatSource(q), SOURCE)
        | (Load::Voltage(q), VOLTS)
        | (Load::Current { amps: q, .. }, AMPS) => *q = v,
        (Load::FrictionHeat(q), FRICTION) if v >= 0.0 => *q = v,
        (Load::MovingHeat(m), POWER) if v >= 0.0 => m.power = v,
        (Load::MovingHeat(m), SPEED) if v > 0.0 => m.speed = v,
        (Load::MovingHeat(m), BEGINS) if v >= 0.0 => m.begins = v,
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picked(options: &'static [&'static str], selected: usize) -> FieldValue {
        FieldValue::Choice { options, selected }
    }

    #[test]
    fn a_convection_takes_its_film_from_still_air_and_back() {
        let mut l = Load::Convection {
            film: 40.0,
            around: 5.0,
            film_over_time: false,
        };
        set(&mut l, FILM_FROM, picked(FILM_WAYS, 1));
        set(&mut l, UP, picked(DIRECTIONS, 1));
        let up = [0.0, 1.0, 0.0];
        assert_eq!(l, Load::StillAir { around: 5.0, up });
        set(&mut l, FILM_FROM, picked(FILM_WAYS, 0));
        let film = USUAL_FILM;
        let back = |film_over_time| Load::Convection {
            film,
            around: 5.0,
            film_over_time,
        };
        assert_eq!(l, back(false));
        set(&mut l, TABLE_OF, picked(TABLE_OF_WAYS, 1));
        assert_eq!(l, back(true));
    }

    #[test]
    fn a_closed_space_has_no_temperature_around() {
        let mut l = Load::Radiation {
            emissivity: 0.5,
            around: 20.0,
            sees: Sees::Surroundings,
        };
        let shown = |l: Load| {
            let mut out = Vec::new();
            rows(l, &[], &mut out);
            out.iter().any(|f| f.key == AROUND)
        };
        assert!(shown(l));
        set(&mut l, SEES, picked(Sees::KEYS, 2));
        assert!(!shown(l));
    }

    #[test]
    fn a_way_is_typed_by_its_ends() {
        let mut l = Load::MovingHeat(Moving::USUAL);
        set(&mut l, TO[0], FieldValue::Length(80.0));
        set(&mut l, SPEED, FieldValue::Number(0.0));
        set(&mut l, POWER, FieldValue::Number(900.0));
        let Load::MovingHeat(m) = l else { panic!() };
        assert_eq!((m.to, m.power), ([80.0, 0.0, 0.0], 900.0));
        assert_eq!(m.speed, Moving::USUAL.speed);
    }
}
