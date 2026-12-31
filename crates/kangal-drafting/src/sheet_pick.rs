// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of the views lies under a point of a sheet (docs/design/drafting.md,
//! "17. A drawing by its things"): the edge or the vertex a click there
//! picks. The dimension and note tools take their picks here.

use crate::drawing::{CachedPrim, DrawingSheet, ItemId, View, THREAD_SOURCE};
use crate::drawing_dim::{nearest, pick_vertex, reference_to, GeomRef, PICK_TOLERANCE};
use glam::DVec2;

/// How close to a vertex a click must come to pick it rather than its
/// edge, paper mm.
pub const VERTEX_TOLERANCE: f64 = 1.0;

/// Finds an edge of a view near a point of its plane, within a tolerance,
/// and says how far off it is.
pub type Picker = fn(&View, DVec2, f64) -> Option<(GeomRef, f64)>;

/// The view of `sheet` nearest to `p` (sheet mm) with an edge `pick` finds
/// within the pick tolerance, limited to view `only` when set; with the
/// reference to the edge and `p` in that view's plane.
pub fn edge_at(
    sheet: &DrawingSheet,
    p: DVec2,
    only: Option<ItemId>,
    pick: Picker,
) -> Option<(ItemId, GeomRef, DVec2)> {
    let mut best: Option<(ItemId, GeomRef, DVec2, f64)> = None;
    for v in &sheet.views {
        if only.is_some_and(|id| id != v.id) {
            continue;
        }
        let q = v.from_sheet(p);
        if let Some((r, dist)) = pick(v, q, PICK_TOLERANCE / v.scale) {
            let paper = dist * v.scale;
            if best.as_ref().is_none_or(|b| paper < b.3) {
                best = Some((v.id, r, q, paper));
            }
        }
    }
    best.map(|(id, r, q, _)| (id, r, q))
}

/// The [`Picker`] of vertices, within [`VERTEX_TOLERANCE`].
pub fn vertex(v: &View, q: DVec2, _tol: f64) -> Option<(GeomRef, f64)> {
    pick_vertex(v, q, VERTEX_TOLERANCE / v.scale)
}

/// The [`Picker`] of the thin lines of cosmetic threads.
pub fn thread_line(v: &View, q: DVec2, tol: f64) -> Option<(GeomRef, f64)> {
    let lines = v.cache.threads.iter().filter(|e| {
        e.source.is_some_and(|[s, _]| s == THREAD_SOURCE)
            && !matches!(e.prim, CachedPrim::Polyline { .. })
    });
    let near = lines.map(|e| (e, nearest(&e.prim, q).0));
    let (e, off) = near
        .filter(|(_, off)| *off <= tol)
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    Some((reference_to(v, e)?, off))
}
