// SPDX-License-Identifier: AGPL-3.0-or-later
//! What looks wrong in an assembly before anything is computed
//! (docs/design/connections.md, "Warnings").

use crate::body::{box_gap, Body};
use crate::bolt::Bolt;
use crate::contact::Contact;
use crate::overlap::Meeting;
use crate::propose::{number, Proposal, ProposalKind};
use crate::Options;
use glam::DVec3;
use kangal_geom::measure::solids_within;
use serde::Serialize;

/// Bodies looked at to find the one nearest to a loose part.
const NEAREST: usize = 4;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum WarningKind {
    /// The part touches nothing. The nearest other one and its distance.
    Loose { nearest: Option<(usize, f64)> },
    /// The assembly falls into groups that do not touch each other.
    Separate { groups: Vec<Vec<usize>> },
    /// Two parts share a volume.
    Overlap {
        volume: f64,
        /// About how deep, for a thin overlap.
        thickness: f64,
    },
    /// The proposal of this number covers a very small area, this part of
    /// the smaller side.
    SmallArea { proposal: usize, share: f64 },
    /// Two parts meet only at an edge or a corner, and nothing else holds
    /// them together: nothing is proposed.
    EdgeOnly { distance: f64 },
    /// The body is no solid and was left out.
    NotASolid,
    /// Whether these two overlap could not be found out.
    NotChecked,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Warning {
    pub kind: WarningKind,
    pub bodies: Vec<usize>,
    /// In plain words with the names of the parts.
    pub text: String,
}

pub(crate) fn warnings(
    bodies: &[Body],
    contacts: &[Contact],
    bolts: &[Bolt],
    proposals: &[Proposal],
    meetings: &[Meeting],
    options: &Options,
) -> Vec<Warning> {
    let name = |b: usize| bodies[b].name.as_str();
    let mut out = Vec::new();
    let mut push = |kind, bodies: Vec<usize>, text| out.push(Warning { kind, bodies, text });
    for (i, b) in bodies.iter().enumerate() {
        if b.bounds.is_none() {
            let text = format!("{} is no solid body and is left out.", b.name);
            push(WarningKind::NotASolid, vec![i], text);
        }
    }

    let groups = connected(bodies, contacts, bolts);
    let mut group_of = vec![usize::MAX; bodies.len()];
    for (k, g) in groups.iter().enumerate() {
        for &b in g {
            group_of[b] = k;
        }
    }
    if bodies.iter().filter(|b| b.bounds.is_some()).count() > 1 {
        for g in groups.iter().filter(|g| g.len() == 1) {
            let i = g[0];
            let nearest = nearest(bodies, i);
            let mut text = format!("{} touches no other part.", name(i));
            if let Some((j, d)) = nearest {
                text.push_str(&format!(
                    " The nearest one is {}, {} mm away.",
                    name(j),
                    number(d)
                ));
            }
            push(WarningKind::Loose { nearest }, vec![i], text);
        }
        let large: Vec<Vec<usize>> = groups.into_iter().filter(|g| g.len() > 1).collect();
        if large.len() > 1 {
            let text = format!(
                "The assembly falls into {} groups of parts that do not touch each other; one of them is that of {}.",
                large.len(),
                name(large[1][0])
            );
            let all = large.iter().flatten().copied().collect();
            push(WarningKind::Separate { groups: large }, all, text);
        }
    }

    for m in meetings {
        match *m {
            Meeting::Nothing => {}
            Meeting::Overlap {
                a,
                b,
                volume,
                thickness,
            } => {
                let size = number(volume);
                let text = format!("{} and {} share a volume of {size} mm³.", name(a), name(b));
                push(WarningKind::Overlap { volume, thickness }, vec![a, b], text);
            }
            // Held together through others: nothing is missing.
            Meeting::EdgeOnly { a, b, .. } if group_of[a] == group_of[b] => {}
            Meeting::EdgeOnly { a, b, distance } => {
                let text = format!(
                    "{} and {} meet only at an edge or a corner; they are not connected.",
                    name(a),
                    name(b)
                );
                push(WarningKind::EdgeOnly { distance }, vec![a, b], text);
            }
            Meeting::Unknown { a, b } => {
                let text = format!(
                    "Whether {} and {} overlap could not be checked.",
                    name(a),
                    name(b)
                );
                push(WarningKind::NotChecked, vec![a, b], text);
            }
        }
    }

    for (k, p) in proposals.iter().enumerate() {
        if matches!(p.kind, ProposalKind::Bolted { .. }) {
            continue;
        }
        let side = |s: usize| -> f64 {
            p.sides[s]
                .iter()
                .flat_map(|x| x.faces.iter().map(|&f| bodies[x.body].face_area(f)))
                .sum()
        };
        let share = p.area / side(0).min(side(1));
        if share < options.small_share {
            let pair: Vec<usize> = p.sides.iter().flatten().map(|s| s.body).collect();
            let names: Vec<&str> = pair.iter().map(|&b| name(b)).collect();
            let text = format!(
                "{} touch over only {} mm², a very small part of their faces.",
                names.join(" and "),
                number(p.area)
            );
            push(WarningKind::SmallArea { proposal: k, share }, pair, text);
        }
    }
    out
}

/// The bodies that hang together through contacts and bolts, each group in
/// order.
fn connected(bodies: &[Body], contacts: &[Contact], bolts: &[Bolt]) -> Vec<Vec<usize>> {
    let mut to: Vec<usize> = (0..bodies.len()).collect();
    fn root(to: &mut [usize], mut i: usize) -> usize {
        while to[i] != i {
            to[i] = to[to[i]];
            i = to[i];
        }
        i
    }
    let mut join = |a: usize, b: usize| {
        let (a, b) = (root(&mut to, a), root(&mut to, b));
        // The lower number leads, so the groups come in order.
        to[a.max(b)] = a.min(b);
    };
    for c in contacts {
        join(c.bodies[0], c.bodies[1]);
    }
    for b in bolts {
        for x in b.head.iter().chain(&b.far) {
            join(b.body, x.fastener);
            join(b.body, x.part);
        }
    }
    let mut groups: Vec<Vec<usize>> = vec![Vec::new(); bodies.len()];
    for i in (0..bodies.len()).filter(|&i| bodies[i].bounds.is_some()) {
        let r = root(&mut to, i);
        groups[r].push(i);
    }
    groups.retain(|g| !g.is_empty());
    groups
}

/// The body nearest to `i`: the exact distance to those with the nearest
/// boxes.
fn nearest(bodies: &[Body], i: usize) -> Option<(usize, f64)> {
    let me = bodies[i].bounds?;
    let mut near: Vec<(f64, usize)> = bodies
        .iter()
        .enumerate()
        .filter(|&(j, _)| j != i)
        .filter_map(|(j, b)| Some((box_gap(&me, &b.bounds?), j)))
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut best: Option<(usize, f64)> = None;
    for &(gap, j) in near.iter().take(NEAREST) {
        if best.is_some_and(|b| b.1 <= gap) {
            break;
        }
        let reach = corner_gap(&bodies[i], &bodies[j]).min(best.map_or(f64::INFINITY, |b| b.1));
        if let Some(c) = solids_within(&bodies[i].solid, &bodies[j].solid, reach + 1e-6) {
            if best.is_none_or(|b| c.distance < b.1) {
                best = Some((j, c.distance));
            }
        }
    }
    best
}

/// The least distance between corners of two bodies: never below that of
/// the bodies.
fn corner_gap(a: &Body, b: &Body) -> f64 {
    const MOST: usize = 500;
    let corners = |s: &Body| -> Vec<DVec3> {
        let all = &s.solid.vertices;
        let step = all.len().div_ceil(MOST).max(1);
        all.iter().step_by(step).copied().collect()
    };
    let (p, q) = (corners(a), corners(b));
    p.iter()
        .flat_map(|x| q.iter().map(move |y| x.distance_squared(*y)))
        .fold(f64::INFINITY, f64::min)
        .sqrt()
}
