// SPDX-License-Identifier: AGPL-3.0-or-later
//! Layups on surfaces, without a document.

use super::build::Laid;
use super::{book, cloths, on_cells};
use crate::body::Body;
use glam::DVec3;
use kangal_composite::{typical::typical, Layer};
use kangal_kernel::body::surface_patch;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::{Frame, Plane};
use kangal_kernel::surface::{Cylinder, Surface};
use kangal_layup::area::{Area, Loop};
use kangal_layup::rosette::Rosette;
use kangal_layup::skin::Skin;
use kangal_layup::zones::LaidPly;
use kangal_layup::LayupError;
use std::sync::Arc;

fn laid(sheet: Solid, along: DVec3, plies: Vec<(Layer, Area)>) -> Laid {
    Laid {
        skin: Skin::new(&sheet, false).unwrap(),
        sheet: Arc::new(Body::new(sheet, Vec::new())),
        rosette: Rosette::Direction(along),
        materials: typical(),
        names: plies.iter().map(|_| String::new()).collect(),
        pieces: plies.iter().map(|p| vec![p.1.clone()]).collect(),
        allowance: kangal_layup::lap::Allowance::default(),
        source: None,
        ends: Vec::new(),
        kept: Vec::new(),
        in_field: Vec::new(),
        seamed: Vec::new(),
        slant: 0.0,
        plies: (plies.into_iter())
            .map(|(layer, area)| LaidPly { layer, area })
            .collect(),
    }
}

fn plate() -> Solid {
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    surface_patch(&Surface::Plane(plane), [0.0, 100.0], [0.0, 60.0]).unwrap()
}

#[test]
fn a_bent_ply_is_laid_from_a_place_on_it() {
    // A tube open over 77 degrees: its middle lies in the air.
    let round = Cylinder {
        frame: Frame::WORLD,
        radius: 50.0,
    };
    let sheet = surface_patch(&Surface::Cylinder(round), [0.0, 4.94], [0.0, 80.0]).unwrap();
    let area = Area::whole(&Skin::new(&sheet, false).unwrap(), 0.01).unwrap();
    let l = laid(sheet, DVec3::Z, vec![(Layer::new(0, 0.0), area)]);
    let at = l.start();
    let spot = l.skin.on(at).unwrap();
    let near = l.plies[0].area.nearest(spot.point, spot.normal).unwrap();
    assert!(
        near.inside && near.distance > 10.0,
        "{at} is {}",
        near.distance
    );
}

#[test]
fn a_flat_ply_is_laid_from_its_middle() {
    let area = Area::whole(&Skin::new(&plate(), false).unwrap(), 0.01).unwrap();
    let l = laid(plate(), DVec3::X, vec![(Layer::new(0, 0.0), area)]);
    assert!(l.start().distance(DVec3::new(50.0, 30.0, 0.0)) < 1e-6);
}

#[test]
fn an_element_finds_the_plies_over_it() {
    let skin = Skin::new(&plate(), false).unwrap();
    let whole = Area::whole(&skin, 0.01).unwrap();
    let corners = [[0.0, 0.0], [40.0, 0.0], [40.0, 60.0], [0.0, 60.0]];
    let corners = corners.map(|[x, y]| DVec3::new(x, y, 0.0));
    let half = Loop::through(&skin, &corners, 5.0).unwrap();
    let half = Area::new(&skin, vec![half]).unwrap();
    let plies = vec![
        (Layer::new(0, 0.0), whole.clone()),
        (Layer::new(1, 45.0), half),
        (Layer::new(0, 90.0), whole),
    ];
    let l = laid(plate(), DVec3::X, plies);
    let centres = [DVec3::new(20.0, 30.0, 0.0), DVec3::new(70.0, 30.0, 0.0)];
    let laid_down = cloths(&l, l.start(), 5.0).unwrap();
    for cloths in [&[][..], &laid_down[..]] {
        let found = on_cells(&l, cloths, &centres).unwrap();
        assert!(found.locked.is_empty());
        assert_eq!(found.cells[0].plies, [0, 1, 2]);
        assert_eq!(found.cells[1].plies, [0, 2]);
        for cell in &found.cells {
            assert!(cell.zero.distance(DVec3::X) < 1e-9);
            assert!(cell.up.distance(l.skin.at(centres[0], None).normal) < 1e-9);
            for (layer, ply) in cell.stack.layers.iter().zip(&cell.plies) {
                // On a flat surface the cloth keeps its directions.
                assert!((layer.angle - l.plies[*ply].layer.angle).abs() < 1e-6);
            }
        }
    }
    let off = on_cells(&l, &[], &[DVec3::new(0.0, 0.0, 0.0)]);
    assert!(off.is_ok(), "the edge still belongs to the ply");
}

/// Round a tight bend a coarse mesh is to blame, not the shear: the first mesh
/// follows the bend, and a wider one is refused with one that does.
#[test]
fn a_mesh_that_spans_a_bend_is_told() {
    let round = Cylinder {
        frame: Frame::WORLD,
        radius: 10.0,
    };
    let sheet = surface_patch(&Surface::Cylinder(round), [0.0, 3.0], [0.0, 400.0]).unwrap();
    let whole = Area::whole(&Skin::new(&sheet, false).unwrap(), 0.01).unwrap();
    let ply = |angle: f64| (Layer::new(0, angle), whole.clone());
    let l = laid(sheet, DVec3::Z, vec![ply(0.0), ply(90.0), ply(0.0)]);
    assert_eq!(l.mesh(), 5.0);
    let at = l.start();
    let good = book(&l, at, l.mesh());
    assert!(good.iter().all(|r| r.laid.is_ok()), "{good:?}");
    assert_eq!(good[0].laid, good[2].laid);
    for row in book(&l, at, 40.0) {
        match row.laid.unwrap_err() {
            LayupError::TooCoarse { radius, finer, .. } => {
                assert!((radius - 10.0).abs() < 0.5, "{radius}");
                assert!((2.0..=5.0).contains(&finer), "{finer}");
            }
            e => panic!("{e}"),
        }
    }
}
