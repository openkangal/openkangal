// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Connection for the values of a behaviour
//! (docs/design/analysis-bodies.md, "Connections"): shown, taken back, and
//! refused when they cannot be used.

use super::*;

impl ConnectionSetup {
    /// The diameters of shank and head: given, found, or usual; 0 when the
    /// shank is not known.
    fn sizes(&self, b: BoltValues) -> [f64; 2] {
        let shank = b.diameter.or(self.found_diameter).unwrap_or(0.0);
        let head = b.head.or(self.found_head);
        [shank, head.unwrap_or(shank * USUAL_HEAD)]
    }

    /// The rows of the values the behaviour has.
    pub(super) fn value_rows(&self, out: &mut Vec<Field>) {
        if let Behaviour::Bolt(b) = self.behaviour {
            out.push(Field {
                key: PRELOAD,
                value: FieldValue::Number(b.preload.unwrap_or(0.0)),
            });
            out.extend(self.tightening.rows(&b));
        }
        let mut number = |key, v: f64| {
            out.push(Field {
                key,
                value: FieldValue::Number(v),
            });
        };
        match self.behaviour {
            Behaviour::Friction(mu) => {
                number(FRICTION, mu);
                number(MOST_FRICTION, self.most_friction);
            }
            Behaviour::Bolt(b) => {
                let [diameter, head] = self.sizes(b);
                for (key, size) in [(DIAMETER, diameter), (HEAD, head)] {
                    out.push(Field {
                        key,
                        value: FieldValue::Length(size),
                    });
                }
            }
            Behaviour::Spring(s) => {
                (STIFFNESS.iter().zip(s.stiffness)).for_each(|(k, v)| number(*k, v));
                (TURNING.iter().zip(s.turning)).for_each(|(k, v)| number(*k, v));
            }
            _ => {}
        }
        out.extend(joining_values::rows(&self.behaviour));
    }

    pub(super) fn set_number(&mut self, key: &str, v: f64) {
        match &mut self.behaviour {
            Behaviour::Friction(mu) if key == FRICTION => *mu = v,
            Behaviour::Bolt(b) if key == PRELOAD => b.preload = (v != 0.0).then_some(v),
            Behaviour::Bolt(b) if key == DIAMETER => b.diameter = (v != 0.0).then_some(v),
            Behaviour::Bolt(b) if key == HEAD => b.head = (v != 0.0).then_some(v),
            Behaviour::Spring(s) => {
                if let Some(i) = STIFFNESS.iter().position(|k| *k == key) {
                    s.stiffness[i] = v;
                } else if let Some(i) = TURNING.iter().position(|k| *k == key) {
                    s.turning[i] = v;
                }
            }
            _ => {}
        }
        match (key, &mut self.heat) {
            (CONDUCTANCE, HeatPass::Conductance(own)) | (ROUGHNESS, HeatPass::Air(own)) => {
                *own = v.max(0.0);
            }
            (_, HeatPass::Radiation { emissivity, .. }) => {
                if let Some(i) = EMISSIVITIES.iter().position(|k| *k == key) {
                    emissivity[i] = v;
                }
            }
            (key, heat) => super::faces::set_joint(heat, key, v),
        }
        match (key, &mut self.start) {
            (START_GAP, Start::Gap(gap)) => *gap = v,
            (MOST_FRICTION, _) => self.most_friction = v.max(0.0),
            (super::faces::RESISTANCE, _) => self.resistance = v.max(0.0),
            (REACH, _) => self.reach = v.max(0.0),
            _ => {}
        }
    }

    /// Why the values cannot be used.
    pub(super) fn bad_value(&self) -> Option<&'static str> {
        if let Some(why) = joining_values::bad(&self.behaviour) {
            return Some(why);
        }
        if let Some(why) = self.bad_wear() {
            return Some(why);
        }
        if !self.heat.is_usable() {
            return Some(match self.heat {
                HeatPass::Filled { .. } | HeatPass::Pressed(_) => "err_ana_joint_values",
                _ => "err_ana_emissivity",
            });
        }
        match self.behaviour {
            Behaviour::Friction(mu) if mu < 0.0 => Some("err_ana_negative"),
            Behaviour::Bolt(b) => {
                let [shank, head] = self.sizes(b);
                match () {
                    _ if b.preload.is_some_and(|p| p < 0.0) => Some("err_ana_negative"),
                    _ if shank <= 0.0 => Some("err_ana_bolt_diameter"),
                    _ if head <= shank => Some("err_ana_bolt_head"),
                    _ => None,
                }
            }
            Behaviour::Spring(s) => {
                let mut all = s.stiffness.iter().chain(&s.turning);
                if all.clone().any(|v| *v < 0.0) {
                    return Some("err_ana_negative");
                }
                all.all(|v| *v == 0.0).then_some("err_ana_spring_none")
            }
            _ => None,
        }
    }
}
