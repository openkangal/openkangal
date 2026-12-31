// SPDX-License-Identifier: AGPL-3.0-or-later
//! A body that touches itself: its skin is split where parts of it come near
//! each other, into one side that follows and one that leads, and these are met
//! as two faces. Done anew each time the faces are met. Design:
//! `docs/design/mesh-connections.md`, "A body that touches itself".

use super::plan::{plan, ContactPlan};
use super::Contact;
use crate::coupling::error::CouplingError;
use crate::coupling::interface::Interface;
use crate::coupling::surface::Patch;
use crate::coupling::tie::Follower;
use crate::coupling::vec3::V3;
use crate::skins::OwnSkin;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Parts further apart than so many times the reach are not looked for; how far
/// a step may go is told by it.
const FURTHEST: f64 = 8.0;
/// The side with elements this much smaller follows.
const FINER: f64 = 1.5;

/// What a plan of a body with itself knows beside the two sides.
#[derive(Clone, Debug)]
pub(crate) struct Own {
    /// The skin without load.
    pub skin: Arc<OwnSkin>,
    /// Parts of it that are not in the plan are further apart than this.
    pub room: f64,
}

/// Meets the parts of `patch`, the whole face, that are near each other.
/// `place`: where a node of it is now. `known`: the skin of an earlier plan;
/// `None`: the body stands as it is without load.
pub(crate) fn plan_own(
    contact: &Contact,
    patch: &Patch,
    offset: usize,
    place: &dyn Fn(u32) -> V3,
    young: f64,
    known: Option<&Own>,
) -> Result<ContactPlan, CouplingError> {
    let triangles = patch.triangles();
    let corners = || {
        let of = triangles.iter().map(|t| t.0.map(|n| n as u32));
        of.collect()
    };
    let skin = known.map_or_else(
        || Arc::new(OwnSkin::new(corners(), place)),
        |own| own.skin.clone(),
    );
    let reach = contact.max_gap.unwrap_or(0.0).max(skin.size());
    let own = Own {
        room: skin.room(place, reach, FURTHEST * reach),
        skin,
    };
    let none = |own| ContactPlan::empty(contact, own);
    let pairs = own.skin.nearest_layers(place, own.skin.pairs(place, reach));
    if pairs.is_empty() {
        return Ok(none(own));
    }
    let follows =
        sides(&own.skin, &pairs).ok_or_else(|| CouplingError::Ambiguous(contact.name.clone()))?;
    let [follower, leader] = split(patch, &triangles, &pairs, &follows);
    let as_two = Contact {
        follower: Follower::First,
        start: Default::default(),
        normals: Default::default(),
        max_gap: Some(reach),
        ..contact.clone()
    };
    let mut out = match plan(&as_two, [&follower, &leader], [offset; 2], [young; 2]) {
        Ok(out) => out,
        Err(CouplingError::NotTouching(_)) => return Ok(none(own)),
        Err(e) => return Err(e),
    };
    // The gaps are those of the places, never closed beforehand.
    for n in &mut out.nodes {
        let over = |(i, w): &(usize, [V3; 3])| -> f64 {
            let at = place(*i as u32);
            (0..3).map(|k| w[0][k] * at[k]).sum()
        };
        n.gap = -n.weights.iter().map(over).sum::<f64>();
    }
    out.own = Some(own);
    Ok(out)
}

impl ContactPlan {
    fn empty(contact: &Contact, own: Own) -> ContactPlan {
        ContactPlan {
            name: contact.name.clone(),
            law: contact.law,
            most: contact.most,
            nodes: Vec::new(),
            springs: super::Springs {
                across: 0.0,
                along: 0.0,
            },
            interface: Interface {
                sides: Default::default(),
                centre: [0.0; 3],
            },
            first_follows: true,
            own: Some(own),
            wear: None,
            fluid: None,
            facets: Vec::new(),
        }
    }
}

/// For every face that is in a pair whether it follows; `None`: the pairs do not
/// make two sides. Faces that hang together are on one side.
fn sides(skin: &OwnSkin, pairs: &[[u32; 2]]) -> Option<BTreeMap<u32, bool>> {
    let mut across: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &[f, g] in pairs {
        across.entry(f).or_default().push(g);
        across.entry(g).or_default().push(f);
    }
    let mut out: BTreeMap<u32, bool> = BTreeMap::new();
    for &start in across.keys() {
        if out.contains_key(&start) {
            continue;
        }
        // All that is joined to the first face, by pairs or by the skin.
        let mut found = BTreeMap::from([(start, true)]);
        let mut open = vec![start];
        while let Some(f) = open.pop() {
            let side = found[&f];
            let beside = skin.beside(f).iter().filter(|g| across.contains_key(g));
            let same = beside.map(|g| (*g, side));
            let other = across[&f].iter().map(|g| (*g, !side));
            for (g, side) in same.chain(other).collect::<Vec<_>>() {
                match found.insert(g, side) {
                    None => open.push(g),
                    Some(was) if was != side => return None,
                    Some(_) => {}
                }
            }
        }
        // The side of the lowest number follows, so that it stays while they
        // slide, but for much smaller elements on the other one.
        let size = |side: bool| {
            let own = found.iter().filter(|f| *f.1 == side).map(|f| *f.0);
            let own: Vec<f64> = own.map(|f| skin.area(f)).collect();
            (own.iter().sum::<f64>() / own.len().max(1) as f64).sqrt()
        };
        let turned = FINER * size(false) < size(true);
        out.extend(found.into_iter().map(|(f, side)| (f, side != turned)));
    }
    Some(out)
}

/// The following and the leading side of `patch`; a face of the first meets only
/// those it is paired with.
fn split(
    patch: &Patch,
    triangles: &[([usize; 3], usize)],
    pairs: &[[u32; 2]],
    follows: &BTreeMap<u32, bool>,
) -> [Patch; 2] {
    let face = |f: u32| triangles[f as usize].1;
    let of = |side: bool| -> Vec<usize> {
        let own = follows.iter().filter(|f| *f.1 == side);
        let mut own: Vec<usize> = own.map(|f| face(*f.0)).collect();
        // The two halves of a face with four sides stand beside each other.
        own.dedup();
        own
    };
    let faces = [of(true), of(false)];
    // Both lists rise.
    let number = |side: usize, f: u32| faces[side].binary_search(&face(f)).ok();
    let only: BTreeSet<(usize, usize)> = pairs
        .iter()
        .filter_map(|&[f, g]| {
            let (f, g) = if follows[&f] { (f, g) } else { (g, f) };
            Some((number(0, f)?, number(1, g)?))
        })
        .collect();
    let mut out = [patch.part(&faces[0]), patch.part(&faces[1])];
    out[0].only = Some(only);
    out
}
