// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a supply that is switched adds to the sines: each leg of a half
//! bridge lies at one of the two ends of a steady voltage, by a sine held
//! against a triangle, and the currents tremble by what is left over
//! (docs/design/machines.md, "A switched supply").

use crate::field::PHASES;
use crate::running::Axes;
use crate::MachineError;
use std::f64::consts::{PI, TAU};

/// Triangles in a period, at least: with fewer the sine is not followed.
const LEAST: f64 = 9.0;
/// Triangles in a period at most; more are too many to be computed.
const MOST: f64 = 20_000.0;
/// Even pieces of half a triangle.
const PIECES: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Switches {
    /// The steady voltage, V.
    pub supply: f64,
    /// Triangles in a second, Hz.
    pub hertz: f64,
    pub is_delta: bool,
}

/// A machine that runs steadily; peaks of a phase.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steady {
    pub pairs: f64,
    /// Of the currents, Hz.
    pub hertz: f64,
    pub voltage: Axes,
    pub current: Axes,
    pub linkage: Axes,
    /// For a small change of the current: of the linkage in d by the currents
    /// in d and q, then of that in q, H.
    pub inductance: [[f64; 2]; 2],
}

#[derive(Clone, Debug, Default)]
pub struct Trembling {
    /// The peak of the sine of a leg over half the supply.
    pub drive: f64,
    /// Triangles in a period, taken as a whole number.
    pub triangles: usize,
    /// Effective, of a phase, beside its sine, A.
    pub current: f64,
    /// From the lowest to the highest value, N·m.
    pub torque: f64,
    /// rad electrical and A of phase A over a period.
    pub course: Vec<[f64; 2]>,
}

/// The three legs over a period: where they switch, and between two places
/// their voltages, half the supply being 1.
struct Pattern {
    at: Vec<f64>,
    /// Between a place and the next.
    legs: Vec<[f64; PHASES]>,
}

/// From -1 at 0 up to 1 and back, `count` times in a period.
fn triangle(x: f64, count: f64) -> f64 {
    let s = (x * count / TAU).rem_euclid(1.0);
    if s < 0.5 {
        4.0 * s - 1.0
    } else {
        3.0 - 4.0 * s
    }
}

/// `wanted`: the voltage of the legs, half the supply being 1, below 1.
fn pattern(wanted: &dyn Fn(f64) -> [f64; PHASES], triangles: usize) -> Pattern {
    let count = triangles as f64;
    let half = PI / count;
    let mut at = Vec::new();
    for k in 0..2 * triangles {
        let from = half * k as f64;
        at.extend((0..PIECES).map(|i| from + half * i as f64 / PIECES as f64));
        for leg in 0..PHASES {
            // On each side of the triangle a leg switches once.
            let over = |x: f64| wanted(x)[leg] > triangle(x, count);
            let (mut low, mut high) = (from + 1e-9 * half, from + (1.0 - 1e-9) * half);
            let first = over(low);
            if first == over(high) {
                continue;
            }
            for _ in 0..60 {
                let middle = 0.5 * (low + high);
                match over(middle) == first {
                    true => low = middle,
                    false => high = middle,
                }
            }
            at.push(0.5 * (low + high));
        }
    }
    at.sort_by(f64::total_cmp);
    at.push(TAU);
    let legs = at.windows(2).map(|w| {
        let x = 0.5 * (w[0] + w[1]);
        let tri = triangle(x, count);
        wanted(x).map(|v| if v > tri { 1.0 } else { -1.0 })
    });
    let legs = legs.collect();
    Pattern { at, legs }
}

fn solved([[a, b], [c, d]]: [[f64; 2]; 2], of: Axes) -> Axes {
    let det = a * d - b * c;
    Axes {
        d: (d * of.d - b * of.q) / det,
        q: (a * of.q - c * of.d) / det,
    }
}

/// How the currents tremble. The resistance is left out of it: at these
/// frequencies the inductance alone holds them.
pub fn trembling(of: &Steady, by: &Switches) -> Result<Trembling, MachineError> {
    if !(of.hertz > 0.0) {
        return MachineError::refuse("a switched supply is computed for a machine that turns");
    }
    let [[a, b], [c, d]] = of.inductance;
    if !(a > 0.0 && d > 0.0 && a * d > b * c) {
        return MachineError::refuse(
            "the currents of the switches cannot be told: the inductance at this current is not \
             above 0",
        );
    }
    let legs = if by.is_delta {
        of.voltage.size() / 3.0_f64.sqrt()
    } else {
        of.voltage.size()
    };
    let drive = 2.0 * legs / by.supply;
    if !(drive <= 1.0) {
        return MachineError::refuse(format!(
            "the supply is too low for sines at this speed: the legs would need {:.0} % of it",
            100.0 * drive
        ));
    }
    let count = by.hertz / of.hertz;
    if !(LEAST..=MOST).contains(&count) {
        return MachineError::refuse(format!(
            "the switches turn {count:.1} times in a period of the currents: {LEAST} to {MOST} \
             can be computed"
        ));
    }
    let triangles = count.round() as usize;
    // In a delta a phase lies between two legs, which lead it by 30° less.
    let phases = |x: f64| of.voltage.phases(x);
    let wanted = |x: f64| {
        let own = if by.is_delta {
            phases(x - PI / 6.0).map(|v| v / 3.0_f64.sqrt())
        } else {
            phases(x)
        };
        own.map(|v| 2.0 * v / by.supply)
    };
    let made = pattern(&wanted, triangles);
    // The flux of each phase beside its sine, V·s.
    let w = TAU * of.hertz;
    let sine = |x: f64| phases(x - 0.5 * PI).map(|v| v / w);
    let mut flux = Vec::with_capacity(made.at.len());
    let mut sum = [0.0; PHASES];
    let mut mean = [0.0; PHASES];
    for (i, x) in made.at.iter().enumerate() {
        let own = sine(*x);
        flux.push([0, 1, 2].map(|p| sum[p] - own[p]));
        let Some(legs) = made.legs.get(i) else { break };
        let long = made.at[i + 1] - x;
        let volts: [f64; PHASES] = if by.is_delta {
            [0, 1, 2].map(|p| legs[p] - legs[(p + 1) % 3])
        } else {
            let star = legs.iter().sum::<f64>() / 3.0;
            legs.map(|v| v - star)
        };
        let before = flux[i];
        let after = sine(made.at[i + 1]);
        for p in 0..PHASES {
            sum[p] += 0.5 * by.supply * volts[p] * long / w;
            mean[p] += 0.5 * long / TAU * (before[p] + sum[p] - after[p]);
        }
    }
    let mut course = Vec::with_capacity(made.at.len());
    let mut trembles: Vec<Axes> = Vec::with_capacity(made.at.len());
    let [mut low, mut high] = [f64::INFINITY, f64::NEG_INFINITY];
    for (x, own) in made.at.iter().zip(&flux) {
        let left = Axes::of([0, 1, 2].map(|p| own[p] - mean[p]), *x);
        let more = solved(of.inductance, left);
        let torque = of.linkage.d * more.q - of.linkage.q * more.d + left.d * of.current.q
            - left.q * of.current.d;
        low = low.min(1.5 * of.pairs * torque);
        high = high.max(1.5 * of.pairs * torque);
        trembles.push(more);
        let all = Axes {
            d: of.current.d + more.d,
            q: of.current.q + more.q,
        };
        course.push([*x, all.phases(*x)[0]]);
    }
    // The mean of the square of a phase. Between two places the current goes straight, its
    // square does not: the mean of the ends alone would be too much.
    let square: f64 = (made.at.windows(2).zip(trembles.windows(2)))
        .map(|(x, v)| {
            let [a, b] = [v[0], v[1]];
            let sum = a.d * a.d + a.d * b.d + b.d * b.d + a.q * a.q + a.q * b.q + b.q * b.q;
            (x[1] - x[0]) / TAU * sum / 6.0
        })
        .sum();
    Ok(Trembling {
        drive,
        triangles,
        current: square.sqrt(),
        torque: high - low,
        course,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The wave `order` of what is even between the places.
    fn wave(made: &Pattern, of: impl Fn([f64; 3]) -> f64, order: f64) -> f64 {
        let mut sum = [0.0; 2];
        for (x, legs) in made.at.windows(2).zip(&made.legs) {
            let v = of(*legs) / (PI * order);
            sum[0] += v * ((order * x[1]).sin() - (order * x[0]).sin());
            sum[1] -= v * ((order * x[1]).cos() - (order * x[0]).cos());
        }
        sum[0].hypot(sum[1])
    }

    /// Drive 0.8, 21 triangles, a supply of 1 V: the sums with Bessel's
    /// functions (D. G. Holmes, T. A. Lipo).
    #[test]
    fn a_leg_has_the_known_waves() {
        let own = Axes { d: 0.8, q: 0.0 };
        let made = pattern(&|x| own.phases(x), 21);
        let leg = |l: [f64; 3]| 0.5 * l[0];
        let known = [
            (1.0, 0.4),
            (21.0, 0.409_036),
            (19.0, 0.109_922),
            (23.0, 0.109_922),
            (25.0, 0.003_818),
            (41.0, 0.157_176),
            (43.0, 0.157_176),
            (45.0, 0.069_733),
        ];
        for (order, size) in known {
            let found = wave(&made, leg, order);
            assert!((found - size).abs() < 3e-5, "{order}: {found} {size}");
        }
        let line = |l: [f64; 3]| 0.5 * (l[0] - l[1]);
        assert!((wave(&made, line, 1.0) - 0.692_82).abs() < 1e-4);
        assert!((wave(&made, line, 19.0) - 0.190_39).abs() < 1e-4);
        assert!(wave(&made, line, 21.0) < 1e-4);
        let pieces = made.at.windows(2).zip(&made.legs);
        let square: f64 = pieces
            .map(|(x, l)| (x[1] - x[0]) / TAU * line(*l).powi(2))
            .sum();
        // Counted over two million places of a period; for endless triangles it goes to
        // `sqrt(sqrt(3) 0.8 / pi)`, 0.664126.
        assert!(
            (square.sqrt() - 0.663_535).abs() < 1e-5,
            "{}",
            square.sqrt()
        );
    }

    /// With one inductance each wave of the voltage has its own current.
    #[test]
    fn the_currents_are_those_of_the_waves() {
        let (hertz, l) = (50.0, 2e-3);
        let of = Steady {
            pairs: 2.0,
            hertz,
            voltage: Axes { d: 0.0, q: 160.0 },
            current: Axes { d: 0.0, q: 10.0 },
            linkage: Axes { d: 0.3, q: 0.02 },
            inductance: [[l, 0.0], [0.0, l]],
        };
        let by = Switches {
            supply: 400.0,
            hertz: 1050.0,
            is_delta: false,
        };
        let own = trembling(&of, &by).unwrap();
        assert_eq!((own.triangles, own.drive), (21, 0.8));
        let made = pattern(&|x| of.voltage.phases(x).map(|v| v / 200.0), 21);
        let phase = |legs: [f64; 3]| 200.0 * (legs[0] - legs.iter().sum::<f64>() / 3.0);
        let square: f64 = (2..2000)
            .map(f64::from)
            .map(|n| wave(&made, phase, n) / (n * TAU * hertz * l))
            .map(|i| 0.5 * i * i)
            .sum();
        let off = own.current / square.sqrt() - 1.0;
        assert!(off.abs() < 1e-3, "{} {}", own.current, square.sqrt());
        // Summed up from the voltage in two million steps.
        assert!((own.current - 4.324_223).abs() < 2e-3, "{}", own.current);
        assert!(own.torque > 0.0);
        // Twice as fast: about half of it.
        let fast = Switches {
            hertz: 2100.0,
            ..by
        };
        let half = trembling(&of, &fast).unwrap().current / own.current;
        assert!((half - 0.5).abs() < 0.05, "{half}");
        let low = Switches {
            supply: 300.0,
            ..by
        };
        assert!(trembling(&of, &low).is_err());
        let delta = Switches {
            is_delta: true,
            ..by
        };
        assert!(trembling(&of, &delta).unwrap().current > 0.0);
    }
}
