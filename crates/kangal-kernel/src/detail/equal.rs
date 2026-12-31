// SPDX-License-Identifier: AGPL-3.0-or-later
//! Are two solids one and the same (docs/design/found-features.md, "The
//! proof")? Volume alone does not tell: a hole beside its place takes the same
//! volume. So every surface needs its partner too, with the same area and the
//! same middle.

use crate::brep::{Face, FaceId, Solid};
use crate::measure::{face_properties, solid_properties};
use crate::surface::Surface;
use glam::DVec3;

/// How far a face may lie beside its partner, mm.
const GAP: f64 = 1e-3;

/// All faces of a solid on one surface: files and booleans cut a face into
/// pieces where they like.
struct Skin<'a> {
    face: &'a Face,
    points: Vec<DVec3>,
    area: f64,
    /// Area times middle.
    moment: DVec3,
    rim: f64,
}

/// Is `b` the solid `a`? `area`: that of the faces that were made anew, within
/// whose skin the volume may differ by the gap.
pub fn is_same(a: &Solid, b: &Solid, area: f64) -> bool {
    let (Some(p), Some(q)) = (solid_properties(a), solid_properties(b)) else {
        return false;
    };
    if (p.volume - q.volume).abs() > 1e-7 * p.volume.abs() + GAP * area {
        return false;
    }
    let (Some(one), Some(other)) = (skins(a), skins(b)) else {
        return false;
    };
    let mut free = vec![true; other.len()];
    one.len() == other.len()
        && one.iter().all(|s| {
            let partner = (0..other.len()).find(|&k| free[k] && s.is(&other[k]));
            partner.is_some_and(|k| std::mem::replace(&mut free[k], false))
        })
}

/// The area of `faces` of `solid`.
pub fn area_of(solid: &Solid, faces: &[FaceId]) -> f64 {
    let areas = faces.iter().filter_map(|f| face_properties(solid, *f));
    areas.map(|p| p.area).sum()
}

/// `None` when a face cannot be measured.
fn skins(solid: &Solid) -> Option<Vec<Skin<'_>>> {
    let mut out: Vec<Skin> = Vec::new();
    for (f, face) in solid.faces.iter().enumerate() {
        let p = face_properties(solid, f)?;
        let one = Skin {
            face,
            points: points(solid, f),
            area: p.area,
            moment: p.centroid * p.area,
            rim: p.perimeter,
        };
        match out.iter_mut().find(|s| s.lies_on(&one)) {
            Some(s) => {
                s.area += one.area;
                s.moment += one.moment;
                s.rim += one.rim;
            }
            None => out.push(one),
        }
    }
    Some(out)
}

/// At least nine points of the border of a face, where there are edges.
fn points(solid: &Solid, f: FaceId) -> Vec<DVec3> {
    let uses = solid.faces[f].loops.iter().flatten();
    let edges: Vec<_> = uses.map(|c| &solid.edges[c.edge]).collect();
    let each = 9usize.div_ceil(edges.len().max(1));
    let on = |k: usize| (k as f64 + 0.37) / each as f64;
    edges
        .iter()
        .flat_map(|e| (0..each).map(move |k| e.eval(e.t0 + (e.t1 - e.t0) * on(k))))
        .collect()
}

fn way_out(face: &Face, p: DVec3) -> DVec3 {
    face.normal(face.surface.project(p))
}

impl Skin<'_> {
    /// Do both lie on one surface, with the material on the same side?
    fn lies_on(&self, other: &Skin) -> bool {
        let kind = |s: &Surface| std::mem::discriminant(s);
        let on = |a: &Skin, b: &Skin| {
            a.points.iter().all(|p| {
                b.face.surface.distance(*p) <= GAP
                    && way_out(a.face, *p).dot(way_out(b.face, *p)) > 1.0 - 1e-5
            })
        };
        kind(&self.face.surface) == kind(&other.face.surface) && on(self, other) && on(other, self)
    }

    fn is(&self, other: &Skin) -> bool {
        // A border moved by the gap changes so much area.
        let slack = 1e-6 * self.area + GAP * self.rim.max(other.rim);
        let middle = |s: &Skin| s.moment / s.area.max(f64::MIN_POSITIVE);
        let apart = middle(self).distance(middle(other));
        let size = self.points.iter().map(|p| p.distance(middle(self)));
        let wide = size.fold(0.0, f64::max);
        (self.area - other.area).abs() <= slack
            && apart * self.area <= slack * wide.max(GAP) + GAP * self.area
            && self.lies_on(other)
    }
}
