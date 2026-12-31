// SPDX-License-Identifier: AGPL-3.0-or-later
//! What follows from a field: torque, the flux through the windings, flux
//! densities, what the magnets stand.

use super::element::shown;
use super::plan::part_along;
use super::{Element, Field, State, PHASES};
use crate::plane::{length, turned, P};
use kangal_electro::MU_0;

/// The field against a magnet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Against {
    /// The strongest, A/mm.
    pub strongest: f64,
    /// The part of the magnets' area where it passes the limit asked for.
    pub beyond: f64,
}

/// The computed part as a picture: triangles over their corners, those of
/// neighbours with other fillings apart.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    /// As drawn.
    pub points: Vec<P>,
    pub triangles: Vec<[u32; 3]>,
    /// The region of each point; `None`: air.
    pub region: Vec<Option<u32>>,
    /// Does it turn?
    pub turns: Vec<bool>,
    /// The elements around each point.
    around: Vec<Vec<(u32, u8)>>,
}

impl Field {
    fn own(&self, e: &Element, a: &[f64]) -> [f64; 6] {
        std::array::from_fn(|i| match e.unknowns[i] {
            u32::MAX => 0.0,
            u => e.signs[i] * a[u as usize],
        })
    }

    /// N·m for each mm of length, on the rotor, to the left; whole machine.
    pub fn torque(&self, s: &State) -> f64 {
        let on = self
            .on_ring
            .each_ref()
            .map(|r| -> Vec<f64> { r.iter().map(|u| s.potential[*u as usize]).collect() });
        let [inner, outer] = self.circles(s.angle);
        let own = self.ring.torque(inner, &on[0], outer, &on[1]);
        let own = if self.plan.inner_turns { own } else { -own };
        self.plan.sectors as f64 * own
    }

    /// Of the circle in the middle of the gap, mm.
    pub fn gap_radius(&self) -> f64 {
        let [low, high] = self.plan.circles();
        (low * high).sqrt()
    }

    /// The flux density there at the angles `at`, outwards and to the left,
    /// V·s/mm², of the waves up to `most` round the axis.
    pub fn gap_flux(&self, s: &State, at: &[f64], most: usize) -> Vec<[f64; 2]> {
        let on = self
            .on_ring
            .each_ref()
            .map(|r| -> Vec<f64> { r.iter().map(|u| s.potential[*u as usize]).collect() });
        let [inner, outer] = self.circles(s.angle);
        let flux = self.ring.flux(inner, &on[0], outer, &on[1], most as f64);
        at.iter().map(|x| flux.at(*x)).collect()
    }

    /// V·s for each mm of length: the flux through all conductors of each
    /// winding in series; whole machine.
    pub fn linkages(&self, s: &State) -> [f64; PHASES] {
        let mut out = [0.0; PHASES];
        for e in &self.elements {
            let Some(r) = e.region else { continue };
            let turns = &self.region(r).filling.turns;
            if turns.iter().all(|t| *t == 0.0) {
                continue;
            }
            let own = self.own(e, &s.potential);
            let mut sum = 0.0;
            for p in &e.places {
                let value: f64 = own.iter().zip(p.values).map(|(a, n)| a * n).sum();
                sum += p.weight * value;
            }
            for (out, t) in out.iter_mut().zip(turns) {
                *out += self.plan.sectors as f64 * t * sum / self.areas[r as usize];
            }
        }
        out
    }

    /// The flux density in the middle of every triangle, V·s/mm², as seen from
    /// its own side of the gap.
    pub fn flux(&self, s: &State) -> Vec<P> {
        let middle = |e: &Element| {
            let own = self.own(e, &s.potential);
            // The middle of a parabola's slopes: the mean over the triangle.
            let (mut sum, mut area) = ([0.0; 2], 0.0);
            for p in &e.places {
                area += p.weight;
                for i in 0..6 {
                    sum[0] += p.weight * own[i] * p.slopes[i][1];
                    sum[1] -= p.weight * own[i] * p.slopes[i][0];
                }
            }
            sum.map(|v| v / area)
        };
        self.elements.iter().map(middle).collect()
    }

    /// mm², of every triangle.
    pub fn triangle_areas(&self) -> Vec<f64> {
        let area = |e: &Element| e.places.iter().map(|p| p.weight).sum();
        self.elements.iter().map(area).collect()
    }

    pub fn region_of(&self, triangle: usize) -> Option<u32> {
        self.elements[triangle].region
    }

    pub fn is_turning(&self, triangle: usize) -> bool {
        self.turns(triangle)
    }

    /// The corners of a triangle as drawn.
    pub fn corners_of(&self, triangle: usize) -> [P; 3] {
        let (half, n) = if triangle < self.outer_from {
            (&self.halves[0], triangle)
        } else {
            (&self.halves[1], triangle - self.outer_from)
        };
        let t = half.mesh.mesh.triangles[n];
        [0, 1, 2].map(|k| half.mesh.mesh.nodes[t[k] as usize])
    }

    /// The field against the magnets, and where it passes `limit`, A/mm.
    pub fn against_magnets(&self, s: &State, limit: Option<f64>) -> Against {
        let mut out = Against::default();
        let mut area = 0.0;
        for e in &self.elements {
            let Some(remanence) = e.remanence else {
                continue;
            };
            let own = self.own(e, &s.potential);
            let mu = match self
                .region(e.region.expect("a magnet has a region"))
                .filling
                .law
            {
                super::Law::Straight(mu) => MU_0 * mu,
                super::Law::Curve(_) => continue,
            };
            for (p, br) in e.places.iter().zip(remanence) {
                let mut b = [0.0; 2];
                for i in 0..6 {
                    b[0] += own[i] * p.slopes[i][1];
                    b[1] -= own[i] * p.slopes[i][0];
                }
                let h = -(part_along(b, br) - length(br)) / mu;
                out.strongest = kangal_field::larger(out.strongest, h);
                area += p.weight;
                if limit.is_some_and(|l| h > l) {
                    out.beyond += p.weight;
                }
            }
        }
        if area > 0.0 {
            out.beyond /= area;
        }
        out
    }

    /// The flux density at `p` as the section stands at the angle of `s`,
    /// V·s/mm²; `None` in the ring without elements or outside. `p` has to lie in
    /// the computed part.
    pub fn flux_at(&self, s: &State, p: P) -> Option<P> {
        let turning = |inner: bool| inner == self.plan.inner_turns;
        for (n, e) in self.elements.iter().enumerate() {
            let turn = if turning(n < self.outer_from) {
                s.angle
            } else {
                0.0
            };
            let q = turned(p, -turn);
            let c = self.corners_of(n);
            let cross = |a: P, b: P| (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
            let all = cross(c[0], c[1]) + cross(c[1], c[2]) + cross(c[2], c[0]);
            let share = [cross(c[1], c[2]), cross(c[2], c[0]), cross(c[0], c[1])];
            if share.iter().any(|v| *v < 0.0) {
                continue;
            }
            // Linear inside a straight triangle: from its corners.
            let own = self.own(e, &s.potential);
            let nodes = self.nodes_of(n);
            let mut b = [0.0; 2];
            for (w, at) in share.iter().zip(shown(&nodes)) {
                for i in 0..6 {
                    b[0] += w / all * own[i] * at.slopes[i][1];
                    b[1] -= w / all * own[i] * at.slopes[i][0];
                }
            }
            return Some(turned(b, turn));
        }
        None
    }

    fn nodes_of(&self, triangle: usize) -> [P; 6] {
        let (half, n) = if triangle < self.outer_from {
            (&self.halves[0], triangle)
        } else {
            (&self.halves[1], triangle - self.outer_from)
        };
        half.mesh.mesh.triangles[n].map(|v| half.mesh.mesh.nodes[v as usize])
    }

    /// The computed part as a picture.
    pub fn sheet(&self) -> Sheet {
        let mut out = Sheet::default();
        let mut known = std::collections::HashMap::new();
        for (n, e) in self.elements.iter().enumerate() {
            let outer = n >= self.outer_from;
            let half = &self.halves[usize::from(outer)];
            let own = half.mesh.mesh.triangles[n - if outer { self.outer_from } else { 0 }];
            let tri = [0u8, 1, 2].map(|k| {
                let node = own[k as usize];
                let at = *known.entry((outer, node, e.region)).or_insert_with(|| {
                    out.points.push(half.mesh.mesh.nodes[node as usize]);
                    out.region.push(e.region);
                    out.turns.push(self.turns(n));
                    out.around.push(Vec::new());
                    out.points.len() as u32 - 1
                });
                out.around[at as usize].push((n as u32, k));
                at
            });
            out.triangles.push(tri);
        }
        out
    }

    /// At the points of `sheet`, as the section stands at the angle of `s`: the
    /// flux density, V·s/mm², and the potential, V·s/mm.
    pub fn on_sheet(&self, s: &State, sheet: &Sheet) -> (Vec<P>, Vec<f64>) {
        let at = |n: usize, e: &Element| {
            let own = self.own(e, &s.potential);
            let turn = if self.turns(n) { s.angle } else { 0.0 };
            let places = shown(&self.nodes_of(n));
            [0, 1, 2].map(|k: usize| {
                let mut b = [0.0; 2];
                for i in 0..6 {
                    b[0] += own[i] * places[k].slopes[i][1];
                    b[1] -= own[i] * places[k].slopes[i][0];
                }
                (turned(b, turn), own[k])
            })
        };
        let all: Vec<[(P, f64); 3]> = (self.elements.iter().enumerate())
            .map(|(n, e)| at(n, e))
            .collect();
        let mean = |around: &Vec<(u32, u8)>| {
            let (mut b, mut a) = ([0.0; 2], 0.0);
            for (n, k) in around {
                let own = all[*n as usize][*k as usize];
                b[0] += own.0[0];
                b[1] += own.0[1];
                a = own.1;
            }
            (b.map(|v| v / around.len() as f64), a)
        };
        sheet.around.iter().map(mean).unzip()
    }
}
