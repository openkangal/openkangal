// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a face group is filled (docs/design/analysis-bodies.md, "Groups"),
//! on a plate with four holes of a circular pattern and a wider one.

use crate::analysis::FillRule;
use crate::command::FieldValue;
use crate::common::products::{circle, id_of, pad, rectangle};
use crate::common::studies::begin_with_static_case;
use crate::doc::AngularMode;
use crate::naming::SubRef;
use crate::reference::{FramePart, FrameRef};
use crate::static_case_tests::{accepted, plane_at};
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use kangal_kernel::surface::Surface;

/// The plate, 100 by 100 by 10: holes of 6 mm at 30 mm from the middle, one
/// of 14 mm in it.
fn plate() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(
        &mut ws,
        false,
        |s| {
            rectangle(DVec2::splat(-50.0), DVec2::splat(50.0))(s);
            circle(DVec2::ZERO, 7.0)(s);
        },
        10.0,
    );
    ws.click_empty();
    assert!(ws.run("hole"));
    let at = DVec3::new(30.0, 0.0, 10.0);
    let (f, face) = plane_at(&ws, at, DVec3::Z);
    ws.click_sub_at(f, SubRef::Face(face), at, false);
    ws.set_field("f_hole_diameter", FieldValue::Length(6.0));
    ws.set_field("f_hole_depth", FieldValue::Length(10.0));
    ws.ok();
    accepted(&ws);
    ws.click_empty();
    let hole = id_of(&ws, "Hole.1");
    ws.click(hole, false);
    assert!(ws.run("circ_pattern"));
    ws.click_frame(FrameRef::origin(FramePart::Z), false);
    let crown = |m: &AngularMode| *m == AngularMode::CompleteCrown;
    ws.set_field(
        "f_cp_mode",
        FieldValue::Choice {
            options: crate::commands::ANGULAR_MODES,
            selected: AngularMode::ALL.iter().position(crown).unwrap(),
        },
    );
    ws.set_field(
        "f_cp_instances",
        FieldValue::Integer {
            value: 4,
            min: 1,
            max: 1000,
        },
    );
    ws.ok();
    accepted(&ws);
    ws
}

/// The walls of radius `r`, one for each hole.
fn walls(ws: &Workspace, r: f64) -> Vec<usize> {
    let faces = ws.cx.build.shapes[0].solid.faces.iter().enumerate();
    faces
        .filter(|(_, f)| matches!(&f.surface, Surface::Cylinder(c) if (c.radius - r).abs() < 1e-6))
        .map(|(i, _)| i)
        .collect()
}

/// How many faces a group has that starts from one wall of a small hole.
fn filled(ws: &mut Workspace, rule: FillRule) -> usize {
    let body = ws.cx.build.shapes[0].feature;
    let wall = walls(ws, 3.0)[0];
    assert!(ws.run("ana_face_group"));
    ws.click_sub(body, SubRef::Face(wall), false);
    ws.set_field(
        "f_ana_fill",
        FieldValue::Choice {
            options: FillRule::KEYS,
            selected: FillRule::ALL.iter().position(|r| *r == rule).unwrap(),
        },
    );
    ws.ok();
    accepted(ws);
    let a = ws.cx.doc.analysis().unwrap();
    a.groups.last().unwrap().faces().count()
}

#[test]
fn a_group_takes_the_copies_of_a_pattern_or_faces_of_the_same_size() {
    let mut ws = plate();
    assert!(ws.run("new_analysis"));
    begin_with_static_case(&mut ws);
    accepted(&ws);
    let small = walls(&ws, 3.0).len();
    assert_eq!(small % 4, 0, "four holes");
    assert_eq!(filled(&mut ws, FillRule::Picked), 1);
    // All four small holes, not the wide one.
    assert_eq!(filled(&mut ws, FillRule::Pattern), small);
    assert_eq!(filled(&mut ws, FillRule::SameSize), small);
    assert_eq!(filled(&mut ws, FillRule::SameRadius), small);
}
