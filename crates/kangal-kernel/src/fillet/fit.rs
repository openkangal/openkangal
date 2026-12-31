// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface of a fillet or chamfer fitted through its sections, and the
//! checks that it is right between them and stays on its faces.

use super::general::{Crossing, Ctx, GeneralError, Section, FIT, MAX_SAMPLES};
use super::skin::passes;
use crate::sweep::SweepSurface;
use glam::{DVec2, DVec3};
use std::collections::BTreeMap;

/// The sections of a chain found so far, by their chain parameter: each
/// found once, several at a time.
pub(super) struct Sections<'a, 'c> {
    ctx: &'a Ctx<'c>,
    /// Finding one is worth a thread's work.
    pub many: bool,
    known: BTreeMap<u64, Section>,
}

impl<'a, 'c> Sections<'a, 'c> {
    pub fn new(ctx: &'a Ctx<'c>) -> Self {
        Sections {
            ctx,
            many: crate::parallel::worth_threads(ctx.solid),
            known: BTreeMap::new(),
        }
    }

    /// The sections at chain parameters `at`.
    pub fn at(&mut self, at: &[f64]) -> Result<Vec<Section>, GeneralError> {
        let new: Vec<f64> = at
            .iter()
            .copied()
            .filter(|s| !self.known.contains_key(&s.to_bits()))
            .collect();
        let found = crate::parallel::map_if(self.many, new.len(), |i| self.ctx.section(new[i]));
        for (s, sec) in new.iter().zip(found) {
            self.known.insert(s.to_bits(), sec.ok_or_else(no_ball)?);
        }
        Ok(at.iter().map(|s| self.known[&s.to_bits()]).collect())
    }

    /// `f` of every index below `n`, spread like the sections are.
    pub fn spread(&self, n: usize, f: impl Fn(usize) -> bool + Sync) -> Vec<bool> {
        crate::parallel::map_if(self.many, n, f)
    }
}

/// The fitted surface and its samples.
pub(super) struct Fit {
    pub surface: SweepSurface,
    /// Chain parameters (shifted to start at the seam section), sections and
    /// surface parameters of the samples.
    pub s: Vec<f64>,
    pub secs: Vec<Section>,
    pub u: Vec<f64>,
    /// The chain parameter of the first sample.
    pub s0: f64,
}

/// The ball or the chamfer has no place somewhere along the edge.
pub(super) fn no_ball() -> GeneralError {
    GeneralError::Unsupported(
        "the rolling ball or chamfer has no position along part of the edge (too large for the faces' curvature)",
    )
}

/// The surface through the sections of the closed chain from `s0` on, one
/// at every parameter of `must`, refined until it is right between them too.
pub(super) fn fit(ctx: &Ctx, s0: f64, must: &[f64]) -> Result<Fit, GeneralError> {
    let k = ctx.chain.edges.len() as f64;
    let rel = |s: f64| (s - s0).rem_euclid(k);
    let mut s: Vec<f64> = (0..ctx.chain.edges.len() * 16)
        .map(|i| i as f64 / 16.0)
        .chain(must.iter().map(|&m| rel(m)))
        .chain(std::iter::once(0.0))
        .map(|x| if x >= k - 1e-12 { 0.0 } else { x })
        .collect();
    s.sort_by(f64::total_cmp);
    s.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
    let shifted = |s: &[f64]| s.iter().map(|x| x + s0).collect::<Vec<f64>>();
    let mut found = Sections::new(ctx);
    let mut secs = found.at(&shifted(&s))?;
    loop {
        let mut u = vec![0.0];
        for i in 1..=secs.len() {
            let (a, b) = (&secs[i - 1], &secs[i % secs.len()]);
            let d = ((a.pts[0] + a.pts[2]) - (b.pts[0] + b.pts[2])).length() / 2.0;
            u.push(u[i - 1] + d.max(1e-9));
        }
        let rows: Vec<[DVec3; 3]> = secs.iter().map(|x| x.pts).collect();
        let ws: Vec<f64> = secs.iter().map(|x| x.w).collect();
        let surface = SweepSurface::interpolate(&u, &rows, &ws)
            .map_err(|_| GeneralError::Unsupported("the fillet surface could not be made"))?;
        // Check sections halfway between samples.
        let mids: Vec<f64> = (0..s.len())
            .map(|i| 0.5 * (s[i] + s.get(i + 1).copied().unwrap_or(k)))
            .collect();
        let checks = found.at(&shifted(&mids))?;
        let right = found.spread(mids.len(), |i| {
            let sec = &checks[i];
            let (u0, u1) = (u[i], u[i + 1]);
            // Mostly the surface is right about halfway; only elsewhere its
            // nearest point is looked for.
            let near = |v: f64, p: DVec3| {
                let line = |x: f64| surface.eval(DVec2::new(x, v));
                passes(&line, p, u0, u1)
            };
            let row = |j: usize| {
                near(0.5 * j as f64, sec.pts[j])
                    || surface.row_distance(j, sec.pts[j], u0, u1) <= FIT
            };
            let p = arc_mid(sec);
            let middle = || surface.eval(surface.project(p)).distance(p) <= FIT;
            row(0) && row(2) && (near(0.5, p) || middle())
        });
        let insert: Vec<(usize, f64, Section)> = (0..mids.len())
            .filter(|&i| !right[i])
            .map(|i| (i, mids[i], checks[i]))
            .collect();
        if insert.is_empty() {
            return Ok(Fit {
                surface,
                s,
                secs,
                u,
                s0,
            });
        }
        if s.len() + insert.len() > MAX_SAMPLES {
            return Err(GeneralError::Unsupported(
                "the fillet surface could not be fitted to the tolerance",
            ));
        }
        for (n, (i, mid, sec)) in insert.into_iter().enumerate() {
            s.insert(i + 1 + n, mid);
            secs.insert(i + 1 + n, sec);
        }
    }
}

/// The midpoint of a section's arc (rational quadratic at `v = ½`).
pub(super) fn arc_mid(sec: &Section) -> DVec3 {
    (sec.pts[0] + sec.pts[1] * (2.0 * sec.w) + sec.pts[2]) / (2.0 + 2.0 * sec.w)
}

/// Every other edge must stay out of the region the sections sweep: the hull of
/// each section (chain point, contacts, the arc's middle control point),
/// widened by how far the faces bulge off the chords and by half the gap to the
/// next section. A ball of the section's reach around the chain point is only
/// the quick first test: it also holds material behind the faces the fillet
/// never touches (the bore of a shelled branch under an outer root fillet).
pub(super) fn fits(ctx: &Ctx, fit: &Fit, crossings: &[Crossing]) -> Result<(), GeneralError> {
    let solid = ctx.solid;
    let secs = &fit.secs;
    let m = secs.len();
    let band: Vec<f64> = (0..m)
        .map(|i| {
            let sec = &secs[i];
            let gap = [(i + m - 1) % m, (i + 1) % m]
                .iter()
                .map(|&j| secs[j].q.distance(sec.q))
                .fold(0.0, f64::max);
            let sag = [(0, sec.pts[0]), (1, sec.pts[2])]
                .iter()
                .map(|&(side, p)| {
                    let mid = 0.5 * (sec.q + p);
                    ctx.foot(side, fit.s[i] + fit.s0, mid).0.distance(mid)
                })
                .fold(0.0, f64::max);
            0.5 * gap + sag + 1e-6
        })
        .collect();
    for (g, e) in solid.edges.iter().enumerate() {
        if ctx.chain.edges.contains(&g) || crossings.iter().any(|c| c.seam == g) {
            continue;
        }
        let n = 48;
        for j in 0..=n {
            let x = e.eval(e.t0 + (e.t1 - e.t0) * j as f64 / n as f64);
            let inside = secs.iter().zip(&band).any(|(sec, &b)| {
                sec.q.distance(x) < sec.reach + 1e-6 && hull_distance(x, sec) <= b
            });
            if inside {
                let mut faces = solid.edge_faces(g);
                faces.extend(ctx.chain.faces());
                faces.sort_unstable();
                faces.dedup();
                return Err(GeneralError::DoesNotFit(faces));
            }
        }
    }
    Ok(())
}

/// The distance from `x` to the hull of a section's chain point, contacts
/// and middle control point (the four triangles of the four points).
fn hull_distance(x: DVec3, sec: &Section) -> f64 {
    let [pa, mid, pb] = sec.pts;
    [
        [sec.q, pa, pb],
        [pa, mid, pb],
        [sec.q, pa, mid],
        [sec.q, mid, pb],
    ]
    .iter()
    .map(|t| triangle_distance(x, t))
    .fold(f64::MAX, f64::min)
}

/// The distance from `p` to triangle `t` (Ericson, Real-Time Collision
/// Detection §5.1.5); a degenerate triangle falls back to its sides.
fn triangle_distance(p: DVec3, t: &[DVec3; 3]) -> f64 {
    let [a, b, c] = *t;
    let segment = |a: DVec3, b: DVec3| {
        let ab = b - a;
        let l = ab.length_squared();
        let s = if l > 0.0 {
            ((p - a).dot(ab) / l).clamp(0.0, 1.0)
        } else {
            0.0
        };
        p.distance(a + ab * s)
    };
    let edges = || segment(a, b).min(segment(b, c)).min(segment(c, a));
    let n = (b - a).cross(c - a);
    let nl = n.length();
    if nl <= 1e-15 {
        return edges();
    }
    let n = n / nl;
    let h = (p - a).dot(n);
    let q = p - n * h;
    // Inside when q is on the inner side of every edge.
    let inside = [(a, b), (b, c), (c, a)]
        .iter()
        .all(|&(u, v)| (v - u).cross(q - u).dot(n) >= 0.0);
    if inside {
        h.abs()
    } else {
        edges()
    }
}
