// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cell of a study: one of the library, one of a table, or one fitted to
//! a measured discharge.

use super::place::CellBody;
use super::{failed, why};
use crate::analysis::{FormCell, Item, Load as Kept, Settings};
use kangal_analysis::AnalysisError;
use kangal_battery::fit::{fit, Discharge, Fitted};
use kangal_battery::{library, Cell, Curve, Lag, Map, ZERO};

/// Drawn so much larger or smaller than the cell chosen: it is another one.
const OTHER_SIZE: f64 = 0.08;

pub(super) struct Asked {
    pub cell: Cell,
    pub known: Option<library::Known>,
    pub fitted: Option<Fitted>,
}

impl Asked {
    pub fn of(l: &Item<Kept>, s: &Settings) -> Result<Asked, AnalysisError> {
        let id = s.chosen("cell");
        if let Some(known) = library::known(id) {
            return Ok(Asked {
                cell: known.cell.clone(),
                known: Some(known),
                fitted: None,
            });
        }
        if l.rows.is_empty() {
            return Err(why(format!("{}: its table is empty", l.name)));
        }
        let own = own(&l.name, s);
        if id == "table" {
            return Ok(Asked {
                cell: by_table(own, &l.rows)?,
                known: None,
                fitted: None,
            });
        }
        let points = l.rows.iter().map(|r| [r[0], r[1], r[2]]).collect();
        let measured = Discharge {
            points,
            charge: s.get("measured_from"),
            kelvin: s.get("measured_at"),
        };
        let fitted = fit(&own, &measured).map_err(failed)?;
        Ok(Asked {
            cell: fitted.cell.clone(),
            known: None,
            fitted: Some(fitted),
        })
    }

    /// What is to be said about the cell and the bodies drawn for it.
    pub fn doubts(&self, bodies: &[CellBody]) -> Vec<String> {
        let mut out = Vec::new();
        let Some(known) = &self.known else {
            return out;
        };
        let [d, l] = known.size;
        let volume = std::f64::consts::FRAC_PI_4 * d * d * l;
        let other = |c: &&CellBody| (c.volume / volume - 1.0).abs() > OTHER_SIZE;
        if let Some(c) = bodies.iter().find(other) {
            out.push(format!(
                "{} is drawn with {:.1} cm³, but the cell chosen has {:.1} cm³ ({d} mm by {l} \
                 mm): choose the cell that is drawn, or draw the one chosen.",
                c.name,
                1e-3 * c.volume,
                1e-3 * volume
            ));
        }
        out
    }

    /// The constants a fit found, as rows of a table.
    pub fn constants(&self) -> Option<Vec<Vec<FormCell>>> {
        let f = self.fitted.as_ref()?;
        let row = |name: &str, v: f64| vec![name.to_owned().into(), v.into()];
        Some(vec![
            row("Resistance at once, mohm", 1e3 * f.series),
            row("Resistance after a while, mohm", 1e3 * f.slow),
            row("That while, s", f.time),
            row("Off in the mean, mV", 1e3 * f.mean_off),
            row("Off at most, mV", 1e3 * f.most_off),
            row("Measured down to a charge of, %", 100.0 * f.charges[0]),
        ])
    }
}

/// What the settings say of a cell of the user's own.
fn own(name: &str, s: &Settings) -> Cell {
    let most = s.get("most_current");
    Cell {
        name: name.to_owned(),
        capacity: s.get("capacity"),
        open: Curve::constant(0.5 * (s.get("lowest") + s.get("highest"))),
        entropy: Curve::constant(0.0),
        series: Map::constant(1.0),
        lags: Vec::new(),
        heat_capacity: s.get("holds"),
        inside: s.get("inside"),
        lowest: s.get("lowest"),
        highest: s.get("highest"),
        most_current: (most > 0.0).then_some(most),
        hottest: s.get("hottest"),
        measured: None,
    }
}

/// Rows of charge in %, °C, V, mohm, mohm, s, mV/K.
fn by_table(own: Cell, rows: &[Vec<f64>]) -> Result<Cell, AnalysisError> {
    let mut warmths: Vec<f64> = rows.iter().map(|r| r[1]).collect();
    warmths.sort_unstable_by(f64::total_cmp);
    warmths.dedup();
    let line = |warmth: f64, column: usize, times: f64| {
        let of = rows.iter().filter(|r| r[1] == warmth);
        let mut points: Vec<[f64; 2]> = of.map(|r| [0.01 * r[0], times * r[column]]).collect();
        points.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let twice = || {
            why(format!(
                "{}: two rows of its table have the same charge at {warmth} °C",
                own.name
            ))
        };
        Curve::new(points).ok_or_else(twice)
    };
    let map = |column: usize, times: f64| -> Result<Map, AnalysisError> {
        let each = warmths
            .iter()
            .map(|t| Ok((t + ZERO, line(*t, column, times)?)));
        let rows: Result<Vec<_>, AnalysisError> = each.collect();
        Map::new(rows?).ok_or(AnalysisError::BadInput("the table of the cell"))
    };
    // The open voltage hardly changes with the temperature: that measured
    // nearest to 25 °C, the change being the last column.
    let near = |a: &&f64, b: &&f64| (*a - 25.0).abs().total_cmp(&(*b - 25.0).abs());
    let middle = *warmths
        .iter()
        .min_by(near)
        .ok_or(AnalysisError::BadInput("a table"))?;
    let slow = map(4, 1e-3)?;
    let lags = rows.iter().any(|r| r[4] > 0.0).then(|| map(5, 1.0));
    let lags = lags.transpose()?.map(|time| Lag {
        resistance: slow,
        time,
    });
    let series = map(3, 1e-3)?;
    let cell = Cell {
        open: line(middle, 2, 1.0)?,
        entropy: line(middle, 6, 1e-3)?,
        measured: series.range(),
        series,
        lags: lags.into_iter().collect(),
        ..own
    };
    cell.check().map_err(failed)?;
    Ok(cell)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, BATTERY_CELLS};

    #[test]
    fn a_table_becomes_a_cell_in_the_units_of_the_engine() {
        let s = Filled::usual(&BATTERY_CELLS).settings;
        let rows: Vec<Vec<f64>> = [
            [100.0, 25.0, 4.2, 20.0, 10.0, 30.0, -0.1],
            [0.0, 25.0, 3.0, 40.0, 10.0, 30.0, 0.2],
            [0.0, 0.0, 2.9, 80.0, 20.0, 60.0, 0.2],
            [100.0, 0.0, 4.1, 40.0, 20.0, 60.0, 0.0],
        ]
        .map(|r| r.to_vec())
        .to_vec();
        let c = by_table(own("Cells", &s), &rows).unwrap();
        assert!((c.open.at(0.5) - 3.6).abs() < 1e-12);
        assert!((c.series.at(0.5, 285.65) - 0.045).abs() < 1e-12);
        assert!((c.entropy.at(1.0) + 1e-4).abs() < 1e-15);
        assert_eq!(c.measured, Some([273.15, 298.15]));
        assert_eq!(c.most_current, None);
        let mut twice = rows;
        twice.push(vec![0.0, 25.0, 3.1, 40.0, 10.0, 30.0, 0.0]);
        assert!(by_table(own("Cells", &s), &twice).is_err());
    }
}
