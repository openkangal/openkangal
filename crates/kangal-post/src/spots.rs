// SPDX-License-Identifier: AGPL-3.0-or-later
//! The corners of the pieces an element is cut into for sections, surfaces of
//! equal value and pictures. In a tetrahedron they are its nodes. In the other
//! shapes the middles of the faces with four sides and that of the element
//! come after them: from there each face is cut the same way whatever stands
//! beside it. Design: `docs/design/result-tools.md`.

use std::borrow::Cow;
use std::collections::HashMap;

use glam::DVec3;
use kangal_field::solid::{centre, corners};
use kangal_field::ElementType;

use crate::element::{kind, node_natural};
use crate::model::Model;

/// The spots of all elements that are no tetrahedra.
#[derive(Debug, Default)]
pub(crate) struct Spots {
    /// Per element, where its own begin in `own`.
    start: Vec<u32>,
    own: Vec<u32>,
    /// An element of each and its natural coordinates there.
    places: Vec<(u32, DVec3)>,
}

impl Spots {
    pub fn of(model: &Model) -> Spots {
        let first = model.node_count() as u32;
        let mut out = Spots::default();
        let all = 0..model.element_count() as u32;
        if (all.clone()).all(|e| kind(model.element(e).len()).is_tet()) {
            return out;
        }
        let mut faces: HashMap<[u32; 4], u32> = HashMap::new();
        for e in all {
            out.start.push(out.own.len() as u32);
            let nodes = model.element(e);
            let ty = kind(nodes.len());
            if ty.is_tet() {
                continue;
            }
            let mut make = |natural: DVec3| {
                out.places.push((e, natural));
                first + out.places.len() as u32 - 1
            };
            for (own, natural) in square_middles(ty) {
                let mut key = [0, 1, 2, 3].map(|i| nodes[own[i]]);
                key.sort_unstable();
                let spot = *faces.entry(key).or_insert_with(|| make(natural));
                out.own.push(spot);
            }
            let middle = make(centre(ty).into());
            out.own.push(middle);
        }
        out.start.push(out.own.len() as u32);
        out
    }

    /// The spots that are no nodes, each with an element and its natural
    /// coordinates there.
    pub fn places(&self) -> &[(u32, DVec3)] {
        &self.places
    }

    /// The nodes of element `e` with the numbers `nodes`, then its other
    /// spots.
    pub fn of_element<'a>(&self, e: u32, nodes: &'a [u32]) -> Cow<'a, [u32]> {
        let e = e as usize;
        let own = match self.start.get(e..e + 2) {
            Some(range) => &self.own[range[0] as usize..range[1] as usize],
            None => &[],
        };
        if own.is_empty() {
            return Cow::Borrowed(nodes);
        }
        Cow::Owned(nodes.iter().chain(own).copied().collect())
    }
}

/// The corners of each face with four sides, and its middle.
fn square_middles(ty: ElementType) -> impl Iterator<Item = (&'static [usize], DVec3)> {
    let faces = ty.faces().iter().filter(|f| f.len() == 4);
    faces.map(move |own| {
        let sum: DVec3 = own.iter().map(|c| DVec3::from(corners(ty)[*c])).sum();
        (*own, 0.25 * sum)
    })
}

/// Natural coordinates of spot `i` of an element with `nodes` nodes.
pub(crate) fn natural(nodes: usize, i: usize) -> DVec3 {
    let ty = kind(nodes);
    match i.checked_sub(nodes) {
        None => node_natural(ty, i),
        Some(k) => (square_middles(ty).nth(k)).map_or(centre(ty).into(), |m| m.1),
    }
}

/// The spot in the middle of face `face`, when it has four sides.
fn square(ty: ElementType, face: usize) -> Option<usize> {
    let before = ty.faces()[..face].iter().filter(|f| f.len() == 4);
    (ty.faces()[face].len() == 4).then(|| ty.node_count() + before.count())
}

/// The spot in the middle of an element that is no tetrahedron.
pub(crate) fn middle(ty: ElementType) -> usize {
    ty.node_count() + ty.faces().iter().filter(|f| f.len() == 4).count()
}

/// A face cut into triangles whose corners are spots, turned outward.
pub(crate) fn triangles(ty: ElementType, face: usize) -> Vec<[usize; 3]> {
    let own = ty.faces()[face];
    let between = |k: usize| ty.middle(own[k], own[(k + 1) % own.len()]);
    if let Some(middle) = square(ty, face) {
        let round = (0..4).flat_map(|k| [Some(own[k]), between(k)]);
        let round: Vec<usize> = round.flatten().collect();
        let next = |k: usize| round[(k + 1) % round.len()];
        return (0..round.len())
            .map(|k| [round[k], next(k), middle])
            .collect();
    }
    let [a, b, c] = [own[0], own[1], own[2]];
    match [0, 1, 2].map(between) {
        [Some(ab), Some(bc), Some(ca)] => {
            vec![[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]
        }
        _ => vec![[a, b, c]],
    }
}
