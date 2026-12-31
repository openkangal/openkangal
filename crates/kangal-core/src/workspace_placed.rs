// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solids of a product's view, moved to where their components are
//! (docs/design/large-documents.md, "Opening a product"). What was already
//! there is not moved again: a component that is found, hidden or added
//! leaves the others as they are.

use crate::build::{Shape, ShapeData};
use crate::doc::FeatureId;
use kangal_kernel::parallel;
use kangal_kernel::transform::Transform;
use std::collections::HashMap;

/// A solid of a part, to be shown at a place under an id.
#[derive(Clone)]
pub(super) struct Wanted {
    pub(super) shape: Shape,
    pub(super) at: Transform,
    pub(super) id: FeatureId,
}

/// The solids shown for `wanted`, each beside the others on threads; those
/// `shown` before for the same (`from`, in the same order) are taken as they
/// are.
pub(super) fn place(wanted: &[Wanted], from: &[Wanted], shown: &[Shape]) -> Vec<Shape> {
    let before: HashMap<FeatureId, (&Wanted, &Shape)> =
        (from.iter().zip(shown)).map(|b| (b.0.id, b)).collect();
    let kept: Vec<Option<&Shape>> = wanted
        .iter()
        .map(|w| {
            let (was, shape) = before.get(&w.id)?;
            (Shape::ptr_eq(&was.shape, &w.shape) && was.at == w.at).then_some(*shape)
        })
        .collect();
    let new = kept.iter().filter(|k| k.is_none()).count();
    // The largest first keep the threads busy to the end.
    let mut order: Vec<usize> = (0..wanted.len()).collect();
    order.sort_by_key(|&k| std::cmp::Reverse(wanted[k].shape.solid.edges.len()));
    let one = |k: usize| {
        let w = &wanted[k];
        kept[k].map_or_else(|| moved(&w.shape, &w.at, w.id), Shape::clone)
    };
    if new > 1 {
        parallel::map_in_order(&order, one)
    } else {
        (0..wanted.len()).map(one).collect()
    }
}

/// `shape` moved by `t`, shown under `id`.
pub(super) fn moved(shape: &Shape, t: &Transform, id: FeatureId) -> Shape {
    let still = *t == Transform::identity();
    let solid = match still {
        true => shape.solid.clone(),
        false => shape.solid.transformed(t),
    };
    Shape::new(ShapeData {
        feature: id,
        solid,
        // The triangles of the part, and the way to where they are shown.
        mesh: shape.mesh.placed(t),
        faces: shape.faces.clone(),
        merged: shape.merged.clone(),
        lone: shape.lone.clone(),
        moved: match (still, &shape.moved) {
            (true, own) => *own,
            (false, None) => Some(*t),
            (false, Some(own)) => Some(own.then(t)),
        },
        index: shape.index.placed(t),
        from: Some(shape.moved_from(t)),
    })
}
