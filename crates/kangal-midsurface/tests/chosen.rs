// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls that are told instead of found.

use glam::{DVec2, DVec3};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Plane;
use kangal_geom::prism::prism;
use kangal_geom::profile::{find_loops, regions, Curve2};
use kangal_midsurface::*;
use kangal_volmesh::MeshOptions;

fn extruded(points: &[[f64; 2]], height: f64) -> Solid {
    let curves: Vec<Curve2> = (0..points.len())
        .map(|n| Curve2::Line {
            a: DVec2::from_array(points[n]),
            b: DVec2::from_array(points[(n + 1) % points.len()]),
        })
        .collect();
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    prism(&plane, &regions(&find_loops(&curves, 1e-9)), 0.0, height).0
}

/// A sheet of 60 by 30, 2 thick, with a pad of 20 across its middle that makes
/// it 6 thick there.
fn padded() -> Solid {
    let outline = [
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 2.0],
        [40.0, 2.0],
        [40.0, 6.0],
        [20.0, 6.0],
        [20.0, 2.0],
        [0.0, 2.0],
    ];
    extruded(&outline, 30.0)
}

/// The largest face that looks along `n`.
fn face(solid: &Solid, n: DVec3) -> usize {
    let own = |f: &usize| {
        let p = solid.faces[*f].plane();
        p.is_some_and(|p| p.normal().dot(n) > 0.99)
    };
    let far = |f: &usize| solid.faces[*f].plane().map_or(0.0, |p| p.origin.dot(n));
    let all = (0..solid.faces.len()).filter(own);
    all.max_by(|a, b| far(a).total_cmp(&far(b))).unwrap()
}

fn walls(solid: &Solid, chosen: &[Chosen]) -> Result<Midsurface, MidsurfaceError> {
    midsurface_with(solid, &MeshOptions::new(4.0), &Thin::default(), chosen)
}

#[test]
fn a_pad_is_a_thicker_place_of_its_sheet() {
    let solid = padded();
    let alone = walls(&solid, &[]);
    assert!(matches!(alone, Err(MidsurfaceError::NotThin { .. })));
    let under = face(&solid, DVec3::NEG_Y);
    let m = walls(
        &solid,
        &[Chosen {
            faces: vec![under],
            thickness: Thickness::Everywhere,
            lies: Lies::Middle,
        }],
    )
    .unwrap();
    println!("{} of the volume", m.volume);
    assert!((m.volume - 1.0).abs() < 0.02);
    assert!(m.tops.iter().all(|f| *f == under));
    // All points are level, and the wall under each place is where it is drawn.
    assert!(m.points.iter().all(|p| (p.y - 1.0).abs() < 1e-9));
    for (n, t) in m.triangles.iter().enumerate() {
        let x = t.iter().map(|p| m.points[*p as usize].x).sum::<f64>() / 3.0;
        let (thick, off) = match (20.0..40.0).contains(&x) {
            // The top of the shell looks down.
            true => (6.0, -2.0),
            false => (2.0, 0.0),
        };
        assert!((m.thickness[n] - thick).abs() < 1e-6, "{x}");
        assert!((m.offsets[n] - off).abs() < 1e-6, "{x}: {}", m.offsets[n]);
    }
}

/// The side that was picked leads, though the other one is larger.
#[test]
fn a_typed_wall_keeps_the_side_that_was_picked() {
    let outline = [[0.0, 0.0], [60.0, 0.0], [59.0, 2.0], [1.0, 2.0]];
    let solid = extruded(&outline, 30.0);
    let (over, under) = (face(&solid, DVec3::Y), face(&solid, DVec3::NEG_Y));
    assert!(walls(&solid, &[]).unwrap().tops.iter().all(|f| *f == under));
    let chosen = |faces: Vec<usize>, lies| Chosen {
        faces,
        thickness: Thickness::Typed(3.0),
        lies,
    };
    // Both sides picked are one wall, not two.
    let m = walls(&solid, &[chosen(vec![over, under], Lies::Under)]).unwrap();
    assert!(m.tops.iter().all(|f| *f == over));
    assert!(m.thickness.iter().all(|t| (t - 3.0).abs() < 1e-12));
    assert!(m.offsets.iter().all(|o| (o + 0.5).abs() < 1e-6));
    assert!((m.volume - 1.0).abs() < 0.05, "{}", m.volume);
    let twice = [
        chosen(vec![over], Lies::Under),
        chosen(vec![over], Lies::Middle),
    ];
    assert!(matches!(
        walls(&solid, &twice),
        Err(MidsurfaceError::BadChoice(_))
    ));
}
