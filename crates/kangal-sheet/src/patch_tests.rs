// SPDX-License-Identifier: AGPL-3.0-or-later
//! A triangle of a surface that is drawn curved.

use crate::{Memory, Metal, Patch, YieldLaw};
use glam::{DQuat, DVec3};

const HALF: f64 = 0.5;

fn metal() -> Metal {
    Metal {
        young: 200_000.0,
        poisson: 0.3,
        density: 7.85e-9,
        curve: vec![[0.0, 1e9]],
        yields: YieldLaw::even(),
    }
}

/// Three points through a wall 1 thick.
fn points() -> Vec<[f64; 2]> {
    let all = kangal_field::gauss(3);
    all.iter().map(|p| p.map(|v| HALF * v)).collect()
}

/// Places on a flat uneven patch, the neighbours outside.
const PLAN: [[f64; 2]; 6] = [
    [0.0, 0.0],
    [4.0, 0.3],
    [1.2, 3.6],
    [4.9, 3.8],
    [-2.6, 2.1],
    [2.3, -3.1],
];

fn on(height: impl Fn(f64, f64) -> f64) -> [DVec3; 6] {
    PLAN.map(|[x, y]| DVec3::new(x, y, height(x, y)))
}

/// Energy and the forces.
fn answers(patch: &Patch, at: &[DVec3; 6]) -> (f64, [DVec3; 6], Vec<[f64; 3]>) {
    let (metal, points) = (metal(), points());
    let mut memory = vec![Memory::default(); points.len()];
    let own = patch.push(&metal, &points, at, 1.0, &mut memory).unwrap();
    let mut energy = 0.0;
    for (layer, p) in own.layers.iter().zip(&points) {
        let both = layer.stress.iter().zip(layer.strain);
        energy += 0.5 * p[1] * patch.area * both.map(|(s, e)| s * e).sum::<f64>();
    }
    let strains = own.layers.iter().map(|l| l.strain).collect();
    (energy, own.forces, strains)
}

const DRAWN: fn(f64, f64) -> f64 = |x, y| 0.05 * x * x + 0.02 * x * y - 0.03 * y * y;
const NODES: [u32; 6] = [0, 1, 2, 3, 4, 5];

#[test]
fn as_drawn_and_turned_as_a_whole_it_is_free_of_strain() {
    let drawn = on(DRAWN);
    let patch = Patch::drawn(NODES, [true; 3], &drawn).unwrap();
    let turned = DQuat::from_rotation_y(1.1) * DQuat::from_rotation_z(0.7);
    let moved = drawn.map(|p| turned * p + DVec3::new(30.0, -5.0, 8.0));
    for at in [drawn, moved] {
        let (energy, forces, strains) = answers(&patch, &at);
        assert!(energy < 1e-12, "{energy}");
        assert!(forces.iter().all(|f| f.length() < 1e-6), "{forces:?}");
        assert!(strains.iter().flatten().all(|e| e.abs() < 1e-11));
    }
}

/// A flat drawing bent to each surface of the second degree: the strain is the
/// height over the middle times the curvature, on this uneven patch too.
#[test]
fn every_even_curvature_is_found() {
    let patch = Patch::drawn(NODES, [true; 3], &on(|_, _| 0.0)).unwrap();
    let small = 1e-6;
    let z = points()[2][0];
    // The first axis of the patch lies along its first side.
    let (sin, cos) = 0.3f64.atan2(4.0).sin_cos();
    let bent: [(fn(f64, f64) -> f64, [f64; 3]); 3] = [
        (|x, _| 0.5 * x * x, [1.0, 0.0, 0.0]),
        (|_, y| 0.5 * y * y, [0.0, 1.0, 0.0]),
        (|x, y| x * y, [0.0, 0.0, 1.0]),
    ];
    for (shape, [xx, yy, xy]) in bent {
        let (_, _, strains) = answers(&patch, &on(|x, y| small * shape(x, y)));
        let want = [
            xx * cos * cos + yy * sin * sin + 2.0 * xy * sin * cos,
            xx * sin * sin + yy * cos * cos - 2.0 * xy * sin * cos,
            2.0 * ((yy - xx) * sin * cos + xy * (cos * cos - sin * sin)),
        ];
        for (got, want) in strains[2].iter().zip(want) {
            assert!((got + z * small * want).abs() < 1e-3 * z * small, "{got}");
        }
    }
}

/// The forces of a triangle drawn curved are the slopes of its energy, and make
/// no force or moment among themselves; with a free side too.
#[test]
fn forces_are_the_slopes_of_the_energy() {
    let drawn = on(DRAWN);
    for has in [[true; 3], [true, false, true]] {
        let patch = Patch::drawn(NODES, has, &drawn).unwrap();
        let mut at = on(|x, y| 0.02 * x * x - 0.05 * x * y + 0.04 * y * y);
        for (n, p) in at.iter_mut().enumerate() {
            *p *= 1.01;
            p.x += 0.02 * (7.3 * n as f64).sin();
        }
        let (_, forces, _) = answers(&patch, &at);
        let size = forces.iter().map(|f| f.length()).fold(0.0, f64::max);
        let sum: DVec3 = forces.iter().sum();
        let moment: DVec3 = forces.iter().zip(at).map(|(f, x)| x.cross(*f)).sum();
        assert!(sum.length() < 1e-9 * size && moment.length() < 1e-8 * size);
        for n in 0..6 {
            for axis in [DVec3::X, DVec3::Y, DVec3::Z] {
                let energy = |by: f64| {
                    let mut moved = at;
                    moved[n] += by * axis;
                    answers(&patch, &moved).0
                };
                let slope = (energy(1e-5) - energy(-1e-5)) / 2e-5;
                let force = forces[n].dot(axis);
                assert!((slope - force).abs() < 1e-5 * size, "{n}: {slope} {force}");
            }
        }
    }
}
