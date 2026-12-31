// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nodes that follow a changed outside: the elements stay, their nodes move. Who lies
//! on which face is the caller's knowledge; here the new places of the outside nodes are
//! given. Design: `docs/design/mesh-follow.md`.

mod harmonic;
mod radial;
#[cfg(test)]
mod tests;

pub use radial::Radial;

use crate::vec3::{add, norm, sub, V3};
use crate::Mesh;

/// The support of the functions over the size of what moves: smaller ones are faster and
/// turn elements over sooner.
const SUPPORT: f64 = 2.5;
/// How near the moves of the outside have to be met: this part of the largest one, or of
/// the shortest edge.
const NEAR_MOVE: f64 = 1e-3;
const NEAR_EDGE: f64 = 0.05;

/// Why nodes cannot follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowFault {
    /// Not a place for each node, or one that is no number.
    Places,
    /// No node has a new place.
    NoneGiven,
    /// This element is flat or turned inside out before anything moves.
    Flat(usize),
    /// The moves cannot be met with a bearable number of functions.
    TooMany,
    /// The iteration did not end.
    Unsettled,
    Stopped,
}

impl std::fmt::Display for FollowFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FollowFault::Places => write!(f, "the new places do not belong to the mesh"),
            FollowFault::NoneGiven => write!(f, "nothing is given that moves"),
            FollowFault::Flat(e) => write!(f, "element {e} is flat"),
            FollowFault::TooMany => write!(f, "the moves are too uneven"),
            FollowFault::Unsettled => write!(f, "the places inside did not settle"),
            FollowFault::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for FollowFault {}

/// The longest side of the box round `places`.
pub fn reach(places: &[V3]) -> f64 {
    let side = |k: usize| {
        let ends = places.iter().map(|p| p[k]);
        let ends = ends.fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], x| {
            [a.min(x), b.max(x)]
        });
        (ends[1] - ends[0]).max(0.0)
    };
    side(0).max(side(1)).max(side(2))
}

/// The support that suits `places`.
pub fn support_of(places: &[V3]) -> f64 {
    SUPPORT * reach(places)
}

/// The ends of the edge each middle node is on.
pub fn ends_of_middles(mesh: &Mesh) -> Vec<Option<[u32; 2]>> {
    let mut out = vec![None; mesh.nodes.len()];
    for (_, ty, own) in mesh.elements().filter(|e| e.1.is_parabolic()) {
        let middles = &own[ty.corner_count()..];
        for (n, &(a, b)) in middles.iter().zip(ty.edges()) {
            out[*n as usize] = Some([own[a], own[b]]);
        }
    }
    out
}

/// Where a middle node goes: it keeps its place beside the middle of its ends.
pub fn middle(was: [V3; 3], ends: [V3; 2]) -> V3 {
    let [own, a, b] = was;
    std::array::from_fn(|k| own[k] + 0.5 * (ends[0][k] - a[k] + ends[1][k] - b[k]))
}

/// The new places of all nodes of `mesh`, of which `given` has those on the outside.
///
/// The corners inside follow by [`Radial`] functions through those outside; where these
/// would be too many, by Laplace's equation. Middle nodes inside stay beside the middle
/// of their edge. Any shift, turn, stretch or shear is followed exactly. Whether the
/// elements bear it is for the caller to look at.
pub fn carried(
    mesh: &Mesh,
    given: &[Option<V3>],
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<V3>, FollowFault> {
    let good = |p: &V3| p.iter().all(|x| x.is_finite());
    let fits = given.len() == mesh.nodes.len();
    if !fits || !given.iter().flatten().chain(&mesh.nodes).all(good) {
        return Err(FollowFault::Places);
    }
    let corners = corners_of(mesh);
    let mut from: Vec<V3> = Vec::new();
    let mut moves: Vec<V3> = Vec::new();
    for ((x, new), _) in mesh.nodes.iter().zip(given).zip(&corners).filter(|c| *c.1) {
        if let Some(new) = new {
            from.push(*x);
            moves.push(sub(*new, *x));
        }
    }
    if from.is_empty() {
        return Err(FollowFault::NoneGiven);
    }
    let inside: Vec<usize> = (0..given.len())
        .filter(|n| corners[*n] && given[*n].is_none())
        .collect();
    let mut out: Vec<V3> = (mesh.nodes.iter().zip(given))
        .map(|(x, new)| new.unwrap_or(*x))
        .collect();
    if !inside.is_empty() {
        let largest = crate::largest(moves.iter().map(|d| norm(*d)));
        let near = (NEAR_MOVE * largest).max(NEAR_EDGE * shortest_edge(mesh));
        match Radial::through(&from, &moves, support_of(&from), near, stopped) {
            Ok(radial) => {
                for (i, n) in inside.iter().enumerate() {
                    if i % 256 == 0 && stopped() {
                        return Err(FollowFault::Stopped);
                    }
                    let way = radial.at(mesh.nodes[*n]);
                    add(&mut out[*n], 1.0, way);
                }
            }
            Err(FollowFault::TooMany) => {
                let way = harmonic::moves(mesh, given, &inside, stopped)?;
                for (n, way) in inside.iter().zip(way) {
                    add(&mut out[*n], 1.0, way);
                }
            }
            Err(why) => return Err(why),
        }
    }
    let ends = ends_of_middles(mesh);
    for (n, ends) in ends.iter().enumerate().filter(|e| given[e.0].is_none()) {
        let Some(ends) = ends.map(|e| e.map(|n| n as usize)) else {
            continue;
        };
        let was = [mesh.nodes[n], mesh.nodes[ends[0]], mesh.nodes[ends[1]]];
        out[n] = middle(was, ends.map(|e| out[e]));
    }
    Ok(out)
}

/// Which nodes are corners of elements.
fn corners_of(mesh: &Mesh) -> Vec<bool> {
    let mut out = vec![false; mesh.nodes.len()];
    for (_, ty, own) in mesh.elements() {
        for n in &own[..ty.corner_count()] {
            out[*n as usize] = true;
        }
    }
    out
}

fn shortest_edge(mesh: &Mesh) -> f64 {
    let mut least = f64::INFINITY;
    for (_, ty, own) in mesh.elements() {
        for &(a, b) in ty.edges() {
            let [a, b] = [a, b].map(|k| mesh.nodes[own[k] as usize]);
            least = least.min(norm(sub(a, b)));
        }
    }
    least
}
