// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the steps of a contact came to: the forces on the nodes, the
//! pressure, the touching area and how the joint stands. Design:
//! `docs/design/mesh-connections.md`, "Contact".

use super::law::Response;
use super::plan::ContactPlan;
use super::Standing;
use crate::coupling::vec3::{add_scaled, V3};
use std::collections::BTreeMap;

/// Less than this part of an area does not count: of the closed one for
/// parting, of the touching one for holding against a slide.
const LITTLE: f64 = 0.01;

/// The end state of one contact.
pub(crate) struct Outcome {
    /// The forces on the nodes of both bodies.
    pub forces: BTreeMap<usize, V3>,
    /// The pressure at the nodes of the following face.
    pub pressure: BTreeMap<usize, f64>,
    pub area: f64,
    /// The furthest the faces moved apart.
    pub gap: f64,
    pub standing: Standing,
}

/// `states`: the response and the overlap of each node of `plan`.
pub(crate) fn outcome(plan: &ContactPlan, states: &[(Response, (f64, [f64; 2]))]) -> Outcome {
    let mut forces: BTreeMap<usize, V3> = BTreeMap::new();
    let mut amounts = BTreeMap::new();
    let (mut closed, mut kept, mut area, mut sliding) = (0.0, 0.0, 0.0, 0.0);
    let mut gap = 0.0f64;
    for (node, (r, (overlap, _))) in plan.nodes.iter().zip(states) {
        let touches = r.pressure > 0.0 || r.bonded;
        if touches {
            area += node.area;
            sliding += if r.slides { node.area } else { 0.0 };
        } else {
            gap = gap.max(-overlap - node.gap.max(0.0));
        }
        if node.gap <= 0.0 {
            closed += node.area;
            kept += if touches { node.area } else { 0.0 };
        }
        amounts.insert(node.node, r.pressure.max(0.0));
        let carried = [r.pressure, r.friction[0], r.friction[1]];
        if carried == [0.0; 3] {
            continue;
        }
        for (i, weights) in &node.weights {
            let sum = forces.entry(*i).or_insert([0.0; 3]);
            for (c, w) in carried.iter().zip(weights) {
                *sum = add_scaled(*sum, -c * node.area, *w);
            }
        }
    }
    let standing = if area == 0.0 {
        Standing::Open
    } else if sliding > (1.0 - LITTLE) * area {
        // The friction is used up, whatever happens at the edges.
        Standing::Sliding
    } else if kept < (1.0 - LITTLE) * closed {
        Standing::PartlyOpen
    } else if sliding > 0.0 {
        Standing::Sliding
    } else {
        Standing::Holding
    };
    let follower = &plan.interface.sides[usize::from(!plan.first_follows)];
    let pressure = follower.values_of(&amounts);
    Outcome {
        forces,
        pressure,
        area,
        gap,
        standing,
    }
}
