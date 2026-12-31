// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the wires outside the iron add to the inductance: the ends of the
//! coils and the rings of a cage, as thin wires in air with their image in
//! the face of the iron, by Neumann's integral
//! (docs/design/machines.md, "Outside the iron"). An estimate: some 20 %.

use crate::winding::Winding;
use kangal_electro::MU_0;
use std::f64::consts::{PI, TAU};

/// The distance at which a round wire of `section` mm² sees itself.
fn own_distance(section: f64) -> f64 {
    (section / PI).sqrt() * (-0.25_f64).exp()
}

/// Pieces of a coil end.
const PIECES: [f64; 2] = [24.0, 200.0];

/// The ends of the coils of one winding.
#[derive(Clone, Copy, Debug)]
pub struct CoilEnds<'a> {
    pub winding: &'a Winding,
    /// Through the middle of the conductors, mm.
    pub radius: f64,
    /// Of the conductors in one slot, mm².
    pub slot_area: f64,
    pub in_slot: f64,
    pub paths: usize,
    /// Wire from slot to slot at one end, mm.
    pub around_end: f64,
}

/// A bow from slot to slot that rises `height` from the iron: middles of its
/// pieces, and the pieces.
fn bow(radius: f64, span: f64, height: f64, pieces: usize) -> Vec<[[f64; 3]; 2]> {
    let at = |i: usize| {
        let t = PI * i as f64 / pieces as f64;
        let (s, c) = (0.5 * span * (1.0 - t.cos())).sin_cos();
        [radius * c, radius * s, height * t.sin()]
    };
    let piece = |i: usize| {
        let (a, b) = (at(i), at(i + 1));
        [
            [0, 1, 2].map(|k| 0.5 * (a[k] + b[k])),
            [0, 1, 2].map(|k| b[k] - a[k]),
        ]
    };
    (0..pieces).map(piece).collect()
}

fn length(of: &[[[f64; 3]; 2]]) -> f64 {
    let one = |p: &[[f64; 3]; 2]| p[1].iter().map(|v| v * v).sum::<f64>().sqrt();
    of.iter().map(one).sum()
}

impl CoilEnds<'_> {
    /// The coils: first slot, phase and sign.
    fn coils(&self) -> Vec<(usize, usize, f64)> {
        let w = self.winding;
        let all = (0..w.slots()).map(|j| (j, w.begins[j].0, w.begins[j].1));
        let is_one_layer = w.begins == w.ends;
        all.filter(|c| !is_one_layer || c.0 % 2 == 0).collect()
    }

    /// Of a phase with the two others carrying the current back, both ends of
    /// the machine, H.
    pub fn inductance(&self) -> f64 {
        let w = self.winding;
        let slots = w.slots();
        let coils = self.coils();
        let sides = 2.0 * coils.len() as f64 / slots as f64;
        let turns = self.in_slot / sides;
        let near = own_distance(self.slot_area / sides);
        let span = TAU * w.span as f64 / slots as f64;
        let chord = self.around_end.max(1e-6);
        let pieces = (1.5 * chord / near).clamp(PIECES[0], PIECES[1]) as usize;
        // As high as the length of the wire allows.
        let [mut low, mut high] = [0.0, chord];
        for _ in 0..50 {
            let middle = 0.5 * (low + high);
            match length(&bow(self.radius, span, middle, 48)) < chord {
                true => low = middle,
                false => high = middle,
            }
        }
        let own = bow(self.radius, span, 0.5 * (low + high), pieces);
        // By the slots from one coil to the other.
        let between = |slots_apart: usize| -> f64 {
            let (s, c) = (TAU * slots_apart as f64 / slots as f64).sin_cos();
            let turned = |[x, y, z]: [f64; 3]| [c * x - s * y, s * x + c * y, z];
            let other: Vec<_> = own.iter().map(|p| p.map(turned)).collect();
            let mut sum = 0.0;
            for [p, d] in &own {
                for [q, e] in &other {
                    let flat = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + near * near;
                    let along = d[0] * e[0] + d[1] * e[1];
                    let up = d[2] * e[2];
                    sum += (along + up) / (flat + (p[2] - q[2]).powi(2)).sqrt();
                    // The image goes the same way along the iron and the
                    // other way across it.
                    sum += (along - up) / (flat + (p[2] + q[2]).powi(2)).sqrt();
                }
            }
            MU_0 / (4.0 * PI) * sum
        };
        let table: Vec<f64> = (0..slots).map(between).collect();
        let mut linked = 0.0;
        for (j, _, sign) in coils.iter().filter(|c| c.1 == 0) {
            for (k, phase, other) in &coils {
                let current = if *phase == 0 { 1.0 } else { -0.5 };
                linked += sign * other * current * table[(k + slots - j) % slots];
            }
        }
        let paths = self.paths as f64;
        2.0 * turns * turns * linked / (paths * paths)
    }
}

/// Of the piece of one ring of a cage from bar to bar, H, while the current
/// goes `pairs` times round it as a sine. The ring lies on the iron.
pub fn ring_piece(radius: f64, section: f64, pairs: usize, bars: usize) -> f64 {
    let near = own_distance(section) / radius;
    let image = section.sqrt() / radius;
    let seen = around(near, pairs) + around(image.hypot(near), pairs);
    MU_0 * radius / (4.0 * PI) * TAU / bars as f64 * seen
}

/// `∫ cos(pφ) cos φ / √(4 sin²(φ/2) + e²) dφ` all round.
fn around(e: f64, pairs: usize) -> f64 {
    // φ = e sinh u spreads the places evenly over the peak.
    const PLACES: usize = 4000;
    let most = (PI / e).asinh();
    let step = most / PLACES as f64;
    let at = |i: usize| {
        let u = step * (i as f64 + 0.5);
        let x = e * u.sinh();
        let own = (pairs as f64 * x).cos() * x.cos();
        own * e * u.cosh() / (4.0 * (0.5 * x).sin().powi(2) + e * e).sqrt()
    };
    2.0 * step * (0..PLACES).map(at).sum::<f64>()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A round ring of round wire: `μ0 R (ln(8R/a) - 7/4)`.
    #[test]
    fn a_whole_ring_has_the_known_inductance() {
        let (radius, a) = (100.0_f64, 2.0_f64);
        let near = own_distance(PI * a * a) / radius;
        let own = MU_0 * radius / (4.0 * PI) * TAU * around(near, 0);
        let known = MU_0 * radius * ((8.0 * radius / a).ln() - 1.75);
        assert!((own / known - 1.0).abs() < 2e-3, "{own} {known}");
        // More poles, less flux, and it falls with the pieces.
        let of = |pairs, bars| ring_piece(radius, 100.0, pairs, bars);
        assert!(of(1, 28) > of(2, 28) && of(2, 28) > 0.0);
        assert!((of(2, 28) / of(2, 56) - 2.0).abs() < 1e-9);
    }

    #[test]
    fn coil_ends_grow_with_the_turns_squared_and_the_size() {
        let winding = Winding::new(36, 2, None, true).unwrap();
        let ends = CoilEnds {
            winding: &winding,
            radius: 60.0,
            slot_area: 100.0,
            in_slot: 40.0,
            paths: 1,
            around_end: 0.5 * PI * 60.0 * TAU * 9.0 / 36.0,
        };
        let own = ends.inductance();
        assert!(own > 0.0);
        let twice = CoilEnds {
            in_slot: 80.0,
            paths: 2,
            ..ends
        };
        assert!((twice.inductance() / own - 1.0).abs() < 1e-9);
        let large = CoilEnds {
            radius: 120.0,
            slot_area: 400.0,
            around_end: 2.0 * ends.around_end,
            ..ends
        };
        assert!((large.inductance() / own - 2.0).abs() < 1e-3);
    }
}
