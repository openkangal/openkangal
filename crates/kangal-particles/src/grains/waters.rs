// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whose water is where: a new contact takes some from both grains, a bridge
//! that breaks gives each half of it back, so the sum stays. Bridges to walls
//! only borrow it.

use super::contacts::Contacts;
use super::damp::{Damp, TAKES};
use super::state::{Body, Part};

/// m³ body `b` can still give; `first` says where the balls of each start.
fn free(contacts: &Contacts, first: &[u32], bodies: &[Body], b: usize) -> f64 {
    let own = first[b] as usize..first[b + 1] as usize;
    let kept = contacts.felt[own]
        .iter()
        .flat_map(|f| f.kept.iter().flatten());
    bodies[b].water - kept.map(|k| k.memory.water).sum::<f64>()
}

/// Fills the bridges that begin and gives back what was spilt, one contact
/// after the other.
pub(super) fn settle(
    contacts: &mut Contacts,
    parts: &[Part],
    first: &[u32],
    bodies: &mut [Body],
    damp: &Damp,
) {
    for i in 0..contacts.felt.len() {
        if !contacts.felt[i].is_told {
            continue;
        }
        let a = parts[i].body as usize;
        let takes = |c: &Contacts, bodies: &[Body], b: usize| {
            let share = TAKES * damp.water(bodies[b].mass);
            share.min(free(c, first, bodies, b)).max(0.0)
        };
        for k in contacts.starts[i] as usize..contacts.starts[i + 1] as usize {
            let (j, memory) = (contacts.near[k].other as usize, contacts.near[k].memory);
            if j < i {
                continue;
            }
            let b = parts[j].body as usize;
            bodies[a].water += 0.5 * memory.spilt;
            bodies[b].water += 0.5 * memory.spilt;
            if !memory.touching || memory.water > 0.0 {
                continue;
            }
            let gives = [a, b].map(|g| takes(contacts, bodies, g));
            bodies[a].water -= gives[0];
            bodies[b].water -= gives[1];
            let whole = gives[0] + gives[1];
            contacts.near[k].memory.water = whole;
            let row = contacts.starts[j] as usize..contacts.starts[j + 1] as usize;
            let other = &mut contacts.near[row];
            if let Ok(at) = other.binary_search_by_key(&(i as u32), |n| n.other) {
                other[at].memory.water = whole;
            }
        }
        for k in 0..contacts.felt[i].kept.len() {
            let asks = |m: &super::law::Memory| m.touching && m.water == 0.0;
            if !(contacts.felt[i].kept[k].as_ref()).is_some_and(|k| asks(&k.memory)) {
                continue;
            }
            let water = takes(contacts, bodies, a);
            if let Some(own) = &mut contacts.felt[i].kept[k] {
                own.memory.water = water;
            }
        }
    }
}

/// Before bodies that `leaves` names are taken away: the others get their half
/// of the bridges to them.
pub(super) fn let_go(
    contacts: &Contacts,
    parts: &[Part],
    bodies: &mut [Body],
    leaves: &dyn Fn(&Body) -> bool,
) {
    for (i, own) in parts.iter().enumerate().take(contacts.felt.len()) {
        let row = contacts.starts[i] as usize..contacts.starts[i + 1] as usize;
        for n in &contacts.near[row] {
            let (a, b) = (own.body as usize, parts[n.other as usize].body as usize);
            if n.memory.water > 0.0 && leaves(&bodies[b]) && !leaves(&bodies[a]) {
                bodies[a].water += 0.5 * n.memory.water;
            }
        }
    }
}

/// m³ of all that is there.
pub(super) fn whole(contacts: &Contacts, bodies: &[Body]) -> f64 {
    let bridges: f64 = contacts.near.iter().map(|n| n.memory.water).sum();
    // Both balls of a pair remember it.
    bodies.iter().map(|b| b.water).sum::<f64>() + 0.5 * bridges
}
