// SPDX-License-Identifier: AGPL-3.0-or-later
//! The place the waves of an antenna seem to come from: the middle of the
//! balls on which their phase is the same, as nearly as there is one.

use super::{directions, FarField};
use crate::scatter::Matrix;
use crate::vector::{dot, C3, J, ONE};
use faer::c64;
use kangal_field::vec3::V3;
use std::f64::consts::TAU;

/// Directions from the middle of the cone to its rim, and around.
const RINGS: usize = 12;
const AROUND: usize = 24;
/// Corrections after each ring that is added: so a phase never runs ahead of
/// what is known by half a turn.
const TURNS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhaseCentre {
    /// mm, from the middle of the room.
    pub at: V3,
    /// rad: how far the phase is from that of waves from there, the root of
    /// the mean square by power.
    pub rest: f64,
}

impl FarField {
    /// Within `cone` rad around the direction `theta`, `phi`, for the field
    /// that points as it does in the middle; `None` where nothing is sent.
    pub fn phase_centre(&self, [theta, phi]: [f64; 2], cone: f64) -> Option<PhaseCentre> {
        let [ray, first, second] = directions(theta, phi);
        let wanted: C3 = self.at(ray);
        if !(crate::vector::square(wanted) > 0.0) {
            return None;
        }
        // What is sent along the wanted direction, by rings.
        let mut seen: Vec<(V3, c64)> = Vec::new();
        for ring in 0..=RINGS {
            let (sin, cos) = (cone * ring as f64 / RINGS as f64).sin_cos();
            let count = if ring == 0 { 1 } else { AROUND };
            for i in 0..count {
                let (up, side) = (TAU * i as f64 / count as f64).sin_cos();
                let n = [0, 1, 2].map(|k| cos * ray[k] + sin * (side * first[k] + up * second[k]));
                if !self.is_open(n) {
                    continue;
                }
                // The wanted one without what points along the ray; its length
                // only weighs.
                let out = dot(n, wanted);
                let own = [0, 1, 2].map(|k| wanted[k] - out * n[k]);
                let e = self.at(n);
                let part: c64 = e.iter().zip(own).map(|(e, o)| *e * o.conj()).sum();
                // The area of the ring.
                let weight = if ring == 0 { 0.25 } else { ring as f64 };
                seen.push((n, part * weight.sqrt()));
            }
        }
        let k = self.wave_number;
        let mut x = [0.0, 0.0, 0.0, seen[0].1.arg()];
        // Some rings may lack directions behind a mirror.
        for step in 1..=RINGS {
            let within = seen.len().min(1 + step * AROUND);
            for _ in 0..TURNS {
                let change = fitted(&seen[..within], k, &x, ray)?;
                x.iter_mut().zip(change).for_each(|(x, c)| *x += c);
            }
        }
        let (mut sum, mut all) = (0.0, 0.0);
        for (n, e) in &seen {
            sum += e.norm_sqr() * off(*n, *e, k, &x).powi(2);
            all += e.norm_sqr();
        }
        Some(PhaseCentre {
            at: [x[0], x[1], x[2]],
            rest: (sum / all).sqrt(),
        })
    }
}

/// By how much the phase is ahead of that of waves from `x`, within half a
/// turn.
fn off(n: V3, e: c64, k: f64, x: &[f64; 4]) -> f64 {
    let wanted = k * (x[0] * n[0] + x[1] * n[1] + x[2] * n[2]) + x[3];
    (e * (J * -wanted).exp()).arg()
}

/// The change of place and phase with the least square of what is left. In a
/// narrow cone the way along the ray can hardly be told from the phase: a
/// little weight holds it.
fn fitted(seen: &[(V3, c64)], k: f64, x: &[f64; 4], ray: V3) -> Option<[f64; 4]> {
    let mut m = [[0.0; 4]; 4];
    let mut side = [0.0; 4];
    let mut all = 0.0;
    for (n, e) in seen {
        let w = e.norm_sqr();
        let row = [k * n[0], k * n[1], k * n[2], 1.0];
        let left = off(*n, *e, k, x);
        for i in 0..4 {
            for j in 0..4 {
                m[i][j] += w * row[i] * row[j];
            }
            side[i] += w * row[i] * left;
        }
        all += w;
    }
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] += 1e-9 * all * k * k * (ray[i] * ray[j] + f64::from(u8::from(i == j)));
        }
    }
    let mut column = vec![side.iter().map(|v| ONE * *v).collect::<Vec<c64>>()];
    let a = Matrix::of(4, |i, j| ONE * m[i][j]);
    a.solve_columns(&mut column)?;
    Some(std::array::from_fn(|i| column[0][i].re))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{dipole, far};
    use std::f64::consts::PI;

    /// A dipole that is moved by several waves is found where it stands.
    #[test]
    fn a_dipole_is_where_its_phase_says() {
        let at = [3.0, -120.0, 400.0];
        let f = far(vec![dipole(at, 0)], Vec::new());
        // A wave is 314 mm long.
        let found = f.phase_centre([0.0, 0.0], PI / 3.0).unwrap();
        for (a, b) in found.at.iter().zip(at) {
            assert!((a - b).abs() < 1e-3, "{:?}", found.at);
        }
        assert!(found.rest < 1e-6);
    }

    /// Two of them apart along the ray have no one place.
    #[test]
    fn two_dipoles_have_no_single_centre() {
        // Equal ones have it between them.
        let mut second = dipole([0.0, 0.0, 150.0], 0);
        second.electric = second.electric.map(|v| v * 0.5);
        let two = vec![dipole([0.0; 3], 0), second];
        let found = far(two, Vec::new()).phase_centre([0.0, 0.0], 1.4).unwrap();
        assert!(found.rest > 1e-3, "{found:?}");
    }
}
