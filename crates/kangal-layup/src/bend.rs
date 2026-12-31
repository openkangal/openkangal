// SPDX-License-Identifier: AGPL-3.0-or-later
//! How tightly a skin bends under its plies: a cloth cannot follow a bend that
//! one of its meshes spans.

use crate::area::Area;
use crate::skin::Skin;
use glam::DVec3;
use kangal_kernel::tess::{exact_vertex_normals, tessellate};

/// Radians between the normals of two places; below it the skin is flat there.
const FLAT: f64 = 0.02;

/// The meshes a cloth needs over the radius of a bend: about 30 degrees each.
pub const MESHES: f64 = 2.0;

/// A place where the skin bends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    pub radius: f64,
    pub at: DVec3,
}

/// The bends of all of a skin, the tightest first.
pub(crate) fn bends(skin: &Skin) -> Vec<Bend> {
    let mesh = tessellate(skin.sheet());
    let normals = exact_vertex_normals(skin.sheet(), &mesh);
    let mut out = Vec::new();
    for (t, n) in mesh.tris.iter().zip(&normals) {
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            let angle = n[a].angle_between(n[b]);
            let chord = t.p[a].distance(t.p[b]);
            if angle > FLAT && chord > 0.0 {
                out.push(Bend {
                    radius: 0.5 * chord / (0.5 * angle).sin(),
                    at: 0.5 * (t.p[a] + t.p[b]),
                });
            }
        }
    }
    out.sort_by(|a, b| a.radius.total_cmp(&b.radius));
    out
}

impl Skin {
    /// The tightest bend within one of the areas; `None`: they are flat.
    pub fn tightest(&self, areas: &[&Area]) -> Option<Bend> {
        let under = |b: &&Bend| {
            let spot = self.at(b.at, None);
            areas.iter().any(|a| a.contains(spot.point, spot.normal))
        };
        self.bends().iter().find(under).copied()
    }
}
