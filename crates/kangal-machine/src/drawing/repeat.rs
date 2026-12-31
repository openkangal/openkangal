// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much of the machine is enough: the smallest part that comes again all
//! round, with the same field or the opposite one, and where it is cut.

use crate::field::{Plan, Region};
use crate::plane::{angle_of, apart, length, polar, sub, turned, wrapped, P};
use crate::MachineError;
use std::f64::consts::TAU;

/// Places looked at on each side.
const PLACES: usize = 4000;
/// So many of them may be otherwise: those on an edge.
const ODD: usize = 12;

fn region_at(regions: &[Region], p: P) -> Option<&Region> {
    regions.iter().find(|r| r.outline.has(p))
}

/// Is what fills `b` the same as what fills `a`, seen from there, with all
/// currents and magnets turned round when `sign` is -1?
fn alike(a: Option<(&Region, P)>, b: Option<(&Region, P)>, angle: f64, sign: f64) -> bool {
    let (Some((a, p)), Some((b, q))) = (a, b) else {
        return a.is_none() && b.is_none();
    };
    let (f, g) = (&a.filling, &b.filling);
    if std::mem::discriminant(&f.law) != std::mem::discriminant(&g.law) {
        return false;
    }
    let turns = f.turns.iter().zip(g.turns);
    if turns
        .into_iter()
        .any(|(s, t)| (sign * s - t).abs() > 1e-6 * s.abs().max(1.0))
    {
        return false;
    }
    match (f.magnet, g.magnet) {
        (None, None) => true,
        (Some(m), Some(n)) => {
            let wanted = turned(m.at(p), angle).map(|x| sign * x);
            length(sub(wanted, n.at(q))) < 0.02 * m.strength()
        }
        _ => false,
    }
}

fn repeats(regions: &[Region], [low, high]: [f64; 2], angle: f64, sign: f64) -> bool {
    // Places without a pattern of their own (R. Cranley, T. N. L. Patterson).
    let share = |i: usize, by: f64| (0.5 + by * i as f64).fract();
    let mut odd = 0;
    for i in 0..PLACES {
        let r = low + (high - low) * share(i, 0.754_877_666_246_693);
        let p = polar(r, TAU * share(i, 0.569_840_290_998_053));
        let q = turned(p, angle);
        let (a, b) = (region_at(regions, p), region_at(regions, q));
        if !alike(a.map(|r| (r, p)), b.map(|r| (r, q)), angle, sign) {
            odd += 1;
            if odd > ODD {
                return false;
            }
        }
    }
    true
}

fn reach(regions: &[Region]) -> [f64; 2] {
    let all = regions.iter().map(|r| r.outline.radii());
    all.reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
        .unwrap_or([0.0, 1.0])
}

/// Where a ray cuts least: not through magnets and conductors when that can be
/// helped, and far from every corner.
fn quiet(regions: &[Region], span: f64, spared: &dyn Fn(&Region) -> bool) -> f64 {
    const TRIES: usize = 240;
    let corners: Vec<f64> = regions
        .iter()
        .flat_map(|r| r.outline.loops.iter().flatten())
        .map(|p| wrapped(angle_of(*p), span))
        .collect();
    let [low, high] = reach(regions);
    let cost = |angle: f64| -> f64 {
        let mut cost = 0.0;
        for i in 0..40 {
            let r = low + (high - low) * (f64::from(i) + 0.5) / 40.0;
            if let Some(own) = region_at(regions, polar(r, angle)) {
                let f = &own.filling;
                if f.magnet.is_some() || f.turns.iter().any(|t| *t != 0.0) || spared(own) {
                    cost += 1.0;
                }
            }
        }
        cost
    };
    // Outlines of circles have points everywhere: only how many are near counts.
    let mut near = vec![0.0_f64; TRIES];
    for c in corners {
        near[((c / span * TRIES as f64) as usize).min(TRIES - 1)] += 1.0;
    }
    let crowd = |k: usize| -> f64 {
        (0..9)
            .map(|d| near[(k + TRIES + d - 4) % TRIES] / (1.0 + (d as f64 - 4.0).abs()))
            .sum()
    };
    let tries = (0..TRIES).map(|k| (k, span * (k as f64 + 0.5) / TRIES as f64));
    let best = tries.min_by(|a, b| {
        let of = |(k, angle): (usize, f64)| cost(angle) + 0.02 * crowd(k);
        of(*a).total_cmp(&of(*b))
    });
    best.map_or(0.0, |b| b.1)
}

/// Finds the smallest part of a machine that is drawn whole. What is `spared`
/// is not cut where that can be helped, as magnets and windings.
pub(super) fn of_whole(plan: &mut Plan, pairs: usize, spared: &dyn Fn(&Region) -> bool) {
    let poles = 2 * pairs;
    for sectors in (2..=poles).rev().filter(|s| poles.is_multiple_of(*s)) {
        let opposite = (poles / sectors) % 2 == 1;
        let sign = if opposite { -1.0 } else { 1.0 };
        let angle = TAU / sectors as f64;
        let all = [&plan.inner, &plan.outer];
        if all.iter().all(|r| repeats(r, reach(r), angle, sign)) {
            plan.start = all.map(|r| quiet(r, angle, spared));
            plan.sectors = sectors;
            plan.opposite = opposite;
            return;
        }
    }
}

/// Finds the two sides at which a drawn part ends.
pub(super) fn of_part(plan: &mut Plan) -> Result<(), MachineError> {
    let span = plan.span();
    let sides = [&plan.inner, &plan.outer];
    let mut start = [0.0; 2];
    for (k, regions) in sides.into_iter().enumerate() {
        // The widest way round without anything is what was not drawn.
        let mut all: Vec<f64> = regions
            .iter()
            .flat_map(|r| r.outline.loops.iter().flatten())
            .filter(|p| length(**p) > 1e-6)
            .map(|p| wrapped(angle_of(*p), TAU))
            .collect();
        all.sort_by(f64::total_cmp);
        let next = |i: usize| all[(i + 1) % all.len()];
        let widest = (0..all.len())
            .max_by(|a, b| {
                let way = |i: usize| wrapped(next(i) - all[i], TAU);
                way(*a).total_cmp(&way(*b))
            })
            .expect("a side has bodies");
        let begin = next(widest);
        let drawn = TAU - wrapped(begin - all[widest], TAU);
        if is_whole(regions) || (drawn / span - 1.0).abs() > 2e-3 {
            return MachineError::refuse(format!(
                "the {} side goes over {:.2}° where one of {} alike parts has {:.2}°: draw both \
                 sides of the gap as the same part of the whole, with flat ends through the axis",
                if k == 0 { "inner" } else { "outer" },
                drawn.to_degrees(),
                plan.sectors,
                span.to_degrees()
            ));
        }
        start[k] = begin + 0.5 * apart(drawn, span);
    }
    plan.start = start;
    Ok(())
}

fn is_whole(regions: &[Region]) -> bool {
    regions.iter().any(|r| r.outline.is_round())
}
