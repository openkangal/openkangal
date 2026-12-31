// SPDX-License-Identifier: AGPL-3.0-or-later
//! A fill as one sheet of least bend (docs/design/match-and-fill.md): any number
//! of sides, some of them free, openings inside and points to pass. The sheet
//! is a height over the plane of the boundary; it is cut out along the boundary
//! and has no seams of its own.

use super::fill_rim::{Rim, Spot};
use super::fill_sides::{readings, FillSide, Filled};
use super::plate::{Least, Plate, Square, Wish};
use super::{Chain, SurfError};
use crate::brep::{CoEdge, Curve, EdgeId, Solid, Surface};
use crate::bspline::{BsplineCurve, BsplineSurface};
use crate::check::check_sheet;
use crate::gsd_ops::Continuity;
use crate::sew::MERGE_DISTANCE;
use crate::tol;
use glam::{DVec2, DVec3};
use std::sync::Arc;

/// A closed run of curves with what each of them asks for.
#[derive(Clone, Debug)]
pub struct Outline {
    pub chain: Chain,
    pub sides: Vec<FillSide>,
    /// Sides the sheet only ends at: their height is not met.
    pub free: Vec<bool>,
}

/// Spans each way to start with, and the most.
const SPANS: [usize; 2] = [10, 40];

/// Places round the outline that tell inside from outside, for every curve.
const ROUND: usize = 48;

/// A support that leans less than this against the plane's normal (its cosine)
/// is too steep for a height.
const STEEP: f64 = 0.5;

/// The plane the heights stand on.
struct Base {
    o: DVec3,
    x: DVec3,
    y: DVec3,
    up: DVec3,
}

impl Base {
    fn of(chain: &Chain) -> Result<Base, SurfError> {
        let up = chain.area().try_normalize().ok_or(SurfError::Degenerate)?;
        let points = chain.samples(16);
        let x = up.any_orthonormal_vector();
        Ok(Base {
            o: points.iter().copied().sum::<DVec3>() / points.len() as f64,
            x,
            y: up.cross(x),
            up,
        })
    }

    fn flat(&self, v: DVec3) -> DVec2 {
        DVec2::new(v.dot(self.x), v.dot(self.y))
    }

    fn place(&self, p: DVec3) -> (DVec2, f64) {
        let d = p - self.o;
        (self.flat(d), d.dot(self.up))
    }
}

/// Whether `p` lies in the polygons by the number of times a ray meets them.
fn within(rings: &[Vec<DVec2>], p: DVec2) -> bool {
    let mut inside = false;
    for ring in rings {
        for (k, a) in ring.iter().enumerate() {
            let b = ring[(k + 1) % ring.len()];
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
                inside = !inside;
            }
        }
    }
    inside
}

/// The sheet inside `outer` without the openings `holes`, through the points
/// `passing`. The first reading is of the sides of `outer`, then those of the
/// openings in their order; free sides read nothing.
pub fn fill_energy(
    outer: &Outline,
    holes: &[Outline],
    passing: &[DVec3],
) -> Result<Filled, SurfError> {
    let base = Base::of(&outer.chain)?;
    let mut rings: Vec<&Outline> = vec![outer];
    rings.extend(holes);
    let rims = (rings.iter())
        .map(|r| Rim::new(&r.chain, &r.sides))
        .collect::<Result<Vec<_>, _>>()?;
    let polygons: Vec<Vec<DVec2>> = (rings.iter())
        .map(|r| {
            let mut out = Vec::new();
            for c in &r.chain.curves {
                let [a, b] = c.domain();
                let at = |k: usize| c.eval(a + (b - a) * k as f64 / ROUND as f64);
                out.extend((0..ROUND).map(|k| base.place(at(k)).0));
            }
            out
        })
        .collect();
    let inside = |p: DVec2| within(&polygons, p);
    if passing.iter().any(|p| !inside(base.place(*p).0)) {
        return Err(SurfError::FillOutside);
    }
    let (mut lo, mut hi) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    for p in &polygons[0] {
        (lo, hi) = (lo.min(*p), hi.max(*p));
    }
    let half = 0.525 * (hi - lo).max_element();
    let curved = (rings.iter().zip(&rims)).any(|(ring, rim)| {
        (0..ring.sides.len()).any(|k| !ring.free[k] && rim.continuity(k) == Continuity::Curvature)
    });
    let least = if curved { Least::Rate } else { Least::Bend };
    let mut spans = SPANS[0];
    let surface = loop {
        let mut wishes: Vec<Wish> = (passing.iter())
            .map(|p| base.place(*p))
            .map(|(at, value)| wish(at, DVec2::X, 0, value, 1.0))
            .collect();
        // Two places in every span the boundary runs through.
        let step = half / spans as f64;
        for (ring, rim) in rings.iter().zip(&rims) {
            for (k, c) in ring.chain.curves.iter().enumerate() {
                if ring.free[k] {
                    continue;
                }
                let [a, b] = c.domain();
                let n = (((rim.arc.length_to(k, b) - rim.arc.length_to(k, a)) / step).ceil()
                    as usize)
                    .max(16);
                for i in 0..=n {
                    let t = i as f64 / n as f64;
                    let spot = rim.spot_on(k, a + (b - a) * t);
                    side_wishes(&base, rim, &spot, t, &mut wishes)?;
                }
            }
        }
        let square = Square {
            centre: 0.5 * (lo + hi),
            half,
            spans,
        };
        let plate = Plate::new(square, least, &inside, &wishes)?;
        let mut off: f64 = 0.0;
        for ring in &rings {
            for (c, _) in ring.chain.curves.iter().zip(&ring.free).filter(|x| !x.1) {
                let [a, b] = c.domain();
                for i in 0..61 {
                    let p = c.eval(a + (b - a) * (f64::from(i) + 0.37) / 61.0);
                    let (at, z) = base.place(p);
                    off = off.max((plate.height(at) - z).abs());
                }
            }
        }
        if off <= 0.2 * MERGE_DISTANCE || spans >= SPANS[1] {
            if off > MERGE_DISTANCE {
                return Err(SurfError::NotFitted { deviation: off });
            }
            break plate.sheet(base.o, base.x, base.y, base.up)?;
        }
        spans *= 2;
    };
    let sheet = cut_out(&base, surface, &rings)?;
    let mut sides = Vec::new();
    for (ring, rim) in rings.iter().zip(&rims) {
        let read = readings(&sheet, rim).into_iter().zip(&ring.free);
        sides.extend(read.map(|(r, free)| if *free { Default::default() } else { r }));
    }
    Ok(Filled { sheet, sides })
}

fn wish(at: DVec2, way: DVec2, across: usize, value: f64, weight: f64) -> Wish {
    Wish {
        at,
        way,
        across,
        value,
        weight,
    }
}

/// The wishes at a place `t` (0 to 1) along a side.
fn side_wishes(
    base: &Base,
    rim: &Rim,
    spot: &Spot,
    t: f64,
    out: &mut Vec<Wish>,
) -> Result<(), SurfError> {
    let (at, z) = base.place(spot.at);
    out.push(wish(at, DVec2::X, 0, z, 1.0));
    let Some(held) = rim.held(spot, DVec3::ZERO) else {
        return Ok(());
    };
    // Square to the boundary in the plane.
    let along = base.flat(spot.t).try_normalize();
    let way = along.ok_or(SurfError::FillSteep)?.perp();
    let m = base.x * way.x + base.y * way.y;
    let lean = held.n.dot(base.up);
    if lean.abs() < STEEP {
        return Err(SurfError::FillSteep);
    }
    let slope = -held.n.dot(m) / lean;
    // Beside a corner the neighbour has its say as well: places come first.
    let smooth = |k: usize| rim.corner(k) < super::fill_rim::CORNER;
    let n = rim.sides.len();
    let start = smooth(spot.curve) || t > 0.05;
    let end = smooth((spot.curve + 1) % n) || t < 0.95;
    let weight = if start && end { 0.3 } else { 0.01 };
    out.push(wish(at, way, 1, slope, weight));
    if rim.continuity(spot.curve) == Continuity::Curvature {
        let second = held.bend(m + base.up * slope) / lean;
        out.push(wish(at, way, 2, second, weight));
    }
    Ok(())
}

/// The part of `surface` inside the rings, whose curves are laid onto it along
/// the height.
fn cut_out(base: &Base, surface: BsplineSurface, rings: &[&Outline]) -> Result<Solid, SurfError> {
    let on = |p: DVec3| surface.eval(base.place(p).0);
    let mut s = Solid::default();
    let mut loops = Vec::with_capacity(rings.len());
    for (k, ring) in rings.iter().enumerate() {
        let curves = &ring.chain.curves;
        let n = curves.len();
        let corners: Vec<usize> = (curves.iter())
            .map(|c| s.add_vertex(on(c.start())))
            .collect();
        let mut run: Vec<EdgeId> = Vec::with_capacity(n);
        for (i, c) in curves.iter().enumerate() {
            let [a, b] = c.domain();
            let laid = BsplineCurve::approximate(|t| on(c.eval(t)), a, b, false, 3, FIT)
                .map_err(|_| SurfError::Degenerate)?
                .curve;
            let ends = (corners[i], corners[(i + 1) % n]);
            // The fit runs by its own parameter, not by that of `c`.
            let range = laid.domain();
            let curve = Curve::Bspline(Arc::new(laid));
            run.push(s.add_edge(curve, range, ends.0, ends.1, false));
        }
        // The sheet lies on the left of its outline and of its openings.
        let left = ring.chain.area().dot(base.up) > 0.0;
        loops.push(if left == (k == 0) {
            run.into_iter().map(CoEdge::fwd).collect()
        } else {
            run.into_iter().rev().map(CoEdge::rev).collect()
        });
    }
    let face = s.add_face(Surface::Bspline(Arc::new(surface)), false, loops);
    s.add_lump(vec![face]);
    let s = s.into_sheet();
    check_sheet(&s).map_err(|_| SurfError::Degenerate)?;
    Ok(s)
}

/// How near an edge of the cut-out runs to the sheet.
const FIT: f64 = 0.1 * tol::LINEAR;

#[cfg(test)]
#[path = "fill_energy_tests.rs"]
mod tests;
