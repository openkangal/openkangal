// SPDX-License-Identifier: AGPL-3.0-or-later
//! In bent elements a sum over other points than the solution has is another
//! number. The slopes are those of the numbers the solution gives, to the
//! last digits a difference leaves.

use super::*;

/// The slope of `value` at 0 without the error of the square of the step.
fn slope(value: impl Fn(f64) -> f64) -> f64 {
    let of = |h: f64| (value(h) - value(-h)) / (2.0 * h);
    (4.0 * of(5e-4) - of(1e-3)) / 3.0
}

/// A way for each node, another for every one.
fn ways(count: usize) -> Vec<[f64; 3]> {
    let one = |i: usize| [7.0, 11.0, 13.0].map(|k| (k * i as f64).sin());
    (0..count).map(one).collect()
}

/// The nodes `h` along their ways.
fn moved(mesh: &Mesh, h: f64) -> Mesh {
    let mut out = mesh.clone();
    for (p, w) in out.nodes.iter_mut().zip(ways(mesh.nodes.len())) {
        (0..3).for_each(|k| p[k] += h * w[k]);
    }
    out
}

/// How much the slopes say that does.
fn told(slopes: &[[f64; 3]]) -> f64 {
    let ways = ways(slopes.len());
    slopes.iter().zip(ways).map(|(s, w)| dot(*s, w)).sum()
}

fn arch() -> Mesh {
    ring(&[4.0, 6.0], [0.0, 2.0 * FRAC_PI_4], 2, 3.0)
}

fn foot(mesh: &Mesh, problem: &mut Problem) {
    problem.restrain_set(mesh, "y0", [true; 3], 0.0).unwrap();
}

#[test]
fn warm_bent_elements_are_followed_exactly() {
    let warm = |p: [f64; 3]| 40.0 + 25.0 * (0.7 * p[0] + p[1] * p[2]).sin();
    let part = Part::new(arch(), foot).warm_unevenly(warm);
    let tip = part.mesh.node_sets["y1"][0];
    let of = Of::Motion(tip, [0.6, 0.0, 0.8]);
    let (told, seen) = (
        told(&part.slopes(of)),
        slope(|h| part.value(&moved(&part.mesh, h), of)),
    );
    println!("motion: {told} for {seen}, {:e}", told / seen - 1.0);
    assert!((told / seen - 1.0).abs() < 1e-6);
}

#[test]
fn the_mass_of_bent_elements_is_followed_exactly() {
    let mesh = arch();
    let first = |mesh: &Mesh| {
        let mut problem = Problem::new(STEEL);
        foot(mesh, &mut problem);
        let options = SolveOptions::default();
        crate::modes(mesh, &problem, TONNES, 1, &options)
            .unwrap()
            .modes
    };
    let d = STEEL.d_matrix();
    let (_, slopes) = frequency(&mesh, &d, TONNES, &first(&mesh), &never).unwrap();
    let hertz = |h: f64| first(&moved(&mesh, h))[0].omega2.sqrt() / std::f64::consts::TAU;
    let (told, seen) = (told(&slopes), slope(hertz));
    println!("frequency: {told} for {seen}, {:e}", told / seen - 1.0);
    assert!((told / seen - 1.0).abs() < 1e-6);
}
