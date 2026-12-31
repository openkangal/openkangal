// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a value that differs from place to place
//! (docs/design/values-by-place.md, "In the window"): a formula of the place or
//! a table of points, and from where the places are counted.

use super::analysis_typed_rows::{typed, written};
use super::analysis_values::{choice, lengths, numbers, put, row, FORCE, MOMENT, POINT};
use super::point_rows::{axes_rows, set_axes};
use crate::analysis::{Load, OffPoints, Spreading, Varies, VariesBy, MOST_POINTS};
use crate::command::{Field, FieldValue};
use crate::units::Quantity;

const VARIES: &str = "f_ana_varies";
const WAYS: &[&str] = &["ana_varies_not", "ana_varies_formula", "ana_varies_points"];
const FORMULA: &str = "f_ana_varies_formula";
const PROBLEM: &str = "f_ana_varies_problem";
const TABLE: &str = "f_ana_varies_table";
const BETWEEN: &str = "f_ana_varies_between";
const BEYOND: &str = "f_ana_varies_beyond";
const FROM: &str = "f_ana_varies_from";
const SUMS: &str = "f_ana_varies_sums";
/// How many times the values act: the number of the load then.
pub(super) const TIMES: &str = "f_ana_varies_times";
/// Why it cannot be computed with.
pub(super) const BAD: &str = "err_ana_varies";

/// Is row `key` the value of a load that the formula or the table has instead?
pub(super) fn stands_for(key: &str) -> bool {
    key.starts_with("f_ana_pressure") || matches!(key, "f_ana_heat_flux" | "f_ana_film")
}

/// How many times the values of `l` act; `None` where they are added to it.
pub(super) fn times(l: &Load) -> Option<f64> {
    match l {
        Load::Pressure(v) | Load::HeatFlux(v) | Load::Convection { film: v, .. } => Some(*v),
        _ => None,
    }
}

/// `l` acts so many times.
pub(super) fn set_times(l: &mut Load, times: f64) {
    match l {
        Load::Pressure(v) | Load::HeatFlux(v) if times.is_finite() => *v = times,
        Load::Convection { film, .. } if times.is_finite() && times >= 0.0 => *film = times,
        _ => {}
    }
}

/// The number of `l` is no longer its value everywhere: its values act once, and
/// are added to 0 degrees Celsius.
pub(super) fn begin(l: &mut Load) {
    match l {
        Load::FixedTemperature(t) => *t = 0.0,
        l => set_times(l, 1.0),
    }
}

pub(super) struct PlaceRows {
    own: Option<Varies>,
    /// What its values measure.
    quantity: Quantity,
}

impl PlaceRows {
    pub(super) fn of(own: Option<&Varies>, quantity: Quantity) -> PlaceRows {
        PlaceRows {
            own: own.cloned(),
            quantity,
        }
    }

    /// Its values measure `quantity` from now on.
    pub(super) fn measure(&mut self, quantity: Quantity) {
        self.quantity = quantity;
    }

    pub(super) fn own(&self) -> Option<&Varies> {
        self.own.as_ref()
    }

    /// Can what it says be computed with?
    pub(super) fn fits(&self) -> bool {
        match self.own.as_ref().map(|v| &v.by) {
            None => true,
            Some(VariesBy::Points { rows, .. }) => !rows.is_empty(),
            Some(VariesBy::Formula(_)) => self.problem().is_none(),
        }
    }

    fn problem(&self) -> Option<String> {
        self.own.as_ref()?.problem(self.quantity)
    }

    pub(super) fn push_rows(&self, out: &mut Vec<Field>) {
        let way = match self.own.as_ref().map(|v| &v.by) {
            None => 0,
            Some(VariesBy::Formula(_)) => 1,
            Some(VariesBy::Points { .. }) => 2,
        };
        out.push(choice(VARIES, WAYS, way));
        let Some(own) = &self.own else { return };
        match &own.by {
            VariesBy::Formula(_) => {
                out.push(row(FORMULA, FieldValue::Edit));
                if self.problem().is_some() {
                    out.push(row(PROBLEM, FieldValue::Text));
                }
            }
            VariesBy::Points {
                between, beyond, ..
            } => {
                out.push(row(TABLE, FieldValue::Edit));
                out.push(choice(BETWEEN, Spreading::KEYS, between.index()));
                out.push(choice(BEYOND, OffPoints::KEYS, beyond.index()));
            }
        }
        axes_rows(own.axes, out);
        out.push(row(FROM, FieldValue::Bool(own.at.is_some())));
        if let Some(at) = own.at {
            lengths(POINT, at, out);
        }
        // Only a pressure comes to a force.
        if self.quantity == Quantity::Pressure {
            out.push(row(SUMS, FieldValue::Bool(own.sums.is_some())));
            if let Some([a, b, c, d, e, f]) = own.sums {
                numbers(FORCE, [a, b, c], out);
                numbers(MOMENT, [d, e, f], out);
            }
        }
    }

    /// Takes a row; false: it is none of these.
    pub(super) fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        if let (VARIES, FieldValue::Choice { selected, .. }) = (key, value) {
            self.choose(*selected);
            return true;
        }
        let Some(own) = &mut self.own else {
            return false;
        };
        match (key, value) {
            (BETWEEN, FieldValue::Choice { selected, .. }) => {
                if let VariesBy::Points { between, .. } = &mut own.by {
                    *between = Spreading::ALL.get(*selected).copied().unwrap_or(*between);
                }
            }
            (BEYOND, FieldValue::Choice { selected, .. }) => {
                if let VariesBy::Points { beyond, .. } = &mut own.by {
                    *beyond = OffPoints::ALL.get(*selected).copied().unwrap_or(*beyond);
                }
            }
            (FROM, FieldValue::Bool(on)) => own.at = on.then_some(own.at.unwrap_or_default()),
            (SUMS, FieldValue::Bool(on)) => {
                own.sums = on.then_some(own.sums.unwrap_or_default());
            }
            (key, value) => {
                if let Some(at) = &mut own.at {
                    if put(POINT, key, *value, at) {
                        return true;
                    }
                }
                if let Some(sums) = &mut own.sums {
                    let [a, b, c, d, e, f] = *sums;
                    let (mut force, mut moment) = ([a, b, c], [d, e, f]);
                    if put(FORCE, key, *value, &mut force) || put(MOMENT, key, *value, &mut moment)
                    {
                        let ([a, b, c], [d, e, f]) = (force, moment);
                        *sums = [a, b, c, d, e, f];
                        return true;
                    }
                }
                return set_axes(&mut own.axes, key, *value);
            }
        }
        true
    }

    fn choose(&mut self, way: usize) {
        let by = match (way, self.own.as_ref().map(|v| &v.by)) {
            (0, _) => {
                self.own = None;
                return;
            }
            (1, Some(VariesBy::Formula(_))) | (2, Some(VariesBy::Points { .. })) => return,
            (1, _) => VariesBy::Formula(match self.quantity {
                Quantity::Pressure => "1 MPa".into(),
                Quantity::TemperatureDifference => "20 K".into(),
                _ => "1".into(),
            }),
            _ => VariesBy::Points {
                rows: Vec::new(),
                between: Spreading::default(),
                beyond: OffPoints::default(),
            },
        };
        match &mut self.own {
            Some(own) => own.by = by,
            None => self.own = Some(Varies::new(by)),
        }
    }

    pub(super) fn text(&self, key: &str) -> Option<String> {
        match (key, self.own.as_ref().map(|v| &v.by)) {
            (FORMULA, Some(VariesBy::Formula(text))) => Some(text.clone()),
            (PROBLEM, _) => self.problem(),
            (TABLE, Some(VariesBy::Points { rows, .. })) => {
                let rows: Vec<Vec<f64>> = rows.iter().map(|r| r.to_vec()).collect();
                Some(written(&rows))
            }
            _ => None,
        }
    }

    /// The user typed `text` into row `key`, which may be another's.
    pub(super) fn set_text(&mut self, key: &str, text: &str) -> Result<(), &'static str> {
        match (key, self.own.as_mut().map(|v| &mut v.by)) {
            // A fault in it is told in a row of its own.
            (FORMULA, Some(VariesBy::Formula(own))) => *own = text.trim().to_owned(),
            (TABLE, Some(VariesBy::Points { rows, .. })) => {
                let next = typed(text, 4)?;
                if next.len() > MOST_POINTS {
                    return Err(BAD);
                }
                *rows = next.iter().map(|r| [r[0], r[1], r[2], r[3]]).collect();
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choose(key: &str, own: &mut PlaceRows, selected: usize) {
        let options = WAYS;
        assert!(own.set(key, &FieldValue::Choice { options, selected }));
    }

    #[test]
    fn a_formula_is_told_what_is_wrong_with_it() {
        let mut own = PlaceRows::of(None, Quantity::Pressure);
        assert!(own.fits() && !own.set(FROM, &FieldValue::Bool(true)));
        choose(VARIES, &mut own, 1);
        assert!(own.fits(), "it begins with one that can be computed");
        own.set_text(FORMULA, "2 MPa * z / 10").unwrap();
        assert!(!own.fits() && own.text(PROBLEM).is_some());
        own.set_text(FORMULA, "2 MPa * z / 10 mm").unwrap();
        assert!(own.fits() && own.text(PROBLEM).is_none());
        assert!(own.set(FROM, &FieldValue::Bool(true)));
        assert!(own.set(POINT[2], &FieldValue::Length(4.0)));
        assert_eq!(own.own().unwrap().at, Some([0.0, 0.0, 4.0]));
        assert!(own.set(SUMS, &FieldValue::Bool(true)));
        assert!(own.set(MOMENT[0], &FieldValue::Number(3.0)));
        let sums = own.own().unwrap().sums;
        assert_eq!(sums, Some([0.0, 0.0, 0.0, 3.0, 0.0, 0.0]));
    }

    #[test]
    fn a_table_is_pasted() {
        let mut own = PlaceRows::of(None, Quantity::Real);
        choose(VARIES, &mut own, 2);
        assert!(!own.fits(), "it has no rows yet");
        own.set_text(TABLE, "0\t0\t0\t1\n10\t0\t0\t2\n").unwrap();
        assert!(own.fits());
        assert_eq!(own.text(TABLE).unwrap(), "0 0 0 1; 10 0 0 2");
        assert!(own.set_text(TABLE, "1 2 3").is_err());
        choose(BETWEEN, &mut own, 3);
        let VariesBy::Points { between, .. } = own.own().unwrap().by else {
            panic!("a table");
        };
        assert_eq!(between, Spreading::Nearest);
        let mut out = Vec::new();
        own.push_rows(&mut out);
        assert!(out.iter().all(|f| f.key != SUMS), "it is no pressure");
    }
}
