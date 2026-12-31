// SPDX-License-Identifier: AGPL-3.0-or-later
//! One side of the gap at one frequency: its complex equations, with the
//! bars of a cage among them.

use crate::field::{Element, Field, Law, Link};
use crate::plane::P;
use crate::MachineError;
use kangal_electro::MU_0;
use kangal_linsolve::{c64, Analysis, ComplexCsr, ComplexFactor, Coo, Csr};

/// What is left of the equations, as a part of the right side.
const LEFT: f64 = 1e-9;
const NOWHERE: u32 = u32::MAX;
const ZERO: c64 = c64::new(0.0, 0.0);

struct Bar {
    region: u32,
    /// mm², as meshed.
    area: f64,
    /// Its elements, as the field numbers them.
    elements: Vec<usize>,
    /// The integral of each function over it, by unknown of this side.
    seen: Vec<(u32, f64)>,
    /// Where the products of these go, row by row.
    places: Vec<u32>,
}

/// The metal of the bars and the way back through the rings.
#[derive(Clone, Copy, Debug)]
pub(super) struct Way {
    /// 1/(ohm mm).
    pub conductivity: f64,
    /// Of the rings for one bar, ohm for each mm of the bar.
    pub back: c64,
    /// The frequency in this side, rad/s.
    pub w: f64,
}

impl Way {
    /// The current of a bar of `area` for a unit of `∫ A dS` over it.
    fn current(&self, area: f64) -> c64 {
        c64::new(0.0, -self.w * self.conductivity) / (self.back * self.conductivity * area + 1.0)
    }
}

pub(super) struct Side {
    /// The first of its unknowns, as the field counts.
    first: u32,
    elements: std::ops::Range<usize>,
    unknowns: usize,
    pattern: Csr,
    analysis: Analysis,
    places: Vec<[u32; 36]>,
    ring_places: Vec<u32>,
    ring: Vec<f64>,
    /// The wave that passes the gap, on the nodes of the circle.
    passing: Vec<(u32, c64)>,
    bars: Vec<Bar>,
}

/// The equations of one side, factorised, and the answer to one unit of the
/// wave from the other side.
pub(super) struct Solved {
    matrix: Vec<c64>,
    factor: ComplexFactor,
    pub of_wave: Vec<c64>,
    /// What the wave finds in it.
    pub answer: c64,
}

impl Side {
    /// `k`: 0 within the gap, 1 outside. `bars`: regions.
    pub fn new(field: &Field, k: usize, link: Link, bars: &[u32]) -> Result<Side, MachineError> {
        let elements = match k {
            0 => 0..field.outer_from,
            _ => field.outer_from..field.elements.len(),
        };
        let free = || field.halves[k].unknown.iter().flatten().map(|u| u.0);
        let first = free().min().unwrap_or(0);
        let unknowns = free().max().map_or(0, |last| (last + 1 - first) as usize);
        let own = |u: u32| if u == NOWHERE { u } else { u - first };

        let mut found = Vec::new();
        for region in bars {
            let mut bar = Bar {
                region: *region,
                area: 0.0,
                elements: Vec::new(),
                seen: Vec::new(),
                places: Vec::new(),
            };
            let mut sum = std::collections::BTreeMap::new();
            for n in elements.clone() {
                let e = &field.elements[n];
                if e.region != Some(*region) {
                    continue;
                }
                bar.elements.push(n);
                for p in &e.places {
                    bar.area += p.weight;
                    for i in (0..6).filter(|i| e.unknowns[*i] != NOWHERE) {
                        *sum.entry(own(e.unknowns[i])).or_insert(0.0) +=
                            p.weight * e.signs[i] * p.values[i];
                    }
                }
            }
            if bar.elements.is_empty() {
                continue;
            }
            // One that the sides of the computed part cut in two has its
            // other half in a neighbour with another current.
            if (bar.area / field.areas[*region as usize] - 1.0).abs() > 0.02 {
                return MachineError::refuse(
                    "a side of the smallest repeating part goes through a bar of the cage: draw \
                     one such part alone, with its flat ends in the middle of teeth, and type how \
                     many alike parts make the whole",
                );
            }
            bar.seen = sum.into_iter().collect();
            found.push(bar);
        }

        let nodes: Vec<u32> = field.on_ring[k].iter().map(|u| own(*u)).collect();
        let mut coo = Coo::new(unknowns, unknowns);
        for e in &field.elements[elements.clone()] {
            for a in e.unknowns.iter().filter(|a| **a != NOWHERE) {
                for b in e.unknowns.iter().filter(|b| **b != NOWHERE) {
                    coo.push(own(*a) as usize, own(*b) as usize, 0.0);
                }
            }
        }
        let together = found.iter().map(|b| b.seen.iter().map(|s| s.0).collect());
        let mut blocks: Vec<Vec<u32>> = together.collect();
        blocks.push(nodes.clone());
        for block in &blocks {
            for a in block {
                for b in block {
                    coo.push(*a as usize, *b as usize, 0.0);
                }
            }
        }
        let pattern = coo.to_csr();
        let place = |a: u32, b: u32| -> u32 {
            if a == NOWHERE || b == NOWHERE {
                return NOWHERE;
            }
            let row = pattern.indptr[a as usize]..pattern.indptr[a as usize + 1];
            let k = pattern.indices[row.clone()].binary_search(&b);
            (row.start + k.expect("a place of the pattern")) as u32
        };
        let of_element = |e: &Element| -> [u32; 36] {
            std::array::from_fn(|k| place(own(e.unknowns[k / 6]), own(e.unknowns[k % 6])))
        };
        let places = (field.elements[elements.clone()].iter())
            .map(of_element)
            .collect();
        let pairs = |all: &[u32]| -> Vec<u32> {
            let mut out = Vec::with_capacity(all.len() * all.len());
            for a in all {
                out.extend(all.iter().map(|b| place(*a, *b)));
            }
            out
        };
        let ring_places = pairs(&nodes);
        for (bar, block) in found.iter_mut().zip(&blocks) {
            bar.places = pairs(block);
        }
        let analysis = Analysis::of(&pattern)?;
        let start = field.circles(0.0)[k].start;
        let step = 0.5 * field.ring.span / field.ring.elements as f64;
        let passing = nodes.iter().enumerate().map(|(i, n)| {
            let (s, c) = (link.order * (start + step * i as f64)).sin_cos();
            (*n, c64::new(c, -s) * link.seen[i % 2])
        });
        let passing = passing.collect();
        Ok(Side {
            first,
            elements,
            unknowns,
            passing,
            analysis,
            places,
            ring_places,
            ring: field.ring.own_apart(),
            bars: found,
            pattern,
        })
    }

    fn values(&self, e: &Element, a: &[c64]) -> [c64; 6] {
        std::array::from_fn(|i| match e.unknowns[i] {
            NOWHERE => ZERO,
            u => a[(u - self.first) as usize] * e.signs[i],
        })
    }

    /// What the wave that passes finds in `a`.
    pub fn found(&self, a: &[c64]) -> c64 {
        let mut sum = ZERO;
        for (n, v) in &self.passing {
            sum += v.conj() * a[*n as usize];
        }
        sum
    }

    /// `nu`: at the places of each element of the field. What the wave that
    /// passes adds is not in it: it hangs on both sides.
    pub fn solve(
        &self,
        field: &Field,
        nu: &[Vec<f64>],
        way: Option<&Way>,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Solved, MachineError> {
        let mut matrix = vec![ZERO; self.pattern.nnz()];
        for (n, to) in self.elements.clone().zip(&self.places) {
            let e = &field.elements[n];
            let mut k = [0.0; 36];
            for (p, nu) in e.places.iter().zip(&nu[n]) {
                for (m, k) in k.iter_mut().enumerate() {
                    let (a, b) = (p.slopes[m / 6], p.slopes[m % 6]);
                    *k += p.weight * nu * (a[0] * b[0] + a[1] * b[1]);
                }
            }
            for (m, to) in to.iter().enumerate().filter(|(_, t)| **t != NOWHERE) {
                matrix[*to as usize].re += e.signs[m / 6] * e.signs[m % 6] * k[m];
            }
        }
        for (to, v) in self.ring_places.iter().zip(&self.ring) {
            matrix[*to as usize].re += v;
        }
        if let Some(way) = way.filter(|w| w.w != 0.0) {
            for bar in &self.bars {
                for n in &bar.elements {
                    let e = &field.elements[*n];
                    let to = &self.places[*n - self.elements.start];
                    for p in &e.places {
                        let by = way.w * way.conductivity * p.weight;
                        for (m, to) in to.iter().enumerate().filter(|(_, t)| **t != NOWHERE) {
                            let (a, b) = (m / 6, m % 6);
                            matrix[*to as usize].im +=
                                by * p.values[a] * p.values[b] * e.signs[a] * e.signs[b];
                        }
                    }
                }
                // The voltage along the bar, which the rings leave.
                let by = way.current(bar.area) * way.back * way.conductivity;
                let count = bar.seen.len();
                for (m, to) in bar.places.iter().enumerate() {
                    matrix[*to as usize] += by * (bar.seen[m / count].1 * bar.seen[m % count].1);
                }
            }
        }
        let own = ComplexCsr {
            pattern: &self.pattern,
            values: matrix,
        };
        let factor = self.analysis.factor_complex(&own, stopped)?;
        let mut wave = vec![ZERO; self.unknowns];
        for (n, v) in &self.passing {
            wave[*n as usize] += *v;
        }
        let of_wave = factor.solve_checked(&own, &wave, LEFT)?;
        Ok(Solved {
            answer: self.found(&of_wave),
            matrix: own.values,
            factor,
            of_wave,
        })
    }

    /// The answer to `currents` in one conductor of each winding, the peaks.
    pub fn of_currents(
        &self,
        field: &Field,
        solved: &Solved,
        currents: &[c64; 3],
    ) -> Result<Vec<c64>, MachineError> {
        let mut right = vec![ZERO; self.unknowns];
        for e in &field.elements[self.elements.clone()] {
            let Some(r) = e.region else { continue };
            let turns = &field.region(r).filling.turns;
            let mut density = ZERO;
            for (t, i) in turns.iter().zip(currents) {
                density += *i * (*t / field.areas[r as usize]);
            }
            if density == ZERO {
                continue;
            }
            for p in &e.places {
                for i in (0..6).filter(|i| e.unknowns[*i] != NOWHERE) {
                    right[(e.unknowns[i] - self.first) as usize] +=
                        density * (p.weight * p.values[i] * e.signs[i]);
                }
            }
        }
        let own = ComplexCsr {
            pattern: &self.pattern,
            values: solved.matrix.clone(),
        };
        Ok(solved.factor.solve_checked(&own, &right, LEFT)?)
    }

    /// The flux through each winding in the computed part, V·s/mm.
    pub fn linkages(&self, field: &Field, a: &[c64]) -> [c64; 3] {
        let mut out = [ZERO; 3];
        for e in &field.elements[self.elements.clone()] {
            let Some(r) = e.region else { continue };
            let turns = &field.region(r).filling.turns;
            if turns.iter().all(|t| *t == 0.0) {
                continue;
            }
            let own = self.values(e, a);
            let mut sum = ZERO;
            for p in &e.places {
                for (v, n) in own.iter().zip(p.values) {
                    sum += *v * (p.weight * n);
                }
            }
            for (out, t) in out.iter_mut().zip(turns) {
                *out += sum * (*t / field.areas[r as usize]);
            }
        }
        out
    }

    /// Turns `nu` towards what the iron has in the field `a` by `part` of the
    /// way, and gives the largest change, as a part.
    pub fn bend(&self, field: &Field, a: &[c64], nu: &mut [Vec<f64>], part: f64) -> f64 {
        let mut largest = 0.0;
        for n in self.elements.clone() {
            let e = &field.elements[n];
            let Some(Law::Curve(curve)) = e.region.map(|r| &field.region(r).filling.law) else {
                continue;
            };
            let own = self.values(e, a);
            for (p, nu) in e.places.iter().zip(&mut nu[n]) {
                let mut slope = [ZERO; 2];
                for (v, d) in own.iter().zip(p.slopes) {
                    slope[0] += *v * d[0];
                    slope[1] += *v * d[1];
                }
                let b = slope[0].norm().hypot(slope[1].norm());
                let at = curve.at(b);
                let wanted = if b > 1e-15 { at.h / b } else { at.slope };
                let change = (wanted / *nu).ln();
                largest = kangal_field::larger(largest, change.abs());
                *nu *= (part * change).exp();
            }
        }
        largest
    }

    /// What flows in the bars in the field `a`.
    pub fn in_bars(&self, field: &Field, a: &[c64], way: &Way) -> InBars {
        let mut out = InBars::default();
        for bar in &self.bars {
            let mut seen = ZERO;
            for (n, s) in &bar.seen {
                seen += a[*n as usize] * *s;
            }
            let current = way.current(bar.area) * seen;
            // The voltage of a mm of the bar.
            let along = -(way.back * current);
            for n in &bar.elements {
                let e = &field.elements[*n];
                let own = self.values(e, a);
                let (mut heat, mut area) = (0.0, 0.0);
                for p in &e.places {
                    let mut value = ZERO;
                    for (v, n) in own.iter().zip(p.values) {
                        value += *v * n;
                    }
                    let push = along - c64::new(0.0, way.w) * value;
                    heat += 0.5 * p.weight * way.conductivity * push.norm().powi(2);
                    area += p.weight;
                }
                out.heat += heat;
                out.by_triangle.push((*n, heat / area));
            }
            out.currents.push((bar.region, current));
        }
        out
    }

    /// What of the unknowns of the field are its own.
    #[cfg(test)]
    pub fn own<'a>(&self, all: &'a [f64]) -> &'a [f64] {
        &all[self.first as usize..][..self.unknowns]
    }

    /// Puts the real part of `a`, `turn` rad later, where the field has its
    /// unknowns.
    pub fn place(&self, a: &[c64], turn: f64, out: &mut [f64]) {
        let (s, c) = turn.sin_cos();
        let to = &mut out[self.first as usize..][..self.unknowns];
        for (to, v) in to.iter_mut().zip(a) {
            *to = v.re * c - v.im * s;
        }
    }
}

#[derive(Default)]
pub(super) struct InBars {
    /// W for each mm of the computed part.
    pub heat: f64,
    /// Of each bar, by its region, the peak, A.
    pub currents: Vec<(u32, c64)>,
    /// W/mm³ in each of their triangles.
    pub by_triangle: Vec<(usize, f64)>,
}

/// At the places of every element: that of iron at 1 T, away from the foot of
/// its curve.
pub(super) fn at_first(field: &Field) -> Vec<Vec<f64>> {
    let own = |e: &Element| {
        let law = e.region.map(|r| &field.region(r).filling.law);
        let nu = match law {
            None => 1.0 / MU_0,
            Some(Law::Straight(mu)) => 1.0 / (MU_0 * mu),
            Some(Law::Curve(curve)) => curve.at(1e-6).h / 1e-6,
        };
        vec![nu; e.places.len()]
    };
    field.elements.iter().map(own).collect()
}

/// The peaks along both axes of what swings, from two moments a quarter of a
/// period apart.
pub(super) fn peaks(now: &[P], later: &[P]) -> Vec<P> {
    let one = |(a, b): (&P, &P)| [a[0].hypot(b[0]), a[1].hypot(b[1])];
    now.iter().zip(later).map(one).collect()
}
