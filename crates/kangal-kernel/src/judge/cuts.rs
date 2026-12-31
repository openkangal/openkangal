// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plane cuts of a skin with the bend of the cut curve. The curve is not fitted:
//! its curvature follows from the skin's own derivatives (the normal curvature
//! along the cut over the sine of the angle between plane and skin).

use super::{crossing, face_of, Place};
use crate::brep::{Face, Solid};
use crate::geom::Tri;
use crate::surface::Surface;
use glam::{DMat2, DVec2, DVec3};
use std::collections::HashMap;

/// A place of a cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutPlace {
    pub at: DVec3,
    /// The unit normal of the cut within its plane.
    pub side: DVec3,
    /// 1/mm, with the sign along `side`; `None` where the plane grazes the skin.
    pub bend: Option<f64>,
}

/// Below this sine of the angle between the plane and the skin the cut grazes.
const GRAZES: f64 = 0.05;

/// The curvature of the cut of `surface` by a plane of unit normal `m`, and the
/// unit normal of the cut in the plane it is measured along. `None` where the
/// plane grazes the surface or the surface has no normal.
pub fn bend_of_cut(surface: &Surface, uv: DVec2, m: DVec3) -> Option<(f64, DVec3)> {
    let [su, sv] = surface.d1(uv);
    let n = su.cross(sv).try_normalize()?;
    let t = n.cross(m);
    if t.length() < GRAZES {
        return None;
    }
    let t = t.normalize();
    let g = DMat2::from_cols(
        DVec2::new(su.dot(su), su.dot(sv)),
        DVec2::new(su.dot(sv), sv.dot(sv)),
    );
    let way = g.inverse() * DVec2::new(t.dot(su), t.dot(sv));
    let [suu, suv, svv] = surface.d2(uv);
    let (a, b) = (way.x, way.y);
    let along = (suu * (a * a) + suv * (2.0 * a * b) + svv * (b * b)).dot(n);
    let side = m.cross(t);
    let k = along / n.dot(side);
    k.is_finite().then_some((k, side))
}

/// Points this near are one, mm.
const SAME: f64 = 1e-6;

/// The cut of `solid`, whose display triangles are `tris`, by the plane through
/// `o` with the unit normal `m`: a run of places for every piece on a face,
/// about `count` over all of them, evenly by length, both ends among them.
pub fn cut(solid: &Solid, tris: &[Tri], o: DVec3, m: DVec3, count: usize) -> Vec<Vec<CutPlace>> {
    let value = |f: &Face, uv: DVec2| Some((f.surface.eval(uv) - o).dot(m));
    let mut faces: Vec<Vec<[DVec3; 2]>> = vec![Vec::new(); solid.faces.len()];
    for tri in tris {
        let v = tri.p.map(|p| (p - o).dot(m));
        let size = tri.p[0].distance(tri.p[1]).max(tri.p[0].distance(tri.p[2]));
        // The skin may bulge off its triangle.
        if v.iter().all(|v| *v > size) || v.iter().all(|v| *v < -size) {
            continue;
        }
        let face = face_of(solid, tri);
        let corners = tri.p.map(|p| Place::near(face, p));
        // A corner in the plane counts to one side: an edge in it is met once.
        let v = corners.map(|p| super::sided((p.at - o).dot(m)));
        let mut met: Vec<DVec3> = Vec::new();
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            if (v[i] > 0.0) == (v[j] > 0.0) {
                continue;
            }
            if let Some(p) = crossing(face, corners[i], corners[j], &value) {
                if met.iter().all(|q| q.distance(p.at) > SAME) {
                    met.push(p.at);
                }
            }
        }
        if let [a, b] = met.as_slice() {
            faces[tri.face as usize].push([*a, *b]);
        }
    }
    let runs: Vec<(usize, Vec<DVec3>)> = (faces.into_iter().enumerate())
        .flat_map(|(f, pieces)| chained(&pieces).into_iter().map(move |r| (f, r)))
        .collect();
    let long = |r: &[DVec3]| r.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>();
    let whole: f64 = runs.iter().map(|r| long(&r.1)).sum();
    (runs.iter())
        .map(|(f, run)| {
            let share = long(run) / whole.max(1e-300);
            let n = ((count as f64 * share).round() as usize).max(1);
            let face = &solid.faces[*f];
            even(run, n)
                .into_iter()
                .map(|p| {
                    let place = onto(face, p, o, m);
                    let read = bend_of_cut(&face.surface, place.uv, m);
                    CutPlace {
                        at: place.at,
                        side: read.map_or(DVec3::ZERO, |r| r.1),
                        bend: read.map(|r| r.0),
                    }
                })
                .collect()
        })
        .collect()
}

/// The place of the face and the plane next to `p`.
fn onto(face: &Face, p: DVec3, o: DVec3, m: DVec3) -> Place {
    let mut place = Place::near(face, p);
    for _ in 0..6 {
        let off = (place.at - o).dot(m);
        if off.abs() < 1e-10 {
            break;
        }
        let n = face.normal(place.uv);
        let way = m - n * m.dot(n);
        if way.length_squared() < 1e-6 {
            break;
        }
        place = Place::near(face, place.at - way * (off / way.length_squared()));
    }
    place
}

/// `n + 1` points evenly along a run.
fn even(run: &[DVec3], n: usize) -> Vec<DVec3> {
    let whole: f64 = run.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut out = vec![run[0]];
    let (mut gone, mut k) = (0.0, 1);
    for w in run.windows(2) {
        let long = w[0].distance(w[1]);
        while k < n && gone + long >= whole * k as f64 / n as f64 && long > 0.0 {
            let s = (whole * k as f64 / n as f64 - gone) / long;
            out.push(w[0].lerp(w[1], s));
            k += 1;
        }
        gone += long;
    }
    out.push(run[run.len() - 1]);
    out
}

/// Segments put end to end.
pub(super) fn chained(pieces: &[[DVec3; 2]]) -> Vec<Vec<DVec3>> {
    let key = |p: DVec3| (p / (10.0 * SAME)).round().to_array().map(|x| x as i64);
    let mut ends: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    for (k, piece) in pieces.iter().enumerate() {
        for p in piece {
            ends.entry(key(*p)).or_default().push(k);
        }
    }
    let mut used = vec![false; pieces.len()];
    let next = |p: DVec3, used: &mut Vec<bool>| -> Option<DVec3> {
        // A point may have been rounded to the raster place beside.
        let [x, y, z] = key(p);
        for d in 0..27 {
            let at = [x + d % 3 - 1, y + d / 3 % 3 - 1, z + d / 9 - 1];
            for &k in ends.get(&at).into_iter().flatten() {
                if used[k] {
                    continue;
                }
                let [a, b] = pieces[k];
                let near = |q: DVec3| q.distance(p) < 10.0 * SAME;
                if near(a) || near(b) {
                    used[k] = true;
                    return Some(if near(a) { b } else { a });
                }
            }
        }
        None
    };
    let mut out = Vec::new();
    for k in 0..pieces.len() {
        if used[k] {
            continue;
        }
        used[k] = true;
        let mut run = pieces[k].to_vec();
        while let Some(p) = next(run[run.len() - 1], &mut used) {
            run.push(p);
        }
        run.reverse();
        while let Some(p) = next(run[run.len() - 1], &mut used) {
            run.push(p);
        }
        out.push(run);
    }
    out
}
