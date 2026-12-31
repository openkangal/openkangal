// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rule by pixels.

use super::*;
use kangal_kernel::geom::Frame;
use kangal_kernel::primitive::{make_box, make_cylinder};
use kangal_kernel::tess::tessellate;

const MOST: usize = 1 << 20;

fn sag(how: Fineness) -> f64 {
    match how {
        Fineness::Within(sag) => sag,
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_step_keeps_its_part_of_a_pixel() {
    let mut s = ViewSettings::default();
    assert_eq!(s.accuracy, Accuracy::Automatic);
    let mut last = f64::INFINITY;
    for a in [Accuracy::Automatic, Accuracy::Fine, Accuracy::Finest] {
        s.accuracy = a;
        for zoom in [0.03, 1.0, 7.3, 900.0] {
            let on_screen = sag(s.fineness(zoom, None)) * zoom;
            let pixels = a.pixels().unwrap();
            assert!(on_screen <= pixels && on_screen > pixels / 2.0 - 1e-12);
        }
        assert!(a.pixels().unwrap() < last);
        last = a.pixels().unwrap();
    }
    assert!(Accuracy::Automatic.pixels().unwrap() <= 1.0 / 3.0);
}

#[test]
fn a_small_change_of_the_zoom_makes_nothing_new() {
    let s = ViewSettings::default();
    let now = s.fineness(10.0, None);
    assert_eq!(s.fineness(9.0, Some(now)), now);
    assert_eq!(s.fineness(3.0, Some(now)), now);
    // Far out a coarser one, far in a finer one.
    assert!(sag(s.fineness(0.5, Some(now))) > sag(now));
    assert!(sag(s.fineness(40.0, Some(now))) < sag(now));
}

#[test]
fn the_settings_of_before_keep_their_meaning() {
    let mut s = ViewSettings {
        accuracy: Accuracy::Standard,
        ..Default::default()
    };
    assert_eq!(s.fineness(1e3, None), Fineness::Own);
    s.accuracy = Accuracy::BySize;
    s.facets = 200;
    assert_eq!(s.fineness(1e3, None), Fineness::Facets(200));
    s.accuracy = Accuracy::Fixed;
    s.sag = 0.02;
    assert_eq!(s.fineness(1e3, None), Fineness::Within(0.02));
}

#[test]
fn only_what_is_seen_is_made() {
    let cylinder = make_cylinder(&Frame::WORLD, 50.0, 5.0).unwrap();
    let own = tessellate(&cylinder);
    // Fine enough as it is.
    let far = drawn(&cylinder, &own, Fineness::Within(0.1), MOST);
    assert!(matches!(far, Some(Drawn::Own)));
    // Zoomed in: a finer one, no further off than asked.
    let Some(Drawn::Made(mesh, off)) = drawn(&cylinder, &own, Fineness::Within(0.001), MOST) else {
        panic!("no finer mesh");
    };
    assert!(off <= 0.001 && mesh.tris.len() > own.tris.len());
    // Planes are what they are.
    let block = make_box(&Frame::WORLD, 1.0, 2.0, 3.0).unwrap();
    let flat = drawn(&block, &tessellate(&block), Fineness::Within(1e-6), MOST);
    assert!(matches!(flat, Some(Drawn::Own)));
}

/// A large ring with small rounds: its own mesh is as fine as asked at the
/// ring and far finer than asked at the rounds.
#[test]
fn a_heavy_body_gets_a_mesh_for_the_screen() {
    let ring = make_cylinder(&Frame::WORLD, 200.0, 5.0).unwrap();
    let mut own = tessellate(&ring);
    let sag = 1.1 * kangal_kernel::tess_within::own_error(&ring);
    let far = |own: &Mesh| drawn(&ring, own, Fineness::Within(sag), MOST);
    assert!(matches!(far(&own), Some(Drawn::Own)));
    while own.tris.len() <= HEAVY {
        own.tris.extend(own.tris.clone());
    }
    let Some(Drawn::Made(mesh, _)) = far(&own) else {
        panic!("a mesh of its own");
    };
    assert!(mesh.tris.len() < 1_000);
}

/// A texture is drawn by its own triangles: the solid under them is smooth.
#[test]
fn a_mesh_that_is_not_the_solid_is_left_alone() {
    let cylinder = make_cylinder(&Frame::WORLD, 50.0, 5.0).unwrap();
    let mut own = tessellate(&cylinder);
    for t in &mut own.tris {
        t.p = t.p.map(|p| p * 1.02);
    }
    assert!(drawn(&cylinder, &own, Fineness::Within(0.001), MOST).is_none());
}
