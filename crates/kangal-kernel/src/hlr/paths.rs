// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a view draws before visibility: the B-rep edges (sharp, smooth or
//! outline) and the silhouettes of the curved faces (`outline`), with the
//! points visibility is tested at.

use super::model::Model;
use super::outline::{self, Path};
use super::turns::turns;
use super::EdgeKind;
use crate::boolean::chart::FaceChart;
use crate::brep::{Edge, Solid};
use crate::curve::Curve;
use glam::DVec3;

/// One thing to draw, before it is split by visibility.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub path: Path,
    pub t0: f64,
    pub t1: f64,
    /// A closed path run once round (`t0` and `t1` the same point).
    pub closed: bool,
    pub kind: EdgeKind,
    pub source: Option<(usize, usize)>,
    /// For silhouettes, the face (solid, face) whose outline it is.
    pub face: Option<(usize, usize)>,
    /// `(t, point)` from `t0` to `t1`, at the chord tolerance.
    pub samples: Vec<(f64, DVec3)>,
    /// Where a face beside it turns away from the eye (`turns`).
    pub turns: Vec<f64>,
    /// Added to the points tested for visibility (a cosmetic thread's
    /// line is seen where the thread's surface in front of it is).
    pub lift: DVec3,
}

/// Cosine of the largest angle between the faces of a smooth edge
/// (the default tangency threshold, 0.5°).
const SMOOTH_COS: f64 = 0.999_961_923_064_171_4;

/// Every edge and silhouette of the model. Smooth edges only with `smooth`.
pub(super) fn pieces(m: &Model, smooth: bool) -> Vec<Piece> {
    // Work items: every solid's edges as one item, every face apart (the
    // contours of free-form faces are what costs).
    let mut items: Vec<(usize, Option<usize>)> = Vec::new();
    for (si, s) in m.solids.iter().enumerate() {
        items.push((si, None));
        items.extend((0..s.faces.len()).map(|fi| (si, Some(fi))));
    }
    let one = |k: usize| -> Vec<Piece> {
        let (si, face) = items[k];
        let s = m.solids[si];
        match face {
            Some(fi) => match &m.charts[si][fi] {
                Some(chart) => silhouettes(m, (si, fi), chart),
                None => Vec::new(),
            },
            None => edges(m, s, si, smooth),
        }
    };
    crate::parallel::map(items.len(), one)
        .into_iter()
        .flatten()
        .collect()
}

/// The pieces of the solid's edges.
fn edges(m: &Model, s: &Solid, si: usize, smooth: bool) -> Vec<Piece> {
    // The faces of every edge, in one pass (`Solid::edge_faces` scans all
    // faces for each edge).
    let mut faces_of: Vec<Vec<usize>> = vec![Vec::new(); s.edges.len()];
    for (f, face) in s.faces.iter().enumerate() {
        for ce in face.loops.iter().flatten() {
            if ce.edge < faces_of.len() {
                faces_of[ce.edge].push(f);
            }
        }
    }
    let mut out = Vec::new();
    for (ei, e) in s.edges.iter().enumerate() {
        if e.seam {
            continue;
        }
        let kind = edge_kind(s, &faces_of[ei], e, m.toward);
        if kind == EdgeKind::Smooth && !smooth {
            continue;
        }
        let path = Path::Curve(e.curve.clone());
        let samples = sample(&path, e.t0, e.t1, m.chord);
        out.push(Piece {
            path,
            t0: e.t0,
            t1: e.t1,
            closed: e.is_closed(),
            kind,
            source: Some((m.ids[si], ei)),
            face: None,
            samples,
            turns: turns(m, e, faces_of[ei].iter().map(|&f| &s.faces[f])),
            lift: DVec3::ZERO,
        });
    }
    out
}

/// Sharp, smooth, or (smooth, with both faces seen edge-on along it) the
/// outline of the part.
fn edge_kind(s: &Solid, faces: &[usize], e: &Edge, toward: DVec3) -> EdgeKind {
    if faces.len() != 2 || faces[0] == faces[1] {
        return EdgeKind::Sharp;
    }
    let (a, b) = (&s.faces[faces[0]], &s.faces[faces[1]]);
    let mut edge_on = true;
    for k in 1..=5 {
        let p = e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 6.0);
        let na = a.normal(a.surface.project(p));
        let nb = b.normal(b.surface.project(p));
        if na.dot(nb) < SMOOTH_COS {
            return EdgeKind::Sharp;
        }
        edge_on &= na.dot(toward).abs() < 1e-6 && nb.dot(toward).abs() < 1e-6;
    }
    if edge_on {
        EdgeKind::Silhouette
    } else {
        EdgeKind::Smooth
    }
}

/// Samples of the path on `[t0, t1]`: uniform for circles (by the chord
/// tolerance), the vertices for polylines, adaptive bisection otherwise.
pub(super) fn sample(path: &Path, t0: f64, t1: f64, chord: f64) -> Vec<(f64, DVec3)> {
    let at = |t: f64| (t, path.eval(t));
    match path {
        Path::Curve(Curve::Line(_)) => vec![at(t0), at(t1)],
        Path::Curve(Curve::Circle(c)) => {
            let step = 2.0 * (1.0 - (chord / c.radius).min(1.0)).acos();
            let n = ((t1 - t0) / step.max(1e-9)).ceil().clamp(8.0, 4096.0) as usize;
            (0..=n)
                .map(|k| at(t0 + (t1 - t0) * k as f64 / n as f64))
                .collect()
        }
        Path::Poly(p) => (0..p.len()).map(|i| (i as f64, p[i])).collect(),
        Path::Curve(_) => {
            let n0 = 32;
            let mut out = vec![at(t0)];
            for k in 0..n0 {
                let a = t0 + (t1 - t0) * k as f64 / n0 as f64;
                let b = t0 + (t1 - t0) * (k + 1) as f64 / n0 as f64;
                subdivide(path, at(a), at(b), chord, 0, &mut out);
            }
            out
        }
    }
}

fn subdivide(
    path: &Path,
    a: (f64, DVec3),
    b: (f64, DVec3),
    chord: f64,
    depth: u32,
    out: &mut Vec<(f64, DVec3)>,
) {
    let tm = 0.5 * (a.0 + b.0);
    let pm = path.eval(tm);
    let off = (pm - a.1).reject_from(b.1 - a.1).length();
    if depth < 10 && (off > chord || !off.is_finite()) {
        subdivide(path, a, (tm, pm), chord, depth + 1, out);
        subdivide(path, (tm, pm), b, chord, depth + 1, out);
    } else {
        out.push(b);
    }
}

/// The silhouettes of face `fi` of solid `si`.
fn silhouettes(m: &Model, (si, fi): (usize, usize), chart: &FaceChart) -> Vec<Piece> {
    let near = 1e-6 * m.diag.max(1.0);
    outline::of_face(m.solids[si], fi, chart, m.toward, m.chord, near)
        .into_iter()
        .map(|(k, o)| Piece {
            samples: sample(&o.path, o.t0, o.t1, m.chord),
            path: o.path,
            t0: o.t0,
            t1: o.t1,
            closed: o.closed,
            kind: EdgeKind::Silhouette,
            source: Some((m.ids[si], super::silhouette_source(fi, k))),
            face: Some((si, fi)),
            turns: Vec::new(),
            lift: DVec3::ZERO,
        })
        .collect()
}
