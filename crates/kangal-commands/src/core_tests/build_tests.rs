// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the update: names, valid solids, upstream edits.

use crate::build::*;
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::Role;
use crate::naming::{FaceName, SubName, SubRef};
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Surface;

/// A pad of a 40 x 20 rectangle (elements 1..=4: bottom, right, top, left).
fn rectangle_pad() -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    s.run("rectangle");
    s.point(DVec2::new(0.0, 0.0), 0.0);
    s.point(DVec2::new(40.0, 20.0), 0.0);
    let sketch = s.cx.active_sketch.unwrap();
    s.run("exit_sketch");
    s.run("pad");
    s.ok();
    let pad = s.cx.build.members[0].0;
    (s, sketch, pad)
}

fn plane_normal(shape: &Shape, face: usize) -> DVec3 {
    match shape.solid.faces[face].surface {
        Surface::Plane(p) => p.normal(),
        _ => panic!("not planar"),
    }
}

fn side(pad: FeatureId, element: u32) -> SubName {
    SubName::Face(FaceName {
        feature: pad,
        role: Role::Side,
        element: ElementId(element),
        piece: 0,
        instance: None,
        seen: None,
    })
}

#[test]
fn every_face_edge_and_vertex_of_a_pad_has_a_unique_name() {
    let (s, _, _) = rectangle_pad();
    let shape = &s.cx.build.shapes[0];
    let subs = (0..shape.solid.faces.len())
        .map(SubRef::Face)
        .chain((0..shape.solid.edges.len()).map(SubRef::Edge))
        .chain((0..shape.solid.vertices.len()).map(SubRef::Vertex));
    for sub in subs {
        assert_eq!(shape.resolve(&shape.name_of(sub)), Ok(sub));
    }
}

#[test]
fn pads_are_valid_solids() {
    let (s, _, _) = rectangle_pad();
    assert_eq!(
        kangal_kernel::check_solid(&s.cx.build.shapes[0].solid),
        Ok(())
    );
}

#[test]
fn names_survive_upstream_edits() {
    let (mut s, sketch, pad) = rectangle_pad();
    let right = side(pad, 2);
    let top_edge_of_right = {
        let shape = &s.cx.build.shapes[0];
        let SubRef::Face(f) = shape.resolve(&right).unwrap() else {
            unreachable!()
        };
        assert!(plane_normal(shape, f).abs_diff_eq(DVec3::X, 1e-12));
        let mut faces = vec![
            FaceName {
                feature: pad,
                role: Role::EndCap,
                element: ElementId(1),
                piece: 0,
                instance: None,
                seen: None,
            },
            shape.faces[f],
        ];
        faces.sort();
        SubName::Edge(faces.into())
    };
    assert!(s.cx.build.shapes[0].resolve(&top_edge_of_right).is_ok());

    // Make the rectangle wider (the right side moves), and add a hole.
    s.cx.doc.checkpoint();
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for e in &mut sk.elements {
        if let SketchEntity::Line { a, b } = &mut e.curve {
            for p in [a, b] {
                if p.x > 39.0 {
                    p.x = 70.0;
                }
            }
        }
    }
    sk.add(SketchEntity::Circle {
        center: DVec2::new(20.0, 10.0),
        radius: 4.0,
    });
    let b = build(&s.cx.doc);
    let shape = b.shape(pad).unwrap();
    assert_eq!(shape.solid.faces.len(), 7, "the hole added a face");
    let SubRef::Face(f) = shape.resolve(&right).unwrap() else {
        unreachable!()
    };
    assert!(plane_normal(shape, f).abs_diff_eq(DVec3::X, 1e-12));
    assert!(shape.resolve(&top_edge_of_right).is_ok());
}

#[test]
fn a_name_whose_element_is_gone_fails_cleanly() {
    let (mut s, sketch, pad) = rectangle_pad();
    let right = side(pad, 2);
    s.cx.doc.sketch_mut(sketch).unwrap().remove(ElementId(2));
    // Close the profile again with a new element (a new id, not 2).
    s.cx.doc
        .sketch_mut(sketch)
        .unwrap()
        .add(SketchEntity::Line {
            a: DVec2::new(40.0, 0.0),
            b: DVec2::new(40.0, 20.0),
        });
    let b = build(&s.cx.doc);
    let shape = b.shape(pad).expect("the pad still builds");
    assert_eq!(shape.resolve(&right), Err("err_ref_missing"));
    assert!(shape.resolve(&side(pad, 5)).is_ok());
}

#[test]
fn reversed_pad_keeps_the_start_cap_on_the_sketch() {
    let (mut s, _, pad) = rectangle_pad();
    let start = SubName::Face(FaceName {
        feature: pad,
        role: Role::StartCap,
        element: ElementId(1),
        piece: 0,
        instance: None,
        seen: None,
    });
    for reversed in [false, true] {
        if let Some(FeatureKind::Pad(p)) = s.cx.doc.feature_mut(pad).map(|f| &mut f.kind) {
            p.reversed = reversed;
        }
        let b = build(&s.cx.doc);
        let shape = b.shape(pad).unwrap();
        let SubRef::Face(f) = shape.resolve(&start).unwrap() else {
            unreachable!()
        };
        let Surface::Plane(plane) = shape.solid.faces[f].surface else {
            unreachable!()
        };
        assert!(
            plane.origin.z.abs() < 1e-12,
            "start cap lies on the sketch plane"
        );
    }
}

#[test]
fn naming_is_deterministic() {
    let (s, _, _) = rectangle_pad();
    let a = build(&s.cx.doc);
    let b = build(&s.cx.doc);
    assert_eq!(a.shapes[0].faces, b.shapes[0].faces);
}
