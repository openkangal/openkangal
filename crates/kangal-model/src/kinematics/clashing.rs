// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which parts run into each other while a command goes through its range,
//! and from where to where (docs/design/kinematics.md "Clashes in Motion").
//! The motion is not stopped, so all of them are found in one go.

use super::machine::Machine;
use super::range::{go_on, Position};
use super::Motion;
use crate::asm_flexible::AsBuilt;
use crate::clash::{depths_after, DEFAULT_SAG};
use crate::product::{ComponentId, Product};
use crate::progress;

/// A border is found to this: 0.01 mm, a thousandth of a degree.
const CLOSE_LENGTH: f64 = 0.01;
const CLOSE_ANGLE: f64 = 1e-3 * std::f64::consts::PI / 180.0;

/// How near the border of a clash is found on the way of command `i`.
pub(super) fn close_of(machine: &Machine, i: usize) -> Option<f64> {
    Some(match machine.commands.get(i)?.motion {
        Motion::Angle => CLOSE_ANGLE,
        Motion::Length => CLOSE_LENGTH,
    })
}

/// Two parts and a part of the range in which they run into each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub parts: (ComponentId, ComponentId),
    /// The values of the command where it begins and ends.
    pub from: f64,
    pub to: f64,
    /// Whether they did so already where the range begins, and do still where
    /// it ends.
    pub open: [bool; 2],
    /// The least move that would take them apart where they go into each other
    /// deepest, mm, and the value there; `None`: not known.
    pub deepest: Option<(f64, f64)>,
}

/// So often the place between two steps is looked for where a clash is
/// deepest: to a hundredth of what the steps leave open.
const LOOKS: usize = 11;

/// The greatest of `depth` and where it is, looked for between the values
/// around the greatest of `seen` (rising values with their depths), within
/// `from` and `to`.
pub(super) fn deepest(
    seen: &[(f64, f64)],
    [from, to]: [f64; 2],
    depth: &mut dyn FnMut(f64) -> f64,
) -> Option<(f64, f64)> {
    let k = (0..seen.len()).reduce(|a, b| if seen[b].1 > seen[a].1 { b } else { a })?;
    let mut best = (seen[k].1, seen[k].0);
    let mut lo = k.checked_sub(1).map_or(from, |i| seen[i].0);
    let mut hi = seen.get(k + 1).map_or(to, |s| s.0);
    // The golden section keeps one of its two places for the next round.
    let part = (5.0_f64.sqrt() - 1.0) / 2.0;
    let mut ask = |v: f64, best: &mut (f64, f64)| {
        let d = depth(v);
        if d > best.0 {
            *best = (d, v);
        }
        d
    };
    let (mut a, mut b) = (hi - part * (hi - lo), lo + part * (hi - lo));
    let (mut at_a, mut at_b) = (ask(a, &mut best), ask(b, &mut best));
    for _ in 2..LOOKS {
        if at_a >= at_b {
            (hi, b, at_b) = (b, a, at_a);
            a = hi - part * (hi - lo);
            at_a = ask(a, &mut best);
        } else {
            (lo, a, at_a) = (a, b, at_b);
            b = lo + part * (hi - lo);
            at_b = ask(b, &mut best);
        }
    }
    (best.0 > 0.0).then_some(best)
}

/// Where, between a value `clear` and one that is `crossing`, `crosses` begins
/// to hold: halved until the two are within `close`.
pub(super) fn border(
    mut clear: f64,
    mut crossing: f64,
    close: f64,
    crosses: &mut dyn FnMut(f64) -> bool,
) -> f64 {
    while (crossing - clear).abs() > close {
        let middle = 0.5 * (clear + crossing);
        if crosses(middle) {
            crossing = middle;
        } else {
            clear = middle;
        }
    }
    0.5 * (clear + crossing)
}

/// The stretches of `values` in which `seen` says yes, their borders looked
/// for between the values: `crosses(k, v)` asks at `v`, reached from value `k`.
fn runs(
    values: &[f64],
    seen: &[bool],
    close: f64,
    crosses: &mut dyn FnMut(usize, f64) -> bool,
) -> Vec<(f64, f64, [bool; 2])> {
    let mut out = Vec::new();
    let mut began: Option<(f64, bool)> = None;
    for k in 0..values.len() {
        match (began, seen[k]) {
            (None, true) if k == 0 => began = Some((values[0], true)),
            (None, true) => {
                let ask = &mut |v| crosses(k - 1, v);
                began = Some((border(values[k - 1], values[k], close, ask), false));
            }
            (Some((from, open)), false) => {
                let ask = &mut |v| crosses(k - 1, v);
                let to = border(values[k], values[k - 1], close, ask);
                out.push((from, to, [open, false]));
                began = None;
            }
            _ => {}
        }
    }
    if let (Some((from, open)), Some(last)) = (began, values.last()) {
        out.push((from, *last, [open, true]));
    }
    out
}

/// The stretches in which parts run into each other while command `i` goes
/// through `positions`, in the order of the parts. `p`: the product as the
/// view `built` shows it. `None`: stopped.
pub fn clashing(
    p: &Product,
    built: &AsBuilt,
    i: usize,
    positions: &[Position],
) -> Option<Vec<Stretch>> {
    let operation = progress::current();
    type Hit = ((ComponentId, ComponentId), f64);
    let hits = |m: &Machine| -> Vec<Hit> {
        let all = depths_after(p, built, &m.placements(), DEFAULT_SAG);
        let sorted = |(a, b, depth): (ComponentId, ComponentId, f64)| ((a.min(b), a.max(b)), depth);
        all.into_iter().map(sorted).collect()
    };
    let of = |found: &[Hit], pair: &(ComponentId, ComponentId)| {
        found.iter().find(|h| h.0 == *pair).map(|h| h.1)
    };
    let mut found = Vec::new();
    for (k, at) in positions.iter().enumerate() {
        if !go_on(operation.as_deref(), k, positions.len()) {
            return None;
        }
        found.push(hits(&at.machine));
    }
    let mut pairs: Vec<_> = found.iter().flatten().map(|h| h.0).collect();
    pairs.sort_unstable();
    pairs.dedup();
    let values: Vec<f64> = positions.iter().map(|at| at.value).collect();
    let close = close_of(&positions.first()?.machine, i)?;
    let mut out = Vec::new();
    for (n, pair) in pairs.iter().enumerate() {
        if !go_on(operation.as_deref(), n, pairs.len()) {
            return None;
        }
        let depths: Vec<Option<f64>> = found.iter().map(|f| of(f, pair)).collect();
        let seen: Vec<bool> = depths.iter().map(Option::is_some).collect();
        let look = |k: usize, v: f64| {
            let mut m = positions[k].machine.clone();
            m.drive(i, v, None);
            of(&hits(&m), pair)
        };
        let runs = runs(&values, &seen, close, &mut |k, v| look(k, v).is_some());
        for (from, to, open) in runs {
            let inside = values.iter().zip(&depths);
            let inside = inside.filter(|(v, _)| (from..=to).contains(*v));
            let inside: Vec<(f64, f64)> = inside.filter_map(|(v, d)| Some((*v, (*d)?))).collect();
            let deepest = deepest(&inside, [from, to], &mut |v| {
                // From the last place before it.
                let k = values.iter().rposition(|w| *w <= v).unwrap_or(0);
                look(k, v).unwrap_or(0.0)
            });
            out.push(Stretch {
                parts: *pair,
                from,
                to,
                open,
                deepest,
            });
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A depth of 3 - |v - 41.37|, seen at 40 and 42 of a stretch from 38.37.
    #[test]
    fn the_deepest_place_lies_between_the_steps() {
        let depth = |v: f64| (3.0 - (v - 41.37_f64).abs()).max(0.0);
        let seen = [40.0, 42.0, 44.0].map(|v| (v, depth(v)));
        let (deep, at) = deepest(&seen, [38.37, 44.37], &mut |v| depth(v)).unwrap();
        assert!((at - 41.37).abs() < 0.06, "{at}");
        assert!((deep - 3.0).abs() < 0.06, "{deep}");
        assert!(deepest(&[(1.0, 0.0)], [0.0, 2.0], &mut |_| 0.0).is_none());
    }

    /// Two bodies that cross from 40.3 to 42.7, looked at every 1 (methods,
    /// Q53).
    #[test]
    fn the_borders_of_a_stretch_lie_between_the_steps() {
        let values: Vec<f64> = (0..=90).map(f64::from).collect();
        let inside = |v: f64| (40.3..=42.7).contains(&v);
        let seen: Vec<bool> = values.iter().map(|v| inside(*v)).collect();
        assert_eq!(seen.iter().filter(|s| **s).count(), 2);
        let found = runs(&values, &seen, 1e-3, &mut |_, v| inside(v));
        let [(from, to, open)] = found[..] else {
            panic!("{found:?}")
        };
        assert!((from - 40.3).abs() < 1e-3 && (to - 42.7).abs() < 1e-3);
        assert_eq!(open, [false, false]);
        // One that is there from the beginning, and one to the end.
        let ends = |v: f64| v < 2.5 || v > 88.25;
        let seen: Vec<bool> = values.iter().map(|v| ends(*v)).collect();
        let found = runs(&values, &seen, 1e-3, &mut |_, v| ends(v));
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].0, found[0].2), (0.0, [true, false]));
        assert!((found[1].0 - 88.25).abs() < 1e-3);
        assert_eq!((found[1].1, found[1].2), (90.0, [false, true]));
        assert!(runs(&values, &[false; 91], 1e-3, &mut |_, _| true).is_empty());
    }
}
