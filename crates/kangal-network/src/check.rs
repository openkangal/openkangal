// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is looked at before anything is computed.

use crate::body::{Film, With};
use crate::error::NetworkError;
use crate::model::{Network, Store};

/// The nodes that hang together, group by group.
pub fn circuits(net: &Network) -> Vec<Vec<usize>> {
    let n = net.nodes.len();
    let mut group: Vec<usize> = (0..n).collect();
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    for l in &net.links {
        let (a, b) = (root(&mut group, l.from), root(&mut group, l.to));
        group[a.max(b)] = a.min(b);
    }
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
    for i in 0..n {
        out[root(&mut group, i)].push(i);
    }
    out.retain(|g| !g.is_empty());
    out
}

fn bad(part: &str, what: &'static str) -> NetworkError {
    NetworkError::Bad {
        part: part.to_owned(),
        what,
    }
}

fn above_zero(part: &str, all: &[(&'static str, f64)]) -> Result<(), NetworkError> {
    match crate::part::not_above_zero(all) {
        Some(what) => Err(bad(part, what)),
        None => Ok(()),
    }
}

fn store(net: &Network) -> Result<(), NetworkError> {
    for n in &net.nodes {
        let gas = (net.fluids.get(n.fluid))
            .ok_or_else(|| bad(&n.name, "the fluid"))?
            .is_gas();
        match &n.store {
            Store::None => {}
            // One that boils has the temperature of its boiling.
            Store::Held {
                pressure,
                temperature,
            } => {
                let sound = |v: f64| v.is_finite() && v > 0.0;
                if !pressure.values().all(sound) {
                    return Err(bad(&n.name, "the pressure"));
                }
                if !temperature.values().all(sound) {
                    return Err(bad(&n.name, "the temperature"));
                }
            }
            Store::Filled {
                volume,
                pressure,
                temperature,
            } => above_zero(
                &n.name,
                &[
                    ("the volume", *volume),
                    ("the pressure", *pressure),
                    ("the temperature", *temperature),
                ],
            )?,
            Store::Cushion {
                volume,
                filled_to,
                exponent,
                pressure,
                temperature,
            } => {
                if gas {
                    return Err(bad(&n.name, "a cushion of gas over a gas"));
                }
                above_zero(
                    &n.name,
                    &[
                        ("the volume", *volume),
                        ("the pressure of the gas", *filled_to),
                        ("the exponent", *exponent),
                        ("the pressure", *pressure),
                        ("the temperature", *temperature),
                    ],
                )?;
            }
            Store::Surface {
                area,
                level,
                temperature,
            } => {
                if gas {
                    return Err(bad(&n.name, "an open tank for a gas"));
                }
                if !level.is_finite() {
                    return Err(bad(&n.name, "the level"));
                }
                above_zero(
                    &n.name,
                    &[("the surface", *area), ("the temperature", *temperature)],
                )?;
            }
        }
    }
    Ok(())
}

/// Fluids that may boil, and what a closed circuit is filled with.
fn real(net: &Network) -> Result<(), NetworkError> {
    let of = |n: usize| net.fluids[net.nodes[n].fluid].real();
    for (i, n) in net.nodes.iter().enumerate() {
        let Some(x) = n.vapour else { continue };
        if of(i).is_none() || !(0.0..=1.0).contains(&x) {
            return Err(bad(&n.name, "the part that is vapour"));
        }
    }
    for l in &net.links {
        if of(l.from).is_some() && !l.part.takes_boiling() {
            return Err(bad(&l.name, "a fluid that may boil in this component"));
        }
    }
    for e in &net.exchangers {
        if !e.links.iter().any(|l| of(net.links[*l].from).is_some()) {
            continue;
        }
        if e.body.is_some() {
            return Err(bad(&e.name, "metal beside a fluid that may boil"));
        }
        if !matches!(
            e.arrangement,
            crate::Arrangement::Counter | crate::Arrangement::Parallel
        ) {
            return Err(bad(
                &e.name,
                "a fluid that may boil, except against the other stream or along with it,",
            ));
        }
    }
    for (i, c) in net.charges.iter().enumerate() {
        let Some(n) = net.nodes.get(c.node) else {
            return Err(bad("the charge", "the tank"));
        };
        above_zero(&n.name, &[("the charge", c.mass)])?;
        if !matches!(n.store, Store::Filled { .. }) {
            return Err(bad(&n.name, "a charge in it"));
        }
        let all = circuits(net);
        let own = all.iter().find(|g| g.contains(&c.node));
        let own = own.map_or(&[][..], |g| g.as_slice());
        let open = own
            .iter()
            .any(|n| !matches!(net.nodes[*n].store, Store::None | Store::Filled { .. }));
        let twice = net.charges[..i].iter().any(|o| own.contains(&o.node));
        let fed = net.sources.iter().any(|s| own.contains(&s.node));
        if open || twice || fed {
            return Err(bad(&n.name, "a charge of a circuit that is not closed"));
        }
        let tanks = own.iter().filter(|n| net.nodes[**n].store != Store::None);
        if tanks.count() > 1 {
            return Err(bad(&n.name, "a charge beside a second tank"));
        }
    }
    Ok(())
}

/// Rods, spools and the valves that listen to them.
fn moving(net: &Network) -> Result<(), NetworkError> {
    use crate::mover::Moves;
    for m in &net.movers {
        if let Some(what) = m.wrong() {
            return Err(bad(&m.name, what));
        }
        if m.control().is_some_and(|c| c >= net.controls.len()) {
            return Err(bad(&m.name, "the controller"));
        }
        let rooms = m.rod().map_or([None; 2], |r| r.rooms);
        for n in rooms.into_iter().flatten() {
            let full = (net.nodes.get(n)).is_some_and(|n| matches!(n.store, Store::Filled { .. }));
            if !full {
                return Err(bad(&m.name, "a room that is not full of the fluid"));
            }
        }
    }
    for l in &net.links {
        let spool = l.part.spool().map(|m| net.movers.get(m).map(|m| &m.what));
        let known = spool.is_none_or(|m| matches!(m, Some(Moves::Spool(_))));
        if !known || l.part.pilot().is_some_and(|n| n >= net.nodes.len()) {
            return Err(bad(&l.name, "what opens it"));
        }
    }
    Ok(())
}

fn links(net: &Network) -> Result<(), NetworkError> {
    let nodes = net.nodes.len();
    for l in &net.links {
        if l.from >= nodes || l.to >= nodes || l.from == l.to {
            return Err(bad(&l.name, "the two ends"));
        }
        let [a, b] = [l.from, l.to].map(|n| &net.nodes[n]);
        if a.fluid != b.fluid {
            return Err(NetworkError::Mixed(b.name.clone()));
        }
        if let Some(what) = l.part.wrong() {
            return Err(bad(&l.name, what));
        }
        if let Some(crate::Turn::Shaft { shaft, ratio }) = l.part.turn() {
            if *shaft >= net.shafts.len() {
                return Err(bad(&l.name, "the shaft"));
            }
            above_zero(&l.name, &[("the ratio of the speeds", *ratio)])?;
        }
        if l.part.control().is_some_and(|c| c >= net.controls.len()) {
            return Err(bad(&l.name, "the controller"));
        }
        let is_gas = net.fluids[a.fluid].is_gas();
        let turbo = matches!(l.part, crate::Part::Compressor(_) | crate::Part::Turbine(_));
        if turbo && !is_gas {
            return Err(bad(&l.name, "a map of a gas in a liquid"));
        }
    }
    Ok(())
}

fn others(net: &Network) -> Result<(), NetworkError> {
    use crate::Sense;
    let shafts = net.shafts.len();
    for s in &net.shafts {
        if s.held.is_none() {
            above_zero(&s.name, &[("the inertia", s.inertia)])?;
        }
        if !(s.start.is_finite() && s.friction.iter().all(|f| *f >= 0.0)) {
            return Err(bad(&s.name, "the speed or the friction"));
        }
        if !(s.passed > 0.0 && s.passed <= 1.0) {
            return Err(bad(&s.name, "the part of the power that arrives"));
        }
    }
    for m in &net.motors {
        if m.shaft >= shafts {
            return Err(bad(&m.name, "the shaft"));
        }
        if m.control.is_some_and(|c| c >= net.controls.len()) {
            return Err(bad(&m.name, "the controller"));
        }
    }
    for f in &net.faces {
        let known = f.nodes.iter().all(|n| *n < net.nodes.len());
        if f.shaft >= shafts || !known {
            return Err(bad(&f.name, "the shaft or the nodes"));
        }
        if !(f.inner >= 0.0 && f.outer > f.inner) {
            return Err(bad(&f.name, "the radii"));
        }
    }
    for c in &net.controls {
        let known = match c.senses {
            Sense::Pressure(n) | Sense::Temperature(n) => n < net.nodes.len(),
            Sense::AboveBoiling(n) => {
                let node = net.nodes.get(n);
                node.is_some_and(|n| net.fluids[n.fluid].real().is_some())
            }
            Sense::Flow(l) => l < net.links.len(),
            Sense::Speed(s) => s < shafts,
        };
        if !known {
            return Err(bad(&c.name, "what it senses"));
        }
        if !(c.band.is_finite() && c.band != 0.0) {
            return Err(bad(&c.name, "the band"));
        }
        if c.reset.is_some_and(|r| !(r.is_finite() && r > 0.0)) {
            return Err(bad(&c.name, "the reset time"));
        }
        if !(0.0..=1.0).contains(&c.start) {
            return Err(bad(&c.name, "the output at the start"));
        }
    }
    for e in &net.exchangers {
        let [a, b] = e.links;
        if a >= net.links.len() || b >= net.links.len() || a == b {
            return Err(bad(&e.name, "its two streams"));
        }
        if !(e.conductance.is_finite() && e.conductance >= 0.0) {
            return Err(bad(&e.name, "the heat transfer"));
        }
    }
    for s in &net.sources {
        if s.node >= net.nodes.len() {
            return Err(bad(&s.name, "the node"));
        }
        above_zero(&s.name, &[("the temperature", s.temperature)])?;
    }
    Ok(())
}

/// Gases mixed into the circuits.
fn mixed(net: &Network) -> Result<(), NetworkError> {
    for g in &net.guests {
        if !net.fluids.get(g.fluid).is_some_and(|f| f.is_gas()) {
            return Err(bad(&g.name, "a gas mixed into a liquid"));
        }
    }
    let known = |node: usize, guest: usize| {
        let node = net.nodes.get(node);
        let guest = net.guests.get(guest);
        node.zip(guest).is_some_and(|(n, g)| n.fluid == g.fluid)
    };
    for s in &net.shares {
        let name = net.nodes.get(s.node).map_or("", |n| &n.name);
        let own = net.shares.iter().filter(|o| o.node == s.node);
        let sum: f64 = own.map(|o| o.part).sum();
        if !known(s.node, s.guest) || !(s.part >= 0.0) || sum > 1.0 + 1e-9 {
            return Err(bad(name, "the parts of its mixture"));
        }
    }
    for s in &net.sources {
        if s.guest.is_some_and(|g| !known(s.node, g)) {
            return Err(bad(&s.name, "the gas it brings"));
        }
    }
    for l in &net.links {
        let leaves = l.part.burning().map(|b| b.guest);
        if leaves.is_some_and(|g| !known(l.from, g)) {
            return Err(bad(&l.name, "the gas its flame leaves"));
        }
    }
    Ok(())
}

/// Metal, what touches it and what follows its temperature.
fn metal(net: &Network) -> Result<(), NetworkError> {
    let bodies = net.bodies.len();
    for b in &net.bodies {
        if let Some(what) = b.wrong() {
            return Err(bad(&b.name, what));
        }
    }
    for c in &net.contacts {
        let other = match c.with {
            With::Stream { link, film, .. } => net.links.get(link).is_some_and(|l| match film {
                Film::Channel => l.part.channel().is_some(),
                Film::Disc | Film::Wall => matches!(l.part, crate::Part::Cavity(_)),
                _ => true,
            }),
            With::Room { node, .. } => node < net.nodes.len(),
            With::Body { other, .. } => other < bodies && other != c.body,
            With::Outside { .. } => true,
        };
        if c.body >= bodies || !other {
            return Err(bad(&c.name, "what it joins"));
        }
        if let Some(what) = c.with.wrong() {
            return Err(bad(&c.name, what));
        }
    }
    for l in &net.links {
        let Some(f) = l.part.follows() else { continue };
        let known = [f.rotor, f.housing].iter().flatten().all(|b| *b < bodies);
        if !known || f.shaft.is_some_and(|s| s >= net.shafts.len()) {
            return Err(bad(&l.name, "what its clearance follows"));
        }
    }
    for e in &net.exchangers {
        if e.body.is_some_and(|b| b >= bodies) {
            return Err(bad(&e.name, "its metal"));
        }
    }
    for s in &net.streams {
        let known =
            s.shaft < net.shafts.len() && s.link < net.links.len() && s.node < net.nodes.len();
        if !known {
            return Err(bad(&s.name, "the shaft, the flow or the point"));
        }
        above_zero(&s.name, &[("the area", s.area)])?;
        if !(-1.0..=1.0).contains(&s.along) {
            return Err(bad(&s.name, "its direction"));
        }
    }
    Ok(())
}

/// Is everything there and can it be so?
pub fn check(net: &Network) -> Result<(), NetworkError> {
    store(net)?;
    links(net)?;
    others(net)?;
    real(net)?;
    moving(net)?;
    mixed(net)?;
    metal(net)?;
    if !(net.ambient.is_finite() && net.ambient > 0.0) || net.nodes.is_empty() {
        return Err(bad("the network", "the pressure around it, or no part,"));
    }
    for group in circuits(net) {
        if group.iter().all(|n| net.nodes[*n].store == Store::None) {
            let name = net.nodes[group[0]].name.clone();
            return Err(NetworkError::NoPressure(name));
        }
    }
    Ok(())
}
