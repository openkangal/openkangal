// SPDX-License-Identifier: AGPL-3.0-or-later
//! The elements of a body as they are compared, and what became of an edge or
//! a corner when its faces are known.

use super::{is_same, matched, Item, Match, Verdict};
use crate::body::Named;
use crate::naming::{Seen, SubRef};
use crate::picked::seen_now;
use kangal_kernel::brep::Solid;

/// The faces along every edge.
fn sides(solid: &Solid) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); solid.edges.len()];
    for (f, face) in solid.faces.iter().enumerate() {
        for ce in face.loops.iter().flatten() {
            if !out[ce.edge].contains(&f) {
                out[ce.edge].push(f);
            }
        }
    }
    out
}

/// The faces that meet in every corner.
fn corners(solid: &Solid) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); solid.vertices.len()];
    for (edge, faces) in solid.edges.iter().zip(sides(solid)) {
        for v in [edge.start, edge.end] {
            for &f in &faces {
                if !out[v].contains(&f) {
                    out[v].push(f);
                }
            }
        }
    }
    out
}

/// All faces: what each looks like and which it touches. `None` when one is
/// broken and has no place or size.
pub(crate) fn faces_of(named: &Named) -> Option<Vec<Item>> {
    let solid = named.solid;
    let along = sides(solid);
    let of = |f: usize| {
        let edges = solid.faces[f].loops.iter().flatten();
        let mut around: Vec<usize> = edges.flat_map(|ce| along[ce.edge].clone()).collect();
        around.sort_unstable();
        around.dedup();
        around.retain(|&g| g != f);
        let seen = seen_now(named, SubRef::Face(f))?;
        Some(Item { seen, around })
    };
    (0..solid.faces.len()).map(of).collect()
}

/// All elements of the kind of `like`, each with the faces that meet in it (of
/// a face: itself).
pub(crate) fn elements(solid: &Solid, like: SubRef) -> Vec<(SubRef, Vec<usize>)> {
    let numbered = |all: Vec<Vec<usize>>, make: fn(usize) -> SubRef| -> Vec<(SubRef, Vec<usize>)> {
        let all = all.into_iter().enumerate();
        all.map(|(k, faces)| (make(k), faces)).collect()
    };
    match like {
        SubRef::Face(_) => (0..solid.faces.len())
            .map(|f| (SubRef::Face(f), vec![f]))
            .collect(),
        SubRef::Edge(_) => numbered(sides(solid), SubRef::Edge),
        SubRef::Vertex(_) => numbered(corners(solid), SubRef::Vertex),
    }
}

/// The element of `body` that looks exactly as `seen`, if it is the only one.
pub(crate) fn only_like(body: &Named, seen: &Seen, like: SubRef) -> Option<SubRef> {
    let all = elements(body.solid, like).into_iter().map(|e| e.0);
    let mut like = all.filter(|&s| seen_now(body, s).is_some_and(|n| is_same(seen, &n)));
    let one = like.next()?;
    like.next().is_none().then_some(one)
}

/// What became of an edge or a corner that looked as `seen` and lay between
/// faces that are now `between` (`None`: not known). It is told by its faces;
/// only of several between them, or when a face is not known, by its looks.
pub(crate) fn between(
    body: &Named,
    seen: &Seen,
    like: SubRef,
    between: &[Option<usize>],
    sure: f64,
) -> (Verdict, Vec<SubRef>) {
    let all = elements(body.solid, like);
    let near: Vec<SubRef> = (all.into_iter())
        .filter(|(_, faces)| between.iter().flatten().all(|f| faces.contains(f)))
        .map(|e| e.0)
        .collect();
    let known = !between.is_empty() && between.iter().all(Option::is_some);
    if let ([one], true) = (&near[..], known) {
        return (Verdict::Propose, vec![*one]);
    }
    let looks = near.iter().filter_map(|&s| Some((s, seen_now(body, s)?)));
    let looks: Vec<(SubRef, Seen)> = looks.collect();
    let alone = |seen: Seen| Item {
        seen,
        around: Vec::new(),
    };
    let new: Vec<Item> = looks.iter().map(|l| alone(l.1)).collect();
    let found = matched(&[alone(*seen)], &new, sure);
    found.first().map_or((Verdict::Gone, Vec::new()), |m| {
        let order = ordered(m).into_iter().map(|j| looks[j].0);
        (m.verdict, order.collect())
    })
}

/// What a match could be, its partner first.
pub(crate) fn ordered(m: &Match) -> Vec<usize> {
    let mut near: Vec<usize> = m.near.iter().map(|n| n.0).collect();
    near.sort_by_key(|&j| Some(j) != m.to);
    near
}
