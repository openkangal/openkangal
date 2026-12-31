// SPDX-License-Identifier: AGPL-3.0-or-later
//! DXF and SVG into a sketch, a face and a sketch out as DXF
//! (docs/design/drawn-files.md).

use crate::command::{FieldValue, FileRequest, SelItem};
use crate::common::plates::{field, id_of, pad_of, v};
use crate::export::dxf::{write_outline, Layer, Outline};
use crate::import::drawn::{self, Drawn};
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::{ConstraintKind, ElementRole, SketchEntity};
use crate::units::UnitSystem;
use kangal_kernel::profile::{find_loops, regions};

fn open_sketch(s: &mut Session) {
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
}

fn line(a: (f64, f64), b: (f64, f64)) -> SketchEntity {
    SketchEntity::Line {
        a: v(a.0, a.1),
        b: v(b.0, b.1),
    }
}

/// A plate 50.8 by 25.4 with a hole of 10, off the origin.
fn plate(inches: bool) -> Vec<u8> {
    let corners = [(100.0, 50.0), (150.8, 50.0), (150.8, 75.4), (100.0, 75.4)];
    let mut curves: Vec<_> = (0..4)
        .map(|i| (Layer::Outline, line(corners[i], corners[(i + 1) % 4])))
        .collect();
    let hole = SketchEntity::Circle {
        center: v(125.4, 62.7),
        radius: 5.0,
    };
    curves.push((Layer::Holes, hole));
    curves.push((Layer::Help, line((90.0, 62.7), (160.0, 62.7))));
    write_outline(&Outline { curves }, inches, false).into_bytes()
}

fn written(s: &mut Session) -> (String, Vec<u8>) {
    match s.cx.file_request.take() {
        Some(FileRequest::Export {
            extension, bytes, ..
        }) => {
            assert_eq!(extension, "dxf");
            let text = String::from_utf8(bytes.clone()).unwrap();
            (text, bytes)
        }
        other => panic!("no file: {other:?}"),
    }
}

/// The area inside the outline less the holes.
fn area(drawn: &Drawn) -> f64 {
    let k = drawn.unit.mm();
    let own = drawn.lines.iter().filter(|l| !l.help);
    let curves: Vec<_> = own
        .map(|l| drawn::scaled(&l.curve, k, v(0.0, 0.0)))
        .collect();
    let found = regions(&find_loops(&curves, 1e-3));
    found
        .iter()
        .map(|r| {
            let holes: f64 = r.holes.iter().map(|h| h.exact_area().abs()).sum();
            r.outer.exact_area().abs() - holes
        })
        .sum()
}

#[test]
fn a_drawing_in_inches_becomes_a_closed_profile() {
    let mut s = Session::new();
    open_sketch(&mut s);
    assert!(s.run("sketch_insert_file"));
    assert_eq!(s.cx.file_request.take(), Some(FileRequest::Import));
    assert_eq!(s.import_filter().1, ["dxf", "svg"]);
    assert!(s.import_file("C:\\work\\plate.dxf", &plate(true)));
    assert_eq!(s.active_id(), Some("sketch_insert_file"));
    assert!(s.field_text("f_di_file").starts_with("plate.dxf: 6"));
    s.ok();
    assert_eq!(s.error, None);
    let id = s.cx.active_sketch.unwrap();
    let sketch = s.cx.doc.sketch(id).unwrap();
    let help = |e: &&crate::sketch::Element| e.role == ElementRole::Construction;
    assert_eq!(sketch.elements.iter().filter(help).count(), 1);
    let ties = sketch.constraints.iter();
    let ties = ties.filter(|c| matches!(c.kind, ConstraintKind::Coincident { .. }));
    assert_eq!(ties.count(), 4);
    // Its corner is the origin, its size true.
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let solid = &s.cx.build.shapes[0].solid;
    let volume = kangal_kernel::measure::solid_properties(solid)
        .unwrap()
        .volume;
    let whole = (50.8 * 25.4 - 25.0 * std::f64::consts::PI) * 10.0;
    assert!((volume - whole).abs() < 1e-2, "{volume} {whole}");
}

#[test]
fn an_svg_without_a_unit_is_asked_and_placed_by_a_click() {
    let mut s = Session::new();
    open_sketch(&mut s);
    let svg = b"<svg viewBox='0 0 40 20'><rect width='40' height='20'/><text>no</text></svg>";
    // File > Import with the sketch open starts the tool by itself.
    assert!(s.import_file("logo.svg", svg));
    assert_eq!(s.active_id(), Some("sketch_insert_file"));
    assert_eq!(s.cx.file_request, None);
    assert!(
        s.prompt().contains("does not say its unit"),
        "{}",
        s.prompt()
    );
    assert!(s.field_text("f_di_file").contains("1 text"));
    // Pixels first; then millimetres.
    let FieldValue::Choice { options, selected } = field(&s, "f_di_unit") else {
        panic!("a list");
    };
    assert_eq!(options[selected], "di_unit_screen");
    let mm = options.iter().position(|o| *o == "unit_mm").unwrap();
    s.set_field(
        "f_di_unit",
        FieldValue::Choice {
            options,
            selected: mm,
        },
    );
    s.set_field("f_di_scale", FieldValue::Number(2.0));
    s.point(v(7.0, 9.0), 0.0);
    assert!(s.active_id().is_none(), "{:?}", s.error);
    let id = s.cx.active_sketch.unwrap();
    let curves = s.cx.doc.sketch(id).unwrap().curves();
    let loops = find_loops(&curves, 1e-6);
    assert_eq!(loops.len(), 1);
    assert!((loops[0].exact_area().abs() - 80.0 * 40.0).abs() < 1e-6);
    let lo = loops[0].points.iter().fold(v(1e9, 1e9), |m, p| m.min(*p));
    assert!(lo.distance(v(7.0, 9.0)) < 1e-6, "{lo}");
}

#[test]
fn a_file_that_is_no_drawing_is_said_and_the_tool_waits_on() {
    let mut s = Session::new();
    open_sketch(&mut s);
    assert!(s.run("sketch_insert_file"));
    assert!(!s.import_file("a.dxf", b"hello"));
    assert_eq!(s.notice, Some("err_drw_dxf_read"));
    assert_eq!(s.active_id(), Some("sketch_insert_file"));
    s.ok();
    assert_eq!(s.error, Some("err_di_no_file"));
    s.cancel();
    // Outside a sketch the words say where such a file goes.
    let mut s = Session::new();
    for (name, key) in [
        ("a.dxf", "err_import_dxf"),
        ("a.SVG", "err_import_svg"),
        ("a.dwg", "err_import_dwg"),
        ("a.3mf", "err_import_mesh_kind"),
        ("a.glb", "err_import_mesh_kind"),
        ("a.xyzw", "err_import_kind"),
    ] {
        assert!(!s.import_file(name, b"0"));
        assert_eq!(s.notice, Some(key), "{name}");
        let text = s.notice_text().unwrap();
        assert!(text.contains(name) && !text.contains("{}"), "{text}");
    }
    assert!(crate::import::is_foreign("a.dxf") && !crate::import::is_foreign("a.kpart"));
}

/// Selects the face on top (`up`) or at the bottom of the only body.
fn select_cap(s: &mut Session, up: f64) {
    let shape = s.cx.build.shapes[0].clone();
    let faces = &shape.solid.faces;
    let cap = |f: &usize| {
        let plane = faces[*f].plane();
        plane.is_some_and(|p| p.normal().z * up > 0.9)
    };
    let face = (0..faces.len()).find(cap).unwrap();
    let item = s.sub_item(shape.feature, SubRef::Face(face)).unwrap();
    s.cx.selection = vec![item];
}

#[test]
fn a_face_with_a_hole_goes_to_the_cutter_and_comes_back() {
    let mut s = Session::new();
    pad_of(&mut s, 80.0, 50.0, 6.0, Some((v(20.0, 15.0), 10.0)));
    let whole = 80.0 * 50.0 - 100.0 * std::f64::consts::PI;
    for up in [1.0, -1.0] {
        select_cap(&mut s, up);
        assert!(s.run("outline_dxf"));
        assert_eq!(s.field_text("f_outline_size"), "80 x 50 mm");
        s.ok();
        assert_eq!(s.error, None);
        let (text, bytes) = written(&mut s);
        assert!(text.contains("  8\r\nHOLES\r\n"));
        let back = drawn::read("a.dxf", &bytes).unwrap();
        assert!((area(&back) - whole).abs() < 1e-3);
        let hole = back.lines.iter().find_map(|l| match l.curve {
            SketchEntity::Circle { center, radius } => Some((center, radius)),
            _ => None,
        });
        let (c, r) = hole.unwrap();
        assert!((r - 10.0).abs() < 1e-6);
        // Seen from outside: from below the hole is on the other side.
        let near = [c.x, 80.0 - c.x].map(|x| (x - 20.0).abs() < 1e-6);
        let across = [c.y, 50.0 - c.y].map(|y| (y - 15.0).abs() < 1e-6);
        assert!(near[0] || near[1]);
        let turned = near[0] == across[0];
        assert_eq!(turned, up > 0.0, "{c}");
    }
    // A document in inches writes inches.
    s.click_empty();
    assert!(s.choose_units(Some(UnitSystem::Inch)));
    select_cap(&mut s, 1.0);
    assert!(s.run("outline_dxf"));
    s.ok();
    let back = drawn::read("a.dxf", &written(&mut s).1).unwrap();
    assert_eq!(back.unit, drawn::Unit::Stated(25.4));
    assert!((area(&back) - whole).abs() < 1e-2);
}

#[test]
fn the_menu_of_a_sketch_writes_it_and_a_round_face_is_refused() {
    let mut s = Session::new();
    pad_of(&mut s, 80.0, 50.0, 6.0, Some((v(20.0, 15.0), 10.0)));
    let sketch = SelItem::Feature(id_of(&s, "Sketch.1"));
    assert!(s.has_outline(&sketch) && s.outline_of(sketch));
    s.ok();
    let (text, _) = written(&mut s);
    assert!(text.contains("OUTLINE") && text.contains("CIRCLE"));
    let shape = s.cx.build.shapes[0].clone();
    let round = (0..shape.solid.faces.len()).find(|f| shape.solid.faces[*f].plane().is_none());
    let item = s.sub_item(shape.feature, SubRef::Face(round.unwrap()));
    let item = item.unwrap();
    assert!(!s.has_outline(&item) && !s.outline_of(item));
    // Nothing chosen: OK says what is missing.
    s.click_empty();
    assert!(s.run("outline_dxf"));
    s.ok();
    assert_eq!(s.error, Some("err_outline_pick"));
}
