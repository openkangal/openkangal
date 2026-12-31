// SPDX-License-Identifier: AGPL-3.0-or-later
//! How many sections a frame-carried sweep needs (docs/design/surfaces.md):
//! the skin through the sections at some stations of the guide is held
//! against the sections halfway between them, and the stations are doubled
//! until those lie on it within [`SWEPT`]. A fixed number left a pipe of
//! radius 8 along a long spiral 0.07 away from its radius.

use super::{columns, grid_sheet, Solid, SurfError};
use crate::bspline::{skin, Coupling, EndCondition, Section, Skin, SkinSpec};
use glam::{DVec2, DVec3};

/// How far a swept surface may lie from its sections, in millimetres.
pub(super) const SWEPT: f64 = 1e-3;

/// Stations per guide curve to begin with, and the most that are tried: a
/// guide with a jump in its curvature comes no nearer by more of them.
const FEWEST: usize = 12;
const MOST: usize = 192;

/// The sections along one guide curve, and the directions in which the
/// surface leaves the first and reaches the last, where these are known.
pub(super) struct Row {
    pub(super) sections: Vec<Section>,
    pub(super) along: Option<[DVec3; 2]>,
}

/// The sheet through the sections `rows` gives for a number of stations per
/// guide curve (one more section than that in every row). A sheet closed around
/// its sections is cut where `coupling` couples them.
pub(super) fn swept(
    closed_u: bool,
    closed_v: bool,
    coupling: Coupling,
    rows: impl Fn(usize) -> Result<Vec<Row>, SurfError>,
) -> Result<Solid, SurfError> {
    let mut n = FEWEST;
    let mut skins = skinned(&rows(n)?, closed_u, coupling)?;
    while n < MOST {
        let finer = rows(2 * n)?;
        if skins.iter().zip(&finer).all(|(s, row)| holds(s, row)) {
            break;
        }
        skins = skinned(&finer, closed_u, coupling)?;
        n *= 2;
    }
    let grid = (skins.iter().map(columns)).collect::<Result<Vec<_>, _>>()?;
    // Every row is cut alike (the same profile throughout).
    if grid.iter().any(|r| r.len() != grid[0].len()) {
        return Err(SurfError::Degenerate);
    }
    grid_sheet(&grid, closed_u, closed_v)
}

fn skinned(rows: &[Row], closed: bool, coupling: Coupling) -> Result<Vec<Skin>, SurfError> {
    (rows.iter())
        .map(|row| {
            let spec = match row.along {
                Some([a, b]) => {
                    SkinSpec::default().with_ends(EndCondition::Along(a), EndCondition::Along(b))
                }
                None => SkinSpec::default(),
            };
            let s = skin(&row.sections, &spec.with_coupling(coupling))?;
            if s.closed == closed {
                Ok(s)
            } else {
                Err(SurfError::Degenerate)
            }
        })
        .collect()
}

/// Whether the sections of `finer` between those the skin was made through
/// (every second one) lie on it.
fn holds(skin: &Skin, finer: &Row) -> bool {
    let s = &skin.surface;
    let [[u0, u1], [v0, v1]] = s.domain();
    let last = finer.sections.len() - 1;
    (1..last).step_by(2).all(|k| {
        let v = v0 + (v1 - v0) * k as f64 / last as f64;
        let curves = &finer.sections[k].segments;
        let lengths: Vec<f64> = curves.iter().map(|c| c.length()).collect();
        let total: f64 = lengths.iter().sum();
        let mut before = 0.0;
        curves.iter().zip(&lengths).all(|(c, length)| {
            let start = before;
            before += length;
            let samples = if curves.len() == 1 { 8 } else { 3 };
            (0..samples).all(|j| {
                let t = (j as f64 + 0.5) / samples as f64;
                let [a, b] = c.domain();
                let p = c.eval(a + (b - a) * t);
                let u = u0 + (u1 - u0) * (start + t * length) / total;
                s.project_from(p, DVec2::new(u, v), SWEPT).is_some()
                    || s.eval(s.project(p)).distance(p) <= SWEPT
            })
        })
    })
}
