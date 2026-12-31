// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the averaged bending of a seam.

use super::*;
use std::f64::consts::TAU;

fn line(lengths: &[f64], from: V3, along: V3) -> Vec<SeamPiece> {
    let mut at = 0.0;
    let piece = |length: &f64| {
        at += length;
        SeamPiece {
            at: add_scaled(from, at - 0.5 * length, along),
            along,
            normal: [0.0, 0.0, 1.0],
            length: *length,
        }
    };
    lengths.iter().map(piece).collect()
}

fn moment(pieces: &[SeamPiece], bending: &[f64]) -> f64 {
    pieces.iter().zip(bending).map(|(p, b)| p.length * b).sum()
}

#[test]
fn the_moment_of_the_seam_stays_and_what_is_even_stays_even() {
    let pieces = line(&[3.0, 5.0, 4.0, 2.0, 6.0], [0.0; 3], [1.0, 0.0, 0.0]);
    let raw = [4.0, -7.0, 12.0, 0.5, 3.0];
    for reach in [0.5, 6.0, 15.0, 20.0, 500.0] {
        let got = averaged_bending(&pieces, &raw, reach);
        let (a, b) = (moment(&pieces, &got), moment(&pieces, &raw));
        assert!((a - b).abs() < 1e-11, "{reach}: {a} {b}");
        for b in averaged_bending(&pieces, &[2.5; 5], reach) {
            assert!((b - 2.5).abs() < 1e-12, "{reach}: {b}");
        }
    }
    assert_eq!(averaged_bending(&pieces, &raw, 0.0), raw);
}

/// Values that jump from piece to piece, as a coarse mesh gives them, come
/// close to the course they jump about.
#[test]
fn jumps_from_piece_to_piece_go() {
    let pieces = line(&[5.0; 12], [0.0; 3], [0.0, 1.0, 0.0]);
    let raw: Vec<f64> = (0..12).map(|i| [16.0, 4.0][i % 2]).collect();
    for b in &averaged_bending(&pieces, &raw, 10.0)[2..10] {
        assert!((b - 10.0).abs() < 1e-9, "{b}");
    }
}

/// Nothing passes round a corner; round a circle it passes everywhere, also
/// where the path begins, and whichever way the pieces point.
#[test]
fn a_corner_parts_and_a_circle_does_not() {
    let mut pieces = line(&[5.0; 4], [0.0; 3], [1.0, 0.0, 0.0]);
    pieces.extend(line(&[5.0; 4], [20.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
    let raw = [1.0, 1.0, 1.0, 1.0, 9.0, 9.0, 9.0, 9.0];
    let got = averaged_bending(&pieces, &raw, 8.0);
    assert!(got.iter().zip(raw).all(|(g, r)| (g - r).abs() < 1e-12));

    for way in [1.0, -1.0] {
        let count = 24;
        let length = 2.0 * 10.0 * (0.5 * TAU / count as f64).sin();
        let circle: Vec<SeamPiece> = (0..count)
            .map(|i| {
                let (s, c) = (TAU * i as f64 / count as f64).sin_cos();
                SeamPiece {
                    at: [10.0 * c, 10.0 * s, 0.0],
                    along: [-way * s, way * c, 0.0],
                    normal: [0.0, 0.0, 1.0],
                    length,
                }
            })
            .collect();
        let mut raw = vec![0.0; count];
        raw[0] = 6.0;
        let got = averaged_bending(&circle, &raw, length);
        assert!(
            (got[1] - got[count - 1]).abs() < 1e-12 && got[1] > 0.5,
            "{got:?}"
        );
        assert!((moment(&circle, &got) - moment(&circle, &raw)).abs() < 1e-11);
    }
}
