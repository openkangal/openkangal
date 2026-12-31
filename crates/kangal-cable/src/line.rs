// SPDX-License-Identifier: AGPL-3.0-or-later
//! The middle line of a run at rest: a bar of straight pieces of one length
//! that keeps its length, bends at the points and carries its weight. The idea
//! of the bar: Bergou, Wardetzky, Robinson, Audoly, Grinspun, Discrete Elastic
//! Rods, 2008; the form used here and its rounds are in
//! `docs/design/cable-bundles.md`.

use crate::equations::solve;
use glam::DVec3;

/// Rounds of one search.
const ROUNDS: usize = 60;
/// How far the search goes on: a part of the length.
const EXACT: f64 = 1e-10;
/// While a step is longer than this part, pieces that are pressed count as
/// not pressed.
const ROUGH: f64 = 1e-3;
/// The pull that keeps a bar from turning about its chord, over its stiffness
/// by the third power of its length: it moves the least radius by less than a
/// thousandth.
const STEADY: f64 = 1e-2;

/// The two ends of a run: where they are, and the direction of the run there,
/// both from the first to the last. `None`: it turns freely.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ends {
    pub at: [DVec3; 2],
    pub along: [Option<DVec3>; 2],
}

/// What a run with slack is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hanger {
    pub length: f64,
    /// Against bending, N mm².
    pub stiffness: f64,
    /// Of a length, N/mm, and where to.
    pub weight: DVec3,
}

/// Why there is no line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    /// It is shorter than the distance by this much.
    Short(f64),
    /// No shape at rest was found.
    NoRest,
    Value(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub points: Vec<DVec3>,
    along: [Option<DVec3>; 2],
}

/// The smooth line of a run that is tight: straight, or as short as its
/// directions let a simple curve be.
pub fn tight(ends: &Ends, pieces: usize) -> Line {
    let [a, b] = ends.at;
    let chord = b - a;
    let [s, t] = ends
        .along
        .map(|d| d.map(|d| d.normalize_or_zero() * chord.length()));
    // A free end takes the slope that leaves it unbent.
    let (s, t) = match (s, t) {
        (Some(s), Some(t)) => (s, t),
        (Some(s), None) => (s, 1.5 * chord - 0.5 * s),
        (None, Some(t)) => (1.5 * chord - 0.5 * t, t),
        (None, None) => (chord, chord),
    };
    let at = |k: usize| {
        let u = k as f64 / pieces as f64;
        let (u2, u3) = (u * u, u * u * u);
        (2.0 * u3 - 3.0 * u2 + 1.0) * a
            + (u3 - 2.0 * u2 + u) * s
            + (3.0 * u2 - 2.0 * u3) * b
            + (u3 - u2) * t
    };
    Line {
        points: (0..=pieces).map(at).collect(),
        along: ends.along,
    }
}

impl Line {
    /// The shape at rest of `cable` between `ends`, in `pieces` pieces.
    pub fn at_rest(ends: &Ends, cable: &Hanger, pieces: usize) -> Result<Line, Fault> {
        let (length, chord) = (cable.length, ends.at[1] - ends.at[0]);
        if !(cable.stiffness > 0.0 && cable.stiffness.is_finite()) || pieces < 4 {
            return Err(Fault::Value("the stiffness must be above zero"));
        }
        let missing = chord.length() - length;
        if missing > 1e-9 * length {
            return Err(Fault::Short(missing));
        }
        if missing > -1e-9 * length {
            return Ok(tight(
                &Ends {
                    along: [None; 2],
                    ..*ends
                },
                pieces,
            ));
        }
        let to = sideways(ends, cable);
        let start = first_shape(ends, length, to, pieces);
        let cable = &steadied(ends, cable, to);
        let bar = Bar {
            ends,
            cable: *cable,
            pieces,
        };
        let found = bar.search(&start).or_else(|| {
            // From a stiffer one step by step.
            let mut shape = start;
            for k in 0..=4 {
                let stiffer = 100f64.powf(1.0 - 0.25 * f64::from(k));
                let bar = Bar {
                    cable: Hanger {
                        stiffness: stiffer * cable.stiffness,
                        ..*cable
                    },
                    ..bar
                };
                shape = bar.search(&shape)?;
            }
            Some(shape)
        });
        let points = found.ok_or(Fault::NoRest)?;
        Ok(Line {
            points,
            along: ends.along,
        })
    }

    /// The shape `cable` goes to when its ends move from those of this line to
    /// `ends`: the one next to it, of several that may be at rest.
    pub fn moved(&self, ends: &Ends, cable: &Hanger) -> Result<Line, Fault> {
        let pieces = self.points.len() - 1;
        let chord = ends.at[0].distance(ends.at[1]);
        let slack = chord < cable.length * (1.0 - 1e-9);
        let bar = Bar {
            ends,
            cable: *cable,
            pieces,
        };
        let known = cable.stiffness > 0.0 && cable.stiffness.is_finite();
        let found = (known && slack && pieces >= 4).then(|| bar.search(&self.points));
        match found.flatten() {
            Some(points) => Ok(Line {
                points,
                along: ends.along,
            }),
            None => Line::at_rest(ends, cable, pieces),
        }
    }

    /// Its direction all along: the one it is held in at each end, and that of
    /// every piece.
    pub fn ways(&self) -> Vec<DVec3> {
        let pieces = self.points.windows(2).map(|w| w[1] - w[0]);
        let [first, last] = self.along;
        first.into_iter().chain(pieces).chain(last).collect()
    }

    pub fn length(&self) -> f64 {
        self.points.windows(2).map(|w| w[0].distance(w[1])).sum()
    }

    /// The radius it is bent to at every point.
    pub fn radii(&self) -> Vec<f64> {
        let p = &self.points;
        let last = p.len() - 1;
        let held = |d: Option<DVec3>, a: DVec3| {
            let h = a.length();
            d.map_or(0.0, |d| 2.0 * (a - h * d).length() / (h * h))
        };
        let bend = |i: usize| {
            if i == 0 {
                return held(self.along[0], p[1] - p[0]);
            }
            if i == last {
                return held(self.along[1], p[last] - p[last - 1]);
            }
            let (a, b) = (p[i] - p[i - 1], p[i + 1] - p[i]);
            let h = (a.length() * b.length()).sqrt();
            2.0 * a.cross(b).length() / (h * (h * h + a.dot(b)))
        };
        (0..=last).map(|i| 1.0 / bend(i)).collect()
    }

    /// The least radius it is bent to, and at which point.
    pub fn tightest(&self) -> (f64, usize) {
        let all = self.radii().into_iter().zip(0..);
        let least = |m: (f64, usize), v: (f64, usize)| if v.0 < m.0 { v } else { m };
        all.fold((f64::INFINITY, 0), least)
    }
}

/// Where it leaves its chord to.
fn sideways(ends: &Ends, cable: &Hanger) -> DVec3 {
    let level = (ends.at[1] - ends.at[0]).normalize_or_zero();
    let turned = match ends.along {
        [Some(s), Some(t)] => s - t,
        [Some(s), None] => s,
        [None, Some(t)] => -t,
        [None, None] => DVec3::ZERO,
    };
    let ways = [cable.weight, turned, -DVec3::Z, DVec3::X];
    ways.into_iter()
        .map(DVec3::normalize_or_zero)
        // Along the chord it would only fold.
        .find(|d| *d != DVec3::ZERO && (d.cross(level).length() > 1e-3 || level == DVec3::ZERO))
        .unwrap_or(DVec3::X)
}

/// What nothing turns to one side, a bar whose ends and weight lie along its
/// chord, could be at rest in any plane through it, and no round would end.
/// A pull far below its stiffness lets it lie to the side `to`.
fn steadied(ends: &Ends, cable: &Hanger, to: DVec3) -> Hanger {
    let level = (ends.at[1] - ends.at[0]).normalize_or_zero();
    let aside = |d: DVec3| d.cross(level).length();
    let mut turned = ends.along.into_iter().flatten().map(aside);
    let bend = cable.stiffness / cable.length.powi(3);
    if turned.any(|a| a > STEADY) || aside(cable.weight) > STEADY * bend {
        return *cable;
    }
    Hanger {
        weight: cable.weight + STEADY * bend * to,
        ..*cable
    }
}

/// The chord with half a sine to the side `to`, a little beside it.
fn first_shape(ends: &Ends, length: f64, to: DVec3, pieces: usize) -> Vec<DVec3> {
    let chord = ends.at[1] - ends.at[0];
    let slack = (length.powi(2) - chord.length_squared()).sqrt() / 2.2;
    let side = to.any_orthonormal_vector();
    let way = slack * (to + 1e-3 * side);
    (0..=pieces)
        .map(|k| k as f64 / pieces as f64)
        .map(|u| ends.at[0] + u * chord + (std::f64::consts::PI * u).sin() * way)
        .collect()
}

#[derive(Clone, Copy)]
struct Bar<'a> {
    ends: &'a Ends,
    cable: Hanger,
    pieces: usize,
}

impl Bar<'_> {
    /// The matrix of the bending over all points, and the forces of the held
    /// directions.
    fn bending(&self) -> (Vec<f64>, Vec<DVec3>) {
        let (n, h) = (self.pieces, self.cable.length / self.pieces as f64);
        let size = n + 1;
        let b = self.cable.stiffness / h.powi(3);
        let mut k = vec![0.0; size * size];
        let mut add = |at: usize, row: &[f64], factor: f64| {
            for (i, p) in row.iter().enumerate() {
                for (j, q) in row.iter().enumerate() {
                    k[(at + i) * size + at + j] += factor * p * q;
                }
            }
        };
        (0..n - 1).for_each(|i| add(i, &[1.0, -2.0, 1.0], b));
        let mut held = vec![DVec3::ZERO; size];
        for (at, along) in [0, n - 1].into_iter().zip(self.ends.along) {
            if let Some(along) = along {
                add(at, &[-1.0, 1.0], 2.0 * b);
                let force = 2.0 * b * h * along;
                held[at] += force;
                held[at + 1] -= force;
            }
        }
        (k, held)
    }

    /// Goes from `start` to the shape at rest.
    fn search(&self, start: &[DVec3]) -> Option<Vec<DVec3>> {
        let (n, length) = (self.pieces, self.cable.length);
        let h = length / n as f64;
        let size = n + 1;
        let (bending, held) = self.bending();
        let mut x = start.to_vec();
        (x[0], x[n]) = (self.ends.at[0], self.ends.at[1]);
        let mut pull = vec![0.0_f64; n];
        let scale = self.cable.stiffness / (length * length) + self.cable.weight.length() * length;
        // Unknown: the inner points, then the pulls.
        let inner = 3 * (n - 1);
        let count = inner + n;
        let mut rough = true;
        for _ in 0..ROUNDS {
            let mut q = bending.clone();
            for (i, l) in pull.iter().enumerate() {
                let l = if rough { l.max(0.0) } else { *l } / h;
                q[i * size + i] += l;
                q[(i + 1) * size + i + 1] += l;
                q[i * size + i + 1] -= l;
                q[(i + 1) * size + i] -= l;
            }
            let mut force: Vec<DVec3> = (0..size)
                .map(|r| {
                    let row = &bending[r * size..][..size];
                    let bent: DVec3 = row.iter().zip(&x).map(|(k, x)| *k * *x).sum();
                    bent + held[r] - h * self.cable.weight
                })
                .collect();
            let mut a = vec![0.0; count * count];
            let mut b = vec![0.0; count];
            for i in 0..n {
                let e = (x[i + 1] - x[i]) / h;
                force[i + 1] += pull[i] * e;
                force[i] -= pull[i] * e;
                b[inner + i] = -0.5 * h * (e.length_squared() - 1.0);
                for (p, sign) in [(i, -1.0), (i + 1, 1.0)] {
                    if p == 0 || p == n {
                        continue;
                    }
                    for d in 0..3 {
                        let (r, c) = (inner + i, 3 * (p - 1) + d);
                        a[r * count + c] = sign * e[d];
                        a[c * count + r] = sign * e[d];
                    }
                }
            }
            for i in 1..n {
                for d in 0..3 {
                    let r = 3 * (i - 1) + d;
                    b[r] = -force[i][d];
                    for j in 1..n {
                        a[r * count + 3 * (j - 1) + d] = q[i * size + j];
                    }
                    a[r * count + r] += 1e-9 * scale / h;
                }
            }
            let step = solve(a, b)?;
            let largest = step[..inner].iter().map(|s| s.abs()).reduce(f64::max)?;
            let part = if largest > 0.5 * h {
                0.5 * h / largest
            } else {
                1.0
            };
            for (x, s) in x[1..n].iter_mut().zip(step.chunks_exact(3)) {
                *x += part * DVec3::from_slice(s);
            }
            for (l, s) in pull.iter_mut().zip(&step[inner..]) {
                *l += part * s;
            }
            if largest < EXACT * length {
                return Some(x);
            }
            rough = rough && largest >= ROUGH * length;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Hanging;

    fn deepest(line: &Line) -> f64 {
        line.points.iter().map(|p| -p.z).reduce(f64::max).unwrap()
    }

    /// Parallel ends 200 apart: 400 long the closed solution of the bent bar
    /// has the radius 84.2335.
    #[test]
    fn a_u_between_parallel_ends() {
        let ends = Ends {
            at: [DVec3::ZERO, 200.0 * DVec3::X],
            along: [Some(-DVec3::Z), Some(DVec3::Z)],
        };
        let of = |length, pieces| {
            let cable = Hanger {
                length,
                stiffness: 1.0,
                weight: DVec3::ZERO,
            };
            Line::at_rest(&ends, &cable, pieces).unwrap()
        };
        for (pieces, radius) in [(20, 83.9317), (40, 84.1592), (80, 84.2150)] {
            let line = of(400.0, pieces);
            assert!((line.tightest().0 - radius).abs() < 2e-3, "{pieces}");
            assert!((line.length() - 400.0).abs() < 1e-6);
        }
        // A half circle of radius 100.
        let round = of(100.0 * std::f64::consts::PI, 40);
        assert!((round.tightest().0 - 100.0).abs() < 0.2);
    }

    /// 500 long, parallel ends 260 apart (closed solution 110.684), then 200,
    /// then one of them 100 higher.
    #[test]
    fn a_hose_follows_its_moving_end() {
        let ends = |x, z| Ends {
            at: [DVec3::ZERO, DVec3::new(x, 0.0, z)],
            along: [Some(-DVec3::Z), Some(DVec3::Z)],
        };
        let hose = Hanger {
            length: 500.0,
            stiffness: 1.0,
            weight: DVec3::ZERO,
        };
        let mut line = Line::at_rest(&ends(260.0, 0.0), &hose, 60).unwrap();
        assert!((line.tightest().0 - 110.645).abs() < 2e-3);
        for (z, radius) in [(0.0, 84.730), (100.0, 88.314)] {
            line = line.moved(&ends(200.0, z), &hose).unwrap();
            assert!((line.tightest().0 - radius).abs() < 2e-3);
            assert!((line.length() - 500.0).abs() < 1e-6);
        }
        assert_eq!(line.ways().len(), 62);
    }

    /// Hardly stiff it hangs as the closed line does.
    #[test]
    fn a_soft_one_hangs_like_a_chain() {
        let chain = Hanging::of(1000.0, 0.0, 1100.0).unwrap();
        let slope = -(500.0 / chain.radius).sinh();
        let down = DVec3::new(1.0, 0.0, slope).normalize();
        let ends = Ends {
            at: [DVec3::ZERO, 1000.0 * DVec3::X],
            along: [Some(down), Some(DVec3::new(down.x, 0.0, -down.z))],
        };
        let cable = Hanger {
            length: 1100.0,
            stiffness: 1e-6,
            weight: -1e-3 * DVec3::Z,
        };
        for (pieces, sag) in [(20, 200.5485), (40, 200.3626)] {
            let line = Line::at_rest(&ends, &cable, pieces).unwrap();
            assert!((deepest(&line) - sag).abs() < 1e-3, "{pieces}");
        }
    }

    /// A stiff one with level ends bends most where it is held.
    #[test]
    fn a_stiff_one_bends_most_at_its_ends() {
        let ends = Ends {
            at: [DVec3::ZERO, 1000.0 * DVec3::X],
            along: [Some(DVec3::X); 2],
        };
        let cable = Hanger {
            length: 1010.0,
            stiffness: 5e3,
            weight: -1.5e-3 * DVec3::Z,
        };
        let line = Line::at_rest(&ends, &cable, 40).unwrap();
        assert!((deepest(&line) - 63.0236).abs() < 1e-3);
        let (radius, at) = line.tightest();
        assert!((radius - 169.486).abs() < 0.01 && (at == 0 || at == 40));
    }

    /// Without weight and with free ends: the closed solution of the bent bar
    /// has the radius 241.8715 for 1 % more than the chord of 150, and 85.5813
    /// for 10 %. It lies downwards, for nothing else turns it to a side.
    #[test]
    fn a_free_bar_without_weight_comes_to_rest() {
        let ends = Ends {
            at: [DVec3::ZERO, 150.0 * DVec3::X],
            along: [None; 2],
        };
        let held = Ends {
            along: [Some(DVec3::X); 2],
            ..ends
        };
        for (part, radius) in [(1.01, 241.8715), (1.1, 85.5813)] {
            let cable = Hanger {
                length: 150.0 * part,
                stiffness: 1.0,
                weight: DVec3::ZERO,
            };
            let line = Line::at_rest(&ends, &cable, 40).unwrap();
            assert!((line.tightest().0 / radius - 1.0).abs() < 1e-3, "{part}");
            assert!(deepest(&line) > 0.0 && line.points[20].y.abs() < 0.1);
            assert!(Line::at_rest(&held, &cable, 40).is_ok());
        }
    }

    #[test]
    fn too_short_is_refused_and_just_long_enough_is_straight() {
        let ends = Ends {
            at: [DVec3::ZERO, 100.0 * DVec3::X],
            along: [None; 2],
        };
        let of = |length| {
            let cable = Hanger {
                length,
                stiffness: 1.0,
                weight: -DVec3::Z,
            };
            Line::at_rest(&ends, &cable, 10)
        };
        assert_eq!(of(90.0), Err(Fault::Short(10.0)));
        assert_eq!(of(100.0).unwrap().tightest().0, f64::INFINITY);
    }
}
