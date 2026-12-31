// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places on element faces with bent edges, and how large a face counts
//! (docs/design/mesh-connections.md).

use super::super::vec3::V3;
use super::{face_shape, place_on, FACE_NODES};

/// A flat face whose edges bow by `bow` of their length.
fn bowed(bow: f64) -> [V3; FACE_NODES] {
    [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.5, -bow, 0.0],
        [0.5 + bow, 0.5, 0.0],
        [0.0, 0.5 - bow, 0.0],
        [0.0; 3],
        [0.0; 3],
    ]
}

fn on(x: &[V3; FACE_NODES], count: usize, at: [f64; 2]) -> V3 {
    let shape = face_shape(count, at);
    [0, 1, 2].map(|k| shape.iter().zip(x).map(|(s, x)| s * x[k]).sum())
}

#[test]
fn a_place_on_a_bowed_face_is_found_again() {
    let mut worst = 0.0f64;
    for bow in [0.001, 0.02, 0.1] {
        let x = bowed(bow);
        for at in [[0.2, 0.3], [0.05, 0.9], [0.6, 0.35], [1.0, 0.0]] {
            let start = [at[0] + 0.05, at[1] - 0.05];
            let found = place_on(&x, 6, on(&x, 6, at), start).unwrap();
            worst = worst.max((found[0] - at[0]).hypot(found[1] - at[1]));
        }
    }
    println!("place off by {worst:.1e}");
    assert!(worst < 1e-10);
}

/// A face pressed into a line has no place for a point: that is said, not
/// guessed.
#[test]
fn a_face_without_width_has_no_place() {
    let mut x = bowed(0.0);
    x.iter_mut().for_each(|p| p[1] = 0.0);
    assert_eq!(place_on(&x, 6, [0.3, 0.2, 0.0], [0.3, 0.3]), None);
}

/// A face with four sides that are not parallel: its middle is not where the
/// middles of its two halves say.
#[test]
fn a_place_on_a_skew_four_sided_face_is_found_again() {
    let mut x = [[0.0; 3]; FACE_NODES];
    x[..4].copy_from_slice(&[
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [1.5, 1.0, 0.0],
        [0.0, 1.4, 0.0],
    ]);
    for at in [[0.2, 0.3], [0.5, 0.5], [0.9, 0.95], [1.0, 0.0]] {
        let found = place_on(&x, 4, on(&x, 4, at), [0.4, 0.6]).unwrap();
        assert!((found[0] - at[0]).hypot(found[1] - at[1]) < 1e-10);
    }
}
