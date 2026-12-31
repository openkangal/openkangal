// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a face turns away from the eye along one of its edges
//! (docs/design/drafting.md, "Visibility"). The outline of the face starts
//! there, so the edge may go from seen to hidden, and the outline only
//! touches it: no crossing in the view plane tells it.

use super::model::Model;
use crate::brep::{Edge, Face};
use crate::surface::Surface;

/// How many steps a face's normal is looked at along an edge. Between two
/// of them it turns to or from the eye once at most: a circle does so twice
/// in a turn.
const STEPS: usize = 32;
/// The same for a free-form face, where each look costs a projection.
const STEPS_FREE: usize = 12;
/// A face within this of edge-on (cosine) says nothing about its side.
const EDGE_ON: f64 = 1e-7;

/// The parameters inside edge `e` at which one of `faces` turns to or from
/// the eye.
pub(super) fn turns<'a>(m: &Model, e: &Edge, faces: impl Iterator<Item = &'a Face>) -> Vec<f64> {
    let mut out = Vec::new();
    for f in faces {
        let steps = match f.surface {
            Surface::Plane(_) => continue,
            Surface::Cylinder(_) | Surface::Cone(_) | Surface::Sphere(_) | Surface::Torus(_) => {
                STEPS
            }
            _ => STEPS_FREE,
        };
        let side = |t: f64| f.normal(f.surface.project(e.eval(t))).dot(m.toward);
        let mut last: Option<(f64, f64)> = None;
        for k in 0..=steps {
            let t = e.t0 + (e.t1 - e.t0) * k as f64 / steps as f64;
            let v = side(t);
            if !v.is_finite() || v.abs() < EDGE_ON {
                continue;
            }
            if let Some((mut a, _)) = last.filter(|l| (l.1 < 0.0) != (v < 0.0)) {
                let mut b = t;
                for _ in 0..50 {
                    let mid = 0.5 * (a + b);
                    if (side(mid) < 0.0) == (v < 0.0) {
                        b = mid;
                    } else {
                        a = mid;
                    }
                }
                out.push(0.5 * (a + b));
            }
            last = Some((t, v));
        }
    }
    out
}
