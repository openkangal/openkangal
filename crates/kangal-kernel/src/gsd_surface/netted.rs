// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sheet through a net of points (docs/design/form-finding.md): cubics
//! through its columns, a cubic through what they give across. Where a side
//! of the net lies on a curve the small way from the cubic to the curve is
//! added, fading to the other side, so the sheet ends on the curve.

use super::fill_sides::folded;
use super::fitted::{fitted_sheet, Rims, Row, Target};
use super::paced::Paced;
use super::SurfError;
use crate::brep::Solid;
use crate::bspline::BsplineCurve;
use crate::surface::Surface;
use glam::DVec3;
use std::rc::Rc;

/// The points of a net and what its sides lie on.
pub struct Netting<'a> {
    /// Row by row.
    pub points: &'a [DVec3],
    /// How many a row has.
    pub wide: usize,
    /// The rows are closed: the last point of one is followed by its first.
    pub round: bool,
    /// A closed row has no corner anywhere.
    pub smooth: bool,
    /// The columns and the rows, between the first and the last, along which
    /// the net has a crease.
    pub creases: [&'a [usize]; 2],
    /// The curves of the first and the last row and the first and the last
    /// column, with a place per point; `None` for a side that is as the net
    /// has it.
    pub held: [Option<&'a Paced>; 4],
}

/// `cells` steps cut at `creases`: the first and the last place of each part.
fn parts(cells: usize, creases: &[usize]) -> Vec<[usize; 2]> {
    let ends = creases.iter().copied().chain([cells]);
    let starts = [0].into_iter().chain(creases.iter().copied());
    starts.zip(ends).map(|(a, b)| [a, b]).collect()
}

/// A curve through points at 0, 1, 2, ...
struct Through(Vec<BsplineCurve>);

impl Through {
    /// A cubic per part.
    fn parts(points: &[DVec3], parts: &[[usize; 2]]) -> Result<Through, SurfError> {
        let made = parts.iter().map(|&[a, b]| {
            let at: Vec<f64> = (a..=b).map(|k| k as f64).collect();
            BsplineCurve::interpolate_on_nodes(&points[a..=b], &at)
        });
        Ok(Through(made.collect::<Result<_, _>>()?))
    }

    /// One closed cubic, back at the first point after the last.
    fn round(points: &[DVec3]) -> Result<Through, SurfError> {
        let at: Vec<f64> = (0..=points.len()).map(|k| k as f64).collect();
        let whole = BsplineCurve::interpolate_at(points, &at, 3, true)?;
        Ok(Through(vec![whole]))
    }

    fn at(&self, x: f64) -> DVec3 {
        let own = self.0.iter().find(|c| x <= c.domain()[1]);
        own.unwrap_or(&self.0[self.0.len() - 1]).eval(x)
    }
}

/// The sheet through the points of `net`.
pub fn netted(net: &Netting<'_>) -> Result<Solid, SurfError> {
    let wide = net.wide;
    if wide < 3 || net.points.len() < 3 * wide || net.points.len() % wide != 0 {
        return Err(SurfError::Empty);
    }
    let tall = net.points.len() / wide;
    let across = if net.round { wide } else { wide - 1 };
    let (columns, rows) = (
        parts(across, net.creases[0]),
        parts(tall - 1, net.creases[1]),
    );
    let up: Vec<Through> = (0..wide)
        .map(|k| {
            let column: Vec<DVec3> = net.points[k..].iter().step_by(wide).copied().collect();
            Through::parts(&column, &rows)
        })
        .collect::<Result<_, _>>()?;
    let plain = |v: f64| -> Result<Through, SurfError> {
        let mut points: Vec<DVec3> = up.iter().map(|c| c.at(v)).collect();
        if net.round && net.smooth {
            return Through::round(&points);
        }
        if net.round {
            points.push(points[0]);
        }
        Through::parts(&points, &columns)
    };
    let (far, high) = (across as f64, (tall - 1) as f64);
    let ends = [plain(0.0)?, plain(high)?];
    let ends = &ends;
    let held = net.held;
    let row = |v: f64| -> Result<Row<'_>, SurfError> {
        let own = plain(v)?;
        let lack =
            |side: Option<&Paced>, u: f64| side.map_or(DVec3::ZERO, |side| side.at(v) - own.at(u));
        let (left, right) = (lack(held[2], 0.0), lack(held[3], far));
        let y = v / high;
        Ok(Rc::new(move |u: f64| {
            let off = |k: usize| held[k].map_or(DVec3::ZERO, |side| side.at(u) - ends[k].at(u));
            let x = u / far;
            own.at(u) + off(0) * (1.0 - y) + off(1) * y + left * (1.0 - x) + right * x
        }))
    };
    let breaks = |parts: &[[usize; 2]]| -> Vec<Vec<f64>> {
        let own = |[a, b]: &[usize; 2]| (*a..=*b).map(|k| k as f64).collect();
        parts.iter().map(own).collect()
    };
    let curves = |k: usize| held[k].map_or_else(Vec::new, |side| side.curves().to_vec());
    let sheet = fitted_sheet(&Target {
        row: &row,
        columns: breaks(&columns),
        rows: breaks(&rows),
        closed_u: net.round,
        closed_v: false,
        ruled: false,
        rims: Rims {
            start: curves(0),
            end: curves(1),
        },
    })?;
    let turns_over = |s: &Surface| matches!(s, Surface::Bspline(p) if folded(p));
    if sheet.faces.iter().any(|f| turns_over(&f.surface)) {
        return Err(SurfError::Degenerate);
    }
    Ok(sheet)
}
