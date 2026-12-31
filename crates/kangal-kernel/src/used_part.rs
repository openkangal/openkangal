// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a trimmed face still uses of its surface, as a surface of its own with
//! four sides (docs/design/match-and-fill.md): the outline is cut at its four
//! sharpest corners, the four stretches are blended in the parameters, and the
//! face is fitted over that map.

use crate::brep::{EdgeId, Face, Solid};
use crate::bspline::{BsplineError, BsplineSurface, FitTarget, KnotSpace};
use crate::curve::nearest_periodic;
use crate::geom::Frame;
use crate::surface::{Sphere, Surface};
use crate::uv::{edge_samples, loop_uv, UvPoint};
use glam::{DMat2, DVec2, DVec3};
use std::fmt;

/// Corners turn at least this much, radians.
const TURNS: f64 = 10.0 * std::f64::consts::PI / 180.0;
/// The map is looked at on this many places each way.
const GRID: usize = 33;
/// Points of an edge its length is measured with.
const STEPS: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub enum UsedPartError {
    /// The face has openings.
    Holes,
    /// The face closes on itself or its outline cannot be laid out flat.
    Closed,
    /// The outline has fewer than four corners.
    Corners { found: usize },
    /// The map of the four sides folds: the outline has not four sides.
    Folds,
    /// The surface is only followed within this distance.
    NotFitted { deviation: f64 },
}

impl fmt::Display for UsedPartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UsedPartError::Holes => write!(f, "the face has openings"),
            UsedPartError::Closed => write!(f, "the face closes on itself"),
            UsedPartError::Corners { found } => {
                write!(f, "the outline has {found} corners, not four")
            }
            UsedPartError::Folds => write!(f, "the outline has not four sides"),
            UsedPartError::NotFitted { deviation } => {
                write!(f, "the face is followed within {deviation:.1e} mm only")
            }
        }
    }
}

/// The surface over the used part of a face.
#[derive(Clone, Debug)]
pub struct UsedPart {
    pub surface: BsplineSurface,
    /// The edges of the face along the sides where v begins, u ends, v ends
    /// and u begins.
    pub sides: [Vec<EdgeId>; 4],
    /// How far the surface lies from the face, mm.
    pub deviation: f64,
}

/// A stretch of the outline, run by its length.
struct Stretch<'a> {
    solid: &'a Solid,
    /// Edge, whether it is run backwards, and the length before each place.
    runs: Vec<(EdgeId, bool, Vec<f64>)>,
    length: f64,
}

impl<'a> Stretch<'a> {
    fn new(solid: &'a Solid, uses: &[(EdgeId, bool)]) -> Stretch<'a> {
        let mut length = 0.0;
        let mut runs = Vec::with_capacity(uses.len());
        for &(edge, back) in uses {
            let mut before = vec![length];
            let mut last = place(solid, edge, back, 0.0);
            for k in 1..=STEPS {
                let p = place(solid, edge, back, k as f64 / STEPS as f64);
                length += last.distance(p);
                before.push(length);
                last = p;
            }
            runs.push((edge, back, before));
        }
        Stretch {
            solid,
            runs,
            length,
        }
    }

    fn at(&self, t: f64) -> DVec3 {
        let l = t.clamp(0.0, 1.0) * self.length;
        let run = (self.runs.iter())
            .find(|r| l <= r.2[STEPS])
            .unwrap_or(&self.runs[self.runs.len() - 1]);
        if self.runs.len() == 1 {
            // One edge keeps its own parameters: they are smooth.
            return place(self.solid, run.0, run.1, t);
        }
        let k = run.2.partition_point(|b| *b < l).clamp(1, STEPS);
        let (a, b) = (run.2[k - 1], run.2[k]);
        let share = if b > a { (l - a) / (b - a) } else { 0.0 };
        let t = (k as f64 - 1.0 + share) / STEPS as f64;
        place(self.solid, run.0, run.1, t)
    }
}

fn place(solid: &Solid, edge: EdgeId, back: bool, t: f64) -> DVec3 {
    let e = &solid.edges[edge];
    let t = if back { 1.0 - t } else { t };
    e.eval(e.t0 + (e.t1 - e.t0) * t)
}

/// The parameters of `p` on the sheet of a periodic surface the outline is on.
fn laid(surface: &Surface, outline: &[UvPoint], p: DVec3) -> DVec2 {
    let near = |a: &&UvPoint, b: &&UvPoint| a.p.distance(p).total_cmp(&b.p.distance(p));
    let mut uv = surface.project(p);
    let Some(by) = outline.iter().min_by(near) else {
        return uv;
    };
    let domain = surface.domain();
    if let Some(turn) = domain.u_period {
        uv.x = nearest_periodic(uv.x, by.uv.x, turn);
    }
    if let Some(turn) = domain.v_period {
        uv.y = nearest_periodic(uv.y, by.uv.y, turn);
    }
    uv
}

/// The face of a ball with its poles turned away from it: over a pole the
/// outline goes round in the parameters and has no inside there, though the
/// ball is as good at that place as anywhere else.
fn turned(face: &Face, points: impl Iterator<Item = DVec3>) -> Option<Face> {
    let Surface::Sphere(ball) = &face.surface else {
        return None;
    };
    let middle: DVec3 = points.map(|p| p - ball.frame.origin).sum();
    let x = middle.try_normalize()?;
    let frame = Frame::new(ball.frame.origin, x.any_orthonormal_vector(), x)?;
    Some(Face {
        surface: Surface::Sphere(Sphere { frame, ..*ball }),
        ..face.clone()
    })
}

/// The surface over what face `face` of `solid` uses of its own, within
/// `tolerance`.
pub fn used_part(solid: &Solid, face: usize, tolerance: f64) -> Result<UsedPart, UsedPartError> {
    let f = &solid.faces[face];
    let [outline] = f.loops.as_slice() else {
        return Err(UsedPartError::Holes);
    };
    if outline.iter().any(|ce| solid.edges[ce.edge].seam) {
        return Err(UsedPartError::Closed);
    }
    let samples = edge_samples(solid, crate::CIRCLE_SEGMENTS);
    let around = outline
        .iter()
        .flat_map(|ce| samples[ce.edge].iter().copied());
    let other;
    let (f, flat) = match loop_uv(f, outline, &samples) {
        Ok(flat) => (f, flat),
        Err(_) => {
            other = turned(f, around).ok_or(UsedPartError::Closed)?;
            let flat = loop_uv(&other, outline, &samples).map_err(|_| UsedPartError::Closed)?;
            (&other, flat)
        }
    };
    let uses: Vec<(EdgeId, bool)> = outline.iter().map(|ce| (ce.edge, ce.reversed)).collect();
    // How much the outline turns where each edge begins.
    let n = uses.len();
    let way = |k: usize, t: f64| {
        let (edge, back) = uses[k % n];
        let h = 1e-4;
        let (a, b) = (t - h * t, t + h * (1.0 - t));
        (place(solid, edge, back, b) - place(solid, edge, back, a)).normalize_or_zero()
    };
    let turn = |k: usize| way(k + n - 1, 1.0).angle_between(way(k, 0.0));
    let mut corners: Vec<usize> = (0..n).filter(|k| turn(*k) > TURNS).collect();
    if corners.len() < 4 {
        return Err(UsedPartError::Corners {
            found: corners.len(),
        });
    }
    corners.sort_by(|a, b| turn(*b).total_cmp(&turn(*a)).then(a.cmp(b)));
    corners.truncate(4);
    corners.sort_unstable();
    let stretch = |i: usize| -> Vec<(EdgeId, bool)> {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let len = (b + n - a - 1) % n + 1;
        (0..len).map(|k| uses[(a + k) % n]).collect()
    };
    let runs = [0, 1, 2, 3].map(stretch);
    let sides = [0, 1, 2, 3].map(|i| Stretch::new(solid, &runs[i]));
    let on = |p: DVec3| laid(&f.surface, &flat, p);
    // The sides one after the other: bottom, right, top (backwards), left
    // (backwards).
    let ring = [0, 1, 2, 3].map(|i| on(sides[i].at(0.0)));
    let map = |s: f64, t: f64| {
        let q = [
            on(sides[0].at(s)),
            on(sides[1].at(t)),
            on(sides[2].at(1.0 - s)),
            on(sides[3].at(1.0 - t)),
        ];
        let flat = ring[0].lerp(ring[1], s).lerp(ring[3].lerp(ring[2], s), t);
        q[0] * (1.0 - t) + q[2] * t + q[3] * (1.0 - s) + q[1] * s - flat
    };
    let step = 1.0 / (GRID - 1) as f64;
    let grid: Vec<DVec2> = (0..GRID * GRID)
        .map(|k| map((k / GRID) as f64 * step, (k % GRID) as f64 * step))
        .collect();
    let mut signs = [false; 2];
    for i in 1..GRID {
        for j in 1..GRID {
            let at = |a: usize, b: usize| grid[(i - 1 + a) * GRID + j - 1 + b];
            for (o, x, y) in [
                (at(0, 0), at(1, 0), at(0, 1)),
                (at(1, 1), at(0, 1), at(1, 0)),
            ] {
                let area = DMat2::from_cols(x - o, y - o).determinant();
                signs[usize::from(area > 0.0)] = true;
                if area == 0.0 {
                    return Err(UsedPartError::Folds);
                }
            }
        }
    }
    if signs == [true; 2] {
        return Err(UsedPartError::Folds);
    }
    let point = |uv: DVec2| f.surface.eval(map(uv.x, uv.y));
    let target = FitTarget {
        point: &point,
        weight: None,
    };
    let bad = |e: BsplineError| match e {
        BsplineError::NotWithinTolerance { deviation } => UsedPartError::NotFitted { deviation },
        _ => UsedPartError::Folds,
    };
    let space = || KnotSpace::uniform(3, 0.0, 1.0, 2, false);
    let fit = BsplineSurface::approximate(
        &target,
        space().map_err(bad)?,
        space().map_err(bad)?,
        tolerance,
    )
    .map_err(bad)?;
    let mut deviation: f64 = 0.0;
    for k in 0..GRID * GRID {
        let uv = DVec2::new(k as f64 / GRID as f64, k as f64 % GRID as f64) / GRID as f64;
        let uv = uv.min(DVec2::ONE);
        deviation = deviation.max(fit.surface.eval(uv).distance(point(uv)));
    }
    Ok(UsedPart {
        surface: fit.surface,
        sides: runs.map(|r| r.into_iter().map(|u| u.0).collect()),
        deviation,
    })
}

#[cfg(test)]
#[path = "used_part_tests.rs"]
mod tests;
