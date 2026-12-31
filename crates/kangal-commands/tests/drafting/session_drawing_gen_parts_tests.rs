// SPDX-License-Identifier: AGPL-3.0-or-later
//! Generate Dimensions of more than plain pads (docs/design/drafting.md
//! section 12): a turned pin whose radii come as diameters, with a groove's
//! fillet and a chamfer; a plate with four rounded corners and a pattern of
//! holes, counted; a pad to both sides of its sketch; the offset of two
//! parts in a product.

use crate::command::FieldValue;
use crate::common::products::{block, circle, id_of, pad, product_of, rectangle};
use crate::doc::FeatureId;
use crate::drawing::{self, Direction};
use crate::naming::SubRef;
use crate::product::view_id;
use crate::session::Session;
use crate::sketch::{ConstraintKind, Element, ElementRole, Ref, SketchEntity};
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use kangal_kernel::curve::Curve;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn accepted(s: &Session) {
    assert!(s.error.is_none(), "{:?}", s.error);
    assert_eq!(s.active_id(), None);
}

/// Runs dress-up `id` on the edges `wanted` with row `key` set.
fn dress(
    s: &mut Session,
    id: &str,
    (key, value): (&str, f64),
    wanted: impl Fn(&Curve, DVec3, DVec3) -> bool,
) {
    s.click_empty();
    assert!(s.run(id), "{id} does not start: {:?}", s.error);
    s.set_field(key, FieldValue::Length(value));
    let shape = s.cx.build.shapes[0].clone();
    let edges: Vec<usize> = (0..shape.solid.edges.len())
        .filter(|&i| {
            let e = &shape.solid.edges[i];
            !e.seam && wanted(&e.curve, e.eval(e.t0), e.eval(e.t1))
        })
        .collect();
    assert!(!edges.is_empty(), "{id}: no such edge");
    for e in edges {
        s.click_sub(shape.feature, SubRef::Edge(e), true);
    }
    s.ok();
    accepted(s);
}

/// A pin turned about the x axis: 32 across for 30 mm, then 20 across to
/// 80, its end chamfered and its shoulder rounded.
fn pin(s: &mut Session) {
    assert!(s.run("sketch"));
    s.click(id_of(s, "xy plane"), false);
    let id = s.cx.active_sketch.expect("a sketch");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    let p = [v(0.0, 0.0), v(80.0, 0.0), v(80.0, 10.0)];
    let q = [v(30.0, 10.0), v(30.0, 16.0), v(0.0, 16.0)];
    let outline: Vec<DVec2> = p.into_iter().chain(q).collect();
    let lines: Vec<_> = (0..6)
        .map(|i| {
            sk.add(SketchEntity::Line {
                a: outline[i],
                b: outline[(i + 1) % 6],
            })
        })
        .collect();
    let axis = sk.add(SketchEntity::Line {
        a: v(0.0, 0.0),
        b: v(100.0, 0.0),
    });
    sk.set_role(axis, ElementRole::Axis);
    for (of, value) in [(lines[2], 10.0), (lines[4], 16.0)] {
        sk.constrain(ConstraintKind::Distance {
            a: Ref::curve(axis),
            b: Ref::curve(of),
            value,
            side: 1,
        });
    }
    sk.constrain(ConstraintKind::Length {
        line: Ref::curve(lines[4]),
        value: 30.0,
    });
    assert!(s.run("exit_sketch"));
    assert!(s.run("shaft"));
    s.ok();
    accepted(s);
    let rim = |at: f64, radius: f64| {
        move |c: &Curve, _: DVec3, _: DVec3| {
            matches!(c, Curve::Circle(k)
                if (k.center.x - at).abs() < 1e-9 && (k.radius - radius).abs() < 1e-9)
        }
    };
    dress(
        s,
        "edge_chamfer",
        ("f_chamfer_length1", 1.5),
        rim(80.0, 10.0),
    );
    dress(s, "edge_fillet", ("f_fillet_radius", 2.0), rim(30.0, 10.0));
}

/// A 100 x 60 plate, 6 to each side of its sketch, its corners rounded
/// with 8, with a row of four 9 mm holes 20 apart.
fn plate(s: &mut Session) {
    let outline = |s: &mut Session| rectangle(DVec2::ZERO, v(100.0, 60.0))(s);
    pad(s, false, outline, 6.0);
    s.activate(id_of(s, "Pad.1"));
    s.set_field("f_mirrored", FieldValue::Bool(true));
    s.ok();
    accepted(s);
    dress(s, "edge_fillet", ("f_fillet_radius", 8.0), |_, a, b| {
        (a - b).truncate().length() < 1e-9
    });
    assert!(s.run("sketch"));
    s.click(id_of(s, "xy plane"), false);
    circle(v(20.0, 30.0), 4.5)(s);
    let id = s.cx.active_sketch.expect("a sketch");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    let bore = sk.elements.iter().rev();
    let mut bore = bore.filter(|e| matches!(e.curve, SketchEntity::Circle { .. }));
    let bore = bore.next().expect("the bore").id;
    sk.constrain(ConstraintKind::Diameter {
        circle: Ref::curve(bore),
        value: 9.0,
    });
    assert!(s.run("exit_sketch"));
    assert!(s.run("pocket"));
    s.set_field("f_length", FieldValue::Length(6.0));
    s.set_field("f_mirrored", FieldValue::Bool(true));
    s.ok();
    accepted(s);
    assert!(s.run("rect_pattern"));
    s.click(id_of(s, "yz plane"), false);
    let four = FieldValue::Integer {
        value: 4,
        min: 1,
        max: 1000,
    };
    s.set_field("f_pat_instances1", four);
    s.set_field("f_pat_spacing1", FieldValue::Length(20.0));
    s.ok();
    accepted(s);
}

/// The views of a new drawing of the active document: the front view and
/// the one from the direction numbered `other`.
fn drawn(ws: &mut Workspace, others: &[usize]) {
    assert!(ws.run("new_drawing"));
    ws.ok();
    assert!(ws.run("drw_front_view"));
    ws.ok();
    let front = ws.cx.doc.drawing().unwrap().views().next().unwrap().id;
    for selected in others {
        assert!(ws.run("drw_projection_view"));
        ws.click(drawing::item(front), false);
        let direction = FieldValue::Choice {
            options: Direction::KEYS,
            selected: *selected,
        };
        ws.set_field("f_drw_direction", direction);
        ws.ok();
    }
}

fn generate(ws: &mut Workspace, set: &[(&str, bool)]) {
    assert!(ws.run("drw_generate_dimensions"), "{:?}", ws.notice);
    for (key, on) in set {
        ws.set_field(key, FieldValue::Bool(*on));
    }
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
}

/// Every dimension of the drawing: (generated from, what it says).
fn dims(ws: &Workspace) -> Vec<(String, String)> {
    let all = ws.cx.doc.drawing().unwrap().views();
    all.flat_map(|v| &v.dimensions)
        .map(|d| (d.generated.clone().unwrap_or_default(), d.label()))
        .collect()
}

fn said<'a>(all: &'a [(String, String)], from: &str) -> Vec<&'a str> {
    let of = all.iter().filter(|(g, _)| g.contains(from));
    of.map(|(_, t)| t.as_str()).collect()
}

#[test]
fn a_turned_pin_gets_its_diameters_its_chamfer_and_its_fillet() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pin(&mut ws);
    drawn(&mut ws, &[1]);
    generate(&mut ws, &[]);
    let all = dims(&ws);
    let mut sketch = said(&all, "Sketch.1\\");
    sketch.sort_unstable();
    assert_eq!(sketch, ["30", "Ø20", "Ø32"], "{all:?}");
    assert_eq!(said(&all, "Chamfer.1\\Length1"), ["1.5 x 45°"], "{all:?}");
    assert_eq!(said(&all, "EdgeFillet.1\\Radius"), ["R2"], "{all:?}");
}

#[test]
fn a_plate_says_how_many_corners_and_holes_it_has() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    plate(&mut ws);
    drawn(&mut ws, &[0, 2]);
    generate(&mut ws, &[]);
    let all = dims(&ws);
    assert_eq!(said(&all, "Pad.1\\Length"), ["12"], "{all:?}");
    assert_eq!(said(&all, "EdgeFillet.1\\Radius"), ["4x R8"], "{all:?}");
    assert_eq!(said(&all, "Sketch.2\\"), ["4x Ø9"], "{all:?}");
    // And so it is drawn, the count before the sign.
    let drawn = super::drawn_parts::texts(&ws);
    for text in ["4x Ø9", "4x R8"] {
        assert!(drawn.contains(&text.to_owned()), "{text}: {drawn:?}");
    }
    assert_eq!(said(&all, "FirstSpacing"), ["20"], "{all:?}");
    // Only what is asked for: no lengths.
    assert!(ws.run("undo"));
    generate(&mut ws, &[("f_drw_gen_lengths", false)]);
    let all = dims(&ws);
    assert_eq!(all.len(), 2, "{all:?}");
    // The next run is set the same, and has nothing left to add.
    generate(&mut ws, &[]);
    assert_eq!(dims(&ws).len(), 2);
}

/// A plate with two 9 mm holes one above the other, each with a diameter of
/// its own in the sketch; `rows`: a second pair 20 beside it, and both
/// pairs again 40 beside that.
fn pairs(s: &mut Session, rows: bool) {
    let outline = |s: &mut Session| rectangle(DVec2::ZERO, v(100.0, 60.0))(s);
    pad(s, false, outline, 6.0);
    assert!(s.run("sketch"));
    s.click(id_of(s, "xy plane"), false);
    circle(v(12.0, 15.0), 4.5)(s);
    circle(v(12.0, 45.0), 4.5)(s);
    let id = s.cx.active_sketch.expect("a sketch");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    let round = |e: &&Element| matches!(e.curve, SketchEntity::Circle { .. });
    let bores: Vec<_> = sk.elements.iter().filter(round).map(|e| e.id).collect();
    assert_eq!(bores.len(), 2);
    for bore in bores {
        sk.constrain(ConstraintKind::Diameter {
            circle: Ref::curve(bore),
            value: 9.0,
        });
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pocket"));
    s.set_field("f_length", FieldValue::Length(6.0));
    s.set_field("f_mirrored", FieldValue::Bool(true));
    s.ok();
    accepted(s);
    let patterns = [("Pocket.1", 20.0), ("RectPattern.1", 40.0)];
    for (of, step) in patterns.into_iter().filter(|_| rows) {
        s.click(id_of(s, of), false);
        assert!(s.run("rect_pattern"), "{of}: {:?}", s.error);
        s.click(id_of(s, "yz plane"), false);
        let two = FieldValue::Integer {
            value: 2,
            min: 1,
            max: 1000,
        };
        s.set_field("f_pat_instances1", two);
        s.set_field("f_pat_spacing1", FieldValue::Length(step));
        s.ok();
        accepted(s);
    }
}

#[test]
fn equal_holes_are_counted_whichever_way_they_were_made() {
    for (rows, wanted) in [(false, "2x Ø9"), (true, "8x Ø9")] {
        let mut ws = Workspace::empty();
        assert!(ws.run("new"));
        pairs(&mut ws, rows);
        drawn(&mut ws, &[0, 2]);
        generate(&mut ws, &[]);
        let all = dims(&ws);
        assert_eq!(said(&all, "Sketch.2\\Diameter"), [wanted], "{all:?}");
        // The diameter it stands for is not added by another run.
        generate(&mut ws, &[]);
        assert_eq!(dims(&ws), all);
    }
}

/// The face of the component shown as `f` at height `z`.
fn level(ws: &Workspace, f: FeatureId, z: f64, up: bool) -> (FeatureId, SubRef) {
    let shape = ws.cx.build.shapes.iter().find(|s| s.feature == f).unwrap();
    let at = shape.solid.faces.iter().position(|face| {
        face.plane().is_some_and(|p| {
            let n = p.normal().z;
            (p.origin.z - z).abs() < 1e-9 && if up { n > 0.9 } else { n < -0.9 }
        })
    });
    (f, SubRef::Face(at.expect("the face")))
}

#[test]
fn a_product_shows_its_offsets_and_on_request_its_parts() {
    let at = [DVec3::ZERO, DVec3::new(0.0, 0.0, 17.0)];
    let parts: [(&str, fn(&mut Session)); 1] = [("Block", block)];
    let file = "/work/parts/Block.kpart";
    let (mut ws, c) = product_of(&parts, &[file, file], &at);
    ws.click_empty();
    assert!(ws.run("asm_offset"));
    let (a, b) = (
        level(&ws, view_id(c[0], 0), 10.0, true),
        level(&ws, view_id(c[1], 0), 17.0, false),
    );
    ws.click_sub(a.0, a.1, false);
    ws.click_sub(b.0, b.1, false);
    ws.ok();
    accepted(&ws);
    ws.sync_products();
    drawn(&mut ws, &[]);
    generate(&mut ws, &[]);
    let all = dims(&ws);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(said(&all, "Offset.1"), ["7"], "{all:?}");
    // The block's own height too, once for both instances.
    generate(&mut ws, &[("f_drw_gen_parts", true)]);
    let all = dims(&ws);
    assert_eq!(said(&all, "Pad.1\\FirstLimit"), ["10"], "{all:?}");
}
