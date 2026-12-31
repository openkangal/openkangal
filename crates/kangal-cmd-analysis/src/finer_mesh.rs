// SPDX-License-Identifier: AGPL-3.0-or-later
//! The meshes of an analysis one step finer, to see whether a result still
//! moves with the mesh (docs/design/design-loop.md, "Goal Search").

use crate::analysis::{Analysis, Fineness, HoleRings, Item, LocalSize, MeshDetail, MeshPart};
use crate::analysis_case::size_of;
use crate::analysis_source::Source;

/// The element size over the one before: about three times the elements.
pub(crate) const STEP: f64 = 0.7;

fn more(count: u32, most: u32) -> u32 {
    ((f64::from(count) / STEP).ceil() as u32).min(most)
}

/// The next finer one; none after the finest.
fn next(fineness: Fineness) -> Option<Fineness> {
    let at = Fineness::ALL.iter().position(|f| *f == fineness)?;
    Fineness::ALL.get(at + 1).copied()
}

fn local(item: &mut Item<LocalSize>) {
    let own = &mut item.what;
    own.size *= STEP;
    if let Some(d) = &mut own.divisions {
        d.count = more(d.count, u32::MAX);
    }
    if let Some(count) = own.swept.as_mut().and_then(|s| s.count.as_mut()) {
        *count = more(*count, LocalSize::MOST);
    }
    if let Some(rings) = &mut own.rings {
        rings.around = more(rings.around, HoleRings::AROUND_LIMITS[1]);
        rings.count = rings.count.map(|n| more(n, HoleRings::MOST));
    }
    // Thin layers stay: their heights follow from the flow, not from the mesh.
}

/// `mesh` one step finer: every size that was given, and those the program
/// chooses by the next step of its fineness.
fn finer(mesh: &mut MeshPart, source: &Source) {
    let detail = mesh.detail;
    let stepped = mesh.size.is_none().then(|| next(detail.fineness)).flatten();
    let around = match stepped {
        Some(f) => {
            mesh.detail.fineness = f;
            detail.per_circle
        }
        None => {
            // A size that was given, or the finest step already.
            let solid = source.solid(mesh.body);
            let size = mesh.size.or(solid.map(|s| size_of(mesh, s)));
            mesh.size = size.map(|s| STEP * s);
            Some(detail.around())
        }
    };
    let most = MeshDetail::CIRCLE_LIMITS[1];
    mesh.detail.per_circle = around.map(|n| more(n, most));
    mesh.detail.min_size = detail.min_size.map(|s| STEP * s);
    mesh.sag = mesh.sag.map(|s| STEP * s);
    mesh.local_sizes.iter_mut().for_each(local);
}

/// All meshes of `a`, an analysis of `source`, one step finer.
pub(crate) fn make_finer(a: &mut Analysis, source: &Source) {
    a.meshes.iter_mut().for_each(|m| finer(m, source));
}
