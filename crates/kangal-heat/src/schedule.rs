// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the loads and the mesh say about the steps in time: where one has to
//! end, how large they may be, and what differences of temperature count.
//! Design: `docs/design/heat.md`, "Over time".

use crate::curve::{Amount, Coefficient};
use crate::films::Films;
use crate::model::{FaceAction, HeatModel, Rubbing, Strength};
use crate::system::System;
use crate::TimeSpan;

/// Limits of the step size, s.
#[derive(Clone, Copy)]
pub(crate) struct Limits {
    pub first: f64,
    pub smallest: f64,
    pub largest: f64,
}

/// All the tables of the loads.
fn amounts<'m>(model: &'m HeatModel) -> impl Iterator<Item = &'m Amount> + 'm {
    let of = |c: &'m Coefficient| match c {
        Coefficient::OverTime(a) | Coefficient::Both(a, _) => Some(a),
        Coefficient::OverTemperature(_) => None,
    };
    let conditions = model.conditions.iter().flat_map(move |c| match &c.action {
        FaceAction::Temperature(a)
        | FaceAction::TemperatureBy(_, a)
        | FaceAction::Flow(a)
        | FaceAction::Flux(a)
        | FaceAction::FluxBy(_, a) => [Some(a), None, None],
        FaceAction::Stream(s) => [Some(&s.enters), Some(&s.film), Some(&s.carries)],
        FaceAction::Convection { film: by, around }
        | FaceAction::Radiation {
            emissivity: by,
            around,
        } => [Some(around), of(by), None],
        FaceAction::NaturalConvection { around, .. } => [Some(around), None, None],
        FaceAction::Spot(s) => [Some(&s.power), None, None],
        FaceAction::ConvectionBy(_) | FaceAction::ConvectionOver(_) => [None, None, None],
    });
    let sources = model.sources.iter().filter_map(|s| match &s.strength {
        Strength::PerVolume(a) | Strength::Total(a) => Some(a),
        Strength::AtNodes(_) | Strength::ByTemperature(_) => None,
    });
    let enclosures = model.enclosures.iter().flat_map(move |e| {
        let own = e.faces.iter().filter_map(move |r| of(&r.emissivity));
        own.chain(&e.surroundings)
    });
    let frictions = model.frictions.iter().map(|f| match &f.heat {
        Rubbing::PerArea(a) | Rubbing::Total(a) => a,
    });
    (conditions.flatten().chain(sources))
        .chain(enclosures)
        .chain(frictions)
}

pub(crate) fn stops(model: &HeatModel, keep: &[f64], end: f64) -> Vec<(f64, bool)> {
    let moving = model.conditions.iter().flat_map(|c| match &c.action {
        FaceAction::Spot(s) => s.path.iter().map(|p| p.0).collect(),
        FaceAction::ConvectionOver(fields) => fields.iter().map(|f| f.0).collect(),
        _ => Vec::new(),
    });
    let bends = amounts(model).flat_map(Amount::breaks).chain(moving);
    let bends = bends.map(|t| (t, true));
    let others = keep.iter().copied().chain([end]).map(|t| (t, false));
    let mut all: Vec<(f64, bool)> = bends.chain(others).collect();
    all.retain(|s| s.0 > 0.0 && s.0 <= end);
    all.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
    all.dedup_by(|b, a| a.0 == b.0);
    all
}

/// Puts more times at which something jumps or bends among `stops`.
pub(crate) fn add_stops(stops: &mut Vec<(f64, bool)>, more: &[f64]) {
    let end = stops.last().map_or(0.0, |s| s.0);
    let more = more.iter().filter(|t| **t > 0.0 && **t <= end);
    stops.extend(more.map(|t| (*t, true)));
    stops.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
    stops.dedup_by(|b, a| a.0 == b.0);
}

/// The spread of the temperatures that are given.
pub(crate) fn given_spread(system: &System) -> [f64; 2] {
    let mut out = [f64::MAX, f64::MIN];
    for (i, c) in system.model.conditions.iter().enumerate() {
        if let Some([low, high]) = system.films[i].as_ref().and_then(Films::range) {
            out = [out[0].min(low), out[1].max(high)];
        }
        if let FaceAction::TemperatureBy(_, more) = &c.action {
            let mut by = [f64::MAX, f64::MIN];
            widen(&mut by, more);
            if let Some([low, high]) = system.ground_range(i) {
                out = [out[0].min(low + by[0]), out[1].max(high + by[1])];
            }
            continue;
        }
        let (FaceAction::Temperature(a)
        | FaceAction::Convection { around: a, .. }
        | FaceAction::NaturalConvection { around: a, .. }
        | FaceAction::Radiation { around: a, .. }
        | FaceAction::Stream(crate::Stream { enters: a, .. })) = &c.action
        else {
            continue;
        };
        widen(&mut out, a);
    }
    let outside = system
        .model
        .enclosures
        .iter()
        .filter_map(|e| e.surroundings.as_ref());
    outside.for_each(|a| widen(&mut out, a));
    out
}

/// Widens a spread by all values of `a`.
fn widen(out: &mut [f64; 2], a: &Amount) {
    let values: Vec<f64> = match a {
        Amount::Constant(v) => vec![*v],
        Amount::Table(points) => points.iter().map(|p| p[1]).collect(),
    };
    for v in values {
        *out = [out[0].min(v), out[1].max(v)];
    }
}

/// The step sizes: what is not asked for follows from the time heat needs
/// to cross an element.
pub(crate) fn limits(system: &System, span: &TimeSpan, t: &[f64]) -> Limits {
    let mut crossing = f64::MAX;
    for (b, body) in system.model.bodies.iter().enumerate() {
        let size = (system.volumes[b] / body.mesh.element_count() as f64).cbrt();
        let warm = t[system.offsets[b]];
        let k = body.material.conductivity.tensor(warm, body.mesh.nodes[0]);
        let k = k[0][0].max(k[1][1]).max(k[2][2]);
        let c = body.material.capacity.as_ref().map_or(0.0, |c| c.at(warm));
        crossing = crossing.min(size * size * c / k);
    }
    let own = (0.01 * span.end).min(0.05 * crossing);
    let spots = system
        .model
        .conditions
        .iter()
        .filter_map(|c| match &c.action {
            FaceAction::Spot(s) => Some(s.step()),
            _ => None,
        });
    let own_largest = spots.fold(span.end, f64::min);
    let largest = span.size.largest.unwrap_or(own_largest);
    let first = span.size.first.unwrap_or(own).min(largest);
    Limits {
        first,
        smallest: span.size.smallest.unwrap_or(1e-3 * first).min(first),
        largest,
    }
}
