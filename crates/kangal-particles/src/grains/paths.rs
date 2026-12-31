// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ways of heat of a heap at rest, for the time after its grains were
//! followed.

use super::contacts::{Contacts, Rules};
use super::state::{Body, Part};
use super::{Paths, Study, Warm};

/// Faster than this on average, m/s, a heap is not at rest: its contacts are
/// others all the time.
const REST: f64 = 2e-3;

pub(super) fn is_at_rest(bodies: &[Body]) -> bool {
    let sum: f64 = bodies.iter().map(|b| b.velocity.length()).sum();
    !bodies.is_empty() && sum / bodies.len() as f64 <= REST
}

/// W/K a grain gives to the gas around it.
pub(super) fn to_gas(study: &Study, warm: &Warm, b: &Body) -> f64 {
    let across = study.kinds[b.kind as usize].shape.as_ball() * b.size;
    let area = std::f64::consts::PI * across * across;
    warm.gas.map_or(0.0, |g| g.exchange * area)
}

pub(super) fn of(
    study: &Study,
    warm: &Warm,
    contacts: &Contacts,
    parts: &[Part],
    bodies: &[Body],
    rules: &Rules,
) -> Paths {
    let capacity = |b: &Body| b.mass * warm.capacity[study.kinds[b.kind as usize].stuff];
    let mut out = Paths {
        holds: bodies.iter().map(capacity).collect(),
        ..Paths::default()
    };
    for (i, own) in parts.iter().enumerate() {
        let row = contacts.starts[i] as usize..contacts.starts[i + 1] as usize;
        for n in &contacts.near[row] {
            let other = &parts[n.other as usize];
            let reach = own.radius + other.radius;
            let radius = own.radius * other.radius / reach;
            let depth = reach - own.at.distance(other.at);
            if (n.other as usize) < i || -depth > rules.longest {
                continue;
            }
            let half = n.memory.half(radius, depth);
            let stuffs = [own.stuff as usize, other.stuff as usize];
            let leads = warm.leads(stuffs, half, 2.0 * radius, -depth);
            if leads > 0.0 {
                out.pairs.push((own.body, other.body, leads));
            }
        }
        for k in contacts.felt[i].kept.iter().flatten() {
            if let Some(end) = warm.walls[usize::from(k.wall)].filter(|_| k.leads > 0.0) {
                out.ends.push((own.body, end, k.leads));
            }
        }
    }
    if let Some(gas) = warm.gas {
        let of = |(b, i): (&Body, u32)| (i, gas.temperature, to_gas(study, warm, b));
        out.ends.extend(bodies.iter().zip(0..).map(of));
    }
    out
}
