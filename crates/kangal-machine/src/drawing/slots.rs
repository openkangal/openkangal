// SPDX-License-Identifier: AGPL-3.0-or-later
//! The conductors in the slots: the slots are the gaps between the teeth, in
//! the circle through the middle of the conductors.

use super::{Asked, Body, Face, Stuff};
use crate::field::PHASES;
use crate::plane::{angle_of, apart, length, polar, wrapped};
use crate::winding::Winding;
use crate::MachineError;
use std::collections::HashMap;
use std::f64::consts::TAU;

/// Places looked at on the circle.
const PLACES: usize = 28_800;

pub(super) struct Wound {
    /// The turns through each face that carries current.
    pub turns: HashMap<usize, [f64; PHASES]>,
    pub winding: Option<Winding>,
    pub slots: usize,
    pub area: f64,
}

/// A face of the winding.
struct Wire {
    face: usize,
    area: f64,
    radius: f64,
    angle: f64,
}

/// The gaps between the teeth on the circle of `radius`: their middles and
/// widths, by rising angle.
fn gaps(bodies: &[Body], standing: &[(usize, &Face)], radius: f64) -> Vec<[f64; 2]> {
    let iron: Vec<&Face> = standing
        .iter()
        .map(|(_, f)| *f)
        .filter(|f| matches!(bodies[f.body].stuff, Stuff::Iron(_)))
        .filter(|f| f.radii[0] <= radius && f.radii[1] >= radius)
        .collect();
    let at = |i: usize| TAU * (i % PLACES) as f64 / PLACES as f64;
    let tooth: Vec<bool> = (0..PLACES)
        .map(|i| iron.iter().any(|f| f.outline.has(polar(radius, at(i)))))
        .collect();
    let Some(first) = (0..PLACES).find(|i| tooth[*i] && !tooth[(i + 1) % PLACES]) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut begin = None;
    for i in first..=first + PLACES {
        match (tooth[i % PLACES], begin) {
            (false, None) => begin = Some(i),
            (true, Some(b)) => {
                let middle = at(1) * 0.5 * (b + i - 1) as f64;
                out.push([wrapped(middle, TAU), at(1) * (i - b) as f64]);
                begin = None;
            }
            _ => {}
        }
    }
    out.sort_by(|a, b| a[0].total_cmp(&b[0]));
    out
}

pub(super) fn wound(
    bodies: &[Body],
    standing: &[(usize, &Face)],
    asked: &Asked,
) -> Result<Wound, MachineError> {
    let given: HashMap<usize, [f64; PHASES]> = standing
        .iter()
        .filter_map(|(n, f)| Some((*n, bodies[f.body].turns?)))
        .collect();
    let wires: Vec<Wire> = standing
        .iter()
        .filter(|(_, f)| match &bodies[f.body] {
            b if b.turns.is_some() => true,
            b => matches!(b.stuff, Stuff::Conductor { .. }) && !f.outline.is_round(),
        })
        .map(|(n, f)| {
            let (area, middle) = f.outline.area();
            Wire {
                face: *n,
                area,
                radius: length(middle),
                angle: angle_of(middle),
            }
        })
        .collect();
    let all: f64 = wires.iter().map(|w| w.area).sum();
    let radius = wires.iter().map(|w| w.radius * w.area).sum::<f64>() / all;
    let gaps = gaps(bodies, standing, radius);
    let mut in_gap: Vec<Vec<&Wire>> = gaps.iter().map(|_| Vec::new()).collect();
    let mut lost = 0;
    for w in &wires {
        let own = gaps
            .iter()
            .position(|[middle, wide]| apart(w.angle, *middle).abs() <= 0.5 * wide);
        match own {
            Some(k) => in_gap[k].push(w),
            None => lost += 1,
        }
    }
    let filled: Vec<Vec<&Wire>> = in_gap.into_iter().filter(|g| !g.is_empty()).collect();
    let slots = filled.len() * asked.drawn;
    if !given.is_empty() {
        if given.len() != wires.len() {
            return MachineError::refuse(
                "some conductors have a phase of their own and others have none: give one to all \
                 or to none",
            );
        }
        let area = all * asked.drawn as f64 / slots.max(1) as f64;
        return Ok(Wound {
            turns: given,
            winding: None,
            slots,
            area,
        });
    }
    if filled.is_empty() || lost > 0 {
        return MachineError::refuse(
            "the conductors do not lie between teeth of iron: give each its phase with Phase",
        );
    }
    let mean = all / filled.len() as f64;
    let sum = |g: &[&Wire]| g.iter().map(|w| w.area).sum::<f64>();
    if let Some(bad) = filled.iter().find(|g| (sum(g) / mean - 1.0).abs() > 0.03) {
        return MachineError::refuse(format!(
            "the slots do not hold the same area of conductors ({:.1} and {mean:.1} mm²): a part \
             of the machine has to begin and end in the middle of a tooth",
            sum(bad)
        ));
    }
    let winding = Winding::new(slots, asked.pairs, asked.span, asked.two_layers)?;
    let own = filled.len();
    // The other parts have to carry the same currents, or opposite ones.
    let sign = if (2 * asked.pairs / asked.drawn) % 2 == 1 {
        -1.0
    } else {
        1.0
    };
    for j in 0..slots - own {
        let (a, b) = (winding.turns(j, 1.0), winding.turns(j + own, 1.0));
        if a.iter().zip(b).any(|(a, b)| (a * sign - b).abs() > 1e-9) {
            return MachineError::refuse(
                "the winding does not repeat with the drawn part: draw a larger part of the \
                 machine",
            );
        }
    }
    let mut turns = HashMap::new();
    for (j, wires) in filled.iter().enumerate() {
        let (begins, ends) = (winding.begins[j], winding.ends[j]);
        let area = sum(wires);
        let [mut low, mut high]: [Vec<&Wire>; 2] = [Vec::new(), Vec::new()];
        if begins != ends && wires.len() > 1 {
            // Two halves: beside each other or above each other, whichever is
            // the larger way.
            let spread = |f: &dyn Fn(&Wire) -> f64| {
                let own = wires.iter().map(|w| f(w));
                let most = own.clone().fold(f64::NEG_INFINITY, f64::max);
                most - own.fold(f64::INFINITY, f64::min)
            };
            let middle = wires[0].angle;
            let beside = |w: &Wire| radius * apart(w.angle, middle);
            let above = |w: &Wire| w.radius;
            let is_beside = spread(&beside) > spread(&above);
            let mut order: Vec<&Wire> = wires.clone();
            order.sort_by(|a, b| {
                if is_beside {
                    // A coil begins on the side of its own tooth, to the left.
                    beside(b).total_cmp(&beside(a))
                } else {
                    above(a).total_cmp(&above(b))
                }
            });
            let mut have = 0.0;
            for w in order {
                if have + 0.5 * w.area <= 0.5 * area {
                    low.push(w);
                } else {
                    high.push(w);
                }
                have += w.area;
            }
            let half = |g: &[&Wire]| g.iter().map(|w| w.area).sum::<f64>() / area;
            if (half(&low) - 0.5).abs() > 0.02 {
                // An odd number of bars: each holds a share of both layers.
                low.clear();
                high.clear();
            }
        }
        if low.is_empty() {
            let own = winding.turns(j, asked.in_slot);
            for w in wires {
                turns.insert(w.face, own.map(|t| t * w.area / area));
            }
        } else {
            for (half, (phase, sign)) in [(&low, begins), (&high, ends)] {
                for w in half {
                    let mut own = [0.0; PHASES];
                    own[phase] = sign * asked.in_slot * w.area / area;
                    turns.insert(w.face, own);
                }
            }
        }
    }
    Ok(Wound {
        turns,
        winding: Some(winding),
        slots,
        area: mean,
    })
}
