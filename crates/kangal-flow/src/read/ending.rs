// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the rounds of a steady flow ended, told by the numbers that were followed: what a
//! user wants to know may stand still long before the last cell does, and may swing for
//! ever though all looks calm.

use super::doubt::{self, Told};
use crate::{Round, Watched};

/// Fewer rounds than this tell nothing.
const FEWEST: usize = 40;
/// Rounds that are looked at, at most.
const MOST: usize = 400;
/// Changes below this part of a number count as standing still.
pub const STILL: f64 = 1e-3;
/// Rounds a flow has to stand still before it may end by that.
const HELD: usize = 200;
/// Rounds from one look at the doubt of the numbers to the next.
const LOOKED: usize = 10;
/// What may be left out of balance then.
const NEARLY: f64 = 1e-3;

/// How the rounds of a steady flow ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ending {
    /// Everything balances.
    Settled,
    /// The numbers stand still: how much each changed at most over the last `rounds`, as a
    /// part of it.
    Still { change: f64, rounds: usize },
    /// The number at `which` goes on changing: by how much over the last `rounds`.
    Moving {
        which: usize,
        change: f64,
        rounds: usize,
    },
    /// The number at `which` goes up and down without calming: from the lowest to the
    /// highest, and how many rounds from one height to the next.
    Swings {
        which: usize,
        change: f64,
        every: f64,
    },
    /// Nothing was followed, or too few rounds.
    Unknown,
}

/// How the rounds of a steady flow ended. `wanted`: what was followed.
pub fn ending(rounds: &[Round], wanted: &[Watched], converged: bool) -> Ending {
    if converged {
        return Ending::Settled;
    }
    let window = (rounds.len() / 2).min(MOST);
    look(rounds, wanted, window)
}

/// Whether a flow that does not balance to the last digit may end: its numbers changed by
/// less than `within` for long and will not creep farther than that, and little is out of
/// balance. The longer it runs the longer it has to stand still: so a slow wave is not
/// taken for rest at its crest.
pub(crate) fn stands(rounds: &[Round], wanted: &[Watched], within: f64) -> bool {
    let calm = |r: &Round| r.worst() < NEARLY;
    // Not from the start on: there a flow may linger too.
    rounds.len() > 2 * HELD
        && !wanted.is_empty()
        && rounds.last().is_some_and(calm)
        && matches!(
            look(rounds, wanted, HELD.max(rounds.len() / 3)),
            Ending::Still { change, .. } if change < within
        )
}

/// What the numbers that were followed are worth, in their order; empty where nothing was
/// followed, or too few rounds.
pub fn told(rounds: &[Round], wanted: &[Watched]) -> Vec<Told> {
    let all = series(rounds, wanted, HELD.max(rounds.len() / 3));
    let one = |v: &Vec<f64>| doubt::told(v, swings(v));
    all.iter().flatten().map(one).collect()
}

/// Whether a flow may end because every number is known to `within` of itself: it stands, or
/// it swings about a mean that does.
pub(crate) fn is_known(rounds: &[Round], wanted: &[Watched], within: f64) -> bool {
    if rounds.len() <= 2 * HELD || !rounds.len().is_multiple_of(LOOKED) {
        return false;
    }
    let Some(all) = series(rounds, wanted, HELD.max(rounds.len() / 3)) else {
        return false;
    };
    let told: Vec<Told> = all.iter().map(|v| doubt::told(v, swings(v))).collect();
    let calm = rounds.last().is_some_and(|r| r.worst() < NEARLY);
    let swinging = told.iter().any(|t| t.swings.is_some());
    // Of a swinging flow the last round never balances.
    let small = |(t, size): (&Told, f64)| t.doubt <= within * size;
    (calm || swinging) && told.iter().zip(sizes(&all, wanted)).all(small)
}

/// The last `window` rounds number by number; `None` when they tell nothing.
fn series(rounds: &[Round], wanted: &[Watched], window: usize) -> Option<Vec<Vec<f64>>> {
    let last = &rounds[rounds.len() - window.min(rounds.len())..];
    let full = last.iter().all(|r| r.watched.len() == wanted.len());
    if last.len() < FEWEST || wanted.is_empty() || !full {
        return None;
    }
    let one = |k: usize| last.iter().map(|r| r.watched[k]).collect();
    Some((0..wanted.len()).map(one).collect())
}

/// What a change of each number is measured by. A force across the stream is small beside the
/// one along it: all forces are measured by the largest.
fn sizes(all: &[Vec<f64>], wanted: &[Watched]) -> Vec<f64> {
    let is_force = |k: usize| matches!(wanted[k], Watched::Force { .. });
    let means: Vec<f64> = (all.iter())
        .map(|v| (v.iter().sum::<f64>() / v.len() as f64).abs())
        .collect();
    let force = (0..wanted.len())
        .filter(|k| is_force(*k))
        .map(|k| means[k])
        .fold(0.0, kangal_field::larger);
    (0..wanted.len())
        .map(|k| if is_force(k) { force } else { means[k] })
        .collect()
}

fn look(rounds: &[Round], wanted: &[Watched], window: usize) -> Ending {
    let Some(all) = series(rounds, wanted, window) else {
        return Ending::Unknown;
    };
    let mut worst = (0.0, 0);
    for (k, (v, size)) in all.iter().zip(sizes(&all, wanted)).enumerate() {
        let change = range(v).max(ahead(v)) / size.max(f64::MIN_POSITIVE);
        // Not a number is the worst.
        if change.is_nan() {
            return Ending::Moving {
                which: k,
                change: f64::NAN,
                rounds: window,
            };
        }
        if range(v) > 0.0 && change > worst.0 {
            worst = (change, k);
        }
    }
    let (change, which) = worst;
    if change < STILL {
        return Ending::Still {
            change,
            rounds: window,
        };
    }
    match swings(&all[which]) {
        Some(every) => Ending::Swings {
            which,
            change,
            every,
        },
        None => Ending::Moving {
            which,
            change,
            rounds: window,
        },
    }
}

/// How far a number that creeps one way has still to go, if its steps go on shrinking as they
/// did from third to third.
fn ahead(v: &[f64]) -> f64 {
    let third = v.len() / 3;
    let mean = |k: usize| v[k * third..(k + 1) * third].iter().sum::<f64>() / third as f64;
    let (first, second) = (mean(1) - mean(0), mean(2) - mean(1));
    if third == 0 || first * second <= 0.0 {
        return 0.0;
    }
    let shrinks = (second / first).min(0.95);
    second.abs() * shrinks / (1.0 - shrinks)
}

fn range(v: &[f64]) -> f64 {
    let low = v.iter().copied().fold(f64::INFINITY, f64::min);
    let high = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if v.iter().any(|v| v.is_nan()) {
        f64::NAN
    } else {
        high - low
    }
}

/// Rounds from height to height of a number that goes up and down about a line, as strongly
/// at the end as before.
fn swings(v: &[f64]) -> Option<f64> {
    let n = v.len() as f64;
    let (middle, mean) = (0.5 * (n - 1.0), v.iter().sum::<f64>() / n);
    let (mut up, mut all) = (0.0, 0.0);
    for (i, v) in v.iter().enumerate() {
        let x = i as f64 - middle;
        up += x * (v - mean);
        all += x * x;
    }
    let off: Vec<f64> = (v.iter().enumerate())
        .map(|(i, v)| v - mean - up / all * (i as f64 - middle))
        .collect();
    let (first, second) = off.split_at(off.len() / 2);
    let (whole, before, after) = (range(&off), range(first), range(second));
    // Noise about the line is no crossing.
    let mut side = 0.0;
    let mut crossed = Vec::new();
    for (i, v) in off.iter().enumerate() {
        if v.abs() > 0.1 * whole && v.signum() != side {
            side = v.signum();
            crossed.push(i);
        }
    }
    let lasts = after > 0.6 * before && whole > 0.5 * range(v);
    if crossed.len() < 5 || !lasts {
        return None;
    }
    let turns = (crossed.len() - 1) as f64;
    Some(2.0 * (crossed[crossed.len() - 1] - crossed[0]) as f64 / turns)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    fn told(of: impl Fn(f64) -> [f64; 3], n: usize) -> Vec<Round> {
        (0..n)
            .map(|i| Round {
                round: i + 1,
                mass: 1e-4,
                watched: of(i as f64).into(),
                ..Round::default()
            })
            .collect()
    }

    fn wanted() -> Vec<Watched> {
        let force = |along| Watched::Force {
            walls: Vec::new(),
            along,
        };
        vec![
            force(DVec3::X),
            force(DVec3::Y),
            Watched::VolumeFlow(crate::Place::Side(0)),
        ]
    }

    #[test]
    fn what_stands_still_is_told_from_what_moves_and_what_swings() {
        let of = |r: &[Round]| ending(r, &wanted(), false);
        let still = told(
            |i| [5.0 + (-i / 20.0).exp(), 1e-5 * (i / 3.0).sin(), 2.0],
            600,
        );
        assert!(
            matches!(of(&still), Ending::Still { .. }),
            "{:?}",
            of(&still)
        );
        assert!(stands(&still, &wanted(), 1e-4));

        let moving = told(|i| [5.0, 0.0, 2.0 + 1.0 / (1.0 + i / 100.0)], 600);
        assert!(matches!(of(&moving), Ending::Moving { which: 2, .. }));
        assert!(!stands(&moving, &wanted(), 1e-4));

        // Slower and slower, a hundredth to go and less than the limit in the last rounds.
        let creep = told(|i| [5.0, 0.0, 2.0 - 0.1 * (-i / 4000.0).exp()], 1500);
        let last = &creep[creep.len() - HELD..];
        assert!(range(&last.iter().map(|r| r.watched[2]).collect::<Vec<_>>()) < 2.0 * 2e-3);
        for n in 401..creep.len() {
            assert!(!stands(&creep[..n], &wanted(), 1e-3), "{n}");
        }
        assert!(matches!(of(&creep), Ending::Moving { which: 2, .. }));

        // A wave longer than all the rounds, at its crest and elsewhere.
        for period in [150.0, 900.0, 4000.0] {
            let wave = |i: f64| {
                [
                    5.0,
                    0.0,
                    2.0 + 0.02 * (i * std::f64::consts::TAU / period).sin(),
                ]
            };
            let wave = told(wave, 1500);
            for n in 401..wave.len() {
                assert!(!stands(&wave[..n], &wanted(), 1e-4), "{period} {n}");
            }
        }

        let swing = told(
            |i| [5.0, 0.4 * (i * std::f64::consts::TAU / 50.0).sin(), 2.0],
            600,
        );
        let Ending::Swings {
            which,
            change,
            every,
        } = of(&swing)
        else {
            panic!("{:?}", of(&swing));
        };
        assert!(which == 1 && (change - 0.16).abs() < 0.01 && (every - 50.0).abs() < 3.0);

        let calming = |i: f64| [5.0 + (-i / 60.0).exp() * (i / 5.0).sin(), 0.0, 2.0];
        assert!(!matches!(of(&told(calming, 400)), Ending::Swings { .. }));
        assert_eq!(of(&told(|_| [1.0; 3], 20)), Ending::Unknown);
        assert_eq!(ending(&still, &wanted(), true), Ending::Settled);
    }

    #[test]
    fn a_flow_ends_once_its_numbers_are_known() {
        let creep = |i: f64| [5.0, 0.0, 2.0 - 0.1 * (-i / 300.0).exp()];
        let creep = told(creep, 2000);
        let ends = |r: &[Round], within: f64| {
            (1..=r.len()).find(|n| is_known(&r[..*n], &wanted(), within))
        };
        let [rough, careful] = [1e-2, 1e-3].map(|w| ends(&creep, w).unwrap());
        assert!(rough < careful, "{rough} {careful}");
        for (n, within) in [(rough, 1e-2), (careful, 1e-3)] {
            let last = creep[n - 1].watched[2];
            assert!((last - 2.0).abs() < within * 2.0, "{n}: {last}");
        }

        // Much out of balance and steady numbers: no end, unless they swing.
        let mut loud = creep.clone();
        loud.iter_mut().for_each(|r| r.mass = 1e-2);
        assert_eq!(ends(&loud, 1e-2), None);
        let swing = |i: f64| [5.0, 0.4 * (i * std::f64::consts::TAU / 25.0).sin(), 2.0];
        let mut swing = told(swing, 1200);
        swing.iter_mut().for_each(|r| r.mass = 1e-2);
        assert!(ends(&swing, 1e-2).is_some());
        let worth = super::told(&swing, &wanted());
        assert!(worth[1].value.abs() < 0.01 && worth[1].swings.unwrap() > 0.39);
        assert!(super::told(&swing[..20], &wanted()).is_empty());
    }
}
