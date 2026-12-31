// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sheet through rows of points: a measured skin, a blade or a hull out of
//! one table (docs/design/ducts-and-edits.md §7). Rows of as many points each
//! make a grid, rows of different numbers a skin through a curve each. A grid
//! may also be only followed, within a tolerance, by fewer control points.

use super::{grid_sheet, multi_sections, Chain, SectionInput, SurfError};
use crate::brep::Solid;
use crate::bspline::{
    BsplineCurve, BsplineSurface, Coupling, Interpolation, KnotSpace, Parametrization,
};
use crate::check::check_sheet;
use crate::tol;
use glam::{DVec2, DVec3};

/// Why there is no sheet.
#[derive(Clone, Debug, PartialEq)]
pub enum RowsError {
    /// Fewer than two rows, or three of a closed way.
    FewRows,
    /// This row (from 0) has fewer than two points, or three of a closed one.
    ShortRow(usize),
    /// Two neighbours of this row (from 0) are one point.
    Twice(usize),
    /// The tolerance is not above 0, or the rows differ in number: only a grid
    /// is followed within a tolerance.
    Tolerance,
    Surface(SurfError),
}

/// A sheet and how far the farthest point is off it.
#[derive(Clone, Debug)]
pub struct RowsSheet {
    pub sheet: Solid,
    pub deviation: f64,
}

/// The sheet over `rows`, `closed` across the rows and along them (the first
/// point is not repeated), of `degree` across and along; within `tolerance` of
/// every point, or through them all.
pub fn through_rows(
    rows: &[Vec<DVec3>],
    closed: [bool; 2],
    degree: [usize; 2],
    tolerance: Option<f64>,
) -> Result<RowsSheet, RowsError> {
    let least = closed.map(|c| if c { 3 } else { 2 });
    if rows.len() < least[0] {
        return Err(RowsError::FewRows);
    }
    let twice = |r: &[DVec3], round: bool| {
        r.windows(2).any(|w| w[0].distance(w[1]) <= tol::LINEAR)
            || (round && r[0].distance(r[r.len() - 1]) <= tol::LINEAR)
    };
    for (k, r) in rows.iter().enumerate() {
        if r.len() < least[1] {
            return Err(RowsError::ShortRow(k));
        }
        if twice(r, closed[1]) {
            return Err(RowsError::Twice(k));
        }
    }
    let grid = rows.iter().all(|r| r.len() == rows[0].len());
    if !grid {
        if tolerance.is_some() {
            return Err(RowsError::Tolerance);
        }
        return skinned(rows, closed, degree[1]);
    }
    let failed = |e| RowsError::Surface(SurfError::from(e));
    let surface = match tolerance {
        None => {
            BsplineSurface::interpolate_grid(rows, degree, Parametrization::ChordLength, closed)
                .map_err(failed)?
        }
        Some(t) if t.is_finite() && t > 0.0 => within(rows, closed, degree, t)?,
        Some(_) => return Err(RowsError::Tolerance),
    };
    let sheet = grid_sheet(&[vec![surface]], closed[0], closed[1]).map_err(RowsError::Surface)?;
    check_sheet(&sheet).map_err(|_| RowsError::Surface(SurfError::Degenerate))?;
    let deviation = (rows.iter().flatten())
        .map(|p| crate::gsd_ops::gap_to(&sheet, *p))
        .fold(0.0, f64::max);
    Ok(RowsSheet { sheet, deviation })
}

/// A curve through each row, then a skin through the curves.
fn skinned(rows: &[Vec<DVec3>], closed: [bool; 2], degree: usize) -> Result<RowsSheet, RowsError> {
    if closed[0] {
        // A skin does not come back to its first section.
        return Err(RowsError::Tolerance);
    }
    let sections = (rows.iter())
        .map(|r| {
            let options = Interpolation {
                degree,
                closed: closed[1],
                ..Default::default()
            };
            let curve = BsplineCurve::interpolate(r, &options)?;
            Ok(SectionInput {
                chain: Chain {
                    curves: vec![curve],
                    closed: closed[1],
                },
                closing: closed[1].then_some(0),
                reversed: false,
            })
        })
        .collect::<Result<Vec<_>, crate::bspline::BsplineError>>()
        .map_err(|e| RowsError::Surface(e.into()))?;
    let sheet = multi_sections(&sections, Coupling::Ratio).map_err(RowsError::Surface)?;
    let deviation = (rows.iter().flatten())
        .map(|p| crate::gsd_ops::gap_to(&sheet, *p))
        .fold(0.0, f64::max);
    Ok(RowsSheet { sheet, deviation })
}

/// The shares of the way along the runs `lines`, averaged, from 0 to 1; of a
/// closed way without the 1.
fn shares(lines: &[Vec<DVec3>], closed: bool) -> Vec<f64> {
    let n = lines[0].len();
    let mut out = vec![0.0; n];
    for line in lines {
        let mut at = vec![0.0; n];
        for k in 1..n {
            at[k] = at[k - 1] + line[k].distance(line[k - 1]);
        }
        let last = if closed {
            line[0].distance(line[n - 1])
        } else {
            0.0
        };
        let all = at[n - 1] + last;
        for (o, a) in out.iter_mut().zip(&at) {
            *o += a / all / lines.len() as f64;
        }
    }
    if !closed {
        out[n - 1] = 1.0;
    }
    out
}

/// The surface with the fewest equal spans tried that passes every point of
/// the grid within `tolerance`; through them when no such one is lighter.
fn within(
    rows: &[Vec<DVec3>],
    closed: [bool; 2],
    degree: [usize; 2],
    tolerance: f64,
) -> Result<BsplineSurface, RowsError> {
    let count = [rows.len(), rows[0].len()];
    let columns: Vec<Vec<DVec3>> = (0..count[1])
        .map(|j| rows.iter().map(|r| r[j]).collect())
        .collect();
    if columns
        .iter()
        .any(|c| c.windows(2).all(|w| w[0].distance(w[1]) <= tol::LINEAR))
    {
        return Err(RowsError::Twice(0));
    }
    let at = [shares(&columns, closed[0]), shares(rows, closed[1])];
    let points: Vec<DVec3> = rows.iter().flatten().copied().collect();
    let mut spans = [0, 1].map(|d| if closed[d] { degree[d] + 1 } else { 1 });
    let fits = |s: [usize; 2]| {
        // Fewer coefficients than points, else it is no fit.
        (0..2).all(|d| {
            let c = if closed[d] { s[d] } else { s[d] + degree[d] };
            c < count[d].max(degree[d] + 1) && degree[d] < count[d]
        })
    };
    while fits(spans) {
        let space = |d: usize| KnotSpace::uniform(degree[d], 0.0, 1.0, spans[d], closed[d]);
        let made = space(0).and_then(|su| {
            space(1).and_then(|sv| BsplineSurface::fit_grid(&su, &sv, &at[0], &at[1], &points))
        });
        // Points too far apart for so many spans: through them.
        let Ok(made) = made else { break };
        let off = |i: usize, j: usize| {
            made.eval(DVec2::new(at[0][i], at[1][j]))
                .distance(rows[i][j])
        };
        let worst = (0..count[0])
            .flat_map(|i| (0..count[1]).map(move |j| (i, j)))
            .map(|(i, j)| off(i, j))
            .fold(0.0, f64::max);
        if worst <= tolerance {
            return Ok(made);
        }
        // More where it lags: along the way whose finer half helps.
        let wider = |d: usize| {
            let mut s = spans;
            s[d] = s[d] + (s[d] / 2).max(1);
            s
        };
        let gain = |s: [usize; 2]| {
            if !fits(s) {
                return f64::INFINITY;
            }
            let su = KnotSpace::uniform(degree[0], 0.0, 1.0, s[0], closed[0]);
            let sv = KnotSpace::uniform(degree[1], 0.0, 1.0, s[1], closed[1]);
            let made = su.and_then(|su| {
                sv.and_then(|sv| BsplineSurface::fit_grid(&su, &sv, &at[0], &at[1], &points))
            });
            made.map_or(f64::INFINITY, |m| {
                let off = |(k, p): (usize, &DVec3)| {
                    let (i, j) = (k / count[1], k % count[1]);
                    m.eval(DVec2::new(at[0][i], at[1][j])).distance(*p)
                };
                points.iter().enumerate().map(off).fold(0.0, f64::max)
            })
        };
        let (a, b) = (wider(0), wider(1));
        let (ga, gb) = (gain(a), gain(b));
        if ga.is_infinite() && gb.is_infinite() {
            break;
        }
        spans = if ga <= gb { a } else { b };
    }
    BsplineSurface::interpolate_grid(rows, degree, Parametrization::ChordLength, closed)
        .map_err(|e| RowsError::Surface(e.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn tube(n: usize, z: f64) -> Vec<DVec3> {
        (0..n)
            .map(|k| {
                let (s, c) = (TAU * k as f64 / n as f64).sin_cos();
                DVec3::new(20.0 * c, 20.0 * s, z)
            })
            .collect()
    }

    #[test]
    fn a_grid_is_met_at_every_point() {
        let rows: Vec<Vec<DVec3>> = (0..5)
            .map(|i| {
                let row = |j: usize| {
                    let (x, y) = (10.0 * i as f64, 12.0 * j as f64);
                    DVec3::new(x, y, (0.05 * x).sin() * 4.0 + 0.01 * y * y)
                };
                (0..7).map(row).collect()
            })
            .collect();
        let made = through_rows(&rows, [false; 2], [3, 3], None).unwrap();
        assert!(made.deviation < 1e-6, "{}", made.deviation);
        assert_eq!(made.sheet.faces.len(), 1);
        let near = through_rows(&rows, [false; 2], [3, 3], Some(0.5)).unwrap();
        assert!(near.deviation <= 0.5, "{}", near.deviation);
    }

    #[test]
    fn rows_of_different_numbers_and_closed_ones() {
        let rows = vec![tube(12, 0.0), tube(12, 20.0), tube(12, 40.0)];
        let made = through_rows(&rows, [false, true], [3, 3], None).unwrap();
        assert!(made.deviation < 1e-6, "{}", made.deviation);
        // Two halves, a rim at either end.
        assert_eq!(made.sheet.faces.len(), 2);
        let rows = vec![tube(12, 0.0), tube(16, 20.0), tube(9, 40.0)];
        let made = through_rows(&rows, [false, true], [3, 3], None).unwrap();
        assert!(made.deviation < 1e-4, "{}", made.deviation);
        assert!(matches!(
            through_rows(&rows, [false, true], [3, 3], Some(0.1)),
            Err(RowsError::Tolerance)
        ));
    }

    #[test]
    fn what_makes_no_sheet() {
        let one = vec![tube(12, 0.0)];
        let none = through_rows(&one, [false; 2], [3, 3], None);
        assert!(matches!(none, Err(RowsError::FewRows)));
        let p = DVec3::X;
        let twice = vec![vec![DVec3::ZERO, p], vec![p, p]];
        let none = through_rows(&twice, [false; 2], [3, 3], None);
        assert!(matches!(none, Err(RowsError::Twice(1))));
    }
}
