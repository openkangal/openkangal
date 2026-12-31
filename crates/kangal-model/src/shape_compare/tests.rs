// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two sides compared: what each kind of change is called, how much material
//! went and came, which faces changed, and what is drawn of it.

use super::run::{made, moved};
use super::*;
use glam::DVec3;
use kangal_kernel::boolean::{subtract, BooleanResult};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Frame;
use kangal_kernel::primitive::{make_box, make_cylinder};

fn block(height: f64) -> Solid {
    make_box(&Frame::WORLD, 20.0, 10.0, height).unwrap()
}

fn drilled() -> Solid {
    let at = Frame {
        origin: DVec3::new(10.0, 5.0, -1.0),
        ..Frame::WORLD
    };
    let tool = make_cylinder(&at, 2.0, 12.0).unwrap();
    match subtract(&block(10.0), &tool) {
        Ok(BooleanResult::Solid { solid, .. }) => solid,
        _ => panic!("a block with a hole"),
    }
}

fn body(name: &str, solid: Solid) -> Body {
    Body {
        path: Vec::new(),
        part: name.to_owned(),
        body: FeatureId(1),
        name: name.to_owned(),
        shape: made(solid, FeatureId(1)),
        at: Transform::identity(),
        hidden: false,
    }
}

fn at(mut body: Body, x: f64) -> Body {
    let t = Transform::translation(DVec3::new(x, 0.0, 0.0));
    body.shape = moved(&body.shape, &t);
    body.at = t;
    body
}

fn side(title: &str, bodies: Vec<Body>) -> Side {
    Side {
        title: title.to_owned(),
        bodies,
        notes: Vec::new(),
    }
}

fn compared(old: Vec<Body>, new: Vec<Body>) -> Comparison {
    compare(&side("A.1", old), &side("A.2", new)).expect("nothing cancels it")
}

#[test]
fn a_block_made_higher_has_material_added() {
    let c = compared(
        vec![body("Block", block(10.0))],
        vec![body("Block", block(12.0))],
    );
    let row = &c.rows[0];
    assert_eq!((c.rows.len(), row.status), (1, Status::Changed));
    let p = row.pieces.as_ref().expect("two solids");
    assert!(p.only_old.is_none() && p.removed == 0.0);
    assert!((p.added - 400.0).abs() < 1e-6, "{}", p.added);
    // The bottom alone is as it was.
    assert_eq!(row.changed_faces(), (5, 5));
}

#[test]
fn a_hole_takes_material_away_and_marks_the_faces_it_goes_through() {
    let c = compared(
        vec![body("Block", block(10.0))],
        vec![body("Block", drilled())],
    );
    let row = &c.rows[0];
    let p = row.pieces.as_ref().expect("two solids");
    let hole = std::f64::consts::PI * 4.0 * 10.0;
    assert!((p.removed - hole).abs() < 1e-3 * hole, "{}", p.removed);
    assert!(p.only_new.is_none());
    // Top, bottom and the hole; before, top and bottom.
    assert_eq!(row.changed_faces(), (3, 2));
}

#[test]
fn a_moved_body_is_compared_where_it_is_now() {
    let c = compared(
        vec![body("Block", block(10.0)), body("Other", block(10.0))],
        vec![
            at(body("Block", block(10.0)), 30.0),
            at(body("Other", drilled()), 30.0),
        ],
    );
    let of = |name: &str| c.rows.iter().find(|r| r.name == name).unwrap();
    assert_eq!(of("Block").status, Status::Moved);
    assert!((of("Block").shift - 30.0).abs() < 1e-9);
    assert_eq!(of("Other").status, Status::MovedAndChanged);
    assert!(of("Other").pieces.is_some());
}

#[test]
fn what_only_one_side_has_was_added_or_is_missing() {
    let mut hidden = body("Hidden", block(1.0));
    hidden.hidden = true;
    let c = compared(
        vec![
            body("Same", block(10.0)),
            body("Gone", block(5.0)),
            hidden.clone(),
        ],
        vec![body("Same", block(10.0)), body("New", block(5.0)), hidden],
    );
    let found: Vec<_> = c.rows.iter().map(|r| (r.name.as_str(), r.status)).collect();
    let wanted = [
        ("Gone", Status::Missing),
        ("New", Status::Added),
        ("Same", Status::Same),
    ];
    assert_eq!(found, wanted, "what differs comes first");
    assert_eq!((c.differing(), c.hidden), (2, 1));
}

#[test]
fn two_parts_of_one_body_are_a_pair_whatever_they_are_called() {
    let c = compared(
        vec![body("PartBody", block(10.0))],
        vec![body("Import", block(10.0))],
    );
    assert_eq!((c.rows.len(), c.rows[0].status), (1, Status::Same));
}

#[test]
fn the_picture_follows_the_view_and_the_slider() {
    let c = compared(
        vec![body("Block", block(10.0)), body("Rest", block(10.0))],
        vec![body("Block", drilled()), body("Rest", block(10.0))],
    );
    let colours = |how: Picture| -> Vec<([u8; 3], u8)> {
        let scene = picture(&c, &how);
        assert_eq!(scene.shapes.len(), scene.looks.len());
        assert_eq!(scene.shapes.len(), scene.lines.len());
        let first = scene.looks.iter().map(|l| l[0]);
        first.map(|l| (l.color.unwrap(), l.opacity)).collect()
    };
    let both = Picture::default();
    assert_eq!(colours(both), [(BOTH, 100), (OLDER, 100), (BOTH, 100)]);
    // At the newer end the older one's own material is gone.
    let newer = Picture { blend: 1.0, ..both };
    assert_eq!(colours(newer), [(BOTH, 100), (BOTH, 100)]);
    let half = Picture {
        blend: 0.75,
        ..both
    };
    assert_eq!(colours(half)[1], (OLDER, 50));
    let differences = Picture {
        view: View::Differences,
        ..both
    };
    assert_eq!(colours(differences), [(OLDER, 100)]);
    // The faces that changed are marked in a side by itself.
    let older = Picture {
        view: View::Older,
        ..both
    };
    let looks = &picture(&c, &older).looks[0];
    let marked = looks.iter().filter(|l| l.color == Some(OLDER)).count();
    assert_eq!((marked, looks.len()), (2, 6));
    // One row looked at: the other is pale.
    let one = Picture {
        only: Some(0),
        ..both
    };
    assert_eq!(colours(one)[2], (BOTH, 15));
}
