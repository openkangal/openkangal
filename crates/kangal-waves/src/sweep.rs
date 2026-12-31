// SPDX-License-Identifier: AGPL-3.0-or-later
//! Many frequencies from few solutions. The field changes smoothly with the
//! frequency, so what it can be in a range is well described by a mixture of
//! the fields at some of its frequencies. The equations written for the
//! mixture are tiny; they give the parameters at all others, resonances
//! between the solved ones included (a Galerkin projection on solutions;
//! R. D. Slone, R. Lee, J. F. Lee, IEEE Trans. Antennas Propag. 51 (2003)
//! 2442 for the class of methods).
//!
//! New solutions are taken where the answer still changes most. Each is
//! compared with what was foretold there: that is the error the sweep tells.
//! Design: `docs/design/waves.md`, "Sweeps".

use crate::matrices::System;
use crate::port::{PortMode, Shape};
use crate::scatter::{Matrix, Scattering};
use crate::vector::{J, NOTHING, ONE};
use crate::waves::{check_number, scattering, Waves};
use crate::{WaveError, Z0};
use faer::c64;

/// Up to so many frequencies each is solved.
const FEW: usize = 4;
/// Of a new solution less than this part is new: it adds nothing.
const KNOWN: f64 = 1e-10;
const BESIDE: f64 = 1e-6;

/// The ports at one wave number.
#[derive(Clone, Debug)]
pub struct SweepPoint {
    pub wave_number: f64,
    pub modes: Vec<Option<PortMode>>,
    pub scattering: Scattering,
}

#[derive(Clone, Debug)]
pub struct Sweep {
    pub points: Vec<SweepPoint>,
    /// At how many of them the whole equations were solved.
    pub solved: usize,
    /// The largest error of a scattering parameter where the last foretold
    /// ones were checked; 0 when all were solved.
    pub error: f64,
}

/// The equations for mixtures of solutions.
struct Reduced {
    basis: Vec<Vec<c64>>,
    /// Of each term by pairs of the basis: `blocks[term][i][j]`, `j <= i`.
    blocks: Vec<Vec<Vec<c64>>>,
    /// Of each term and each of the basis its product with the unknowns of
    /// the ports.
    at_ports: Vec<Vec<Vec<c64>>>,
}

fn inner(a: &[c64], b: &[c64]) -> c64 {
    a.iter().zip(b).map(|(a, b)| a.conj() * *b).sum()
}

impl Reduced {
    fn new(system: &System) -> Reduced {
        Reduced {
            basis: Vec::new(),
            blocks: vec![Vec::new(); system.terms.len()],
            at_ports: vec![Vec::new(); system.terms.len()],
        }
    }

    fn add(&mut self, system: &System, x: &[c64]) {
        let mut v = x[..system.inner].to_vec();
        let before = inner(&v, &v).re.sqrt();
        for _ in 0..2 {
            for b in &self.basis {
                let c = inner(b, &v);
                v.iter_mut().zip(b).for_each(|(v, b)| *v -= c * *b);
            }
        }
        let left = inner(&v, &v).re.sqrt();
        if !(left > KNOWN * before) {
            return;
        }
        v.iter_mut().for_each(|v| *v = *v / left);
        self.basis.push(v);
        let v = self.basis.last().expect("just added");
        let a = &system.pattern;
        for (t, term) in system.terms.iter().enumerate() {
            let row = |r: usize| -> c64 {
                let all = a.indptr[r]..a.indptr[r + 1];
                let own = all.map(|at| (at, a.indices[at] as usize));
                let own = own.take_while(|(_, c)| *c < system.inner);
                own.map(|(at, c)| term.values[at] * v[c]).sum()
            };
            let w: Vec<c64> = (0..system.inner).map(row).collect();
            let plain = |b: &Vec<c64>| b.iter().zip(&w).map(|(b, w)| *b * *w).sum();
            self.blocks[t].push(self.basis.iter().map(plain).collect());
            self.at_ports[t].push((system.inner..system.count).map(row).collect());
        }
    }

    /// The admittances of ports with these shapes.
    fn admittance(&self, system: &System, k: f64, shapes: &[Option<Shape>]) -> Option<Matrix> {
        let factors: Vec<c64> = system.terms.iter().map(|t| t.law.factor(k)).collect();
        let n = self.basis.len();
        let matrix = Matrix::of(n, |i, j| {
            let (i, j) = (i.max(j), i.min(j));
            let each = factors.iter().zip(&self.blocks);
            each.map(|(f, b)| *f * b[i][j]).sum()
        });
        let side = |s: &Option<Shape>| -> Vec<c64> {
            let field = s.as_ref().map_or(&[][..], |s| &s.field);
            (0..n)
                .map(|i| {
                    let each = factors.iter().zip(&self.at_ports);
                    let of = |p: &Vec<Vec<c64>>| -> c64 {
                        let all = field.iter();
                        all.map(|(u, v)| p[i][*u as usize - system.inner] * *v)
                            .sum()
                    };
                    each.map(|(f, p)| *f * of(p)).sum()
                })
                .collect()
        };
        let sides: Vec<Vec<c64>> = shapes.iter().map(side).collect();
        let mut mixed = sides.clone();
        matrix.solve_columns(&mut mixed)?;
        let between = between_ports(system, &factors, shapes);
        let over = ONE / (J * (k * Z0));
        let entry = |i: usize, j: usize| {
            let by: c64 = sides[i].iter().zip(&mixed[j]).map(|(a, x)| *a * *x).sum();
            (between.at(i, j) - by) * over
        };
        Some(Matrix::of(shapes.len(), |i, j| {
            (entry(i, j) + entry(j, i)) * 0.5
        }))
    }
}

/// The products of the shapes themselves.
fn between_ports(system: &System, factors: &[c64], shapes: &[Option<Shape>]) -> Matrix {
    let a = &system.pattern;
    let width = system.count - system.inner;
    let mut dense = vec![NOTHING; width];
    let mut out = Matrix::zero(shapes.len());
    for (j, s) in shapes.iter().enumerate() {
        let Some(s) = s else { continue };
        dense.iter_mut().for_each(|v| *v = NOTHING);
        for (u, v) in &s.field {
            dense[*u as usize - system.inner] = *v;
        }
        for (i, other) in shapes.iter().enumerate() {
            let Some(other) = other else { continue };
            let mut sum = NOTHING;
            for (u, v) in &other.field {
                for at in a.indptr[*u as usize]..a.indptr[*u as usize + 1] {
                    let c = a.indices[at] as usize;
                    if c >= system.inner {
                        let each = system.terms.iter().zip(factors);
                        let entry: c64 = each.map(|(t, f)| *f * t.values[at]).sum();
                        sum += *v * entry * dense[c - system.inner];
                    }
                }
            }
            out.set(i, j, sum);
        }
    }
    out
}

impl Waves<'_> {
    /// The ports at all of `numbers`, rising wave numbers, with an error of
    /// the scattering parameters of about `accuracy`. `done` hears after each
    /// solution how many there were; `false` ends the computation.
    pub fn sweep(
        &mut self,
        numbers: &[f64],
        accuracy: f64,
        done: &mut dyn FnMut(usize) -> bool,
    ) -> Result<Sweep, WaveError> {
        for k in numbers {
            check_number(*k)?;
        }
        if numbers.windows(2).any(|w| w[1] <= w[0]) {
            return Err(WaveError::BadValue("frequencies that do not rise".into()));
        }
        let n = numbers.len();
        let mut known: Vec<Option<SweepPoint>> = vec![None; n];
        let mut solved = 0;
        let mut solve = |waves: &mut Self,
                         i: usize,
                         reduced: Option<&mut Reduced>|
         -> Result<SweepPoint, WaveError> {
            let answer = waves.at(numbers[i])?;
            solved += 1;
            if let Some(r) = reduced {
                (answer.fields.iter()).for_each(|x| r.add(&waves.system, x));
            }
            match done(solved) {
                true => Ok(SweepPoint {
                    wave_number: answer.wave_number,
                    modes: answer.modes,
                    scattering: answer.scattering,
                }),
                false => Err(WaveError::Stopped),
            }
        };
        if n <= FEW {
            for i in 0..n {
                known[i] = Some(solve(self, i, None)?);
            }
            return Ok(Sweep {
                points: known.into_iter().flatten().collect(),
                solved,
                error: 0.0,
            });
        }
        let mut reduced = Reduced::new(&self.system);
        let shapes = numbers.iter().map(|k| self.shapes(*k));
        let shapes: Vec<Vec<Option<Shape>>> = shapes.collect::<Result<_, _>>()?;
        for i in [0, n - 1, n / 2] {
            known[i] = Some(solve(self, i, Some(&mut reduced))?);
        }
        let mut now = self.foretold(&reduced, numbers, &shapes)?;
        let mut before: Option<Vec<Scattering>> = None;
        let (mut error, mut good) = (f64::INFINITY, 0);
        while good < 2 && known.iter().any(Option::is_none) {
            let change = |i: usize| before.as_ref().map_or(0.0, |b| now[i].s.off(&b[i].s));
            let open = (0..n).filter(|i| known[*i].is_none());
            let most = open.max_by(|a, b| change(*a).total_cmp(&change(*b)));
            let next = match most {
                Some(i) if change(i) > accuracy => i,
                _ => widest(&known),
            };
            let point = solve(self, next, Some(&mut reduced))?;
            error = point.scattering.s.off(&now[next].s);
            known[next] = Some(point);
            let new = self.foretold(&reduced, numbers, &shapes)?;
            let changes = new.iter().zip(&now).map(|(a, b)| a.s.off(&b.s));
            let change = changes.fold(0.0, kangal_field::larger);
            good = if error < accuracy && change < accuracy {
                good + 1
            } else {
                0
            };
            before = Some(std::mem::replace(&mut now, new));
        }
        let all_solved = known.iter().all(Option::is_some);
        let points = known.into_iter().zip(now).zip(shapes).zip(numbers);
        let points = points.map(|(((known, scattering), shapes), k)| {
            known.unwrap_or_else(|| SweepPoint {
                wave_number: *k,
                modes: shapes.into_iter().map(|s| s.map(|s| s.mode)).collect(),
                scattering,
            })
        });
        Ok(Sweep {
            points: points.collect(),
            solved,
            error: if all_solved { 0.0 } else { error },
        })
    }

    /// What the mixtures say at every wave number.
    fn foretold(
        &self,
        reduced: &Reduced,
        numbers: &[f64],
        shapes: &[Vec<Option<Shape>>],
    ) -> Result<Vec<Scattering>, WaveError> {
        let one = |(k, shapes): (&f64, &Vec<Option<Shape>>)| {
            let at = |k: f64| reduced.admittance(&self.system, k, shapes);
            let found = at(*k).or_else(|| at(k * (1.0 + BESIDE)));
            let none = || WaveError::Solve("the sweep met a resonance it cannot pass".into());
            scattering(found.ok_or_else(none)?, shapes)
        };
        numbers.iter().zip(shapes).map(one).collect()
    }
}

/// The middle of the widest range without a solution.
fn widest(known: &[Option<SweepPoint>]) -> usize {
    let there: Vec<usize> = (0..known.len()).filter(|i| known[*i].is_some()).collect();
    let gaps = there.windows(2).map(|w| (w[1] - w[0], (w[0] + w[1]) / 2));
    gaps.max_by_key(|g| g.0).map_or(0, |g| g.1)
}
