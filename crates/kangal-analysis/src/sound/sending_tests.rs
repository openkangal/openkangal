// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::{mesh, MeshSpec, Watch};
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_box;
use kangal_sound::radiation::Around;

/// A block that is pushed along X moves its two ends out and in, and the
/// others not at all; one that swells moves all out.
#[test]
fn patterns_move_the_triangles_of_the_skin() {
    let block = make_box(&Frame::WORLD, 40.0, 30.0, 20.0).unwrap();
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let meshed = mesh(&block, &MeshSpec::of_size(10.0), &mut watch).unwrap();
    let (surface, faces) = skin_mesh(&block, 15.0, &|_| true, || false).unwrap();
    assert_eq!(surface.triangles.len(), faces.len());
    let skin = Skin::of(&surface, Around::Free).unwrap();
    let area: f64 = skin.pieces.iter().map(|p| p.area).sum();
    assert!((area - 2.0 * (1200.0 + 800.0 + 600.0)).abs() < 1e-6);

    let nodes = meshed.places();
    let push = [1.0, 0.0, 0.0].repeat(nodes.len());
    let swell: Vec<f64> = nodes.iter().flat_map(|p| p.to_array()).collect();
    let out = moved_out(&[&meshed], &[&push, &swell, &[]], &skin).unwrap();
    for (i, piece) in skin.pieces.iter().enumerate() {
        assert!((out[0][i] - piece.normal[0]).abs() < 1e-9);
        assert!((out[1][i] - dot(piece.centre, piece.normal)).abs() < 1e-9);
        assert_eq!(out[2][i], 0.0);
    }
    // The volume moved is that of the block, three times.
    let volume: f64 = (skin.pieces.iter().zip(&out[1]))
        .map(|(p, u)| p.area * u)
        .sum();
    assert!((volume - 3.0 * 24_000.0).abs() < 1e-6);
}
