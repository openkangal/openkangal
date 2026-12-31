// SPDX-License-Identifier: AGPL-3.0-or-later
//! Proposals that are alike, such as the bolts of a flange, so that they
//! are shown and set as one (docs/design/connections.md, "Alike").

use crate::body::Body;
use crate::bolt::{is_small, Bolt};
use crate::contact::Contact;
use crate::propose::{Proposal, ProposalKind};
use glam::DVec3;
use serde::Serialize;

/// How the places of a group lie.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum Layout {
    /// Evenly around a circle: a bolt circle.
    Circle {
        centre: DVec3,
        axis: DVec3,
        diameter: f64,
    },
    /// Evenly along a line.
    Row {
        step: DVec3,
    },
    Other,
}

/// Two or more proposals that differ only in their place.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AlikeGroup {
    pub proposals: Vec<usize>,
    pub layout: Layout,
}

fn close(a: f64, b: f64, part: f64) -> bool {
    (a - b).abs() <= part * a.abs().max(b.abs()) + 1e-4
}

/// Every proposal is in one group at most.
pub(crate) fn groups(
    bodies: &[Body],
    contacts: &[Contact],
    bolts: &[Bolt],
    proposals: &[Proposal],
) -> Vec<AlikeGroup> {
    let mut taken = vec![false; proposals.len()];
    let mut out = Vec::new();
    for i in 0..proposals.len() {
        if taken[i] {
            continue;
        }
        let rest = (i + 1..proposals.len()).filter(|&j| !taken[j]);
        let found: Vec<usize> = match proposals[i].kind {
            ProposalKind::Bolted { bolt } => rest
                .filter(|&j| match proposals[j].kind {
                    ProposalKind::Bolted { bolt: o } => same_bolts(bodies, &bolts[bolt], &bolts[o]),
                    _ => false,
                })
                .collect(),
            _ => {
                // A row of pins in one plate, or of plates on one pin:
                // the side with more of them.
                let with = |common: usize| -> Vec<usize> {
                    rest.clone()
                        .filter(|&j| same_pairs(bodies, &proposals[i], &proposals[j], common))
                        .collect()
                };
                let (a, b) = (with(0), with(1));
                if b.len() > a.len() {
                    b
                } else {
                    a
                }
            }
        };
        if found.is_empty() {
            continue;
        }
        let mut group = vec![i];
        group.extend(found);
        for &j in &group {
            taken[j] = true;
        }
        let places: Vec<DVec3> = group
            .iter()
            .map(|&j| place(contacts, bolts, &proposals[j]))
            .collect();
        out.push(AlikeGroup {
            layout: layout(&places),
            proposals: group,
        });
    }
    out
}

fn same_bolts(bodies: &[Body], a: &Bolt, b: &Bolt) -> bool {
    // Washers differ from bolt to bolt, the parts they hold do not.
    let split = |x: &Bolt| -> (Vec<usize>, Vec<usize>) {
        x.clamped
            .iter()
            .copied()
            .partition(|&m| is_small(bodies, x, m))
    };
    let ((wa, pa), (wb, pb)) = (split(a), split(b));
    let alike = |x: &[usize], y: &[usize]| {
        x.len() == y.len() && x.iter().zip(y).all(|(&p, &q)| bodies[p].alike(&bodies[q]))
    };
    let thread = |x: &Bolt| x.nuts.is_empty().then(|| x.far.first().map(|f| f.part));
    a.end == b.end
        && pa == pb
        && alike(&wa, &wb)
        && alike(&a.nuts, &b.nuts)
        && thread(a) == thread(b)
        && bodies[a.body].alike(&bodies[b.body])
        && close(a.diameter, b.diameter, 1e-6)
        && close(a.clamped_length, b.clamped_length, 1e-6)
        && a.axis.cross(b.axis).length() <= 1e-3
}

/// Whether `q` connects the body on side `common` of `p` to a copy of the
/// other one in the same way.
fn same_pairs(bodies: &[Body], p: &Proposal, q: &Proposal, common: usize) -> bool {
    let body = |x: &Proposal, k: usize| x.sides[k].first().map(|s| s.body);
    let (Some(shared), Some(other)) = (body(p, common), body(p, 1 - common)) else {
        return false;
    };
    let (Some(a), Some(b)) = (body(q, 0), body(q, 1)) else {
        return false;
    };
    let copy = if a == shared {
        b
    } else if b == shared {
        a
    } else {
        return false;
    };
    let gaps = match (p.gap, q.gap) {
        (Some(x), Some(y)) => close(x.min, y.min, 1e-3) && close(x.max, y.max, 1e-3),
        _ => false,
    };
    p.kind == q.kind
        && p.contacts.len() == q.contacts.len()
        && gaps
        && close(p.area, q.area, 0.01)
        && bodies[other].alike(&bodies[copy])
}

fn place(contacts: &[Contact], bolts: &[Bolt], p: &Proposal) -> DVec3 {
    if let ProposalKind::Bolted { bolt } = p.kind {
        return bolts[bolt].origin;
    }
    let area = p.area.max(f64::MIN_POSITIVE);
    p.contacts
        .iter()
        .map(|&k| contacts[k].centre * (contacts[k].area / area))
        .sum()
}

fn layout(places: &[DVec3]) -> Layout {
    let n = places.len();
    if n < 2 {
        return Layout::Other;
    }
    let centre = places.iter().sum::<DVec3>() / n as f64;
    let size = places
        .iter()
        .map(|p| p.distance(centre))
        .fold(0.0, f64::max);
    let near = 1e-3 * size + 1e-4;
    // A row: in order along the line through the two farthest from the
    // middle.
    if let Some(along) = places
        .iter()
        .max_by(|a, b| a.distance(centre).total_cmp(&b.distance(centre)))
        .and_then(|p| (*p - centre).try_normalize())
    {
        let mut line = places.to_vec();
        line.sort_by(|a, b| a.dot(along).total_cmp(&b.dot(along)));
        let step = (line[n - 1] - line[0]) / (n - 1) as f64;
        if step.length() > near
            && line
                .iter()
                .enumerate()
                .all(|(k, p)| p.distance(line[0] + step * k as f64) <= near)
        {
            return Layout::Row { step };
        }
    }
    circle(places, centre, near).unwrap_or(Layout::Other)
}

/// The circle the places lie on evenly.
fn circle(places: &[DVec3], centre: DVec3, near: f64) -> Option<Layout> {
    let n = places.len();
    if n < 3 {
        return None;
    }
    let radius = places[0].distance(centre);
    let x = (places[0] - centre).try_normalize()?;
    let axis = places[1..]
        .iter()
        .map(|p| x.cross(*p - centre))
        .max_by(|a, b| a.length().total_cmp(&b.length()))?
        .try_normalize()?;
    let y = axis.cross(x);
    let mut angles = Vec::with_capacity(n);
    for p in places {
        let d = *p - centre;
        if (d.length() - radius).abs() > near || d.dot(axis).abs() > near {
            return None;
        }
        let a = d.dot(y).atan2(d.dot(x));
        // The first one, at 0, must not come out just below a turn.
        angles.push(if a < -near / radius {
            a + std::f64::consts::TAU
        } else {
            a
        });
    }
    angles.sort_by(f64::total_cmp);
    let step = std::f64::consts::TAU / n as f64;
    angles
        .iter()
        .enumerate()
        .all(|(k, a)| (a - k as f64 * step).abs() * radius <= 2.0 * near)
        .then_some(Layout::Circle {
            centre,
            axis,
            diameter: 2.0 * radius,
        })
}
