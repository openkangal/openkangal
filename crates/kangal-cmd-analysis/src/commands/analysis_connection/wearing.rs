// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Connection for what its sides lose by rubbing and for a pressure
//! that enters between them (docs/design/nonlinear-case.md, "Wear, and a pressure that
//! enters"). Only studies that follow the way of the loads use them, so they
//! are shown when the analysis has one.

use super::*;
use crate::analysis::StudyKind;

const WEAR: [&str; 2] = ["f_ana_wear_first", "f_ana_wear_second"];
const REPEATS: &str = "f_ana_wear_repeats";
const ENTERS: &str = "f_ana_pressure_enters";
const FACTOR: &str = "f_ana_pressure_factor";

/// Is `key` one of these rows?
pub(super) fn has(key: &str) -> bool {
    WEAR.contains(&key) || [REPEATS, ENTERS, FACTOR].contains(&key)
}

/// Is there a study that uses them?
pub(super) fn used(a: &Analysis) -> bool {
    let follows = |s: &Study| matches!(s.kind, StudyKind::Nonlinear(_));
    a.studies.iter().any(follows)
}

impl ConnectionSetup {
    pub(super) fn wear_rows(&self, out: &mut Vec<Field>) {
        if !self.of_way {
            return;
        }
        let mut number = |key, v| {
            out.push(Field {
                key,
                value: FieldValue::Number(v),
            });
        };
        if self.behaviour.rubs() {
            let own = self.wear.unwrap_or(Wearing::NONE);
            (WEAR.iter().zip(own.sides)).for_each(|(key, v)| number(*key, v));
            if own.sides.iter().any(|v| *v > 0.0) {
                number(REPEATS, own.repeats);
            }
        }
        if self.behaviour.lets_in() {
            out.push(Field {
                key: ENTERS,
                value: FieldValue::Bool(self.enters.is_some()),
            });
            if let Some(factor) = self.enters {
                out.push(Field {
                    key: FACTOR,
                    value: FieldValue::Number(factor),
                });
            }
        }
    }

    pub(super) fn set_wear(&mut self, key: &str, value: &FieldValue) -> bool {
        match value {
            FieldValue::Bool(on) if key == ENTERS => {
                self.enters = on.then(|| self.enters.unwrap_or(1.0));
                true
            }
            FieldValue::Number(v) if key == FACTOR => {
                self.enters = Some(*v);
                true
            }
            FieldValue::Number(v) => {
                let own = self.wear.get_or_insert(Wearing::NONE);
                if key == REPEATS {
                    own.repeats = *v;
                    return true;
                }
                let side = WEAR.iter().position(|k| *k == key);
                side.inspect(|i| own.sides[*i] = *v).is_some()
            }
            _ => false,
        }
    }

    /// Why they cannot be used.
    pub(super) fn bad_wear(&self) -> Option<&'static str> {
        let worn = self.wear.filter(|_| self.behaviour.rubs());
        if worn.is_some_and(|w| w.sides.iter().any(|v| *v < 0.0)) {
            return Some("err_ana_negative");
        }
        if worn.is_some_and(|w| w != Wearing::NONE && w.repeats <= 0.0) {
            return Some("err_ana_wear_repeats");
        }
        let factor = self.enters.filter(|_| self.behaviour.lets_in());
        (factor.is_some_and(|f| f <= 0.0)).then_some("err_ana_pressure_factor")
    }

    pub(super) fn put_wear(&self, c: &mut Connection) {
        let wears = |w: &Wearing| w.is_usable() && self.behaviour.rubs();
        c.wear = self.wear.filter(wears);
        c.enters = self.enters.filter(|_| self.behaviour.lets_in());
    }
}
