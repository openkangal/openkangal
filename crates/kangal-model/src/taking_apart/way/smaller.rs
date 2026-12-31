// SPDX-License-Identifier: AGPL-3.0-or-later
//! A body made smaller by a little on all sides, so that what it touches in the
//! product leaves it a gap (docs/design/way-out.md, "Contact").

use super::tree::Tri;
use glam::{DMat3, DVec3};
use std::collections::HashMap;

/// Corners nearer than this are one, mm.
const SAME: f64 = 1e-5;

/// `tris` with every face moved in by `by`. A corner goes to where the moved
/// faces that meet in it come nearest to meeting again.
pub fn smaller(tris: &[Tri], by: f64) -> Vec<Tri> {
    let key = |p: DVec3| (p / SAME).round().to_array().map(|v| v as i64);
    let volume: f64 = tris.iter().map(|t| t[0].dot(t[1].cross(t[2]))).sum();
    // A mesh that is inside out.
    let out = if volume < 0.0 { -1.0 } else { 1.0 };
    let mut meet: HashMap<[i64; 3], Vec<DVec3>> = HashMap::new();
    for t in tris {
        let normal = (t[1] - t[0]).cross(t[2] - t[0]).try_normalize();
        let Some(normal) = normal.map(|n| n * out) else {
            continue;
        };
        for p in t {
            let own = meet.entry(key(*p)).or_default();
            // One face counts once, however many triangles it has there.
            if !own.iter().any(|n| n.dot(normal) > 1.0 - 1e-6) {
                own.push(normal);
            }
        }
    }
    let moved: HashMap<[i64; 3], DVec3> = meet
        .into_iter()
        .map(|(k, normals)| (k, inwards(&normals) * by))
        .collect();
    let place = |p: DVec3| p + moved.get(&key(p)).copied().unwrap_or_default();
    tris.iter().map(|t| t.map(place)).collect()
}

/// The v with n . v = -1 for all `normals`, as nearly as can be.
fn inwards(normals: &[DVec3]) -> DVec3 {
    // A little is added so that directions no face speaks of stay as they are.
    let mut m = DMat3::from_diagonal(DVec3::splat(1e-6));
    let mut sum = DVec3::ZERO;
    for n in normals {
        m += DMat3::from_cols(*n * n.x, *n * n.y, *n * n.z);
        sum -= *n;
    }
    // At the tip of a needle the faces meet again far away.
    (m.inverse() * sum).clamp_length_max(3.0)
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::piece;
    use super::super::tree::bounds;
    use super::*;

    #[test]
    fn a_block_loses_as_much_on_every_side() {
        let block = piece(&[[[0.0; 3], [10.0, 20.0, 30.0]]]).tris;
        let (lo, hi) = bounds(&smaller(&block, 0.1));
        assert!((lo - DVec3::splat(0.1)).length() < 1e-4, "{lo}");
        let far = DVec3::new(9.9, 19.9, 29.9);
        assert!((hi - far).length() < 1e-4, "{hi}");
        // Inside out it is the same body.
        let turned: Vec<Tri> = block.iter().map(|[a, b, c]| [*a, *c, *b]).collect();
        let (lo, _) = bounds(&smaller(&turned, 0.1));
        assert!((lo - DVec3::splat(0.1)).length() < 1e-4, "{lo}");
    }
}
