// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cross section of a swept fillet or chamfer as control points: a
//! circular arc, a conic, a segment, or a curve that meets both faces with
//! their own curvature (docs/design/fillet-options.md §2).

use super::general::Section;
use crate::brep::Face;
use crate::intersect::normal_curvature;
use glam::DVec3;

/// The shape of a fillet's cross section.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SectionShape {
    /// The rolling ball's own arc.
    #[default]
    Circular,
    /// A conic through the ball's contacts, tangent to both faces there.
    /// The parameter says how far towards the corner it reaches: 0.5 is a
    /// parabola, less an arc of an ellipse, more one of a hyperbola.
    Conic(f64),
    /// A curve from contact to contact with the faces' own tangents and
    /// curvatures; the tension says how far it keeps to them.
    Curvature(f64),
    /// A straight line: a chamfer's section (`super::shaped::chamfer`).
    Flat,
}

impl SectionShape {
    /// The values a conic's parameter and a curvature continuous section's
    /// tension may take.
    pub const RANGE: [f64; 2] = [0.05, 0.95];

    pub(super) fn valid(&self) -> bool {
        match *self {
            SectionShape::Circular | SectionShape::Flat => true,
            SectionShape::Conic(x) | SectionShape::Curvature(x) => {
                (Self::RANGE[0]..=Self::RANGE[1]).contains(&x)
            }
        }
    }
}

/// How a face bends at a contact, across the edge.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bend {
    /// The face's outward normal.
    pub normal: DVec3,
    /// Its normal curvature along the section, positive towards `normal`.
    pub curvature: f64,
}

/// One section with the control points of its curve, a rational Bezier
/// curve from the contact on side 0 to the one on side 1.
#[derive(Clone, Copy, Debug)]
pub(super) struct Profile {
    pub sec: Section,
    rows: [(DVec3, f64); 6],
    count: usize,
}

impl Profile {
    /// The section as it is: the ball's arc, or a chamfer's segment.
    pub fn plain(sec: Section) -> Profile {
        let [a, m, b] = sec.pts;
        let mut rows = [(DVec3::ZERO, 1.0); 6];
        rows[..3].copy_from_slice(&[(a, 1.0), (m, sec.w), (b, 1.0)]);
        Profile {
            sec,
            rows,
            count: 3,
        }
    }

    /// The conic of parameter `rho` through the contacts of the ball's
    /// section `sec`.
    pub fn conic(mut sec: Section, rho: f64) -> Profile {
        sec.w = rho / (1.0 - rho);
        Profile::plain(sec)
    }

    /// The curve of degree 5 between the contacts of the ball's section
    /// `sec` that has there the tangents of the section and the curvatures
    /// of the faces. Its second control points divide the way to the
    /// corner of the tangents by `tension / 2`, the third by `tension`.
    pub fn curvature(sec: Section, tension: f64, bends: [Bend; 2]) -> Profile {
        let [a, corner, b] = sec.pts;
        let side = |p: DVec3, bend: Bend| {
            let first = (corner - p) * (0.5 * tension);
            // The second derivative at the end, 20 (P2 - 2 P1 + P0), must
            // stand off the face by the curvature times the speed squared.
            let off = 1.25 * first.length_squared() * bend.curvature;
            (p + first, p + first * 2.0 + bend.normal * off)
        };
        let ((a1, a2), (b1, b2)) = (side(a, bends[0]), side(b, bends[1]));
        Profile {
            sec,
            rows: [a, a1, a2, b2, b1, b].map(|p| (p, 1.0)),
            count: 6,
        }
    }

    /// The control points and their weights.
    pub fn rows(&self) -> &[(DVec3, f64)] {
        &self.rows[..self.count]
    }

    /// The point at `v` in `[0, 1]`.
    pub fn eval(&self, v: f64) -> DVec3 {
        let n = self.count - 1;
        let mut h: [(DVec3, f64); 6] = self.rows.map(|(p, w)| (p * w, w));
        for left in (1..=n).rev() {
            for i in 0..left {
                h[i] = (
                    h[i].0.lerp(h[i + 1].0, v),
                    h[i].1 + (h[i + 1].1 - h[i].1) * v,
                );
            }
        }
        h[0].0 / h[0].1
    }
}

/// Where the face beside a fillet changes to one of another curvature, the
/// part of the jump the sections `off` from there take up: a half right at
/// the place, none from `reach` on.
pub(super) fn easing(off: f64, reach: f64) -> f64 {
    let left = (1.0 - off / reach).max(0.0);
    0.5 * left * left * (3.0 - 2.0 * left)
}

/// The normal curvature of `face` at its point nearest to `p` in the
/// direction `along`, positive towards the outward normal, with that normal.
pub(super) fn bend(face: &Face, p: DVec3, along: DVec3) -> Option<Bend> {
    let uv = face.surface.project(p);
    let normal = face.normal(uv);
    let t = along.reject_from_normalized(normal).try_normalize()?;
    let curvature = normal_curvature(&face.surface, p, normal, t)?;
    Some(Bend { normal, curvature })
}
