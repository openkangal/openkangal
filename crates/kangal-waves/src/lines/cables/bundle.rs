// SPDX-License-Identifier: AGPL-3.0-or-later
//! Round wires beside each other over flat metal, with a resistor at each end: at one
//! frequency by the exact answer of the equations, over time by steps of the length of a
//! piece, which are exact inside of the line (derived beside the program; near end after J.
//! Lansink Rotgerink, H. Schippers, Crosstalk modelling of unshielded wire pairs).

use crate::vector::J;
use crate::{c64, Matrix, WaveError, LIGHT, Z0};
use std::f64::consts::TAU;

/// Nearer than so many radii the charge of a wire is pushed aside by the other.
const FREE: f64 = 4.0;

/// A round wire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strand {
    pub radius: f64,
    /// Of its middle over the metal.
    pub height: f64,
    /// Its place along the metal, across the line.
    pub aside: f64,
}

/// Wires with their values per mm.
#[derive(Clone, Debug)]
pub struct Bundle {
    /// H/mm.
    inductance: Matrix,
    /// F/mm.
    capacitance: Matrix,
    /// Are two of them, or one and the metal, nearer than the formulas like?
    pub is_close: bool,
}

/// The resistors at the ends of each wire, ohm. The first wire has a voltage behind its
/// near one.
#[derive(Clone, Debug, PartialEq)]
pub struct Ends {
    pub near: Vec<f64>,
    pub far: Vec<f64>,
}

/// The voltages at the ends at a time, s.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub at: f64,
    pub near: Vec<f64>,
    pub far: Vec<f64>,
}

/// Of a line short against a wave, what the change of the voltage behind the first wire,
/// V/s, brings to the ends of the second, V: s, by the magnetic field between the loops
/// and by the electric field between the wires.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FirstLook {
    pub near: [f64; 2],
    pub far: [f64; 2],
}

fn bad(what: &str) -> WaveError {
    WaveError::BadValue(what.into())
}

fn real(size: usize, of: impl Fn(usize, usize) -> f64) -> Matrix {
    Matrix::of(size, |i, j| c64::new(of(i, j), 0.0))
}

fn at_ends(all: &[f64]) -> Matrix {
    real(all.len(), |i, j| if i == j { all[i] } else { 0.0 })
}

fn plus(a: &Matrix, b: &Matrix, by: c64) -> Matrix {
    Matrix::of(a.size, |i, j| a.at(i, j) + b.at(i, j) * by)
}

fn scaled(a: &Matrix, by: c64) -> Matrix {
    Matrix::of(a.size, |i, j| a.at(i, j) * by)
}

fn on(a: &Matrix, v: &[c64]) -> Vec<c64> {
    let row = |i: usize| (0..a.size).map(|j| a.at(i, j) * v[j]).sum();
    (0..a.size).map(row).collect()
}

/// A real matrix, row by row, for the steps in time.
struct Plain(Vec<Vec<f64>>);

impl Plain {
    fn of(m: &Matrix, by: f64) -> Plain {
        let row = |i: usize| (0..m.size).map(|j| by * m.at(i, j).re).collect();
        Plain((0..m.size).map(row).collect())
    }

    fn row(&self, i: usize, v: impl Fn(usize) -> f64) -> f64 {
        self.0[i].iter().enumerate().map(|(j, a)| a * v(j)).sum()
    }
}

impl Ends {
    fn check(&self, wires: usize) -> Result<(), WaveError> {
        let good = |r: &f64| *r > 0.0 && r.is_finite();
        let all = self.near.iter().chain(&self.far).all(good);
        match all && self.near.len() == wires && self.far.len() == wires {
            true => Ok(()),
            false => Err(bad("the resistance at an end")),
        }
    }
}

impl Bundle {
    pub fn of(wires: &[Strand]) -> Result<Bundle, WaveError> {
        let good = |w: &Strand| {
            w.radius > 0.0 && w.height > w.radius && w.height.is_finite() && w.aside.is_finite()
        };
        if wires.is_empty() || !wires.iter().all(good) {
            return Err(bad("a wire that is not over the metal"));
        }
        let apart = |a: &Strand, b: &Strand| (a.aside - b.aside).hypot(a.height - b.height);
        let mut is_close = wires.iter().any(|w| 2.0 * w.height < FREE * w.radius);
        for (i, a) in wires.iter().enumerate() {
            for b in &wires[..i] {
                if apart(a, b) <= a.radius + b.radius {
                    return Err(bad("two wires in the same place"));
                }
                is_close |= apart(a, b) < FREE * a.radius.max(b.radius);
            }
        }
        let by = Z0 / LIGHT / TAU;
        let inductance = real(wires.len(), |i, j| {
            let (a, b) = (&wires[i], &wires[j]);
            match i == j {
                true => by * (2.0 * a.height / a.radius).ln(),
                // The wire and its picture below the metal.
                false => {
                    let mirrored = (a.aside - b.aside).hypot(a.height + b.height);
                    by * (mirrored / apart(a, b)).ln()
                }
            }
        });
        let inverse = inductance.inverse();
        let inverse = inverse.ok_or_else(|| bad("two wires in the same place"))?;
        let held = 1.0 / (LIGHT * LIGHT);
        Ok(Bundle {
            capacitance: scaled(&inverse, c64::new(held, 0.0)),
            inductance,
            is_close,
        })
    }

    pub fn wires(&self) -> usize {
        self.inductance.size
    }

    /// H/mm; `i` and `j` apart: what they share.
    pub fn inductance(&self, i: usize, j: usize) -> f64 {
        self.inductance.at(i, j).re
    }

    /// F/mm, below 0 between two wires.
    pub fn capacitance(&self, i: usize, j: usize) -> f64 {
        self.capacitance.at(i, j).re
    }

    /// What wire `i` alone is for a wave on it, ohm.
    pub fn impedance(&self, i: usize) -> f64 {
        LIGHT * self.inductance(i, i)
    }

    /// The voltages at the near and at the far ends for 1 V behind the first wire.
    pub fn at_frequency(
        &self,
        frequency: f64,
        length: f64,
        ends: &Ends,
    ) -> Result<[Vec<c64>; 2], WaveError> {
        let n = self.wires();
        ends.check(n)?;
        if !(length > 0.0 && length.is_finite() && frequency > 0.0 && frequency.is_finite()) {
            return Err(bad("the length or the frequency"));
        }
        let turn = TAU * frequency / LIGHT * length;
        let (sin, cos) = turn.sin_cos();
        let (one, cos) = (c64::new(1.0, 0.0), c64::new(cos, 0.0));
        let impedances = scaled(&self.inductance, c64::new(LIGHT, 0.0));
        let admittances = scaled(&self.capacitance, c64::new(LIGHT, 0.0));
        let (near, far) = (at_ends(&ends.near), at_ends(&ends.far));
        // Along the line: V = cos V0 + b I0, I = g V0 + cos I0.
        let b = scaled(&impedances, -J * sin);
        let g = scaled(&admittances, -J * sin);
        let even = scaled(&Matrix::one(n), cos);
        // V0 = Vs - near I0 and V = far I.
        let through = plus(&even, &g.times(&near), -one);
        let left = plus(&plus(&b, &near, -cos), &far.times(&through), -one);
        let right = plus(&far.times(&g), &even, -one);
        let mut source = vec![c64::new(0.0, 0.0); n];
        source[0] = one;
        let inverse = left.inverse();
        let inverse = inverse.ok_or_else(|| WaveError::Solve("the line has no answer".into()))?;
        let current = on(&inverse, &on(&right, &source));
        let drop = on(&near, &current);
        let v0: Vec<c64> = source.iter().zip(&drop).map(|(s, d)| s - d).collect();
        let (one, two) = (on(&even, &v0), on(&b, &current));
        let end = one.iter().zip(&two).map(|(a, b)| a + b).collect();
        Ok([v0, end])
    }

    /// The voltages over time until `until` s, with `source` behind the first wire, V at a
    /// time in s; everything is at rest before. A step is what light needs for one of the
    /// `cells`. `stopped` is asked now and then.
    pub fn over_time(
        &self,
        length: f64,
        ends: &Ends,
        cells: usize,
        until: f64,
        source: &dyn Fn(f64) -> f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<Moment>, WaveError> {
        let n = self.wires();
        ends.check(n)?;
        if !(length > 0.0 && length.is_finite() && cells > 1 && until > 0.0 && until.is_finite()) {
            return Err(bad("the length, its pieces or the time"));
        }
        let piece = length / cells as f64;
        let dt = piece / LIGHT;
        let none = || bad("the values of the wires");
        // dt / dx is one over the speed of light.
        let forward = self.inductance.inverse().ok_or_else(none)?;
        let forward = Plain::of(&forward, 1.0 / LIGHT);
        let backward = Plain::of(
            &scaled(&self.inductance, c64::new(LIGHT * LIGHT, 0.0)),
            1.0 / LIGHT,
        );
        // Half a piece at each end, with its resistor.
        let half = 0.5 * piece / dt;
        let end = |all: &[f64]| {
            let own = |sign: f64| {
                real(n, |i, j| {
                    let out = if i == j { sign * 0.5 / all[i] } else { 0.0 };
                    half * self.capacitance(i, j) + out
                })
            };
            let inverse = own(1.0).inverse().ok_or_else(none)?;
            Ok::<_, WaveError>((Plain::of(&inverse, 1.0), Plain::of(&own(-1.0), 1.0)))
        };
        let (near, far) = (end(&ends.near)?, end(&ends.far)?);
        let mut v = vec![vec![0.0; n]; cells + 1];
        let mut i = vec![vec![0.0; n]; cells];
        let steps = (until / dt).ceil() as usize;
        let mut out = Vec::with_capacity(steps + 1);
        let moment = |at: f64, v: &[Vec<f64>]| Moment {
            at,
            near: v[0].clone(),
            far: v[cells].clone(),
        };
        out.push(moment(0.0, &v));
        for step in 0..steps {
            if step % 4096 == 0 && stopped() {
                return Err(WaveError::Stopped);
            }
            for (x, own) in i.iter_mut().enumerate() {
                for (w, current) in own.iter_mut().enumerate() {
                    *current -= forward.row(w, |k| v[x + 1][k] - v[x][k]);
                }
            }
            for x in 1..cells {
                for w in 0..n {
                    let out = backward.row(w, |k| i[x][k] - i[x - 1][k]);
                    v[x][w] -= out;
                }
            }
            let driven = source((step as f64 + 0.5) * dt) / ends.near[0];
            let given: Vec<f64> = (0..n)
                .map(|w| {
                    let own = if w == 0 { driven } else { 0.0 };
                    near.1.row(w, |k| v[0][k]) + own - i[0][w]
                })
                .collect();
            v[0] = (0..n).map(|w| near.0.row(w, |k| given[k])).collect();
            let given: Vec<f64> = (0..n)
                .map(|w| far.1.row(w, |k| v[cells][k]) + i[cells - 1][w])
                .collect();
            v[cells] = (0..n).map(|w| far.0.row(w, |k| given[k])).collect();
            out.push(moment((step + 1) as f64 * dt, &v));
        }
        Ok(out)
    }

    /// Of the first wire onto the second, for a line shorter than a twentieth of a wave.
    pub fn first_look(&self, length: f64, ends: &Ends) -> Result<FirstLook, WaveError> {
        ends.check(self.wires())?;
        if self.wires() < 2 {
            return Err(bad("one wire alone"));
        }
        let loops = self.inductance(0, 1) * length;
        let nearness = -self.capacitance(0, 1) * length;
        let (driven, end) = (ends.near[0], ends.far[0]);
        let (rn, rf) = (ends.near[1], ends.far[1]);
        let by_loop = loops / (driven + end) / (rn + rf);
        let by_near = rn * rf / (rn + rf) * nearness * end / (driven + end);
        Ok(FirstLook {
            near: [rn * by_loop, by_near],
            far: [-rf * by_loop, by_near],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: f64 = 2000.0;

    fn pair() -> (Bundle, Ends) {
        let wire = |aside: f64| Strand {
            radius: 0.4,
            height: 20.0,
            aside,
        };
        let ends = Ends {
            near: vec![50.0; 2],
            far: vec![50.0; 2],
        };
        (Bundle::of(&[wire(0.0), wire(10.0)]).unwrap(), ends)
    }

    #[test]
    fn two_wires_have_their_values() {
        let (b, _) = pair();
        // nH/m and pF/m.
        assert!((b.inductance(0, 0) * 1e12 - 921.034).abs() < 1e-3);
        assert!((b.inductance(0, 1) * 1e12 - 283.321).abs() < 1e-3);
        assert!((b.capacitance(0, 0) * 1e15 - 13.34303).abs() < 1e-5);
        assert!((b.capacitance(1, 0) * 1e15 + 4.10448).abs() < 1e-5);
        assert!((b.impedance(0) - 276.1191).abs() < 1e-4 && !b.is_close);
    }

    #[test]
    fn a_wire_is_heard_in_the_other() {
        let (b, ends) = pair();
        let look = b.first_look(LONG, &ends).unwrap();
        for (f, near, far, first) in [
            (
                1e4,
                1.844_631e-4,
                1.715_685e-4,
                [1.844_633e-4, 1.715_687e-4],
            ),
            (
                1e6,
                1.817_698e-2,
                1.691_900e-2,
                [1.844_633e-2, 1.715_687e-2],
            ),
            (1e7, 7.661_753e-2, 7.688_662e-2, [0.184_463_3, 0.171_568_7]),
            (3e7, 2.902_932e-2, 5.631_766e-2, [0.553_39, 0.514_706]),
        ] {
            let [v0, v] = b.at_frequency(f, LONG, &ends).unwrap();
            assert!((v0[1].norm() / near - 1.0).abs() < 1e-6, "{f}: {}", v0[1]);
            assert!((v[1].norm() / far - 1.0).abs() < 1e-6, "{f}: {}", v[1]);
            let short = |own: [f64; 2]| TAU * f * (own[0] + own[1]).abs();
            assert!((short(look.near) / first[0] - 1.0).abs() < 1e-5);
            assert!((short(look.far) / first[1] - 1.0).abs() < 1e-5);
        }
    }

    /// What is given at one end is taken at the resistors, to rounding.
    #[test]
    fn no_power_is_lost_on_the_way() {
        let (b, ends) = pair();
        for f in [1e6, 1e7, 3e7, 2e8] {
            let [v0, v] = b.at_frequency(f, LONG, &ends).unwrap();
            let one = c64::new(1.0, 0.0);
            let given = ((one - v0[0]) / 50.0).re;
            let all = (one - v0[0]).norm_sqr() + v0[1].norm_sqr();
            let taken = (all + v[0].norm_sqr() + v[1].norm_sqr()) / 50.0;
            assert!((given - taken).abs() < 1e-9 * given, "{f}: {given} {taken}");
        }
    }

    #[test]
    fn over_time_it_is_the_same() {
        let (b, ends) = pair();
        let pulse = |t: f64| (-((t - 8e-9) / 2e-9f64).powi(2)).exp();
        for (cells, off) in [(40, 2e-4), (80, 5e-5)] {
            let all = b
                .over_time(LONG, &ends, cells, 4e-7, &pulse, &|| false)
                .unwrap();
            for f in [1e7, 3e7] {
                let sum = |of: &dyn Fn(&Moment) -> f64| {
                    let turn = |t: f64| {
                        let (sin, cos) = (-TAU * f * t).sin_cos();
                        c64::new(cos, sin)
                    };
                    all.iter().map(|m| turn(m.at) * of(m)).sum::<c64>()
                };
                let source = sum(&|m| pulse(m.at));
                let found = [
                    (sum(&|m| m.near[1]) / source).norm(),
                    (sum(&|m| m.far[1]) / source).norm(),
                ];
                let [v0, v] = b.at_frequency(f, LONG, &ends).unwrap();
                let wanted = [v0[1].norm(), v[1].norm()];
                for (a, b) in found.iter().zip(wanted) {
                    assert!((a / b - 1.0).abs() < off, "{cells} {f}: {a} {b}");
                }
            }
        }
    }

    #[test]
    fn a_ramp_brings_an_even_voltage() {
        let (b, ends) = pair();
        let ramp = |t: f64| (t / 4e-7).clamp(0.0, 1.0);
        let all = b
            .over_time(LONG, &ends, 40, 3.9e-7, &ramp, &|| false)
            .unwrap();
        let last = all.last().unwrap();
        assert!((last.near[1] - 7.339_56e-3).abs() < 2e-7, "{:?}", last);
        assert!((last.far[1] + 6.826_50e-3).abs() < 2e-7, "{:?}", last);
    }

    #[test]
    fn wires_that_cannot_be_are_refused() {
        let wire = |height: f64, aside: f64| Strand {
            radius: 1.0,
            height,
            aside,
        };
        assert!(Bundle::of(&[wire(0.5, 0.0)]).is_err());
        assert!(Bundle::of(&[wire(10.0, 0.0), wire(10.0, 1.5)]).is_err());
        assert!(
            Bundle::of(&[wire(10.0, 0.0), wire(10.0, 3.0)])
                .unwrap()
                .is_close
        );
        let (b, mut ends) = pair();
        ends.far[1] = 0.0;
        assert!(b.at_frequency(1e6, LONG, &ends).is_err());
    }
}
