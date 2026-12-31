// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of what stands at the openings and walls of a flow
//! (docs/design/flow-case.md): which value stands in which row, for making
//! and for editing. The dialog itself is that of the other loads
//! (analysis_supports.rs).

use super::flow_zone_values as zone;
use crate::analysis::{Amount, FlowZone, Load, Support};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_state::face_of;
use crate::analysis_symbols::axis_of;
use crate::build::Shape;
use crate::command::{Field, FieldValue};
use crate::units::Quantity;
use kangal_analysis::flow::passage;

/// By what the amount is given as.
const AMOUNT: [&str; 3] = [
    "f_ana_inlet_speed",
    "f_ana_inlet_volume",
    "f_ana_inlet_mass",
];
const AMOUNT_AS: &str = "f_ana_inlet_as";
const DEGREES: &str = "f_ana_inlet_degrees";
/// The part of what enters that is the substance the flow carries.
const SHARE: &str = "f_ana_inlet_share";
const STIR: &str = "f_ana_inlet_stir";
const SWIRL: &str = "f_ana_inlet_swirl";
const LOSS: &str = "f_ana_open_loss";
const EVEN: &str = "f_ana_open_even";
/// The stir of what enters without a typed one, %.
const USUAL_STIR: f64 = 5.0;
const PRESSURE: &str = "f_ana_open_pressure";
const TURNS: &str = "f_ana_wall_turns";
const SLIDES: [&str; 3] = ["f_ana_slide_x", "f_ana_slide_y", "f_ana_slide_z"];
const ROUGHNESS: &str = "f_ana_wall_roughness";
const SLIPS: &str = "f_ana_wall_slips";
/// Straight pieces of a circle while a face is only looked at.
const COARSE: usize = 24;

fn number(key: &'static str, value: f64) -> Field {
    Field {
        key,
        value: FieldValue::Number(value),
    }
}

/// What the number in row `key` measures.
pub(super) fn quantity_of(key: &str) -> Option<Quantity> {
    Some(match key {
        DEGREES => Quantity::Temperature,
        TURNS => Quantity::AngularVelocity,
        key => return zone::quantity_of(key),
    })
}

/// The rows of `l`; none when it is no load of a flow.
pub(super) fn rows(l: Load, out: &mut Vec<Field>) {
    match l {
        Load::Inlet {
            amount,
            temperature,
            share,
            stir,
            swirl,
        } => {
            let (options, selected) = (Amount::KEYS, amount.index());
            out.push(number(AMOUNT[selected], amount.value()));
            out.push(Field {
                key: AMOUNT_AS,
                value: FieldValue::Choice { options, selected },
            });
            out.push(number(DEGREES, temperature + ZERO_CELSIUS));
            out.push(number(SHARE, share));
            // What is drawn out brings nothing with it.
            if amount.value() > 0.0 {
                let percent = stir.map_or(USUAL_STIR, |s| 100.0 * s);
                out.push(number(STIR, percent));
                out.push(number(SWIRL, swirl));
            }
        }
        Load::OpenEnd {
            pressure,
            temperature,
            share,
            loss,
            even,
        } => {
            out.push(number(PRESSURE, pressure));
            out.push(Field {
                key: EVEN,
                value: FieldValue::Bool(even),
            });
            if !even {
                out.push(number(LOSS, loss));
            }
            out.push(number(DEGREES, temperature + ZERO_CELSIUS));
            out.push(number(SHARE, share));
        }
        Load::MovingWall {
            slides,
            turns,
            roughness,
            slips,
        } => {
            out.push(Field {
                key: SLIPS,
                value: FieldValue::Bool(slips),
            });
            if slips {
                return;
            }
            out.push(number(TURNS, turns));
            out.extend(
                SLIDES
                    .into_iter()
                    .zip(slides)
                    .map(|(key, v)| number(key, v)),
            );
            out.push(Field {
                key: ROUGHNESS,
                value: FieldValue::Length(roughness),
            });
        }
        Load::Zone(z) => zone::rows(z, out),
        _ => {}
    }
}

/// Puts `value` of row `key` into `l`; false when it is no load of a flow.
pub(super) fn set(l: &mut Load, key: &str, value: FieldValue) -> bool {
    let typed = match value {
        FieldValue::Number(v) | FieldValue::Length(v) if v.is_finite() => Some(v),
        _ => None,
    };
    match l {
        Load::Inlet {
            amount,
            temperature,
            share,
            stir,
            swirl,
        } => {
            if let (AMOUNT_AS, FieldValue::Choice { selected, .. }) = (key, value) {
                *amount = Amount::of_index(selected, amount.value());
            } else if key == AMOUNT[amount.index()] {
                *amount = Amount::of_index(amount.index(), typed.unwrap_or(amount.value()));
            } else if key == STIR {
                let part = typed.map(|v| v / 100.0);
                *stir = part.filter(|p| *p > 0.0 && *p <= Load::MOST_STIR).or(*stir);
            } else if key == SWIRL {
                let own = typed.filter(|v| v.abs() <= Load::MOST_SWIRL);
                *swirl = own.unwrap_or(*swirl);
            } else {
                set_entering(temperature, share, key, typed);
            }
        }
        Load::OpenEnd {
            pressure,
            temperature,
            share,
            loss,
            even,
        } => {
            if let (EVEN, FieldValue::Bool(on)) = (key, value) {
                *even = on;
            } else if key == LOSS {
                *loss = typed.filter(|v| *v >= 0.0).unwrap_or(*loss);
            } else if key == PRESSURE {
                *pressure = typed.unwrap_or(*pressure);
            } else {
                set_entering(temperature, share, key, typed);
            }
        }
        Load::MovingWall {
            slides,
            turns,
            roughness,
            slips,
        } => {
            if let (SLIPS, FieldValue::Bool(on)) = (key, value) {
                *slips = on;
            }
            let Some(v) = typed else { return true };
            match key {
                TURNS => *turns = v,
                ROUGHNESS if v >= 0.0 => *roughness = v,
                key => {
                    if let Some(i) = SLIDES.iter().position(|k| *k == key) {
                        slides[i] = v;
                    }
                }
            }
        }
        Load::Zone(z) => zone::set(z, key, value),
        _ => return false,
    }
    true
}

/// How warm it enters, and the part of it that is the substance.
fn set_entering(celsius: &mut f64, share: &mut f64, key: &str, typed: Option<f64>) {
    if let Some(part) = typed.filter(|v| key == SHARE && (0.0..=1.0).contains(v)) {
        *share = part;
    }
    if let Some(kelvin) = typed.filter(|v| key == DEGREES && *v > 0.0) {
        *celsius = kelvin - ZERO_CELSIUS;
    }
}

/// Why `l` cannot stand on the faces chosen: a text key.
pub(super) fn problem(l: Load, solid: &Shape, supports: &[Support]) -> Option<&'static str> {
    let mut faces = supports.iter().filter_map(|s| face_of(solid, s));
    match l {
        // A flat face without a hole is the end of a body of fluid.
        Load::Inlet { .. } | Load::OpenEnd { .. } => {
            let flat = |f: usize| solid.solid.faces[f].plane().is_some();
            let ends = |f: usize| flat(f) || passage(&solid.solid, f, 0, COARSE).is_ok();
            (!faces.all(ends)).then_some("err_ana_no_opening")
        }
        Load::MovingWall { slips: true, .. } => {
            let flat = |f: usize| solid.solid.faces[f].plane().is_some();
            (!faces.all(flat)).then_some("err_ana_mirror_not_flat")
        }
        Load::MovingWall { turns, slides, .. } if turns != 0.0 => {
            if slides != [0.0; 3] {
                return Some("err_ana_turns_or_slides");
            }
            let round = faces.any(|f| axis_of(solid, f).is_some());
            (!round && !supports.is_empty()).then_some("err_ana_no_axis")
        }
        // Told by any face of the body that is round.
        Load::Zone(FlowZone::Rotor { .. }) => {
            let mut all = 0..solid.solid.faces.len();
            let round = all.any(|f| axis_of(solid, f).is_some());
            (!round && !supports.is_empty()).then_some("err_ana_no_axis")
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_shows_what_was_typed_into_it() {
        let inlet = |i| Load::Inlet {
            amount: Amount::of_index(i, 1.0),
            temperature: 20.0,
            share: 0.0,
            stir: None,
            swirl: 0.0,
        };
        let all = [
            inlet(0),
            inlet(1),
            inlet(2),
            Load::OpenEnd {
                pressure: 0.0,
                temperature: 20.0,
                share: 0.0,
                loss: 0.0,
                even: false,
            },
            Load::MovingWall {
                slides: [0.0; 3],
                turns: 0.0,
                roughness: 0.0,
                slips: false,
            },
        ];
        for load in all {
            let mut before = Vec::new();
            rows(load, &mut before);
            for f in before {
                let typed = match f.value {
                    FieldValue::Number(_) if f.key == SHARE => FieldValue::Number(0.5),
                    FieldValue::Number(_) if [STIR, SWIRL].contains(&f.key) => {
                        FieldValue::Number(25.0)
                    }
                    FieldValue::Number(_) => FieldValue::Number(300.0),
                    FieldValue::Length(_) => FieldValue::Length(0.5),
                    FieldValue::Bool(b) => FieldValue::Bool(!b),
                    FieldValue::Choice { options, .. } => FieldValue::Choice {
                        options,
                        selected: 2,
                    },
                    other => panic!("{other:?}"),
                };
                let mut changed = load;
                assert!(set(&mut changed, f.key, typed));
                let mut now = Vec::new();
                rows(changed, &mut now);
                let own = now.iter().find(|r| r.key == f.key).map(|r| r.value);
                assert_eq!(own, Some(typed), "{load:?} {}", f.key);
            }
        }
        assert!(!set(
            &mut Load::Pressure(1.0),
            PRESSURE,
            FieldValue::Number(2.0)
        ));
    }
}
