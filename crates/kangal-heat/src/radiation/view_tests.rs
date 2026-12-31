// SPDX-License-Identifier: AGPL-3.0-or-later
//! Views against closed forms.

use super::facets::Patch;
use super::lambert::Triangle;
use super::mirrors::{images, Image};
use super::model::Mirror;
use super::rays::Obstacles;
use super::view::{make_whole, Scene};
use std::f64::consts::PI;

/// A parallelogram in `n` by `n` pieces as one patch, its front where
/// `u × v` points.
fn sheet(at: [f64; 3], u: [f64; 3], v: [f64; 3], n: usize) -> Patch {
    let p = |i: usize, j: usize| {
        let (a, b) = (i as f64 / n as f64, j as f64 / n as f64);
        [0, 1, 2].map(|k| at[k] + a * u[k] + b * v[k])
    };
    let mut out = Patch::default();
    for i in 0..n {
        for j in 0..n {
            let (a, b, c, d) = (p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1));
            out.triangles.extend([[a, b, c], [a, c, d]]);
        }
    }
    out.area = out.flat_area();
    out
}

fn views(patches: &[Patch], mirrors: &[Mirror], things: Vec<Triangle>) -> Vec<f64> {
    let all = images(mirrors, [0.0; 3], 1.0);
    let scene = Scene::new(patches, mirrors, all, Obstacles::new(things));
    scene.areas(&|| false).expect("not stopped")
}

const X: [f64; 3] = [1.0, 0.0, 0.0];
const Y: [f64; 3] = [0.0, 1.0, 0.0];
const Z: [f64; 3] = [0.0, 0.0, 1.0];

/// Two unit squares facing each other at a distance of one.
fn opposite() -> f64 {
    let s = 2f64.sqrt();
    let logs = (4.0f64 / 3.0).sqrt().ln();
    2.0 / PI * (logs + 2.0 * s * (1.0 / s).atan() - 2.0 * 1f64.atan())
}

#[test]
fn squares_that_face_or_touch() {
    let floor = sheet([0.0; 3], X, Y, 4);
    let roof = sheet(Z, Y, X, 3);
    let wall = sheet([0.0; 3], Y, Z, 4);
    let f = views(&[floor, roof, wall], &[], Vec::new());
    println!("on squares: {:.6} and {:.6}", f[1], f[2]);
    assert!((f[1] - opposite()).abs() < 2e-4, "{} {}", f[1], opposite());
    // What the other five sides of a cube leave.
    let beside = (1.0 - opposite()) / 4.0;
    assert!((f[2] - beside).abs() < 1e-3, "{} {beside}", f[2]);
    assert_eq!(f[1], f[3]);
}

#[test]
fn a_screen_hides_what_is_behind_it() {
    let pair = || [sheet([0.0; 3], X, Y, 4), sheet(Z, Y, X, 4)];
    let whole = sheet([-1.0, -1.0, 0.5], [3.0, 0.0, 0.0], [0.0, 3.0, 0.0], 1);
    assert_eq!(views(&pair(), &[], whole.triangles)[1], 0.0);
    // Half a screen between equal squares leaves, by symmetry of what it
    // hides, less than all and more than nothing; from the middle plane of
    // each square on it hides every line that crosses it.
    let half = sheet([0.0, -1.0, 0.5], [0.5, 0.0, 0.0], [0.0, 3.0, 0.0], 1);
    let half_seen = views(&pair(), &[], half.triangles)[1];
    let other = sheet([0.5, -1.0, 0.5], [0.5, 0.0, 0.0], [0.0, 3.0, 0.0], 1);
    let other_seen = views(&pair(), &[], other.triangles)[1];
    println!("on half screens: {half_seen:.5} and {other_seen:.5}");
    // Every line passes one half or the other.
    assert!((half_seen + other_seen - opposite()).abs() < 0.02 * opposite());
    assert!((half_seen - other_seen).abs() < 0.02 * opposite());
}

#[test]
fn a_quarter_with_mirrors_sees_as_the_whole() {
    let quarter = |z: f64, up: bool| {
        let (u, v) = ([0.5, 0.0, 0.0], [0.0, 0.5, 0.0]);
        let at = [0.5, 0.5, z];
        if up {
            sheet(at, u, v, 3)
        } else {
            sheet(at, v, u, 3)
        }
    };
    let mirrors = [X, Y].map(|normal| Mirror {
        point: [0.5, 0.5, 0.0],
        normal,
    });
    let f = views(&[quarter(0.0, true), quarter(1.0, false)], &mirrors, vec![]);
    println!("on a quarter: {:.6}", 4.0 * f[1]);
    assert!((4.0 * f[1] - opposite()).abs() < 3e-4);
}

#[test]
fn views_are_made_whole() {
    let mut a = vec![0.0, 0.97, 1.02, 0.97, 0.0, 1.0, 1.02, 1.0, 1.03];
    let own = [2.0, 2.0, 3.0];
    let (missed, left) = make_whole(&mut a, &own, true);
    assert!(missed.mean > 0.0 && missed.mean < 0.03);
    assert_eq!(left, [0.0; 3]);
    for i in 0..3 {
        let sum: f64 = a[3 * i..3 * i + 3].iter().sum();
        assert!((sum - own[i]).abs() < 1e-12);
        (0..3).for_each(|j| assert_eq!(a[3 * i + j], a[3 * j + i]));
    }
    let mut b = vec![0.0, 0.5, 0.5, 0.0];
    let (missed, left) = make_whole(&mut b, &[1.0, 1.0], false);
    assert_eq!((missed.mean, left), (0.0, vec![0.5, 0.5]));
}

#[test]
fn mirrors_make_as_many_images_as_there_are() {
    let at = |normal: [f64; 3], point: [f64; 3]| Mirror { point, normal };
    let count = |m: &[Mirror]| images(m, [0.3; 3], 1.0).len();
    assert_eq!(count(&[]), 1);
    assert_eq!(
        count(&[at(X, [0.0; 3]), at(Y, [0.0; 3]), at(Z, [0.0; 3])]),
        8
    );
    // Two that face each other go on until it is enough.
    assert_eq!(count(&[at(X, [0.0; 3]), at([-1.0, 0.0, 0.0], X)]), 25);
    assert!(images(&[], [0.0; 3], 1.0).iter().all(Image::is_the_thing));
}
