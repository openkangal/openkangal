// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outlines of round faces where no shading shows them (Hidden Lines
//! Removed): the lines along which a bent face turns away from the eye.
//! They run along the triangles the face is drawn with, so they end the
//! picture exactly where the hidden surface does (docs/design/view-display.md,
//! "Styles").

use super::*;
use std::collections::HashMap;

/// Two triangles leaning further apart than this (cosine, about 40 degrees)
/// across the border of two faces meet in a sharp edge, which is drawn as
/// one.
const SMOOTH: f64 = 0.77;

/// A line of a mesh between two triangles of a bent face, or of two faces
/// that run into each other.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Bend {
    ends: [DVec3; 2],
    normals: [DVec3; 2],
}

/// The lines of `mesh` that can be part of an outline.
pub(super) fn bends(mesh: &Mesh) -> Vec<Bend> {
    let key = |p: DVec3| (p + DVec3::ZERO).to_array().map(f64::to_bits);
    let mut open: HashMap<[[u64; 3]; 2], (u32, DVec3)> = HashMap::new();
    let mut out = Vec::new();
    for t in &mesh.tris {
        for k in 0..3 {
            let (a, b) = (t.p[k], t.p[(k + 1) % 3]);
            let (ka, kb) = (key(a), key(b));
            if ka == kb {
                continue;
            }
            // The triangle beside it runs along the line the other way.
            let Some((face, normal)) = open.remove(&[kb, ka]) else {
                open.insert([ka, kb], (t.face, t.normal));
                continue;
            };
            let along = normal.dot(t.normal);
            let bent = along < 1.0 - 1e-12;
            if bent && (face == t.face || along > SMOOTH) {
                out.push(Bend {
                    ends: [a, b],
                    normals: [normal, t.normal],
                });
            }
        }
    }
    out
}

impl Camera {
    /// The lines of `bends` along which the face turns away from the eye.
    pub(super) fn outlines<'a>(
        &'a self,
        bends: &'a [Bend],
    ) -> impl Iterator<Item = [DVec3; 2]> + 'a {
        (bends.iter())
            .filter(|b| {
                let [m, n] = b.normals;
                self.facing(b.ends[0], m) != self.facing(b.ends[0], n)
            })
            .map(|b| b.ends)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_core::kernel::geom::Frame;
    use kangal_core::kernel::primitive::make_cylinder;
    use kangal_core::kernel::tess::tessellate;

    fn camera(from: DVec3, up: DVec3) -> Camera {
        Camera {
            target: DVec3::ZERO,
            rot: looking(up.cross(from), up),
            scale: 3.0,
            eye: EYE_DISTANCE,
            perspective: false,
        }
    }

    fn length(lines: impl Iterator<Item = [DVec3; 2]>) -> f64 {
        lines.map(|[a, b]| a.distance(b)).sum()
    }

    /// A cylinder seen from its side has two outlines as long as itself, one
    /// on each side; its sharp rims are edges, not outlines.
    #[test]
    fn a_cylinder_has_an_outline_on_each_side() {
        let solid = make_cylinder(&Frame::WORLD, 10.0, 25.0).unwrap();
        let bends = bends(&tessellate(&solid));
        // A little off the corners of the facets.
        let from = DVec3::new(1.0, 0.013, 0.0);
        let cam = camera(from, DVec3::Z);
        let lines: Vec<_> = cam.outlines(&bends).collect();
        let total = length(lines.iter().copied());
        assert!((total - 50.0).abs() < 1e-9, "{total}");
        for side in [-1.0, 1.0] {
            let one = (lines.iter().copied()).filter(|[a, _]| a.y * side > 0.0);
            assert!((length(one) - 25.0).abs() < 1e-9);
        }
        // They lie where the cylinder ends, within a facet.
        assert!(lines.iter().flatten().all(|p| p.y.abs() > 9.8));
    }

    /// Near by, less than half of the cylinder is seen: its outlines are
    /// nearer to the eye.
    #[test]
    fn an_eye_near_by_sees_less_of_a_cylinder() {
        let solid = make_cylinder(&Frame::WORLD, 10.0, 25.0).unwrap();
        let bends = bends(&tessellate(&solid));
        let mut cam = camera(DVec3::new(1.0, 0.013, 0.0), DVec3::Z);
        cam.perspective = true;
        cam.eye = 3.0 * 20.0;
        let distance = cam.eye_distance();
        assert!(distance > 10.0);
        // Tangents from the eye touch at x = r^2 / d.
        let touch = 100.0 / distance;
        for p in cam.outlines(&bends).flatten() {
            assert!((p.x - touch).abs() < 1.5, "{p} but {touch}");
        }
        assert!(cam.outlines(&bends).count() > 0);
    }

    #[test]
    fn a_ball_is_outlined_by_a_circle() {
        let solid = kangal_core::kernel::primitive::make_sphere(&Frame::WORLD, 10.0).unwrap();
        let bends = bends(&tessellate(&solid));
        let from = DVec3::new(1.0, 0.7, 0.4).normalize();
        let up = (DVec3::Z - from * from.z).normalize();
        let cam = camera(from, up);
        let mut round = 0.0;
        for [a, b] in cam.outlines(&bends) {
            let off = a.dot(from);
            assert!(off.abs() < 2.0, "near the great circle, not {off} from it");
            // The way round it, as seen.
            let (a, b) = (a - from * a.dot(from), b - from * b.dot(from));
            round += from.dot(a.cross(b)).atan2(a.dot(b)).abs();
        }
        assert!(round > 0.999 * std::f64::consts::TAU, "{round}");
    }
}
