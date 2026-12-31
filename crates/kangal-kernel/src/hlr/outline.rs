// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outlines (silhouettes) of a curved face seen along a direction: the
//! curves on it where its normal is square to the eye. Lines of cylinders
//! and cones, circles of spheres and of tori seen along or square to their
//! axis are exact; every other face gives refined contour points. The
//! drawing views and the sketcher's silhouette projection share them.

use super::HlrError;
use crate::boolean::chart::{FaceChart, Where};
use crate::brep::Solid;
use crate::curve::{Circle, Curve, Line};
use crate::surface::Surface;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

/// A torus counts as seen along or square to its axis within this (sine).
const SQUARE: f64 = 1e-9;

/// A path in space: a kernel curve, or a polyline parametrised by its
/// vertex index (contours of free-form faces).
#[derive(Clone, Debug)]
pub enum Path {
    Curve(Curve),
    Poly(Vec<DVec3>),
}

impl Path {
    pub fn eval(&self, t: f64) -> DVec3 {
        match self {
            Path::Curve(c) => c.eval(t),
            Path::Poly(p) => {
                let n = p.len() - 1;
                let t = t.clamp(0.0, n as f64);
                let i = (t.floor() as usize).min(n.saturating_sub(1));
                p[i].lerp(p[(i + 1).min(n)], t - i as f64)
            }
        }
    }

    /// Whether the parameter may run past the range (periodic curves).
    pub fn periodic(&self) -> bool {
        matches!(self, Path::Curve(c) if c.period().is_some())
    }
}

/// One outline of a face: `path` from `t0` to `t1`.
#[derive(Clone, Debug)]
pub struct Outline {
    pub path: Path,
    pub t0: f64,
    pub t1: f64,
    /// A closed path run once round (`t0` and `t1` are the same point).
    pub closed: bool,
}

impl Outline {
    /// The points of a contour without a closed form, cut to its range;
    /// `None` where [`Outline::path`] is a curve.
    pub fn points(&self) -> Option<Vec<DVec3>> {
        let Path::Poly(p) = &self.path else {
            return None;
        };
        let inner = (0..p.len()).filter(|&i| {
            let t = i as f64;
            t > self.t0 + 1e-9 && t < self.t1 - 1e-9
        });
        let mut out = vec![self.path.eval(self.t0)];
        out.extend(inner.map(|i| p[i]));
        out.push(self.path.eval(self.t1));
        Some(out)
    }
}

/// The outlines of face `face` of `solid` seen by an eye that lies far away
/// towards `toward` (the opposite direction has the same ones), whether or
/// not something hides them. `chord` is how far the points of a contour
/// without a closed form may lie apart from it.
///
/// An outline that runs along an edge of the face is left out: it is that
/// edge. The order depends on where the outlines lie in space, not on how
/// the face is parametrised, so it stays when the model is rebuilt.
pub fn outlines(
    solid: &Solid,
    face: usize,
    toward: DVec3,
    chord: f64,
) -> Result<Vec<Outline>, HlrError> {
    let d = toward.try_normalize().ok_or(HlrError::BadFrame)?;
    let bad = || HlrError::Face(0, face);
    let f = solid.faces.get(face).ok_or_else(bad)?;
    let chart = FaceChart::new(&solid.vertices, &solid.edges, f).map_err(|_| bad())?;
    let size = solid
        .vertices
        .iter()
        .fold(1.0, |m: f64, v| m.max(v.length()));
    let found = of_face(solid, face, &chart, d, chord.max(1e-9), 1e-6 * size);
    let mut out: Vec<Outline> = found.into_iter().map(|(_, o)| o).collect();
    if out.iter().all(|o| matches!(o.path, Path::Poly(_))) {
        out.sort_by(|a, b| place(a).total_cmp(&place(b)));
    }
    Ok(out)
}

/// Where a contour lies: the middle of its box along a direction no part is
/// symmetric about.
fn place(o: &Outline) -> f64 {
    let points = o.points().unwrap_or_default();
    let far = DVec3::splat(f64::INFINITY);
    let (lo, hi) = points
        .iter()
        .fold((far, -far), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    (lo + hi).dot(DVec3::new(0.832, 0.463, 0.306))
}

/// Adds a whole circle to `paths`.
fn circle(center: DVec3, x: DVec3, y: DVec3, radius: f64, paths: &mut Vec<(Path, f64, f64, bool)>) {
    // A torus whose hole has closed has no inner equator.
    if radius > 1e-9 {
        let circle = Circle {
            center,
            x,
            y,
            radius,
        };
        paths.push((Path::Curve(Curve::Circle(circle)), 0.0, TAU, true));
    }
}

/// The outlines of face `fi` of `s`, clipped to the face, each with its
/// number among the face's: `d` is the unit direction to the eye, `near`
/// how close to an edge an outline is that edge.
pub(super) fn of_face(
    s: &Solid,
    fi: usize,
    chart: &FaceChart,
    d: DVec3,
    chord: f64,
    near: f64,
) -> Vec<(usize, Outline)> {
    let f = &s.faces[fi];
    let mut paths: Vec<(Path, f64, f64, bool)> = Vec::new();
    // The generator lines at `us`, in an order that depends only on where
    // they lie in the view (across the axis, along a direction made
    // canonical), not on how the face's frame is turned: the outline a
    // dimension names stays the same one when the model is rebuilt.
    let generators = |us: &[f64], axis: DVec3, paths: &mut Vec<(Path, f64, f64, bool)>| {
        let across = canonical(d.cross(axis));
        let mut lines: Vec<(f64, DVec3, DVec3)> = us
            .iter()
            .map(|&u| {
                let a = f.surface.eval(DVec2::new(u, chart.lo.y));
                let b = f.surface.eval(DVec2::new(u, chart.hi.y));
                ((a + b).dot(across), a, b)
            })
            .filter(|(_, a, b)| a.distance(*b) > 1e-9)
            .collect();
        lines.sort_by(|x, y| x.0.total_cmp(&y.0));
        for (_, a, b) in lines {
            paths.push((
                Path::Curve(Curve::Line(Line::through(a, b))),
                0.0,
                a.distance(b),
                false,
            ));
        }
    };
    match &f.surface {
        Surface::Plane(_) => return Vec::new(),
        Surface::Cylinder(c) => {
            let (a, b) = (c.frame.x.dot(d), c.frame.y.dot(d));
            if a.hypot(b) > 1e-9 {
                let u = (-a).atan2(b);
                generators(&[u, u + PI], c.frame.z, &mut paths);
            }
        }
        Surface::Cone(c) => {
            let (sa, ca) = c.half_angle.sin_cos();
            let (a, b, k) = (
                ca * c.frame.x.dot(d),
                ca * c.frame.y.dot(d),
                sa * c.frame.z.dot(d),
            );
            let r = a.hypot(b);
            if r > 1e-12 && k.abs() < r * (1.0 - 1e-12) {
                let (phi, delta) = (b.atan2(a), (k / r).acos());
                generators(&[phi + delta, phi - delta], c.frame.z, &mut paths);
            }
        }
        Surface::Sphere(sp) => {
            // The outline circle, counter-clockwise seen from the eye.
            let x = d.any_orthonormal_vector();
            let y = d.cross(x);
            circle(sp.frame.origin, x, y, sp.radius, &mut paths);
        }
        Surface::Torus(t) if d.cross(t.frame.z).length() < SQUARE => {
            // Seen along its axis: the outer and the inner equator.
            for radius in [t.major + t.minor, t.major - t.minor] {
                circle(t.frame.origin, t.frame.x, t.frame.y, radius, &mut paths);
            }
        }
        Surface::Torus(t) if d.dot(t.frame.z).abs() < SQUARE => {
            // Seen square to its axis: the tube on either side of the axis,
            // then its highest and lowest circle.
            let z = canonical(t.frame.z);
            let across = canonical(d.cross(z));
            for side in [-across, across] {
                circle(
                    t.frame.origin + side * t.major,
                    side,
                    z,
                    t.minor,
                    &mut paths,
                );
            }
            for up in [-z, z] {
                let at = t.frame.origin + up * t.minor;
                circle(at, across, z.cross(across), t.major, &mut paths);
            }
        }
        _ => {
            for poly in contours(&f.surface, chart, d, chord) {
                let n = poly.len() as f64 - 1.0;
                paths.push((Path::Poly(poly), 0.0, n, false));
            }
        }
    }
    // The face is closed: a point on its boundary (a cylinder's rim, a
    // sphere's pole) is inside, which the parity test alone leaves to
    // rounding. Without this a silhouette stops short of the edge it ends on.
    let inside =
        |p: DVec3| chart.inside_uv(f.surface.project(p)) || matches!(chart.contains(p), Where::On);
    // A silhouette along the face's boundary is that edge (drawn as an edge,
    // or as the outline when it is smooth).
    let on_edge = |p: DVec3| {
        f.loops.iter().flatten().any(|ce| {
            let e = &s.edges[ce.edge];
            !e.seam && e.curve.eval(e.curve.project_in(p, e.t0, e.t1)).distance(p) < near
        })
    };
    let mut out = Vec::new();
    for (k, (path, t0, t1, closed)) in paths.into_iter().enumerate() {
        for (a, b) in clip(&path, t0, t1, closed, &inside) {
            if on_edge(path.eval(0.5 * (a + b))) {
                continue;
            }
            out.push((
                k,
                Outline {
                    path: path.clone(),
                    t0: a,
                    t1: b,
                    closed: closed && b - a >= (t1 - t0) - 1e-9,
                },
            ));
        }
    }
    out
}

/// `v` or `-v`, whichever has its first clear component positive: a
/// direction that does not flip with the frame it was made from.
fn canonical(v: DVec3) -> DVec3 {
    let first = [v.x, v.y, v.z]
        .into_iter()
        .find(|c| c.abs() > 1e-9)
        .unwrap_or(0.0);
    if first < 0.0 {
        -v
    } else {
        v
    }
}

/// The parameter intervals of the path inside the face: samples, the
/// boundary found by bisection, gaps of no length bridged, and for closed
/// paths the interval over the start joined round.
fn clip(
    path: &Path,
    t0: f64,
    t1: f64,
    closed: bool,
    inside: &dyn Fn(DVec3) -> bool,
) -> Vec<(f64, f64)> {
    let n = match path {
        Path::Poly(p) => p.len() - 1,
        _ => 256,
    };
    let ts: Vec<f64> = (0..=n)
        .map(|k| t0 + (t1 - t0) * k as f64 / n as f64)
        .collect();
    let ins: Vec<bool> = ts.iter().map(|&t| inside(path.eval(t))).collect();
    let edge = |a: f64, b: f64, ia: bool| {
        let (mut a, mut b) = (a, b);
        for _ in 0..50 {
            let m = 0.5 * (a + b);
            if inside(path.eval(m)) == ia {
                a = m;
            } else {
                b = m;
            }
        }
        0.5 * (a + b)
    };
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut start = if ins[0] { Some(t0) } else { None };
    for k in 1..=n {
        match (ins[k - 1], ins[k]) {
            (false, true) => start = Some(edge(ts[k - 1], ts[k], false)),
            (true, false) => {
                if let Some(s) = start.take() {
                    out.push((s, edge(ts[k - 1], ts[k], true)));
                }
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, t1));
    }
    // Gaps the bisection leaves where the path only touches the boundary
    // (a sphere's outline through a pole).
    let gap = 1e-6 * (t1 - t0);
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (a, b) in out {
        match merged.last_mut() {
            Some(last) if a - last.1 < gap => last.1 = b,
            _ => merged.push((a, b)),
        }
    }
    if closed && !merged.is_empty() && path.periodic() {
        let first = merged[0];
        let last = *merged.last().unwrap();
        if first.0 - t0 < gap && t1 - last.1 < gap {
            if merged.len() == 1 {
                // Only a sliver at the start is missing: the whole path.
                merged[0] = (t0, t1);
            } else {
                merged.pop();
                merged[0] = (last.0, first.1 + (t1 - t0));
            }
        }
    }
    merged.retain(|(a, b)| b - a > gap);
    merged
}

/// The contour `n·d = 0` of a free-form face (or a torus) over its
/// parameter box: marching squares, crossings refined on the grid edges,
/// then points added onto the contour until the chords are within `chord`.
fn contours(s: &Surface, chart: &FaceChart, d: DVec3, chord: f64) -> Vec<Vec<DVec3>> {
    let g = |uv: DVec2| s.normal(uv).dot(d);
    // A face turned well toward or away from the eye all over (the normal
    // never within 15° of square to the view on a 13 × 13 sample) has no
    // contour: most faces of a part, skipped before the fine grid.
    let coarse: Vec<f64> = (0..=12)
        .flat_map(|i| (0..=12).map(move |j| (i, j)))
        .map(|(i, j)| g(chart.lo + (chart.hi - chart.lo) * DVec2::new(i as f64, j as f64) / 12.0))
        .collect();
    let bound = 15f64.to_radians().sin();
    if coarse.iter().all(|&v| v > bound) || coarse.iter().all(|&v| v < -bound) {
        return Vec::new();
    }
    let (nu, nv) = (96usize, 96usize);
    // Half a cell past the box in open directions, half a cell back in
    // directions it closes round: a contour along the box's edge (a torus seen along
    // its axis, at v = 0) then runs through cells, not along grid lines,
    // and once only.
    let dom = s.domain();
    let cell = (chart.hi - chart.lo) / DVec2::new(nu as f64, nv as f64);
    let lo = chart.lo - 0.5 * cell;
    let round = |p: Option<f64>, span: f64| p.is_some_and(|p| span >= p - 1e-9);
    let span = chart.hi - chart.lo;
    let hi = DVec2::new(
        chart.hi.x
            + if round(dom.u_period, span.x) {
                -0.5
            } else {
                0.5
            } * cell.x,
        chart.hi.y
            + if round(dom.v_period, span.y) {
                -0.5
            } else {
                0.5
            } * cell.y,
    );
    let at = |i: usize, j: usize| {
        DVec2::new(
            lo.x + (hi.x - lo.x) * i as f64 / nu as f64,
            lo.y + (hi.y - lo.y) * j as f64 / nv as f64,
        )
    };
    let vals: Vec<Vec<f64>> = (0..=nu)
        .map(|i| (0..=nv).map(|j| g(at(i, j))).collect())
        .collect();
    let pos = |i: usize, j: usize| vals[i][j] >= 0.0;
    let zero = |a: DVec2, b: DVec2| {
        let (mut a, mut b) = (a, b);
        let ga = g(a) >= 0.0;
        for _ in 0..50 {
            let m = 0.5 * (a + b);
            if (g(m) >= 0.0) == ga {
                a = m;
            } else {
                b = m;
            }
        }
        0.5 * (a + b)
    };
    // Crossing points keyed by grid edge: horizontal (i, j)-(i+1, j) is
    // 2·(i·(nv+1)+j), vertical (i, j)-(i, j+1) is 2·(i·(nv+1)+j)+1.
    let key_h = |i: usize, j: usize| 2 * (i * (nv + 1) + j);
    let key_v = |i: usize, j: usize| 2 * (i * (nv + 1) + j) + 1;
    let mut point: std::collections::HashMap<usize, DVec2> = std::collections::HashMap::new();
    let mut links: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
    let cross =
        |k: usize, a: DVec2, b: DVec2, point: &mut std::collections::HashMap<usize, DVec2>| {
            point.entry(k).or_insert_with(|| zero(a, b));
            k
        };
    for i in 0..nu {
        for j in 0..nv {
            let c = [pos(i, j), pos(i + 1, j), pos(i + 1, j + 1), pos(i, j + 1)];
            let mut ks = Vec::new();
            if c[0] != c[1] {
                ks.push(cross(key_h(i, j), at(i, j), at(i + 1, j), &mut point));
            }
            if c[1] != c[2] {
                ks.push(cross(
                    key_v(i + 1, j),
                    at(i + 1, j),
                    at(i + 1, j + 1),
                    &mut point,
                ));
            }
            if c[2] != c[3] {
                ks.push(cross(
                    key_h(i, j + 1),
                    at(i, j + 1),
                    at(i + 1, j + 1),
                    &mut point,
                ));
            }
            if c[3] != c[0] {
                ks.push(cross(key_v(i, j), at(i, j), at(i, j + 1), &mut point));
            }
            let mut link = |a: usize, b: usize| {
                links.entry(a).or_default().push(b);
                links.entry(b).or_default().push(a);
            };
            match ks.len() {
                2 => link(ks[0], ks[1]),
                4 => {
                    // A saddle: the centre decides which corners connect.
                    let centre = g(0.5 * (at(i, j) + at(i + 1, j + 1))) >= 0.0;
                    if centre == c[0] {
                        link(ks[0], ks[1]);
                        link(ks[2], ks[3]);
                    } else {
                        link(ks[0], ks[3]);
                        link(ks[1], ks[2]);
                    }
                }
                _ => {}
            }
        }
    }
    // Chain the links, open chains from their ends first.
    let mut used: std::collections::HashSet<usize> = std::collections::HashSet::new();
    let mut keys: Vec<usize> = links.keys().copied().collect();
    keys.sort_unstable_by_key(|k| (links[k].len() != 1, *k));
    let mut chains: Vec<Vec<DVec2>> = Vec::new();
    for k in keys {
        if used.contains(&k) {
            continue;
        }
        let mut chain = vec![k];
        used.insert(k);
        let mut cur = k;
        while let Some(&next) = links[&cur].iter().find(|n| !used.contains(n)) {
            used.insert(next);
            chain.push(next);
            cur = next;
        }
        if chain.len() > 2 && links[&cur].contains(&k) {
            chain.push(k);
        }
        if chain.len() >= 2 {
            chains.push(chain.iter().map(|k| point[k]).collect());
        }
    }
    // Onto the contour: Newton along the gradient of `g`.
    let onto = |mut uv: DVec2| {
        let h = 1e-6 * (hi - lo).length().max(1e-3);
        for _ in 0..6 {
            let v = g(uv);
            let grad = DVec2::new(
                (g(uv + DVec2::X * h) - g(uv - DVec2::X * h)) / (2.0 * h),
                (g(uv + DVec2::Y * h) - g(uv - DVec2::Y * h)) / (2.0 * h),
            );
            let l = grad.length_squared();
            if l < 1e-300 || v.abs() < 1e-14 {
                break;
            }
            uv -= grad * (v / l);
        }
        uv
    };
    let mut out = Vec::new();
    for chain in chains {
        let mut uvs = vec![chain[0]];
        for w in chain.windows(2) {
            densify(s, w[0], w[1], chord, 0, &onto, &mut uvs);
        }
        let pts: Vec<DVec3> = uvs.iter().map(|&uv| s.eval(uv)).collect();
        if pts.len() >= 2 {
            out.push(pts);
        }
    }
    out
}

fn densify(
    s: &Surface,
    a: DVec2,
    b: DVec2,
    chord: f64,
    depth: u32,
    onto: &dyn Fn(DVec2) -> DVec2,
    out: &mut Vec<DVec2>,
) {
    let m = onto(0.5 * (a + b));
    let (pa, pb, pm) = (s.eval(a), s.eval(b), s.eval(m));
    let off = (pm - pa).reject_from(pb - pa).length();
    // Stay between the two ends (the refined point must not jump to
    // another branch of the contour).
    let sane = m.distance(0.5 * (a + b)) < a.distance(b);
    if depth < 6 && sane && off > chord {
        densify(s, a, m, chord, depth + 1, onto, out);
        densify(s, m, b, chord, depth + 1, onto, out);
    } else {
        out.push(b);
    }
}
