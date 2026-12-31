// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which way the magnets point: they lie in groups, one for each pole, north
//! and south in turn.

use super::{Asked, Body, Face, Magnetised, Stuff};
use crate::field::Magnet;
use crate::plane::{angle_of, apart, dot, polar, times};
use crate::MachineError;
use std::collections::HashMap;
use std::f64::consts::PI;

/// Magnets less gathered than this about the middles of the poles (1: all in
/// the middle, 0: spread evenly) do not tell where the poles are.
const GATHERED: f64 = 0.05;

pub(super) fn ways(
    bodies: &[Body],
    magnets: &[(usize, &Face)],
    asked: &Asked,
    inner_turns: bool,
) -> Result<HashMap<usize, Magnet>, MachineError> {
    let mut out = HashMap::new();
    let mut open = Vec::new();
    for (n, f) in magnets {
        let own = &bodies[f.body];
        let Stuff::Magnet { remanence, .. } = own.stuff else {
            continue;
        };
        if let Some(m) = own.magnet {
            out.insert(*n, m);
        } else if f.outline.is_round() {
            // A closed ring: the poles are magnetised into it.
            let at = 0.5 * PI / asked.pairs as f64;
            let way = match asked.magnetised {
                Magnetised::Round | Magnetised::Parallel => Magnet::Poles {
                    remanence,
                    pairs: asked.pairs,
                    at,
                },
                Magnetised::Across | Magnetised::Along => Magnet::Turning {
                    remanence,
                    pairs: asked.pairs,
                    at,
                    outwards: inner_turns,
                },
            };
            out.insert(*n, way);
        } else {
            let (area, middle) = f.outline.area();
            open.push((*n, *f, area, angle_of(middle), remanence));
        }
    }
    if open.is_empty() {
        return Ok(out);
    }
    let poles = 2 * asked.pairs;
    // The middles of the poles from the sum of the magnets as pointers that
    // go round once from pole to pole.
    let mut sum = [0.0; 2];
    let mut all = 0.0;
    for (_, _, area, angle, _) in &open {
        let p = polar(*area, poles as f64 * angle);
        sum = [sum[0] + p[0], sum[1] + p[1]];
        all += area;
    }
    if sum[0].hypot(sum[1]) < GATHERED * all {
        return MachineError::refuse(format!(
            "the magnets lie so evenly that {poles} poles are not told apart: give each its \
             direction with Magnet, or check the number of poles"
        ));
    }
    let step = PI / asked.pairs as f64;
    let first = angle_of(sum) / poles as f64;
    let pole = |angle: f64| ((angle - first) / step).round() as i64;
    let mut areas = vec![0.0; poles];
    for (_, _, area, angle, _) in &open {
        areas[pole(*angle).rem_euclid(poles as i64) as usize] += area;
    }
    let there: Vec<f64> = areas.iter().copied().filter(|a| *a > 0.0).collect();
    let mean = all / there.len() as f64;
    let alike = there.iter().all(|a| (a / mean - 1.0).abs() < 0.02);
    if there.len() != poles / asked.drawn || !alike {
        return MachineError::refuse(format!(
            "the magnets do not fit {poles} poles: {} of them have magnets, {}; check the number \
             of poles and the part that is drawn",
            there.len(),
            if alike { "alike" } else { "not all as much" }
        ));
    }
    for (n, f, _, angle, remanence) in open {
        let k = pole(angle);
        let north = if k.rem_euclid(2) == 0 { 1.0 } else { -1.0 };
        let middle = first + step * k as f64;
        let strength = north * remanence;
        let way = match asked.magnetised {
            Magnetised::Parallel => Magnet::Even(polar(strength, middle)),
            Magnetised::Round => Magnet::Round(strength),
            Magnetised::Along => {
                let along = middle + 0.5 * PI;
                Magnet::Even(polar(strength, along))
            }
            Magnetised::Across => {
                let thin = f.outline.thin_way();
                let out = polar(1.0, middle);
                let lean = dot(thin, out);
                if lean.abs() < 0.02 {
                    return MachineError::refuse(
                        "a magnet is thinnest along the circle: choose the magnetisation along \
                         the circle",
                    );
                }
                Magnet::Even(times(strength * lean.signum(), thin))
            }
        };
        debug_assert!(apart(middle, angle).abs() <= step);
        out.insert(n, way);
    }
    Ok(out)
}
