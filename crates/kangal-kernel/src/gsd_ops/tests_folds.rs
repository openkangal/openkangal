// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where an offset cannot follow a sheet, against a wave worked out by hand
//! and two walls that face each other.

use super::folds::folds;
use crate::body::extrude_sheet;
use crate::brep::Solid;
use crate::bspline::BsplineSurface;
use crate::geom::Plane;
use crate::gsd_surface::grid_sheet;
use crate::profile::{Path, Seg};
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// The height of the wave is `-2 cos(2 pi x / 40)`: its least radius is
/// `1600 / (8 pi^2)` = 20.264237, at the trough x = 0.
fn wave() -> Solid {
    let points: Vec<Vec<DVec3>> = (0..=80)
        .map(|i| {
            let x = -20.0 + 0.5 * f64::from(i);
            let z = -2.0 * (TAU * x / 40.0).cos();
            (0..4)
                .map(|j| DVec3::new(x, 10.0 * f64::from(j), z))
                .collect()
        })
        .collect();
    let surface =
        BsplineSurface::interpolate_grid(&points, [3, 3], Default::default(), [false; 2]).unwrap();
    grid_sheet(&[vec![surface]], false, false).unwrap()
}

/// The side the trough is hollow to.
fn up(sheet: &Solid) -> f64 {
    let face = &sheet.faces[0];
    let uv = face.surface.project(DVec3::new(0.0, 15.0, -2.0));
    face.normal(uv).z.signum()
}

#[test]
fn a_wave_is_marked_beyond_its_least_radius_and_not_before() {
    let sheet = wave();
    let up = up(&sheet);
    assert!(folds(&sheet, 20.0 * up).faces.is_empty());
    let found = folds(&sheet, 25.0 * up);
    let reach = found.reach().expect("the trough folds");
    assert!((reach - 20.264237).abs() < 0.05, "{reach}");
    assert!(found.faces[0].at.x.abs() < 0.5, "{found:?}");
}

/// A flat wall 40 by 30 square to x, facing along x as `towards` says.
fn wall(x: f64, towards: f64) -> Solid {
    let path = Path {
        points: vec![DVec2::new(x, 0.0), DVec2::new(x, 40.0)],
        segs: vec![Seg::Line],
        src: vec![0],
        closed: false,
    };
    let mut made = extrude_sheet(&Plane::XY, &[path], DVec3::Z, 0.0, 30.0)
        .unwrap()
        .0;
    if made.faces[0].normal(DVec2::ZERO).x * towards < 0.0 {
        made.invert_faces();
    }
    made
}

/// Two walls 10 apart: flat faces bend nowhere, but their offsets run into
/// each other past half the gap.
#[test]
fn walls_that_face_each_other_are_marked_by_their_distance() {
    let sheet = Solid::side_by_side(&[&wall(0.0, 1.0), &wall(10.0, -1.0)]);
    let found = folds(&sheet, 6.0);
    assert_eq!(found.faces.len(), 2, "{found:?}");
    for fold in &found.faces {
        assert!(
            !fold.turns_back && (fold.reach - 5.0).abs() < 1e-2,
            "{fold:?}"
        );
    }
    assert!(folds(&sheet, 4.9).faces.is_empty());
    // Away from each other nothing is in the way.
    assert!(folds(&sheet, -6.0).faces.is_empty());
}
