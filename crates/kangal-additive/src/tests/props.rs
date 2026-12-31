// SPDX-License-Identifier: AGPL-3.0-or-later
//! Supports as bodies.

use super::{a_box, boxes, never};
use crate::support::{supports, supports_by, whole_layers, Cover, Form, Left, Mark, Rules, Shape};
use glam::DVec3;
use kangal_kernel::geom::Tri;
use kangal_voxel::Samples;

fn shape(form: Form) -> Shape {
    Shape {
        form,
        angle: 45f64.to_radians(),
        pitch: 3.0,
        thick: 0.8,
        neck: 0.5,
        neck_height: 0.8,
        gap: 0.4,
    }
}

/// A table on one leg: its top hangs all round.
#[test]
fn each_form_holds_a_table_and_touches_it_little() {
    let table = boxes(&[
        a_box([8.0, 8.0, 0.0], [12.0, 12.0, 10.0]),
        a_box([0.0, 0.0, 10.0], [20.0, 20.0, 12.0]),
    ]);
    let hangs = 20.0 * 20.0 - 4.0 * 4.0;
    for form in [Form::Walls, Form::Trees, Form::Lattice] {
        let made = supports(&table, DVec3::Z, &shape(form), &never).unwrap();
        let made = made.expect("something hangs");
        assert!(made.contact > 0.0, "{form:?} touches nothing");
        assert!(made.contact < 0.3 * hangs, "{form:?}: {}", made.contact);
        assert!(
            made.volume < 0.6 * hangs * 10.0,
            "{form:?}: {}",
            made.volume
        );
        assert!(
            made.volume > 0.01 * hangs * 10.0,
            "{form:?}: {}",
            made.volume
        );
        let (lo, hi) = made.body.frame().bounds();
        assert!(lo.z < 0.0 && hi.z > 10.0);
    }
}

#[test]
fn a_block_needs_none_and_nonsense_is_refused() {
    let block = boxes(&[a_box([0.0; 3], [5.0, 5.0, 5.0])]);
    let none = supports(&block, DVec3::Z, &shape(Form::Walls), &never).unwrap();
    assert!(none.is_none());
    let wrong = Shape {
        pitch: 0.1,
        ..shape(Form::Walls)
    };
    assert!(supports(&block, DVec3::Z, &wrong, &never).is_err());
}

/// Two shelves on a wall, one over the other.
fn shelves() -> Vec<Tri> {
    boxes(&[
        a_box([0.0, 0.0, 0.0], [4.0, 20.0, 30.0]),
        a_box([4.0, 0.0, 10.0], [24.0, 20.0, 12.0]),
        a_box([4.0, 0.0, 26.0], [16.0, 20.0, 28.0]),
    ])
}

fn holds(rules: &Rules) -> (f64, Left) {
    let (made, left) = supports_by(&shelves(), DVec3::Z, &shape(Form::Walls), rules, &never)
        .expect("it can be computed");
    let high = made.map_or(0.0, |m| m.body.frame().bounds().1.z);
    (high, left)
}

#[test]
fn from_the_plate_only_a_shelf_over_another_is_told_not_held() {
    let (high, left) = holds(&Rules::default());
    assert!(high > 25.0, "both are held: {high}");
    assert_eq!(left, Left::default());
    let (high, left) = holds(&Rules {
        plate_only: true,
        ..Rules::default()
    });
    assert!(high < 14.0, "only the lower one: {high}");
    assert_eq!(left.places, 1);
    // 12 by 20, less what the wall carries.
    assert!(left.area > 190.0 && left.area < 245.0, "{}", left.area);
    assert!(left.at.iter().all(|p| (p.z - 26.0).abs() < 1.0));
}

/// The face that looks down at the height `z`.
fn under(tris: &[Tri], z: f64) -> u32 {
    let flat = |t: &&Tri| t.normal.z < -0.9 && (t.p[0].z - z).abs() < 1e-9;
    tris.iter().find(flat).expect("an underside").face
}

#[test]
fn the_last_mark_decides_and_a_free_face_is_left_alone() {
    let tris = shelves();
    let top = under(&tris, 26.0);
    let high = |rules: &Rules| {
        let made = supports_by(&tris, DVec3::Z, &shape(Form::Walls), rules, &never);
        let made = made.expect("it can be computed").0;
        made.map_or(0.0, |m| m.body.frame().bounds().1.z)
    };
    let mark = |add| Mark {
        add,
        on: Cover::Face(top),
    };
    let marked = |marks: Vec<Mark>| Rules {
        marks,
        ..Rules::default()
    };
    assert!(high(&marked(vec![mark(false)])) < 14.0, "taken away");
    assert!(high(&marked(vec![mark(false), mark(true)])) > 25.0);
    let free = Rules {
        keep_free: vec![top],
        ..Rules::default()
    };
    assert!(high(&free) < 14.0);
    // A mark by hand counts more than a face kept free.
    let both = Rules {
        marks: vec![mark(true)],
        ..free
    };
    assert!(high(&both) > 25.0);
}

#[test]
fn a_gap_is_whole_layers_and_nothing_touches_across_it() {
    assert!((whole_layers(0.25, 0.2) - 0.4).abs() < 1e-12);
    assert!((whole_layers(0.4, 0.2) - 0.4).abs() < 1e-12);
    assert_eq!(whole_layers(0.0, 0.2), 0.0);
    let block = boxes(&[
        a_box([8.0, 8.0, 0.0], [12.0, 12.0, 10.0]),
        a_box([0.0, 0.0, 10.0], [20.0, 20.0, 12.0]),
    ]);
    let rules = Rules {
        above: 0.8,
        ..Rules::default()
    };
    for form in [Form::Walls, Form::Trees, Form::Lattice] {
        let made = supports_by(&block, DVec3::Z, &shape(form), &rules, &never);
        let made = made.unwrap().0.expect("something hangs");
        assert!(made.contact < 1e-9, "{form:?}: {}", made.contact);
    }
}
