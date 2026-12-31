// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moves the nodes around a crack so that the worst elements there become
//! better. Nodes of the front stay, those of its plane and of the skin stay
//! on them.

use super::contour::Contour;
use super::cut::Cut;
use super::net::{Edge, Net};
use super::Asked;
use crate::error::CrackError;
use glam::DVec3;
use kangal_field::TET_FACES;

const ROUNDS: usize = 8;
/// Elements at least this good are left alone.
const GOOD: f64 = 0.45;
/// Only within so many sizes of the front.
const REACH: f64 = 8.0;
/// A move must make the worst element this much better.
const BETTER: f64 = 1.02;

pub(super) fn smooth(
    net: &mut Net,
    contour: &Contour,
    cut: &Cut,
    asked: &Asked,
) -> Result<(), CrackError> {
    let count = net.nodes.len() as u32;
    let movable = |n: &u32| {
        let near = contour.distance(net.node(*n)) < REACH * asked.size;
        near && !cut.is_front(*n) && !net.is_on_curve(*n)
    };
    let nodes: Vec<u32> = (0..count).filter(movable).collect();
    for _ in 0..ROUNDS {
        if (asked.stopped)() {
            return Err(CrackError::Stopped);
        }
        let moved = nodes.iter().filter(|n| improve(net, contour, cut, **n));
        if moved.count() == 0 {
            break;
        }
    }
    Ok(())
}

/// Tries a few places for `n`; whether it moved.
fn improve(net: &mut Net, contour: &Contour, cut: &Cut, n: u32) -> bool {
    let was = net.worst_at(n);
    if was >= GOOD {
        return false;
    }
    let old = net.node(n);
    let plane = cut.plane.get(&n).copied();
    let around = net.neighbours(n);
    let middle = around.iter().map(|o| net.node(*o)).sum::<DVec3>() / around.len() as f64;
    let away = away_from_worst(net, n) * net.shortest_at(n);
    let inwards = middle - old;
    let ways = [
        inwards,
        0.5 * inwards,
        0.25 * inwards,
        0.3 * away,
        0.1 * away,
    ];
    let normal = plane.map(|_| contour.look(old).normal);
    let mut best = (was, old);
    for way in ways {
        let p = old + net.free(n, way, normal);
        // It stays on its side of the front.
        if plane.is_some_and(|far| far * contour.near(p).beyond <= 0.0) {
            continue;
        }
        net.nodes[n as usize] = p;
        let now = net.worst_at(n);
        if now > BETTER * best.0.max(0.0) && now > best.0 {
            best = (now, p);
        }
    }
    net.nodes[n as usize] = best.1;
    best.1 != old
}

/// From the side across `n` of its worst element towards `n`.
fn away_from_worst(net: &Net, n: u32) -> DVec3 {
    let tets = net.at[n as usize].iter().copied();
    let worst = tets.min_by(|a, b| net.quality(*a).total_cmp(&net.quality(*b)));
    let Some(worst) = worst else {
        return DVec3::ZERO;
    };
    let own = net.tets[worst as usize];
    let across = own.iter().position(|o| *o == n).unwrap_or(0);
    let [a, b, c] = TET_FACES[across].map(|i| net.node(own[i]));
    // Outwards of the element, so away from `n`.
    -(b - a).cross(c - a).normalize_or_zero()
}

/// The pieces of the front: edges between a triangle of the crack and one
/// beyond it.
pub(super) fn front_edges(net: &Net, contour: &Contour, cut: &Cut) -> Vec<Edge> {
    let mut sides = std::collections::BTreeMap::<Edge, [bool; 2]>::new();
    for t in &net.tets {
        for f in TET_FACES {
            let f = f.map(|i| t[i]);
            if !f.iter().all(|n| cut.plane.contains_key(n)) {
                continue;
            }
            let crack = cut.is_crack(net, contour, f);
            for i in 0..3 {
                let (a, b) = (f[i], f[(i + 1) % 3]);
                if cut.is_front(a) && cut.is_front(b) {
                    sides.entry(super::net::edge(a, b)).or_default()[crack as usize] = true;
                }
            }
        }
    }
    let both = sides.into_iter().filter(|(_, s)| s[0] && s[1]);
    both.map(|(e, _)| e).collect()
}
