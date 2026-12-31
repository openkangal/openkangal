// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plain block that stands for a body until its mesh for the screen is
//! there (docs/design/view-display.md §7, "Smooth by itself").
//!
//! Decision: a skin over the outermost points of the body, and not its box.
//! The corners of the box of a ring stand outside the casing around it, and
//! were seen as lines across the casing. No point of this skin is farther out
//! than the body itself, so what covers the body covers the block.

use super::*;
use kangal_core::kernel::geom::Tri;
use std::f64::consts::{PI, TAU};

/// The colour of a block: of no part and of no selection.
pub(super) const GREY: Color32 = Color32::from_rgb(150, 150, 150);
/// How many of the triangles of the body are looked at.
///
/// Decision: some hundreds, picked evenly, whatever the body has. It stands
/// for a moment only, and is made on the thread of the window.
const LOOKED_AT: usize = 600;
/// The directions looked for the outermost points in: round the axis, and
/// from pole to pole.
const ROUND: usize = 24;
const RINGS: usize = 9;

/// The block of `shape`, in its place, with its normals.
pub(super) fn block(shape: &Built) -> finer::Placement {
    let count = shape.mesh.count();
    let step = count.div_ceil(LOOKED_AT).max(1);
    let points: Vec<DVec3> = (0..count)
        .step_by(step)
        .flat_map(|i| shape.mesh.tri(i).p)
        .collect();
    let tris = skin(&points);
    let normals = tris.iter().map(|t| [t.normal; 3]).collect();
    let mesh = Mesh {
        tris,
        ..Default::default()
    };
    finer::Placement::Moved(mesh, Arc::new(normals))
}

/// A closed skin over the outermost of `points`: a net over all directions,
/// each knot of it at the point farthest out there.
fn skin(points: &[DVec3]) -> Vec<Tri> {
    let none = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    let (lo, hi) = (points.iter()).fold(none, |(lo, hi), &p| (lo.min(p), hi.max(p)));
    let size = hi - lo;
    if points.is_empty() || !size.is_finite() {
        return Vec::new();
    }
    // The poles lie on the axis across which the body is most even: that of a
    // wheel, whose rim is then as round as the net is fine.
    let uneven = |k: usize| (size[(k + 1) % 3] - size[(k + 2) % 3]).abs();
    let axis = (0..3)
        .min_by(|&a, &b| uneven(a).total_cmp(&uneven(b)))
        .unwrap_or(2);
    let farthest = |ring: usize, k: usize| {
        let (up, turn) = (
            PI * ring as f64 / RINGS as f64,
            TAU * k as f64 / ROUND as f64,
        );
        let mut d = DVec3::ZERO;
        d[axis] = up.cos();
        d[(axis + 1) % 3] = up.sin() * turn.cos();
        d[(axis + 2) % 3] = up.sin() * turn.sin();
        let far = |p: &&DVec3| p.dot(d);
        let found = points.iter().max_by(|a, b| far(a).total_cmp(&far(b)));
        *found.expect("there are points")
    };
    let net: Vec<Vec<DVec3>> = (0..=RINGS)
        .map(|ring| match ring {
            // A pole is one point.
            0 | RINGS => vec![farthest(ring, 0); ROUND],
            _ => (0..ROUND).map(|k| farthest(ring, k)).collect(),
        })
        .collect();
    let mut tris = Vec::new();
    for pair in net.windows(2) {
        for k in 0..ROUND {
            let next = (k + 1) % ROUND;
            let [a, b] = [pair[0][k], pair[0][next]];
            let [c, d] = [pair[1][k], pair[1][next]];
            for p in [[a, c, d], [a, d, b]] {
                let normal = (p[1] - p[0]).cross(p[2] - p[0]);
                // Neighbours often find the same point.
                if let Some(normal) = normal.try_normalize() {
                    tris.push(Tri { p, normal, face: 0 });
                }
            }
        }
    }
    tris
}

#[cfg(test)]
mod tests {
    use super::super::finer::tests::ring;
    use super::*;

    /// The block of a ring of 200 mm radius and 10 mm height is a disc that
    /// stays within it, closed, with its skin outwards.
    #[test]
    fn the_block_of_a_ring_does_not_stick_out_of_it() {
        let s = ring();
        let block = block(&s.cx.build.shapes[0]);
        let mesh = block.mesh();
        assert!(mesh.edges.is_empty() && !mesh.tris.is_empty());
        assert_eq!(mesh.tris.len(), block.normals().len());
        for p in mesh.tris.iter().flat_map(|t| t.p) {
            assert!(p.truncate().length() <= 200.0 + 1e-6, "{p}");
            assert!((-1e-6..=10.0 + 1e-6).contains(&p.z), "{p}");
        }
        let six = |t: &Tri| t.p[0].dot(t.p[1].cross(t.p[2]));
        let volume = mesh.tris.iter().map(six).sum::<f64>() / 6.0;
        let disc = PI * 200.0 * 200.0 * 10.0;
        assert!(volume > 0.85 * disc && volume <= disc, "{volume} of {disc}");
    }

    #[test]
    fn nothing_and_a_flat_sheet_have_a_block_too() {
        assert!(skin(&[]).is_empty());
        let flat = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::X + DVec3::Y];
        assert!(skin(&flat).iter().all(|t| t.p.iter().all(|p| p.z == 0.0)));
    }
}
