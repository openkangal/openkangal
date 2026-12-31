// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces joined for the mesh only, as the mesher takes them: what is joined by hand
//! and by the rule, and what a load or a support keeps
//! (docs/design/mesh-joined-faces.md).

use crate::analysis::{Join, MeshPart, Support};
use crate::analysis_case::faces;
use crate::analysis_state::{corner_of, edge_of};
use crate::build::Shape;
use kangal_analysis::{DetailLength, InAnyCase, Joined};

/// The edges of `solid` that `supports` stand on; `ends`: with those at their corners.
fn edges(solid: &Shape, supports: &[Support], ends: bool) -> Vec<usize> {
    let mut out: Vec<usize> = supports.iter().filter_map(|s| edge_of(solid, s)).collect();
    if ends {
        for corner in supports.iter().filter_map(|s| corner_of(solid, s)) {
            let all = solid.solid.edges.iter().enumerate();
            let at = all.filter(|(_, e)| [e.start, e.end].contains(&corner));
            out.extend(at.map(|(i, _)| i));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The mesh in any case, when `mesh` asks for it: it has to show whatever carries a
/// load or a support.
pub(crate) fn in_any_case(mesh: &MeshPart, solid: &Shape) -> Option<InAnyCase> {
    if !mesh.detail.in_any_case {
        return None;
    }
    let mut out = InAnyCase {
        gaps: mesh.detail.close_gaps,
        ..InAnyCase::default()
    };
    for on in &mesh.conditions {
        out.faces.extend(faces(solid, on));
        out.edges.extend(edges(solid, on, false));
    }
    for list in [&mut out.faces, &mut out.edges] {
        list.sort_unstable();
        list.dedup();
    }
    Some(out)
}

/// What `mesh` joins on `solid`. An edge or a corner that is held or loaded keeps
/// every detail beside it.
pub(crate) fn of(mesh: &MeshPart, solid: &Shape) -> Joined {
    let mut out = Joined {
        by_rule: mesh.detail.join_slivers,
        ..Joined::default()
    };
    for item in &mesh.local_sizes {
        let Some(join) = item.what.joined else {
            continue;
        };
        let on = faces(solid, &item.supports);
        let edges = edges(solid, &item.supports, false);
        let length = match join {
            Join::Together => {
                if !on.is_empty() {
                    out.faces.push(on);
                }
                out.edges.extend(edges);
                continue;
            }
            Join::Below(length) => length,
            Join::Kept => 0.0,
        };
        if !(on.is_empty() && edges.is_empty()) {
            out.lengths.push(DetailLength {
                faces: on,
                edges,
                length,
            });
        }
    }
    if !out.is_set() {
        return out;
    }
    for on in &mesh.conditions {
        let whole = faces(solid, on);
        if !whole.is_empty() {
            out.conditions.push(whole);
        }
        let edges = edges(solid, on, true);
        if !edges.is_empty() {
            // Last, so that it wins over a length given there.
            out.lengths.push(DetailLength {
                faces: Vec::new(),
                edges,
                length: 0.0,
            });
        }
    }
    out
}
