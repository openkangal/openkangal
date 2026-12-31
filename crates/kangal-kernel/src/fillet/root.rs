// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillet of a root loop (docs/design/fillet-general.md, "Root loops"): a
//! closed loop of edges between one face `B` (the hub) and several faces
//! `A_k` (the sides of a blade or rib standing on it), the faces changing
//! at corners where one straight convex edge `L` of the blade ends on `B`.
//!
//! The loop is cut into *runs* (edges on the same `A_k`) and *corners*. A
//! run is filleted with the exact rolling ball between `A_k` and `B`, from
//! where its contact on `A_k` leaves the previous blade edge to where it
//! reaches the next one (the run is extended over the face surfaces past
//! its ends when the contact gets there later). At a corner the ball rolls
//! around `L`: its centre follows the curve at distance `r` from `B` and
//! from `L`; the section is the arc tangent to `B` at the ball's foot there
//! and ending on `L`, at a point moving evenly from where one run's contact
//! met `L` to where the next one's does. At both ends of a corner that arc
//! is the ball's, so the fillet is tangent across. The fillet climbs `L`
//! between the two contacts: that piece of `L` becomes an edge between the
//! fillet and the blade face whose contact met `L` lower, and `L` is
//! shortened to the higher one.
//!
//! Where the ball's contact runs back down `L` (a folding corner) the
//! corner is blended: conic sections tangent to `b` whose point on `L` is
//! the contact held to a steady climb (`CornerMode::Hull`).
//!
//! The fillet is one face on a [`SweepSurface`] made in pieces (one per run
//! and corner) that meet in position at the corners' ends. Only concave
//! loops (material added) with convex corners are supported; corners where
//! both contacts meet `L` at the same height (an edge standing square to
//! `B`: the ball would pivot on one point) are refused.

use super::fit::arc_mid;
use super::general::{
    arc_section, ball, centre_of, drop_edges, foot, out_dir, uses, wrap_pm, GeneralError, Section,
};
use crate::brep::{CoEdge, EdgeId, Face, FaceId, Solid, VertexId};
use crate::check::check_solid;
use crate::curve::{nearest_periodic, Circle, Curve};
use crate::surface::Surface;
use crate::sweep::SweepSurface;
use glam::{DVec2, DVec3};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Largest distance between a check section and the fitted surface.
const FIT: f64 = 2e-8;
/// Most samples along one loop.
const MAX_SAMPLES: usize = 20_000;

/// An edge of the loop and whether it is walked from its start to its end;
/// the walking direction is the one its `A` face uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Item {
    pub edge: EdgeId,
    pub fwd: bool,
}

/// Consecutive edges of the loop on the same face `a`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Run {
    pub items: Vec<Item>,
    pub a: FaceId,
}

/// A closed loop of edges around face `b` whose other face changes at
/// corners.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RootLoop {
    pub b: FaceId,
    /// In walking order; corner `k` is at the end of run `k`.
    pub runs: Vec<Run>,
    /// The blade edge (a line between the faces of runs `k` and `k + 1`)
    /// ending at corner `k`.
    pub lines: Vec<EdgeId>,
}

impl RootLoop {
    /// The loop's edges in walking order.
    pub fn edges(&self) -> Vec<EdgeId> {
        self.runs
            .iter()
            .flat_map(|r| r.items.iter().map(|i| i.edge))
            .collect()
    }

    /// The faces along the loop: `b` and every `a`.
    pub fn faces(&self) -> Vec<FaceId> {
        let mut f: Vec<FaceId> = std::iter::once(self.b)
            .chain(self.runs.iter().map(|r| r.a))
            .collect();
        f.sort_unstable();
        f.dedup();
        f
    }
}

pub(super) fn start_of(solid: &Solid, i: Item) -> VertexId {
    let e = &solid.edges[i.edge];
    if i.fwd {
        e.start
    } else {
        e.end
    }
}

pub(super) fn end_of(solid: &Solid, i: Item) -> VertexId {
    let e = &solid.edges[i.edge];
    if i.fwd {
        e.end
    } else {
        e.start
    }
}

/// Why `e` is not on a root loop; `specific` when a loop was found but
/// cannot be filleted (the reason is then better than the general one);
/// `found` when that loop is a true root loop, either picked whole (its
/// reason then beats the reasons found walking around the edge's other
/// face) or picked in part (asking for the rest beats them too).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NotRoot {
    pub what: &'static str,
    pub specific: bool,
    pub found: bool,
}

fn no(what: &'static str) -> NotRoot {
    NotRoot {
        what,
        specific: false,
        found: false,
    }
}

fn refuse(what: &'static str) -> NotRoot {
    NotRoot {
        what,
        specific: true,
        found: false,
    }
}

/// The root loop through edge `e` of `solid`; with `picked`, every edge of
/// the loop must be in it.
pub(crate) fn root_loop(
    solid: &Solid,
    e: EdgeId,
    picked: Option<&[EdgeId]>,
) -> Result<RootLoop, NotRoot> {
    let u = uses(solid, e);
    if solid.edges[e].seam || u.len() != 2 || u[0].0 == u[1].0 || u[0].1 == u[1].1 {
        return Err(no("the edge is not between two faces"));
    }
    let mut errs = Vec::new();
    for &(b, rev) in &u {
        match walk(solid, e, b, rev, picked) {
            Ok(l) => return Ok(l),
            Err(w) => errs.push(w),
        }
    }
    Err(errs
        .iter()
        .find(|w| w.found)
        .or(errs.iter().find(|w| w.specific))
        .or(errs.first())
        .cloned()
        .unwrap_or_else(|| no("the edge is not on a loop around one face")))
}

fn walk(
    solid: &Solid,
    e: EdgeId,
    b: FaceId,
    b_rev: bool,
    picked: Option<&[EdgeId]>,
) -> Result<RootLoop, NotRoot> {
    // The face other than `b` using edge `g`, and how `b` uses it.
    let other = |g: EdgeId| -> Option<(FaceId, bool)> {
        let w = uses(solid, g);
        if solid.edges[g].seam || w.len() != 2 || w[0].0 == w[1].0 {
            return None;
        }
        let rb = w.iter().find(|x| x.0 == b)?.1;
        let a = w.iter().find(|x| x.0 != b)?.0;
        Some((a, rb))
    };
    let first = Item {
        edge: e,
        fwd: b_rev,
    };
    let mut items = vec![(first, other(e).ok_or_else(|| no("not on the face"))?.0)];
    let start = start_of(solid, first);
    let mut at = end_of(solid, first);
    while at != start {
        let next: Vec<(Item, FaceId)> = (0..solid.edges.len())
            .filter(|g| !items.iter().any(|x| x.0.edge == *g))
            .filter_map(|g| {
                let (a, rb) = other(g)?;
                let it = Item { edge: g, fwd: rb };
                (start_of(solid, it) == at).then_some((it, a))
            })
            .collect();
        if next.len() != 1 || items.len() > solid.edges.len() {
            return Err(no("the edges do not form one loop around a face"));
        }
        at = end_of(solid, next[0].0);
        items.push(next[0]);
    }
    // Runs: rotate so that the loop starts where its other face changes.
    let n = items.len();
    let Some(cut) = (0..n).find(|&i| items[i].1 != items[(i + n - 1) % n].1) else {
        return Err(no("the loop runs along one face"));
    };
    items.rotate_left(cut);
    // Only a loop picked in full is filleted; its own faults are told first
    // (when every edge is picked, never "select every edge").
    let partial = picked.is_some_and(|p| items.iter().any(|x| !p.contains(&x.0.edge)));
    let lp = check_loop(solid, b, items).map_err(|what| NotRoot {
        what,
        specific: true,
        found: picked.is_some() && !partial,
    })?;
    if partial {
        return Err(NotRoot {
            found: true,
            ..refuse(
                "the edge is part of a loop whose faces change at corners: select every edge of the loop (the fillet runs around all of it)",
            )
        });
    }
    Ok(lp)
}

/// The runs and corner lines of the loop `items` (rotated to start at a
/// change of face) around face `b`, or why it is not a root loop.
fn check_loop(
    solid: &Solid,
    b: FaceId,
    items: Vec<(Item, FaceId)>,
) -> Result<RootLoop, &'static str> {
    let mut runs: Vec<Run> = Vec::new();
    for (it, a) in items {
        match runs.last_mut() {
            Some(r) if r.a == a => r.items.push(it),
            _ => runs.push(Run { items: vec![it], a }),
        }
    }
    let mut faces: Vec<FaceId> = runs.iter().map(|r| r.a).collect();
    faces.sort_unstable();
    faces.dedup();
    if faces.len() != runs.len() {
        return Err("the loop runs along the same face twice");
    }
    let loop_edges: Vec<EdgeId> = runs
        .iter()
        .flat_map(|r| r.items.iter().map(|i| i.edge))
        .collect();
    let is_b_seam = |g: EdgeId| {
        let mut f = solid.edge_faces(g);
        f.dedup();
        solid.edges[g].seam && f == [b]
    };
    // Faces meeting smoothly where they change (the corner edge filleted
    // before): there is no corner line for the ball to pivot about.
    let outward = |f: FaceId, p: DVec3| {
        let face = &solid.faces[f];
        let n = face.surface.normal(face.surface.project(p));
        if face.reversed {
            -n
        } else {
            n
        }
    };
    for k in 0..runs.len() {
        let (r, next) = (&runs[k], &runs[(k + 1) % runs.len()]);
        let v = end_of(solid, *r.items.last().expect("a run has an edge"));
        let p = solid.vertices[v];
        if outward(r.a, p).dot(outward(next.a, p)) > 1.0 - 1e-6 {
            return Err(
                "the loop's faces meet smoothly at a corner (its corner edge was filleted before; not supported yet)",
            );
        }
    }
    let mut lines = Vec::new();
    for k in 0..runs.len() {
        let (r, next) = (&runs[k], &runs[(k + 1) % runs.len()]);
        // Smooth vertices inside the run: only seams of `b` end there.
        for w in r.items.windows(2) {
            let v = end_of(solid, w[0]);
            let t0 = out_dir(solid, w[0].edge, v);
            let t1 = out_dir(solid, w[1].edge, v);
            if (t0 + t1).length() > 1e-6 {
                return Err("the loop has a corner where its faces do not change");
            }
            let extra = (0..solid.edges.len()).any(|g| {
                let ed = &solid.edges[g];
                (ed.start == v || ed.end == v) && !loop_edges.contains(&g) && !is_b_seam(g)
            });
            if extra {
                return Err("another edge ends on the loop");
            }
        }
        // The corner: one blade edge between the two faces ends there.
        let v = end_of(solid, *r.items.last().expect("a run has an edge"));
        let others: Vec<EdgeId> = (0..solid.edges.len())
            .filter(|&g| {
                let ed = &solid.edges[g];
                (ed.start == v || ed.end == v) && !loop_edges.contains(&g) && !is_b_seam(g)
            })
            .collect();
        let [l] = others[..] else {
            return Err(
                "at a corner of the loop, other edges than one edge between its two faces end",
            );
        };
        let mut lf = solid.edge_faces(l);
        lf.sort_unstable();
        let mut want = vec![r.a, next.a];
        want.sort_unstable();
        if lf != want {
            return Err(
                "at a corner of the loop, the edge that ends there is not between its two faces",
            );
        }
        if !matches!(solid.edges[l].curve, Curve::Line(_)) {
            return Err(
                "the blade edge at a corner of the loop is not straight (not supported yet)",
            );
        }
        lines.push(l);
    }
    Ok(RootLoop { b, runs, lines })
}

/// Whether the root loop `lp` of lines and circles is one the tool method
/// cannot fillet but the sweep can: material is added along it (concave
/// edges) and every blade edge at a corner is convex, without standing
/// square on `b` (there the ball would pivot on one point).
pub(crate) fn sweeps_analytic(solid: &Solid, lp: &RootLoop) -> bool {
    let concave = lp
        .runs
        .iter()
        .flat_map(|r| &r.items)
        .all(|i| matches!(super::element(solid, i.edge), Ok(el) if !el.convex));
    let fb = &solid.faces[lp.b];
    let corners = lp.runs.iter().zip(&lp.lines).all(|(run, &l)| {
        let convex = matches!(super::element(solid, l), Ok(el) if el.convex);
        let v = end_of(solid, *run.items.last().expect("a run has an edge"));
        let (_, nb) = foot(fb, solid.vertices[v]);
        convex && out_dir(solid, l, v).cross(nb).length() > 1e-6
    });
    concave && corners
}

/// The loop of `input` found again in `current` (an earlier step may have
/// renumbered the edges): by the positions of its first edge.
pub(crate) fn locate(input: &Solid, lp: &RootLoop, current: &Solid) -> Option<RootLoop> {
    let e = &input.edges[lp.runs[0].items[0].edge];
    let (p0, p1) = (input.vertices[e.start], input.vertices[e.end]);
    let pm = e.eval(0.5 * (e.t0 + e.t1));
    let found = current.edges.iter().position(|f| {
        current.vertices[f.start].distance(p0) <= 1e-9
            && current.vertices[f.end].distance(p1) <= 1e-9
            && f.eval(0.5 * (f.t0 + f.t1)).distance(pm) <= 1e-7
    })?;
    let l = root_loop(current, found, None).ok()?;
    (l.edges().len() == lp.edges().len() && l.runs.len() == lp.runs.len()).then_some(l)
}

/// One run with its faces: positions along it by `s ∈ [0, k]` (edge
/// `⌊s⌋`), continued past both ends over the surfaces of `a` and `b` (in
/// steps of `scale` per unit of `s`).
struct RunGeo<'a> {
    solid: &'a Solid,
    items: &'a [Item],
    fa: &'a Face,
    fb: &'a Face,
    scale: f64,
}

impl RunGeo<'_> {
    fn len(&self) -> f64 {
        self.items.len() as f64
    }

    fn inside(&self, s: f64) -> (DVec3, DVec3) {
        let k = self.items.len();
        let s = s.clamp(0.0, k as f64);
        let i = (s.floor() as usize).min(k - 1);
        let it = self.items[i];
        let e = &self.solid.edges[it.edge];
        let f = s - i as f64;
        let (t, sg) = if it.fwd {
            (e.t0 + f * (e.t1 - e.t0), 1.0)
        } else {
            (e.t1 - f * (e.t1 - e.t0), -1.0)
        };
        (e.eval(t), e.curve.d1(t).normalize() * sg)
    }

    /// Point and unit tangent at `s`.
    fn at(&self, s: f64) -> Option<(DVec3, DVec3)> {
        let k = self.len();
        if (0.0..=k).contains(&s) {
            return Some(self.inside(s));
        }
        let (q, t, d) = if s < 0.0 {
            let (q, t) = self.inside(0.0);
            (q, t, s * self.scale)
        } else {
            let (q, t) = self.inside(k);
            (q, t, (s - k) * self.scale)
        };
        // On both surfaces, in the plane normal to the end tangent.
        let guess = q + t * d;
        let mut x = guess;
        for _ in 0..60 {
            let (pa, na) = foot(self.fa, x);
            let (pb, nb) = foot(self.fb, x);
            let res = DVec3::new((x - pa).dot(na), (x - pb).dot(nb), (x - guess).dot(t));
            if res.length() <= 1e-14 * (1.0 + x.length()) {
                let tt = na.cross(nb).normalize();
                return Some((x, if tt.dot(t) < 0.0 { -tt } else { tt }));
            }
            let j = glam::DMat3::from_cols(na, nb, t).transpose();
            if j.determinant().abs() <= 1e-12 {
                return None;
            }
            x -= j.inverse() * res;
        }
        None
    }

    fn section(&self, s: f64, r: f64) -> Option<Section> {
        let (q, t) = self.at(s)?;
        ball(self.fa, self.fb, q, t, r, false)
    }
}

/// A blade edge seen from one of its faces: points `p` of that face near
/// the line are inside it when `(p − foot) · into > 0`.
#[derive(Clone, Copy)]
struct Side {
    origin: DVec3,
    dir: DVec3,
    into: DVec3,
}

impl Side {
    fn depth(&self, p: DVec3) -> f64 {
        let f = self.origin + self.dir * (p - self.origin).dot(self.dir);
        (p - f).dot(self.into)
    }

    fn snap(&self, p: DVec3) -> DVec3 {
        self.origin + self.dir * (p - self.origin).dot(self.dir)
    }
}

/// Blade edge `l` from the corner vertex `v`, seen from face `fa` whose run
/// passes through `inner`.
fn side(solid: &Solid, l: EdgeId, v: VertexId, fa: &Face, inner: DVec3) -> Side {
    let origin = solid.vertices[v];
    let dir = out_dir(solid, l, v);
    let (_, n) = foot(fa, origin);
    let mut into = n.cross(dir).normalize();
    if into.dot(inner - origin) < 0.0 {
        into = -into;
    }
    Side { origin, dir, into }
}

/// Where the contact of run `g` on its face reaches the blade edge `side`,
/// searching from `from` (contact inside the face) towards `to`.
fn junction(g: &RunGeo, side: &Side, r: f64, from: f64, to: f64) -> Result<f64, GeneralError> {
    let too_big = || {
        GeneralError::Unsupported(
            "the fillet is too large for a side of the loop (its contact runs past the next corner)",
        )
    };
    let no_ball = || {
        GeneralError::Unsupported(
            "the rolling ball has no position near a corner of the loop (too large for the faces' curvature)",
        )
    };
    let depth = |s: f64| -> Option<f64> { Some(side.depth(g.section(s, r)?.pts[0])) };
    if depth(from).ok_or_else(no_ball)? <= 0.0 {
        return Err(too_big());
    }
    let n = 256;
    let (mut lo, mut hi) = (from, None);
    for i in 1..=n {
        let s = from + (to - from) * i as f64 / n as f64;
        if depth(s).ok_or_else(no_ball)? <= 0.0 {
            hi = Some(s);
            break;
        }
        lo = s;
    }
    let mut hi = hi.ok_or_else(no_ball)?;
    for _ in 0..200 {
        let m = 0.5 * (lo + hi);
        if m == lo || m == hi {
            break;
        }
        if depth(m).ok_or_else(no_ball)? > 0.0 {
            lo = m;
        } else {
            hi = m;
        }
    }
    Ok(0.5 * (lo + hi))
}

/// A corner: the ball rolls around blade edge `line` from the end of one
/// run to the start of the next.
struct CornerGeo<'a> {
    fb: &'a Face,
    /// Ball sections where the runs end and start (contacts on the line).
    first: Section,
    last: Section,
    origin: DVec3,
    dir: DVec3,
    e1: DVec3,
    e2: DVec3,
    phi: f64,
    /// Distances of the two contacts along the line from the corner.
    xa: f64,
    xb: f64,
    /// Outward normals of the faces before and after.
    na: DVec3,
    nb: DVec3,
    /// How the sections are made.
    mode: CornerMode,
}

/// How the sections of a corner are made.
#[derive(Clone, Copy, Debug, PartialEq)]
enum CornerMode {
    /// The ball pivoting about the line touches it at points climbing
    /// steadily from `xa` to `xb`: its arcs are the sections.
    Exact,
    /// Arcs tangent to `b` at the ball's foot through a point moving evenly
    /// along the line.
    Even,
    /// Where the ball's contact runs back down the line (a folding
    /// corner): arcs tangent to `b` at the ball's foot through the ball's
    /// contact, held back to a point that keeps climbing (the contact
    /// clamped between two lines from `xa` and to `xb` a little steeper
    /// than flat); the ball's own arc wherever the contact climbs.
    Hull,
}

impl CornerGeo<'_> {
    /// The centre of the ball of radius `r` touching the line and `b`,
    /// turned by `sigma` of the corner's angle, and the distance of its
    /// contact on the line from the corner.
    fn pivot(&self, sigma: f64, r: f64) -> Option<(DVec3, f64)> {
        let phi = self.phi * sigma;
        let off = (self.e1 * phi.cos() + self.e2 * phi.sin()) * r;
        // The ball's centre at distance `r` from the line and from `b`.
        let mut x = self.xa + (self.xb - self.xa) * sigma;
        for _ in 0..60 {
            let c = self.origin + self.dir * x + off;
            let (p, n) = foot(self.fb, c);
            let f = (c - p).dot(n) - r;
            if f.abs() <= 1e-13 * (1.0 + r) {
                return Some((c, x));
            }
            let d = n.dot(self.dir);
            if d.abs() <= 1e-9 {
                return None;
            }
            x -= f / d;
        }
        None
    }

    /// The contact `x` of the ball at `sigma` held between the lines that
    /// leave `xa` and reach `xb` with a small share of the climb, so that
    /// it climbs steadily from `xa` to `xb`.
    fn hull(&self, x: f64, sigma: f64) -> f64 {
        let eps = 0.05 * (self.xb - self.xa);
        let from_a = self.xa + eps * sigma;
        let to_b = self.xb - eps * (1.0 - sigma);
        if self.xb > self.xa {
            x.max(from_a).min(to_b)
        } else {
            x.min(from_a).max(to_b)
        }
    }

    /// Whether the sections of `mode` exist along the corner and their line
    /// points climb steadily.
    fn works(&mut self, mode: CornerMode, r: f64) -> bool {
        self.mode = mode;
        let n = 64;
        let sg = (self.xb - self.xa).signum();
        let mut prev = self.first.pts[0];
        for i in 1..=n {
            let Some(sec) = self.section(i as f64 / n as f64, r) else {
                return false;
            };
            if (sec.pts[0] - prev).dot(self.dir) * sg <= 0.0 {
                return false;
            }
            prev = sec.pts[0];
        }
        true
    }

    fn section(&self, sigma: f64, r: f64) -> Option<Section> {
        if sigma <= 0.0 {
            return Some(self.first);
        }
        if sigma >= 1.0 {
            return Some(self.last);
        }
        let (c, x) = self.pivot(sigma, r)?;
        if self.mode == CornerMode::Exact {
            // The ball's arc from its contact on the line to its foot on
            // `b` (both on its characteristic circle).
            let (q, _) = foot(self.fb, c);
            return arc_section(self.origin, self.origin + self.dir * x, q, c, r);
        }
        let (q, n) = foot(self.fb, c);
        if self.mode == CornerMode::Hull {
            let h = self.hull(x, sigma);
            let p = self.origin + self.dir * h;
            // The ball's direction about the line at this turn.
            let e = (c - self.origin) - self.dir * (c - self.origin).dot(self.dir);
            let sec = conic_section(self.origin, p, e, q, n, c)?;
            return self.outside(sec, p);
        }
        let p = self.first.pts[0].lerp(self.last.pts[0], sigma);
        // The arc tangent to `b` at `q` through `p`.
        let d = p - q;
        let den = 2.0 * d.dot(n);
        if den <= 1e-12 {
            return None;
        }
        let rho = d.length_squared() / den;
        let sec = arc_section(self.origin, p, q, q + n * rho, rho)?;
        self.outside(sec, p)
    }

    /// The section `sec` ending on the line at `p` if it stays out of the
    /// blade.
    fn outside(&self, sec: Section, p: DVec3) -> Option<Section> {
        for v in [0.25, 0.5, 0.75] {
            let x = arc_point(&sec, v);
            if (x - p).dot(self.na) < -1e-9 && (x - p).dot(self.nb) < -1e-9 {
                return None;
            }
        }
        Some(sec)
    }
}

/// The conic section from `p` on the blade edge to `q` on `b` (normal `n`
/// there) in the plane through `p`, `q` and the ball's centre `c`: tangent
/// to `b` at `q`, and at `p` square to `e`, the ball's direction about the
/// edge (so it leaves the edge on the plane that touches the blade only
/// along it). Where `p` is the ball's contact this is the ball's arc.
fn conic_section(
    origin: DVec3,
    p: DVec3,
    e: DVec3,
    q: DVec3,
    n: DVec3,
    c: DVec3,
) -> Option<Section> {
    let normal = (q - p).cross(c - p);
    if normal.length() <= 1e-12 {
        return None;
    }
    let normal = normal.normalize();
    // The tangents at both ends, in the plane, pointing to the other end.
    let along = |w: DVec3, towards: DVec3| -> Option<DVec3> {
        let t = normal.cross(w);
        let t = t.try_normalize()?;
        Some(if t.dot(towards) < 0.0 { -t } else { t })
    };
    let tp = along(e, q - p)?;
    let tq = along(n, p - q)?;
    // Where the tangent lines meet: p + tp·a = q + tq·b.
    let d = q - p;
    let k = tp.dot(tq);
    let den = 1.0 - k * k;
    if den <= 1e-12 {
        return None;
    }
    let a = (d.dot(tp) - k * d.dot(tq)) / den;
    let b = (k * d.dot(tp) - d.dot(tq)) / den;
    if a <= 0.0 || b <= 0.0 {
        return None;
    }
    let mid = p + tp * a;
    if mid.distance(q + tq * b) > 1e-9 * (1.0 + d.length()) {
        return None;
    }
    // The weight of a circular arc turning as much: cos of half the turn.
    let turn = std::f64::consts::PI - tp.dot(tq).clamp(-1.0, 1.0).acos();
    let w = (0.5 * turn).cos();
    if !(w > 1e-6 && w < 1.0) {
        return None;
    }
    let mut sec = Section {
        q: origin,
        pts: [p, mid, q],
        w,
        reach: 0.0,
    };
    sec.reach = [0.0, 0.25, 0.5, 0.75, 1.0]
        .iter()
        .map(|&v| arc_point(&sec, v).distance(origin))
        .fold(0.0, f64::max);
    Some(sec)
}

/// The point of a section's arc at `v ∈ [0, 1]` (rational quadratic).
fn arc_point(sec: &Section, v: f64) -> DVec3 {
    let b = [(1.0 - v) * (1.0 - v), 2.0 * v * (1.0 - v) * sec.w, v * v];
    (sec.pts[0] * b[0] + sec.pts[1] * b[1] + sec.pts[2] * b[2]) / (b[0] + b[1] + b[2])
}

/// A seam of `b` ending on the loop and where the contact on `b` crosses
/// it.
struct Crossing {
    seam: EdgeId,
    at_start: bool,
    run: usize,
    s: f64,
}

/// One piece of the fillet: a run (`s` over `[lo, hi]`) or a corner
/// (`σ` over `[0, 1]`).
enum Piece {
    Run(usize, f64, f64),
    Corner(usize),
}

/// Fillets the root loop `lp` of `solid` with radius `r`. Returns the new
/// solid (faces keep their indices, the fillet face is the last).
pub(crate) fn sweep_root(
    solid: &Solid,
    lp: &RootLoop,
    r: f64,
) -> Result<(Solid, FaceId), GeneralError> {
    let n = lp.runs.len();
    let fb = &solid.faces[lp.b];
    let geos: Vec<RunGeo> = lp
        .runs
        .iter()
        .map(|run| RunGeo {
            solid,
            items: &run.items,
            fa: &solid.faces[run.a],
            fb,
            scale: r,
        })
        .collect();
    // Concave everywhere.
    for g in &geos {
        for j in 0..(g.items.len() * 8) {
            let (q, t) = g.inside((j as f64 + 0.5) / 8.0);
            let (_, na) = foot(g.fa, q);
            let (_, nb) = foot(g.fb, q);
            let k = na.cross(t).dot(nb);
            if k.abs() <= 1e-6 {
                return Err(GeneralError::Unsupported(
                    "the faces are tangent along the loop",
                ));
            }
            if k < 0.0 {
                return Err(GeneralError::Unsupported(
                    "only a loop where material is added (a blade or rib standing on a face) can change faces at corners",
                ));
            }
        }
    }
    // Junctions: run `k` goes from `ends[k].0` to `ends[k].1`.
    let corner_v: Vec<VertexId> = lp
        .runs
        .iter()
        .map(|run| end_of(solid, *run.items.last().expect("a run has an edge")))
        .collect();
    let mut ends = Vec::with_capacity(n);
    let mut sides = Vec::with_capacity(n);
    for (k, g) in geos.iter().enumerate() {
        let m = g.len();
        let (mid, _) = g.inside(m / 2.0);
        let prev = (k + n - 1) % n;
        let s_in = side(solid, lp.lines[prev], corner_v[prev], g.fa, mid);
        let s_out = side(solid, lp.lines[k], corner_v[k], g.fa, mid);
        let a = junction(g, &s_in, r, m / 2.0, -3.0)?;
        let b = junction(g, &s_out, r, m / 2.0, m + 3.0)?;
        if a >= b {
            return Err(GeneralError::Unsupported(
                "the fillet is too large for a side of the loop",
            ));
        }
        ends.push((a, b));
        sides.push((s_in, s_out));
    }
    // Sections at the junctions, their contacts put on the blade edge.
    let at_end = |k: usize, start: bool| -> Result<Section, GeneralError> {
        let s = if start { ends[k].0 } else { ends[k].1 };
        let mut sec = geos[k].section(s, r).ok_or(GeneralError::Unsupported(
            "the rolling ball has no position at a corner of the loop",
        ))?;
        let sd = if start { sides[k].0 } else { sides[k].1 };
        sec.pts[0] = sd.snap(sec.pts[0]);
        Ok(sec)
    };
    let mut corners = Vec::with_capacity(n);
    for k in 0..n {
        let next = (k + 1) % n;
        let first = at_end(k, false)?;
        let last = at_end(next, true)?;
        let side = sides[k].1;
        let (fa, fn_) = (geos[k].fa, geos[next].fa);
        let (_, na) = foot(fa, first.pts[0]);
        let (_, nb) = foot(fn_, last.pts[0]);
        let dir = side.dir;
        let na_far = foot(fa, side.origin + dir * 10.0 * r).1;
        let nb_far = foot(fn_, side.origin + dir * 10.0 * r).1;
        if na.distance(na_far) > 1e-9 || nb.distance(nb_far) > 1e-9 || na.dot(dir).abs() > 1e-9 {
            return Err(GeneralError::Unsupported(
                "the faces at a corner of the loop are not straight along the blade edge (not supported yet)",
            ));
        }
        // Convex blade edge: the inside of the face before points against
        // the normal of the face after.
        if side.into.dot(nb) >= -1e-6 {
            return Err(GeneralError::Unsupported(
                "the loop has a concave corner (not supported yet)",
            ));
        }
        let e1 = na;
        let mut e2 = dir.cross(e1);
        if e2.dot(nb) < 0.0 {
            e2 = -e2;
        }
        let phi = nb.dot(e2).atan2(nb.dot(e1));
        let xa = (first.pts[0] - side.origin).dot(dir);
        let xb = (last.pts[0] - side.origin).dot(dir);
        if (xa - xb).abs() <= 1e-6 * (1.0 + r) {
            return Err(GeneralError::Unsupported(
                "a blade edge stands square to the face at a corner of the loop: the fillet would pivot on one point (not supported yet)",
            ));
        }
        let l = &solid.edges[lp.lines[k]];
        let len = solid.vertices[l.start].distance(solid.vertices[l.end]);
        if xa <= 0.0 || xb <= 0.0 || xa.max(xb) >= len - 1e-6 {
            let mut f = solid.edge_faces(lp.lines[k]);
            f.dedup();
            return Err(GeneralError::DoesNotFit(f));
        }
        corners.push(CornerGeo {
            fb,
            first,
            last,
            origin: side.origin,
            dir,
            e1,
            e2,
            phi,
            xa,
            xb,
            na,
            nb,
            mode: CornerMode::Even,
        });
        let c = corners.last_mut().expect("just pushed");
        let modes = [CornerMode::Exact, CornerMode::Even, CornerMode::Hull];
        if !modes.into_iter().any(|m| c.works(m, r)) {
            return Err(GeneralError::Unsupported(
                "at a corner of the loop the fillet would fold over the blade edge (the rolling ball's contact runs back down the edge; not supported yet)",
            ));
        }
    }
    // Seams of `b` ending on the loop, crossed by the contact on `b`.
    let cross = crossings(solid, lp, &geos, r, &ends)?;
    // Pieces in surface order: run 0, corner 0, run 1, ...
    let pieces: Vec<Piece> = (0..n)
        .flat_map(|k| [Piece::Run(k, ends[k].0, ends[k].1), Piece::Corner(k)])
        .collect();
    let section_of = |p: &Piece, x: f64| -> Option<Section> {
        match *p {
            Piece::Run(k, a, b) => {
                if x <= a {
                    at_end(k, true).ok()
                } else if x >= b {
                    at_end(k, false).ok()
                } else {
                    geos[k].section(x, r)
                }
            }
            Piece::Corner(k) => corners[k].section(x, r),
        }
    };
    // Samples per piece (both ends included).
    let mut xs: Vec<Vec<f64>> = pieces
        .iter()
        .map(|p| {
            let (a, b, base) = match *p {
                Piece::Run(_, a, b) => (a, b, 16.0 * (b - a)),
                Piece::Corner(_) => (0.0, 1.0, 8.0),
            };
            let cnt = (base.ceil() as usize).max(8);
            let mut v: Vec<f64> = (0..=cnt)
                .map(|i| a + (b - a) * i as f64 / cnt as f64)
                .collect();
            if let Piece::Run(k, ..) = *p {
                v.extend(cross.iter().filter(|c| c.run == k).map(|c| c.s));
            }
            v.sort_by(f64::total_cmp);
            v.dedup_by(|x, y| (*x - *y).abs() <= 1e-9);
            v
        })
        .collect();
    let no_ball_at = |p: &Piece| {
        match *p {
        Piece::Corner(_) => GeneralError::Unsupported(
            "at a corner of the loop the fillet would fold over the blade edge (the rolling ball's contact runs back down the edge; not supported yet)",
        ),
        Piece::Run(..) => GeneralError::Unsupported(
            "the rolling ball has no position along part of the loop (too large for the faces' curvature)",
        ),
    }
    };
    let mut secs: Vec<Vec<Section>> = Vec::new();
    for (p, x) in pieces.iter().zip(&xs) {
        secs.push(
            x.iter()
                .map(|&x| section_of(p, x))
                .collect::<Option<_>>()
                .ok_or_else(|| no_ball_at(p))?,
        );
    }
    let fit = loop {
        // Flatten: each piece without its last section (the next one's
        // first).
        let mut flat: Vec<Section> = Vec::new();
        let mut joints = Vec::new();
        for s in &secs {
            joints.push(flat.len());
            flat.extend_from_slice(&s[..s.len() - 1]);
        }
        let mut u = vec![0.0];
        for i in 1..=flat.len() {
            let (a, b) = (&flat[i - 1], &flat[i % flat.len()]);
            let d = ((a.pts[0] + a.pts[2]) - (b.pts[0] + b.pts[2])).length() / 2.0;
            u.push(u[i - 1] + d.max(1e-9));
        }
        let rows: Vec<[DVec3; 3]> = flat.iter().map(|x| x.pts).collect();
        let ws: Vec<f64> = flat.iter().map(|x| x.w).collect();
        let surface = SweepSurface::interpolate_pieces(&u, &rows, &ws, &joints)
            .map_err(|_| GeneralError::Unsupported("the fillet surface could not be made"))?;
        let mut insert: Vec<(usize, usize, f64, Section)> = Vec::new();
        for (pi, p) in pieces.iter().enumerate() {
            for j in 0..xs[pi].len() - 1 {
                let mid = 0.5 * (xs[pi][j] + xs[pi][j + 1]);
                let sec = section_of(p, mid).ok_or_else(|| no_ball_at(p))?;
                let (u0, u1) = (u[joints[pi] + j], u[joints[pi] + j + 1]);
                let ea = surface.row_distance(0, sec.pts[0], u0, u1);
                let eb = surface.row_distance(2, sec.pts[2], u0, u1);
                let em = {
                    let pm = arc_mid(&sec);
                    surface.eval(surface.project(pm)).distance(pm)
                };
                if ea.max(eb).max(em) > FIT {
                    insert.push((pi, j, mid, sec));
                }
            }
        }
        if insert.is_empty() {
            break (surface, u, joints, flat);
        }
        if flat.len() + insert.len() > MAX_SAMPLES {
            return Err(GeneralError::Unsupported(
                "the fillet surface could not be fitted to the tolerance",
            ));
        }
        for (pi, j, mid, sec) in insert.into_iter().rev() {
            xs[pi].insert(j + 1, mid);
            secs[pi].insert(j + 1, sec);
        }
    };
    let (surface, u, joints, flat) = fit;
    fits(solid, lp, &flat, &cross)?;
    let period = surface.period();
    // Surface parameters of the junctions and the crossings.
    let u_start: Vec<f64> = (0..n).map(|k| u[joints[2 * k]]).collect();
    let u_end: Vec<f64> = (0..n).map(|k| u[joints[2 * k + 1]]).collect();
    let u_cross: Vec<f64> = cross
        .iter()
        .map(|c| {
            let pi = 2 * c.run;
            let j = xs[pi]
                .iter()
                .position(|&x| (x - c.s).abs() <= 1e-9)
                .unwrap_or(0);
            u[joints[pi] + j]
        })
        .collect();

    let mut out = solid.clone();
    let surf = Arc::new(surface.clone());
    // Every contact edge carries its own piece of the row (cheaper to
    // project onto than the whole row).
    let (row0, row2) = (surface.row(0), surface.row(2));
    let piece = |row: &crate::bspline::BsplineCurve,
                 a: f64,
                 b: f64|
     -> Result<Curve, GeneralError> {
        row.segment(a, b)
            .map(|c| Curve::Bspline(Arc::new(c)))
            .map_err(|_| GeneralError::Unsupported("the fillet's contact curve could not be cut"))
    };
    // Both rows are split at the same parameters (u = 0, the junctions and
    // the seam crossings), so that their samples pair up across the face.
    let mut cuts: Vec<f64> = std::iter::once(0.0)
        .chain(u_start.iter().copied())
        .chain(u_end.iter().copied())
        .chain(u_cross.iter().copied())
        .collect();
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() <= 1e-12 * (1.0 + period));
    // Row 0: the junctions carry the contacts put on the blade edges.
    let vs: Vec<VertexId> = (0..n)
        .map(|k| out.add_vertex(corners[(k + n - 1) % n].last.pts[0]))
        .collect();
    let ve: Vec<VertexId> = (0..n)
        .map(|k| out.add_vertex(corners[k].first.pts[0]))
        .collect();
    let v0: Vec<VertexId> = cuts
        .iter()
        .map(|&c| {
            if let Some(k) = u_start.iter().position(|&x| x == c) {
                vs[k]
            } else if let Some(k) = u_end.iter().position(|&x| x == c) {
                ve[k]
            } else {
                out.add_vertex(surface.eval(DVec2::new(c, 0.0)))
            }
        })
        .collect();
    let mut row0_edges = Vec::with_capacity(cuts.len());
    for i in 0..cuts.len() {
        let a = cuts[i];
        let (b, vb) = if i + 1 < cuts.len() {
            (cuts[i + 1], v0[i + 1])
        } else {
            (period, v0[0])
        };
        row0_edges.push((
            a,
            out.add_edge(piece(&row0, a, b)?, [a, b], v0[i], vb, false),
        ));
    }
    // The contact of run `k` on its face and the climb up the blade edge
    // after it.
    let run_edges: Vec<Vec<EdgeId>> = (0..n)
        .map(|k| {
            row0_edges
                .iter()
                .filter(|(a, _)| *a >= u_start[k] && *a < u_end[k])
                .map(|x| x.1)
                .collect()
        })
        .collect();
    let climb: Vec<EdgeId> = (0..n)
        .map(|k| {
            row0_edges
                .iter()
                .find(|(a, _)| *a == u_end[k])
                .map(|x| x.1)
                .expect("a climb starts at every run's end")
        })
        .collect();
    // Shorten each blade edge to the higher contact; the climb belongs to
    // the face whose contact met the edge lower.
    let mut owner = Vec::with_capacity(n);
    for k in 0..n {
        let c = &corners[k];
        let (hi, lower_prev) = if c.xa > c.xb {
            (ve[k], false)
        } else {
            (vs[(k + 1) % n], true)
        };
        owner.push(if lower_prev {
            lp.runs[k].a
        } else {
            lp.runs[(k + 1) % n].a
        });
        let p = out.vertices[hi];
        let v = corner_v[k];
        let e = &mut out.edges[lp.lines[k]];
        let t = e.curve.project(p);
        if e.start == v {
            e.start = hi;
            e.t0 = t;
        } else {
            e.end = hi;
            e.t1 = t;
        }
        if e.t1 - e.t0 <= 1e-9 || e.curve.eval(t).distance(p) > 1e-9 {
            let mut f = solid.edge_faces(lp.lines[k]);
            f.dedup();
            return Err(GeneralError::DoesNotFit(f));
        }
    }
    // Row 2.
    let mut splits: Vec<(f64, VertexId)> = cuts
        .iter()
        .map(|&c| (c, out.add_vertex(surface.eval(DVec2::new(c, 1.0)))))
        .collect();
    out.vertices[splits[0].1] = flat[0].pts[2];
    let mut seam_u: BTreeMap<EdgeId, f64> = BTreeMap::new();
    for (c, &uc) in cross.iter().zip(&u_cross) {
        let v = splits
            .iter()
            .find(|x| x.0 == uc)
            .map(|x| x.1)
            .expect("every crossing is a cut");
        seam_u.insert(c.seam, uc);
        let p = out.vertices[v];
        let e = &mut out.edges[c.seam];
        let t = e.curve.project(p);
        let t = match e.curve.period() {
            Some(per) => nearest_periodic(t, if c.at_start { e.t0 } else { e.t1 }, per),
            None => t,
        };
        if c.at_start {
            e.start = v;
            e.t0 = t;
        } else {
            e.end = v;
            e.t1 = t;
        }
        if e.t1 - e.t0 <= 1e-9 || e.curve.eval(t).distance(p) > 1e-7 {
            return Err(GeneralError::DoesNotFit(vec![lp.b]));
        }
    }
    splits.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut contact_b = Vec::new();
    let mut split_index: BTreeMap<u64, usize> = BTreeMap::new();
    for i in 0..splits.len() {
        let (a, va) = splits[i];
        let (b, vb) = if i + 1 < splits.len() {
            splits[i + 1]
        } else {
            (period, splits[0].1)
        };
        contact_b.push(out.add_edge(piece(&row2, a, b)?, [a, b], va, vb, false));
        split_index.insert(a.to_bits(), i);
    }
    // The seam section of the fillet face: the ball's arc at u = 0.
    let (pa, pb) = (flat[0].pts[0], flat[0].pts[2]);
    let centre = centre_of(&flat[0], r);
    let x = (pa - centre).normalize();
    let y = ((pb - centre) - x * (pb - centre).dot(x)).normalize();
    let th = (pb - centre).dot(y).atan2((pb - centre).dot(x));
    let seam = out.add_edge(
        Curve::Circle(Circle {
            center: centre,
            x,
            y,
            radius: r,
        }),
        [0.0, th],
        vs[0],
        splits[0].1,
        true,
    );
    let loop_edges = lp.edges();
    // Face `b` uses the loop reversed: the contact on `b` against `u`.
    {
        let nb = contact_b.len();
        let run = |from: Option<usize>, to: Option<usize>| -> Vec<CoEdge> {
            let (a, b) = (from.unwrap_or(0), to.unwrap_or(0));
            let mut v = Vec::new();
            let mut i = a;
            loop {
                i = (i + nb - 1) % nb;
                v.push(CoEdge::rev(contact_b[i]));
                if i == b {
                    break;
                }
            }
            v
        };
        let split_of = |e: EdgeId| -> Option<usize> {
            let u = seam_u.get(&e)?;
            split_index.get(&u.to_bits()).copied()
        };
        let face = &mut out.faces[lp.b];
        for l in face.loops.iter_mut() {
            if !l.iter().any(|ce| loop_edges.contains(&ce.edge)) {
                continue;
            }
            if l.iter().all(|ce| loop_edges.contains(&ce.edge)) {
                *l = run(None, None);
                continue;
            }
            let first = l
                .iter()
                .position(|ce| !loop_edges.contains(&ce.edge))
                .unwrap_or(0);
            l.rotate_left(first);
            let mut new = Vec::new();
            let mut i = 0;
            while i < l.len() {
                if !loop_edges.contains(&l[i].edge) {
                    new.push(l[i]);
                    i += 1;
                    continue;
                }
                let before = l[i - 1].edge;
                let mut j = i;
                while j < l.len() && loop_edges.contains(&l[j].edge) {
                    j += 1;
                }
                let after = l[j % l.len()].edge;
                let (Some(a), Some(b)) = (split_of(before), split_of(after)) else {
                    return Err(GeneralError::Unsupported(
                        "the loop meets its face in a way not supported yet",
                    ));
                };
                new.extend(run(Some(a), Some(b)));
                i = j;
            }
            *l = new;
        }
    }
    // Every face `a` uses its run forward: the climb before (if it owns
    // it), the contact, the climb after (if it owns it).
    for k in 0..n {
        let run = &lp.runs[k];
        let prev = (k + n - 1) % n;
        let mut seq = Vec::new();
        if owner[prev] == run.a {
            seq.push(CoEdge::fwd(climb[prev]));
        }
        seq.extend(run_edges[k].iter().map(|&e| CoEdge::fwd(e)));
        if owner[k] == run.a {
            seq.push(CoEdge::fwd(climb[k]));
        }
        let mine: Vec<EdgeId> = run.items.iter().map(|i| i.edge).collect();
        let face = &mut out.faces[run.a];
        let Some(l) = face
            .loops
            .iter_mut()
            .find(|l| l.iter().any(|ce| mine.contains(&ce.edge)))
        else {
            return Err(GeneralError::Unsupported(
                "a face of the loop lost its edges",
            ));
        };
        let Some(first) = l.iter().position(|ce| !mine.contains(&ce.edge)) else {
            return Err(GeneralError::Unsupported(
                "a face of the loop has no other edges",
            ));
        };
        l.rotate_left(first);
        let at: Vec<usize> = (0..l.len())
            .filter(|&i| mine.contains(&l[i].edge))
            .collect();
        if at.len() != mine.len() || at.windows(2).any(|w| w[1] != w[0] + 1) {
            return Err(GeneralError::Unsupported(
                "the loop meets a face of the blade in a way not supported yet",
            ));
        }
        l.splice(at[0]..=at[at.len() - 1], seq);
    }
    // The fillet face: the contact on the blade back, the seam, the contact
    // on `b`, the seam back.
    let mut l: Vec<CoEdge> = row0_edges.iter().rev().map(|x| CoEdge::rev(x.1)).collect();
    l.push(CoEdge::fwd(seam));
    l.extend(contact_b.iter().map(|&e| CoEdge::fwd(e)));
    l.push(CoEdge::rev(seam));
    let q = flat[0].q;
    let (_, na) = foot(geos[0].fa, q);
    let (_, nb) = foot(fb, q);
    let normal = surface.normal(DVec2::new(0.0, 0.5));
    let reversed = normal.dot(na + nb) < 0.0;
    let face = out.add_face(Surface::Sweep(surf), reversed, vec![l]);
    let shell = out
        .shells
        .iter()
        .position(|s| s.faces.contains(&lp.b))
        .unwrap_or(0);
    out.shells[shell].faces.push(face);
    crate::revolved_sweep::rim_circles(&mut out, face);
    let _ = drop_edges(&mut out, &loop_edges);
    check_solid(&out).map_err(GeneralError::Invalid)?;
    Ok((out, face))
}

/// Seams of `b` ending at a vertex of the loop, and where the contact on
/// `b` crosses them (inside a run, between its junctions).
fn crossings(
    solid: &Solid,
    lp: &RootLoop,
    geos: &[RunGeo],
    r: f64,
    ends: &[(f64, f64)],
) -> Result<Vec<Crossing>, GeneralError> {
    let fb = &solid.faces[lp.b];
    let surface = &fb.surface;
    let dom = surface.domain();
    let mut out = Vec::new();
    for (k, run) in lp.runs.iter().enumerate() {
        for (i, it) in run.items.iter().enumerate() {
            let v = start_of(solid, *it);
            for (g, seam) in solid.edges.iter().enumerate() {
                if !seam.seam || (seam.start != v && seam.end != v) {
                    continue;
                }
                let mut f = solid.edge_faces(g);
                f.dedup();
                if f != [lp.b] {
                    continue;
                }
                if i == 0 {
                    return Err(GeneralError::Unsupported(
                        "a seam of the face runs into a corner of the loop",
                    ));
                }
                if seam.start == v && seam.end == v {
                    return Err(GeneralError::Unsupported("a closed seam ends on the loop"));
                }
                let far = if seam.start == v {
                    seam.end
                } else {
                    seam.start
                };
                let (uv0, uv1) = (
                    surface.project(solid.vertices[v]),
                    surface.project(solid.vertices[far]),
                );
                let (iso_u, period) = match (dom.u_period, dom.v_period) {
                    (Some(p), _) if wrap_pm(uv0.x - uv1.x, p).abs() <= 1e-7 => (true, p),
                    (_, Some(p)) if wrap_pm(uv0.y - uv1.y, p).abs() <= 1e-7 => (false, p),
                    _ => {
                        return Err(GeneralError::Unsupported(
                            "a seam on the loop is not an iso-parameter line",
                        ))
                    }
                };
                let level = if iso_u { uv1.x } else { uv1.y };
                let g_of = |s: f64| -> Option<f64> {
                    let sec = geos[k].section(s, r)?;
                    let uv = surface.project(sec.pts[2]);
                    Some(wrap_pm(if iso_u { uv.x } else { uv.y } - level, period))
                };
                let nn = 64;
                let mut best: Option<(f64, f64)> = None;
                let mut prev: Option<(f64, f64)> = None;
                for j in -nn..=nn {
                    let s = i as f64 + 0.5 * j as f64 / nn as f64;
                    let Some(gv) = g_of(s) else {
                        prev = None;
                        continue;
                    };
                    if let Some((ps, pg)) = prev {
                        let small = pg.abs() < period / 4.0 && gv.abs() < period / 4.0;
                        if small && (pg <= 0.0) != (gv <= 0.0) {
                            let d = (0.5 * (ps + s) - i as f64).abs();
                            if best.is_none_or(|b| (0.5 * (b.0 + b.1) - i as f64).abs() > d) {
                                best = Some((ps, s));
                            }
                        }
                    }
                    prev = Some((s, gv));
                }
                let Some((mut lo, mut hi)) = best else {
                    return Err(GeneralError::DoesNotFit(vec![lp.b, run.a]));
                };
                let glo = g_of(lo).unwrap_or(0.0);
                for _ in 0..200 {
                    let mid = 0.5 * (lo + hi);
                    if mid <= lo || mid >= hi {
                        break;
                    }
                    match g_of(mid) {
                        Some(gm) if (gm <= 0.0) == (glo <= 0.0) => lo = mid,
                        Some(_) => hi = mid,
                        None => break,
                    }
                }
                let s = 0.5 * (lo + hi);
                if s <= ends[k].0 + 1e-6 || s >= ends[k].1 - 1e-6 {
                    return Err(GeneralError::Unsupported(
                        "a seam of the face is crossed where the fillet turns around a corner of the loop",
                    ));
                }
                out.push(Crossing {
                    seam: g,
                    at_start: seam.start == v,
                    run: k,
                    s,
                });
            }
        }
    }
    Ok(out)
}

/// Every other edge must stay out of the region the sections sweep; the
/// faces of an edge that does not are the ones the fillet would cut.
fn fits(
    solid: &Solid,
    lp: &RootLoop,
    secs: &[Section],
    cross: &[Crossing],
) -> Result<(), GeneralError> {
    let loop_edges = lp.edges();
    for (g, e) in solid.edges.iter().enumerate() {
        if loop_edges.contains(&g) || lp.lines.contains(&g) || cross.iter().any(|c| c.seam == g) {
            continue;
        }
        let n = 48;
        for j in 0..=n {
            let x = e.eval(e.t0 + (e.t1 - e.t0) * j as f64 / n as f64);
            if secs.iter().any(|sec| sec.q.distance(x) < sec.reach + 1e-6) {
                let mut faces = solid.edge_faces(g);
                faces.sort_unstable();
                faces.dedup();
                return Err(GeneralError::DoesNotFit(faces));
            }
        }
    }
    Ok(())
}
