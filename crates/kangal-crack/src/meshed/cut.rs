// SPDX-License-Identifier: AGPL-3.0-or-later
//! Makes the plane of a crack and its front sides and edges of elements:
//! nodes next to them move onto them, the other edges that cross them are
//! divided there. What is divided stays whole around it, so the mesh never
//! opens a gap.

use super::contour::Contour;
use super::net::{edge, Edge, Net};
use glam::DVec3;
use kangal_field::TET_EDGES;
use std::collections::{BTreeMap, BTreeSet};

/// A node this near, as a part of its shortest edge, moves instead of a cut
/// beside it.
const NEAR: f64 = 0.3;
/// Not if an element becomes worse than this by it.
const WORST: f64 = 0.12;
/// Not if less than this part of the way there is open to it.
const OPEN: f64 = 0.3;
/// The plane is cut so many sizes beyond the front.
const BEYOND: f64 = 2.5;
/// Halvings to a point on an edge.
const HALVES: usize = 60;

/// Which nodes lie where after the cut.
pub(super) struct Cut {
    /// The nodes in the plane, with their distance beyond the outline; 0
    /// exactly on it.
    pub(super) plane: BTreeMap<u32, f64>,
}

impl Cut {
    pub(super) fn is_front(&self, n: u32) -> bool {
        self.plane.get(&n) == Some(&0.0)
    }
}

/// Where `value`, which has another sign at each end, is zero.
fn zero(value: impl Fn(f64) -> f64) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    let start = value(0.0) > 0.0;
    for _ in 0..HALVES {
        let middle = 0.5 * (low + high);
        match (value(middle) > 0.0) == start {
            true => low = middle,
            false => high = middle,
        }
    }
    0.5 * (low + high)
}

/// The edges for which `is_cut` holds.
fn edges(net: &Net, is_cut: impl Fn(Edge) -> bool) -> BTreeSet<Edge> {
    let all = net.tets.iter().flat_map(|t| {
        let of = |&(a, b): &(usize, usize)| edge(t[a], t[b]);
        TET_EDGES.iter().map(of).collect::<Vec<_>>()
    });
    all.filter(|e| is_cut(*e)).collect()
}

pub(super) fn cut(net: &mut Net, contour: &Contour, size: f64) -> Cut {
    let mut plane = cut_plane(net, contour, size);
    cut_front(net, contour, &mut plane);
    let mut out = Cut { plane };
    divide_chords(net, contour, &mut out);
    out
}

/// Distance beyond the outline of the nodes in the plane.
fn cut_plane(net: &mut Net, contour: &Contour, size: f64) -> BTreeMap<u32, f64> {
    let beyond = |p: DVec3| contour.near(p).beyond;
    let reach = BEYOND * size;
    let exact = 1e-9 * size;
    let mut on = BTreeMap::new();
    for n in 0..net.nodes.len() as u32 {
        let p = net.node(n);
        let look = contour.look(p);
        let (height, normal) = (look.height, look.normal);
        let short = net.shortest_at(n);
        if height.abs() >= NEAR * short || look.beyond > reach {
            continue;
        }
        let way = net.free(n, normal, None);
        let open = way.dot(normal);
        let there = height.abs() < exact
            || (open > OPEN && net.move_to(n, p - way * (height / open), WORST));
        if there {
            on.insert(n, beyond(net.node(n)));
        }
    }
    let height = |net: &Net, on: &BTreeMap<u32, f64>, n: u32| match on.contains_key(&n) {
        true => 0.0,
        false => contour.height(net.node(n)),
    };
    let crossing = edges(net, |(a, b)| {
        height(net, &on, a) * height(net, &on, b) < 0.0
    });
    for e in crossing {
        let t = zero(|t| contour.height(net.on_edge(e, t)));
        let far = beyond(net.on_edge(e, t));
        if far < reach {
            on.insert(net.split(e, t), far);
        }
    }
    on
}

fn cut_front(net: &mut Net, contour: &Contour, on: &mut BTreeMap<u32, f64>) {
    let nodes: Vec<(u32, f64)> = on.iter().map(|(n, far)| (*n, *far)).collect();
    for (n, far) in nodes {
        if far.abs() >= NEAR * net.shortest_at(n) {
            continue;
        }
        let there = far.abs() < 1e-9 * net.shortest_at(n)
            || onto_front(net, contour, n).is_some_and(|p| net.move_to(n, p, WORST));
        if there {
            on.insert(n, 0.0);
        }
    }
    let known = |n: u32| on.get(&n).copied();
    let crossing = edges(
        net,
        |(a, b)| matches!((known(a), known(b)), (Some(p), Some(q)) if p * q < 0.0),
    );
    for e in crossing {
        let t = zero(|t| contour.near(net.on_edge(e, t)).beyond);
        on.insert(net.split(e, t), 0.0);
    }
}

/// The point of the front that `n` can reach on the skin it lies on.
fn onto_front(net: &Net, contour: &Contour, n: u32) -> Option<DVec3> {
    let mut p = net.node(n);
    for _ in 0..20 {
        let near = contour.near(p);
        if near.beyond.abs() < 1e-10 * net.shortest_at(n) {
            return Some(p);
        }
        let out = contour.out(near.along);
        let way = net.free(n, out, Some(contour.normal_along(near.along)));
        let open = way.dot(out);
        if open < OPEN {
            return None;
        }
        p -= way * (near.beyond / open);
    }
    None
}

/// An edge from front to front through the crack could not open: it gets a
/// node.
fn divide_chords(net: &mut Net, contour: &Contour, cut: &mut Cut) {
    let through = |e: Edge| {
        let near = contour.near(net.on_edge(e, 0.5));
        let long = net.node(e.0).distance(net.node(e.1));
        // A piece of a round front lies a little inside it as well.
        near.beyond < -1e-3 * long
    };
    let front = |e: &Edge| cut.is_front(e.0) && cut.is_front(e.1);
    let chords = edges(net, |e| {
        front(&e) && through(e) && only_crack(net, cut, contour, e)
    });
    for e in chords {
        let far = contour.near(net.on_edge(e, 0.5)).beyond;
        let new = net.split(e, 0.5);
        cut.plane.insert(new, far);
    }
}

/// Is every triangle of the plane at this edge one of the crack?
fn only_crack(net: &Net, cut: &Cut, contour: &Contour, (a, b): Edge) -> bool {
    let around = net.around((a, b)).into_iter();
    let others = around.flat_map(|t| net.tets[t as usize]);
    let mut others = others.filter(|n| *n != a && *n != b && cut.plane.contains_key(n));
    others.all(|n| cut.is_crack(net, contour, [a, b, n]))
}

impl Cut {
    /// Does the triangle of three nodes lie in the crack?
    pub(super) fn is_crack(&self, net: &Net, contour: &Contour, t: [u32; 3]) -> bool {
        let inside = |n: &u32| self.plane.get(n).is_some_and(|far| *far <= 0.0);
        let middle = t.iter().map(|n| net.node(*n)).sum::<DVec3>() / 3.0;
        t.iter().all(inside) && contour.near(middle).beyond < 0.0
    }
}
