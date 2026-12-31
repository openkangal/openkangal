// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes of bricks, wedges, pyramids and tetrahedra in what stands between
//! the engines and the window (docs/design/element-shapes.md).

use crate::own_stress::FreeStrain;
use crate::skin::skin;
use crate::{Material, Meshed, Paint};
use glam::DVec3;
use kangal_field::generate::{box_mixed, linspace, Cell};
use kangal_field::Mesh;

/// A bar 4 x 1 x 1, each cell of another shape.
fn bar(parabolic: bool) -> Meshed {
    let kinds = [Cell::Brick, Cell::Wedges, Cell::Joint, Cell::Tets];
    let one = [0.0, 1.0];
    let mut mesh = box_mixed(&linspace(0.0, 4.0, 4), &one, &one, |[i, _, _]| kinds[i]);
    if parabolic {
        mesh = mesh.to_parabolic();
    }
    let sides = mesh.outer_faces();
    mesh.side_sets.insert("face:0".into(), sides);
    Meshed::from_parts(mesh, Default::default(), Vec::new())
}

fn area(mesh: &Mesh) -> f64 {
    let each = skin(mesh).into_iter().map(|t| {
        let [a, b, c] = t.map(|n| DVec3::from(mesh.nodes[n as usize]));
        0.5 * (b - a).cross(c - a).length()
    });
    each.sum()
}

#[test]
fn the_skin_the_volume_and_the_parts() {
    for parabolic in [false, true] {
        let whole = bar(parabolic);
        assert!((area(whole.mesh()) - 18.0).abs() < 1e-12);
        assert!((whole.volume() - 4.0).abs() < 1e-12);
        let centre = whole.centre().unwrap();
        assert!(centre.distance(DVec3::new(2.0, 0.5, 0.5)) < 1e-12);
        let faces = whole.skin_faces();
        assert_eq!(faces.len(), skin(whole.mesh()).len());
        assert!(faces.iter().all(|f| *f == 0));

        // Of the bricks and wedges one part, of the rest the other.
        let beyond = whole.beyond(DVec3::X * 2.0, DVec3::X, None);
        let left: Vec<bool> = beyond.iter().map(|b| !b).collect();
        for taken in [&beyond, &left] {
            let part = whole.part(taken).unwrap().meshed;
            assert!((part.volume() - 2.0).abs() < 1e-12);
            assert!((area(part.mesh()) - 10.0).abs() < 1e-12);
        }
    }
}

#[test]
fn every_shape_comes_back_from_its_bytes() {
    for was in [bar(false), bar(true)] {
        let now = Meshed::from_bytes(&was.to_bytes().unwrap()).unwrap();
        assert_eq!(format!("{:?}", now.mesh()), format!("{:?}", was.mesh()));
    }
}

/// An even pull has the same stress everywhere and nothing wrong with it.
#[test]
fn an_even_pull_is_judged_right() {
    let steel = Material {
        young: 210e3,
        poisson: 0.3,
    };
    for parabolic in [false, true] {
        let on = bar(parabolic);
        let strain = 100.0 / steel.young;
        let moved = |p: DVec3| strain * DVec3::new(p.x, -0.3 * p.y, -0.3 * p.z);
        let moved: Vec<DVec3> = on.places().into_iter().map(moved).collect();
        let judged = on.judge(&moved, steel, FreeStrain::Even(0.0)).unwrap();
        assert!(judged.error < 1e-6, "{}", judged.error);
        assert!((judged.energy - 0.5 * 100.0 * strain * 4.0).abs() < 1e-9);
        assert!(judged.stress.iter().all(|s| (s - 100.0).abs() < 1e-8));
        assert!(judged.jump.iter().all(|s| *s < 1e-8));
        let sizes = on.values(Paint::Size).unwrap();
        assert!((sizes[0].unwrap() - 1.0).abs() < 1e-12);
        assert!(on.edges(0).unwrap().len() == 12 && on.corners(0).unwrap().len() == 8);
    }
}
