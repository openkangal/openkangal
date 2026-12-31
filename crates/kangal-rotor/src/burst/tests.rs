// SPDX-License-Identifier: AGPL-3.0-or-later
//! Discs, rings and arms against closed forms.

use super::*;
use std::f64::consts::TAU;

/// A polygon drawn in `[r, z]`, counter-clockwise with r to the right,
/// turned from one angle to another; closed at both ends unless it is whole.
#[derive(Default)]
struct Mesh {
    nodes: Vec<[f64; 3]>,
    triangles: Vec<[u32; 3]>,
}

impl Mesh {
    /// A box in cylinder coordinates.
    fn block(&mut self, r: [f64; 2], z: [f64; 2], angle: [f64; 2], pieces: usize) {
        let whole = angle[1] - angle[0] >= TAU - 1e-12;
        let first = self.nodes.len() as u32;
        let corners = [[r[0], z[0]], [r[1], z[0]], [r[1], z[1]], [r[0], z[1]]];
        let rows = if whole { pieces } else { pieces + 1 };
        for i in 0..rows {
            let a = angle[0] + (angle[1] - angle[0]) * i as f64 / pieces as f64;
            let on = |[r, z]: [f64; 2]| [r * a.cos(), r * a.sin(), z];
            self.nodes.extend(corners.map(on));
        }
        let at = |i: usize, k: usize| first + (4 * (i % rows) + k % 4) as u32;
        for i in 0..pieces {
            for k in 0..4 {
                let quad = [at(i, k), at(i + 1, k), at(i + 1, k + 1), at(i, k + 1)];
                self.triangles.push([quad[0], quad[1], quad[2]]);
                self.triangles.push([quad[0], quad[2], quad[3]]);
            }
        }
        if !whole {
            for (i, turned) in [(0, false), (pieces, true)] {
                for t in [[0, 1, 2], [0, 2, 3]] {
                    let [a, b, c] = t.map(|k| at(i, k));
                    self.triangles
                        .push(if turned { [a, c, b] } else { [a, b, c] });
                }
            }
        }
    }

    fn section(&self) -> Section {
        Section::of(&self.nodes, &self.triangles).unwrap()
    }
}

fn near(a: f64, b: f64, by: f64) {
    assert!((a / b - 1.0).abs() < by, "{a} for {b}");
}

fn steel(section: Section) -> Turning {
    Turning {
        section,
        density: 7850.0,
        tensile: 900.0,
    }
}

/// `ρ ω² (b³ - a³) / (3 (b - a))`.
#[test]
fn a_flat_disc_with_a_hole_has_its_mean_stress() {
    let mut m = Mesh::default();
    let (a, b) = (20.0, 100.0);
    m.block([a, b], [0.0, 10.0], [0.0, TAU], 360);
    let s = m.section();
    near(s.volume, PI * (b * b - a * a) * 10.0, 1e-3);
    near(s.moment, TAU * (b.powi(3) - a.powi(3)) / 3.0 * 10.0, 1e-3);
    near(s.ring, (b - a) * 10.0, 5e-3);
    near(s.radii[0], a, 1e-3);
    let speed = 20_000.0;
    let w = speed * PI / 30.0;
    let by_hand = 7850e-12 * w * w * (b.powi(3) - a.powi(3)) / (3.0 * (b - a));
    near(steel(s).mean_hoop(speed), by_hand, 5e-3);
}

/// Vanes pull at the ring but hold nothing.
#[test]
fn vanes_pull_and_do_not_hold() {
    let mut m = Mesh::default();
    m.block([30.0, 50.0], [0.0, 20.0], [0.0, TAU], 360);
    let bare = m.section();
    for i in 0..8 {
        let from = TAU * f64::from(i) / 8.0;
        m.block([50.0, 80.0], [5.0, 15.0], [from, from + 0.1], 4);
    }
    let s = m.section();
    near(s.ring, bare.ring, 0.02);
    let own = 0.8 * (80f64.powi(3) - 50f64.powi(3)) / 3.0 * 10.0;
    near(s.moment, bare.moment + own, 1e-3);
}

#[test]
fn a_part_of_a_turn_is_no_ring() {
    let mut m = Mesh::default();
    m.block([30.0, 50.0], [0.0, 20.0], [0.0, 3.0], 60);
    let own = steel(m.section());
    assert_eq!(own.section.ring, 0.0);
    assert_eq!(own.mean_hoop(1000.0), f64::INFINITY);
    assert_eq!(Section::of(&[], &[]), Err(OpenSurface));
}

#[test]
fn a_ring_bursts_where_its_stress_is_the_part_of_its_strength() {
    let mut m = Mesh::default();
    m.block([95.0, 105.0], [0.0, 10.0], [0.0, TAU], 360);
    let ring = steel(m.section());
    let set = Set {
        bodies: vec![ring],
        carried: (0.0, 0.0),
        factor: 0.8,
    };
    let speed = set.burst_speed();
    near(ring.mean_hoop(speed), 720.0, 1e-9);
    near(set.burst_alone(0), speed, 1e-9);
    // As much mass again at the middle of the ring: the root of a half.
    let mass = 7850e-9 * ring.section.volume;
    let loaded = Set {
        carried: (mass, 100.0),
        ..set
    };
    near(loaded.burst_speed(), speed / 2f64.sqrt(), 2e-3);
}

#[test]
fn the_factor_to_a_limit_follows_the_parabola() {
    let spin = [100.0, 50.0, 0.0, 0.0, 0.0, 10.0];
    let still = [0.0; 6];
    let von_mises = (100.0f64 * 100.0 + 50.0 * 50.0 - 100.0 * 50.0 + 3.0 * 100.0).sqrt();
    near(times_to(300.0, &still, &spin), 300.0 / von_mises, 1e-12);
    // Pressed where the spin pulls: it helps.
    let stays = [-40.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let pull = [80.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    near(times_to(200.0, &stays, &pull), 3.0, 1e-12);
    near(
        times_to(200.0, &[40.0, 0.0, 0.0, 0.0, 0.0, 0.0], &pull),
        2.0,
        1e-12,
    );
    assert_eq!(times_to(30.0, &stays, &pull), 0.0);
    assert_eq!(times_to(30.0, &still, &still), f64::INFINITY);
}
