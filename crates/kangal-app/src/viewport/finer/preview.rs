// SPDX-License-Identifier: AGPL-3.0-or-later
//! Previews as smooth as they are looked at (docs/design/view-display.md §7,
//! "Smooth by itself"): a preview keeps its solids and the places they stand
//! in (`Mesh::exact`), so a hundred screws about to be placed are one mesh.

use super::{extent, place_of, Entry, Eye, Finers, Of, Placement};
use kangal_core::kernel::geom::{Exact, Mesh};
use kangal_core::kernel::shading::mean_normals;
use kangal_core::kernel::tess::tessellate;
use kangal_core::kernel::transform::Transform;
use kangal_core::DVec3;
use std::collections::HashMap;
use std::sync::Arc;

/// What a preview is known by: the state of the model it belongs to, where
/// its triangles lie in memory, and how many they and its solids are.
pub(super) type Known = (u64, usize, usize, usize);

impl Finers {
    /// Looks at the solids of a preview with the eyes of one view.
    pub(super) fn follow_preview(&mut self, generation: u64, preview: &Mesh, eye: &Eye) {
        let tris = &preview.tris;
        let known = (
            generation,
            tris.as_ptr() as usize,
            tris.len(),
            preview.exact.len(),
        );
        let fits = match self.fits {
            Some((k, fits)) if k == known => fits,
            _ => fits(preview),
        };
        self.fits = Some((known, fits));
        if !fits {
            return;
        }
        for x in &preview.exact {
            let key = place_of(&x.solid);
            self.see(key, || part(preview, x), eye);
            let there = self.entries.get(&key).map(|e| moved(e.own_box, &x.at));
            if let Some(there) = there {
                self.need(key, there, eye);
            }
        }
    }

    /// Hands `each` the meshes to draw a preview with and their normals,
    /// one for every place of its solids. `false`: nothing was handed over,
    /// it is drawn as it is.
    pub fn of_preview(&self, preview: &Mesh, each: &mut dyn FnMut(&Mesh, &[[DVec3; 3]])) -> bool {
        if !self.fits.is_some_and(|(_, fits)| fits) {
            return false;
        }
        let entry = |x: &Exact| self.entries.get(&place_of(&x.solid));
        let entries: Option<Vec<&Entry>> = preview.exact.iter().map(entry).collect();
        let Some(entries) = entries.filter(|all| all.iter().any(|e| e.drawn().is_some())) else {
            return false;
        };
        // A solid whose own mesh is fine enough, or whose finer one is not
        // there yet, is drawn with its own.
        let mut own: HashMap<usize, Vec<[DVec3; 3]>> = HashMap::new();
        for (x, e) in preview.exact.iter().zip(entries) {
            let placed = match e.drawn() {
                Some(finer) => Placement::new(finer, Some(&x.at)),
                None => {
                    let mesh = e.of.mesh();
                    let normals = own.entry(place_of(&x.solid));
                    Placement::put(&mesh, normals.or_insert_with(|| mean_normals(&mesh)), &x.at)
                }
            };
            each(placed.mesh(), placed.normals());
        }
        true
    }
}

/// Whether a preview keeps its solids, and its mesh is still of them: a
/// command may have moved the triangles alone.
pub(super) fn fits(mesh: &Mesh) -> bool {
    if mesh.exact.is_empty() {
        return false;
    }
    let (lo, hi) = extent(mesh);
    let near = 0.02 * (hi - lo).length() + 1e-6;
    let within = |p: DVec3| p.cmpge(lo - near).all() && p.cmple(hi + near).all();
    let mut corners =
        (mesh.exact.iter()).flat_map(|x| x.solid.vertices.iter().map(|p| x.at.point(*p)));
    corners.all(within)
}

/// The box about the box `[lo, hi]` moved by `at`.
fn moved([lo, hi]: [DVec3; 2], at: &Transform) -> [DVec3; 2] {
    if *at == Transform::identity() {
        return [lo, hi];
    }
    let half = 0.5 * (hi - lo);
    let middle = at.point(lo + half);
    let turned = DVec3::from_array([0, 1, 2].map(|k| at.rot.row(k).abs().dot(half)));
    [middle - turned, middle + turned]
}

/// One solid of a preview and its own mesh, where the solid was made. The
/// triangles of a single one that nothing moved are at hand.
fn part(preview: &Mesh, x: &Exact) -> Of {
    let at_hand = preview.exact.len() == 1 && x.at == Transform::identity();
    let own = match at_hand {
        true => Mesh {
            exact: Vec::new(),
            ..preview.clone()
        },
        false => tessellate(&x.solid),
    };
    Of::Preview(x.solid.clone(), Arc::new(own))
}
