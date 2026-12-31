// SPDX-License-Identifier: AGPL-3.0-or-later
//! The occluders of a view: every face of every solid, found through a BVH
//! over their triangles and then hit exactly where the surface allows.

use super::{HlrError, ViewFrame};
use crate::boolean::chart::{FaceChart, Where};
use crate::brep::Solid;
use crate::bvh::Bvh;
use crate::curve::{Curve, Line};
use crate::geom::{ray_triangle, Ray, Tri};
use crate::intersect::{curve_surface, signed_distance, Contact};
use crate::surface::Surface;
use crate::tess::tessellate;
use glam::DVec3;

/// The solids of a view with what the visibility tests need.
pub(super) struct Model<'a> {
    pub solids: Vec<&'a Solid>,
    /// For every solid, its index in the caller's list (named in `source`).
    pub ids: Vec<usize>,
    /// For every solid and face, its parameter-plane chart (`None` when the
    /// face cannot be mapped: then only its triangles occlude).
    pub charts: Vec<Vec<Option<FaceChart>>>,
    tris: Vec<Tri>,
    /// For every triangle, its solid and face.
    owner: Vec<(usize, usize)>,
    bvh: Bvh,
    /// Toward the eye.
    pub toward: DVec3,
    /// Diagonal of the model's box (mm).
    pub diag: f64,
    /// Chord tolerance of the projected curves (mm).
    pub chord: f64,
    /// Hits closer than this to the tested point are its own faces.
    pub eps: f64,
    /// How far the triangles may lie from the exact faces.
    pad: f64,
}

impl<'a> Model<'a> {
    pub fn new(
        solids: &[&'a Solid],
        ids: &[usize],
        frame: &ViewFrame,
    ) -> Result<Model<'a>, HlrError> {
        let mut tris = Vec::new();
        let mut owner = Vec::new();
        let mut charts = Vec::new();
        let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
        for (si, s) in solids.iter().enumerate() {
            let mesh = tessellate(s);
            let mut has = vec![false; s.faces.len()];
            for t in &mesh.tris {
                let f = t.face as usize;
                if f < has.len() {
                    has[f] = true;
                }
                for p in t.p {
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
                tris.push(*t);
                owner.push((si, f));
            }
            for &v in &s.vertices {
                lo = lo.min(v);
                hi = hi.max(v);
            }
            let make = |fi: usize| FaceChart::new(&s.vertices, &s.edges, &s.faces[fi]).ok();
            let row = crate::parallel::map(s.faces.len(), make);
            if let Some(fi) = (0..row.len()).find(|&fi| row[fi].is_none() && !has[fi]) {
                return Err(HlrError::Face(ids[si], fi));
            }
            charts.push(row);
        }
        let diag = if lo.x.is_finite() {
            (hi - lo).length().max(1e-3)
        } else {
            1.0
        };
        let boxes: Vec<_> = tris
            .iter()
            .map(|t| {
                let [a, b, c] = t.p;
                (a.min(b).min(c), a.max(b).max(c))
            })
            .collect();
        let chord = (1e-4 * diag).clamp(1e-4, 0.005);
        Ok(Model {
            solids: solids.to_vec(),
            ids: ids.to_vec(),
            charts,
            bvh: Bvh::new(&boxes),
            tris,
            owner,
            toward: -frame.look(),
            diag,
            chord,
            eps: 1e-4 + 1e-6 * diag,
            // The sagitta of the tessellation (64 segments a turn) is
            // 0.12 % of a radius; the model diagonal bounds the radii.
            pad: 2e-3 * diag + 1e-3,
        })
    }

    /// Whether some face lies between `q` and the eye.
    pub fn hidden(&self, q: DVec3) -> bool {
        let ray = Ray {
            origin: q,
            dir: self.toward,
        };
        let mut cand: Vec<usize> = Vec::new();
        self.bvh.query(&ray, |_| self.pad, |i| cand.push(i));
        if cand.is_empty() {
            return false;
        }
        // Grouped by face, the faces whose triangles the ray itself hits
        // first: they are the likely occluders, and one is enough.
        let hits: Vec<Option<f64>> = cand
            .iter()
            .map(|&i| ray_triangle(&ray, &self.tris[i]))
            .collect();
        let mut order: Vec<usize> = (0..cand.len()).collect();
        order.sort_unstable_by_key(|&k| (hits[k].is_none(), self.owner[cand[k]], cand[k]));
        let mut done: Vec<(usize, usize)> = Vec::new();
        for (n, &k) in order.iter().enumerate() {
            let (si, fi) = self.owner[cand[k]];
            if done.contains(&(si, fi)) {
                continue;
            }
            done.push((si, fi));
            let face = &self.solids[si].faces[fi];
            let chart = self.charts[si][fi].as_ref();
            let inside = |p: DVec3| match chart {
                Some(c) => !matches!(c.contains(p), Where::Out),
                None => true,
            };
            if chart.is_some() {
                if let Some(ts) = exact_hits(&face.surface, q, self.toward) {
                    if ts
                        .iter()
                        .any(|&t| t > self.eps && inside(q + self.toward * t))
                    {
                        return true;
                    }
                    continue;
                }
            }
            // Free-form faces (and faces without a chart): the triangles'
            // hits, moved onto the exact surface where it crosses the ray
            // near them.
            for &k2 in &order[n..] {
                if self.owner[cand[k2]] != (si, fi) {
                    continue;
                }
                let Some(tm) = hits[k2] else {
                    continue;
                };
                let t = match chart {
                    Some(_) => match refine(&face.surface, q, self.toward, tm, self.pad) {
                        Some(t) => t,
                        None => continue,
                    },
                    None => tm,
                };
                let floor = if chart.is_some() { self.eps } else { self.pad };
                if t > floor && inside(q + self.toward * t) {
                    return true;
                }
            }
        }
        false
    }
}

/// Distances along the ray `q + t·d` (`t` of any sign) to the surface, for
/// the surfaces with closed-form or exact hits; `None` for free-form ones.
/// Tangent contacts (the ray grazing the surface) are left out.
fn exact_hits(s: &Surface, q: DVec3, d: DVec3) -> Option<Vec<f64>> {
    let quadratic = |a: f64, b: f64, c: f64| -> Vec<f64> {
        if a.abs() < 1e-14 {
            return if b.abs() < 1e-14 {
                Vec::new()
            } else {
                vec![-c / b]
            };
        }
        let disc = b * b - 4.0 * a * c;
        if disc <= 0.0 {
            return Vec::new();
        }
        let r = disc.sqrt();
        // The stable pair of roots.
        let k = -0.5 * (b + b.signum() * r);
        if k == 0.0 {
            return vec![0.0];
        }
        vec![k / a, c / k]
    };
    match s {
        Surface::Plane(pl) => {
            let n = pl.normal();
            let den = n.dot(d);
            if den.abs() < 1e-12 {
                return Some(Vec::new());
            }
            Some(vec![(pl.origin - q).dot(n) / den])
        }
        Surface::Cylinder(c) => {
            let f = &c.frame;
            let r = q - f.origin;
            let (px, py, dx, dy) = (r.dot(f.x), r.dot(f.y), d.dot(f.x), d.dot(f.y));
            let a = dx * dx + dy * dy;
            if a < 1e-14 {
                return Some(Vec::new());
            }
            Some(quadratic(
                a,
                2.0 * (px * dx + py * dy),
                px * px + py * py - c.radius * c.radius,
            ))
        }
        Surface::Sphere(sp) => {
            let r = q - sp.frame.origin;
            Some(quadratic(
                d.length_squared(),
                2.0 * r.dot(d),
                r.length_squared() - sp.radius * sp.radius,
            ))
        }
        Surface::Cone(c) => {
            let f = &c.frame;
            let r = q - f.origin;
            let (px, py, pz) = (r.dot(f.x), r.dot(f.y), r.dot(f.z));
            let (dx, dy, dz) = (d.dot(f.x), d.dot(f.y), d.dot(f.z));
            let k = c.half_angle.tan();
            let r0 = c.radius + k * pz;
            let a = dx * dx + dy * dy - k * k * dz * dz;
            let b = 2.0 * (px * dx + py * dy - k * dz * r0);
            let cc = px * px + py * py - r0 * r0;
            // Only the nappe: the radius at the hit is not negative.
            Some(
                quadratic(a, b, cc)
                    .into_iter()
                    .filter(|t| c.radius + k * (pz + t * dz) >= -1e-9)
                    .collect(),
            )
        }
        Surface::Torus(_) => {
            let line = Curve::Line(Line { origin: q, dir: d });
            match curve_surface(&line, s) {
                Ok(r) if r.on_surface.is_none() => Some(
                    r.hits
                        .into_iter()
                        .filter(|h| !matches!(h.contact, Contact::Tangent))
                        .map(|h| h.t)
                        .collect(),
                ),
                Ok(_) => Some(Vec::new()),
                Err(_) => None,
            }
        }
        _ => None,
    }
}

/// The exact crossing of the ray with a free-form surface near the
/// triangle's hit `tm`: the signed distance is asked in even steps to both
/// sides up to `pad`, and the change of its sign nearest to `tm` closed in
/// on. `None` when there is none (the ray grazes the face).
fn refine(s: &Surface, q: DVec3, d: DVec3, tm: f64, pad: f64) -> Option<f64> {
    const STEPS: usize = 4;
    let g = |t: f64| signed_distance(s, q + d * t);
    let mid = (tm, g(tm));
    let (mut before, mut after) = (mid, mid);
    for k in 1..=STEPS {
        let step = pad * k as f64 / STEPS as f64;
        let mut found: Option<f64> = None;
        for (side, dir) in [(&mut before, -1.0), (&mut after, 1.0)] {
            let t = tm + dir * step;
            let v = (t, g(t));
            if side.1 == 0.0 || v.1.signum() != side.1.signum() {
                let r = root(&g, v, *side);
                if found.is_none_or(|x| (r - tm).abs() < (x - tm).abs()) {
                    found = Some(r);
                }
            }
            *side = v;
        }
        // Those of a farther step are farther.
        if found.is_some() {
            return found;
        }
    }
    None
}

/// The zero of `g` between two points of different sign, by false position
/// with a halved end (Illinois), halving the interval when that stalls.
fn root(g: &dyn Fn(f64) -> f64, mut a: (f64, f64), mut b: (f64, f64)) -> f64 {
    for k in 0..60 {
        if b.1 == 0.0 {
            return b.0;
        }
        if (b.0 - a.0).abs() <= 1e-12 * (1.0 + b.0.abs()) {
            break;
        }
        let t = if k % 4 == 3 || k > 12 {
            0.5 * (a.0 + b.0)
        } else {
            b.0 - b.1 * (b.0 - a.0) / (b.1 - a.1)
        };
        let v = g(t);
        // The first point keeps the other sign; held twice, it counts half.
        if v.signum() == b.1.signum() {
            a.1 *= 0.5;
        } else {
            a = b;
        }
        b = (t, v);
        if v.abs() <= 1e-13 {
            break;
        }
    }
    b.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_root_between_two_signs_is_found() {
        for (f, a, b, want) in [
            ((|x| x * x - 2.0) as fn(f64) -> f64, 0.0, 3.0, 2f64.sqrt()),
            (|x| (x - 1.0).powi(3), -1.0, 5.0, 1.0),
            (|x| if x < 0.3 { -1.0 } else { 1e-3 }, 0.0, 1.0, 0.3),
        ] {
            let got = root(&f, (a, f(a)), (b, f(b)));
            assert!((got - want).abs() < 1e-3, "{got} {want}");
        }
    }
}
