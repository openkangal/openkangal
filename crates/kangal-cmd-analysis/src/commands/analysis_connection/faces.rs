// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Connection for sides that lie on each other
//! (docs/design/analysis-bodies.md, "Connections"): the start, the reach,
//! the elements and the heat between them.

use super::*;

pub(super) const RESISTANCE: &str = "f_ana_contact_resistance";
pub(super) const AIR: &str = "f_ana_gap_air";
const THICK: &str = "f_ana_filled_thick";
const CONDUCTS: &str = "f_ana_filled_conducts";
pub(super) const PRESSING: &str = "f_ana_pressed_pressure";
pub(super) const HARDNESS: &str = "f_ana_pressed_hardness";
const ROUGH: [&str; 2] = ["f_ana_pressed_rough_first", "f_ana_pressed_rough_second"];
const SLOPE: &str = "f_ana_pressed_slope";
pub(super) const TIPS_AIR: &str = "f_ana_pressed_air";

/// Puts the number `v` of row `key` into `heat`, when it is one of a filled or a
/// pressed joint.
pub(super) fn set_joint(heat: &mut HeatPass, key: &str, v: f64) {
    match (key, heat) {
        (THICK, HeatPass::Filled { thick, .. }) => *thick = v,
        (CONDUCTS, HeatPass::Filled { conducts, .. }) => *conducts = v,
        (PRESSING, HeatPass::Pressed(p)) => p.pressure = v,
        (HARDNESS, HeatPass::Pressed(p)) => p.hardness = v,
        (SLOPE, HeatPass::Pressed(p)) => p.slope = v,
        (key, HeatPass::Pressed(p)) => {
            if let Some(i) = ROUGH.iter().position(|k| *k == key) {
                p.roughness[i] = v;
            }
        }
        _ => {}
    }
}

impl ConnectionSetup {
    /// Where the sides stand, how far they reach, and how heat passes.
    pub(super) fn contact_rows(&self, out: &mut Vec<Field>) {
        let selected = match self.start {
            Start::Closed => 0,
            Start::AsDrawn => 1,
            Start::Gap(_) => 2,
        };
        out.push(Field {
            key: START,
            value: FieldValue::Choice {
                options: Start::KEYS,
                selected,
            },
        });
        if let Start::Gap(gap) = self.start {
            out.push(Field {
                key: START_GAP,
                value: FieldValue::Length(gap),
            });
        }
        out.push(Field {
            key: REACH,
            value: FieldValue::Length(self.reach),
        });
        out.push(Field {
            key: SAME_SIZE,
            value: FieldValue::Bool(
                self.same_mesh || self.same_size.unwrap_or(self.behaviour.opens()),
            ),
        });
        out.push(Field {
            key: SAME_MESH,
            value: FieldValue::Bool(self.same_mesh),
        });
        if self.of_heat {
            self.heat_rows(out);
        }
        // Air and an empty gap insulate anyway.
        let touches = matches!(self.heat, HeatPass::Perfect | HeatPass::Conductance(_));
        if self.of_current && touches {
            out.push(Field {
                key: RESISTANCE,
                value: FieldValue::Number(self.resistance),
            });
        }
    }

    fn heat_rows(&self, out: &mut Vec<Field>) {
        let mut row = |key, value| out.push(Field { key, value });
        row(
            HEAT,
            FieldValue::Choice {
                options: HeatPass::KEYS,
                selected: self.heat.index(),
            },
        );
        match self.heat {
            HeatPass::Perfect => {}
            HeatPass::Conductance(h) => row(CONDUCTANCE, FieldValue::Number(h)),
            HeatPass::Air(added) => row(ROUGHNESS, FieldValue::Length(added)),
            HeatPass::Radiation { emissivity, air } => {
                for (key, e) in EMISSIVITIES.into_iter().zip(emissivity) {
                    row(key, FieldValue::Number(e));
                }
                row(AIR, FieldValue::Bool(air));
            }
            HeatPass::Filled { thick, conducts } => {
                row(THICK, FieldValue::Length(thick));
                row(CONDUCTS, FieldValue::Number(conducts));
            }
            HeatPass::Pressed(p) => {
                row(PRESSING, FieldValue::Number(p.pressure));
                row(HARDNESS, FieldValue::Number(p.hardness));
                for (key, rough) in ROUGH.into_iter().zip(p.roughness) {
                    row(key, FieldValue::Length(rough));
                }
                row(SLOPE, FieldValue::Number(p.slope));
                row(TIPS_AIR, FieldValue::Bool(p.air));
            }
        }
    }
}
