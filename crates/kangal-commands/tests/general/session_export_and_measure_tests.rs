// SPDX-License-Identifier: AGPL-3.0-or-later
//! Export (mesh files) and Measure, driven like a user.

use crate::command::{FieldValue, FileRequest, Pick, SelFilter};
use crate::common::plates::{
    exact_reading, face_where, field, id_of, is_cylinder, pad_of, plane_face, plate,
    plate_with_hole, v,
};
use crate::export::{zip, Format};
use crate::session::Session;

/// The `Choice` field's chosen index.
fn select(s: &Session, key: &str) -> usize {
    match field(s, key) {
        FieldValue::Choice {
            selected: index, ..
        } => index,
        other => panic!("{key}: {other:?}"),
    }
}

fn export_request(s: &mut Session) -> (String, &'static str, Vec<u8>) {
    match s.cx.file_request.take() {
        Some(FileRequest::Export {
            name,
            extension,
            bytes,
        }) => (name, extension, bytes),
        other => panic!("no export request: {other:?}"),
    }
}

fn set_format(s: &mut Session, format: Format) {
    let index = Format::ALL.iter().position(|f| *f == format).unwrap();
    s.set_field(
        "f_format",
        FieldValue::Choice {
            selected: index,
            options: &[],
        },
    );
    assert_eq!(select(s, "f_format"), index);
}

#[test]
fn export_writes_every_format_through_a_file_request() {
    let mut s = plate();
    // Command -> dialog: Pad.1 is selected after Pad; it stands for its body.
    assert!(s.run("export"));
    assert_eq!(s.active_id(), Some("export"));
    assert_eq!(s.request().pick, Some(SelFilter::Body));
    assert!(s.request().dialog);
    let pad = id_of(&s, "PartBody");
    assert_eq!(
        field(&s, "f_export_body"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(pad)),
            active: true
        }
    );
    // A box: 12 triangles.
    assert_eq!(field(&s, "f_triangles"), FieldValue::Count(12));

    for (format, extension) in [
        (Format::StlBinary, "stl"),
        (Format::StlAscii, "stl"),
        (Format::Obj, "obj"),
        (Format::ThreeMf, "3mf"),
        (Format::Iges, "igs"),
        (Format::IgesBrep, "igs"),
        (Format::Step, "stp"),
        (Format::StepAp242, "stp"),
        (Format::Glb, "glb"),
        (Format::Page, "html"),
    ] {
        assert!(s.run("export"));
        set_format(&mut s, format);
        s.ok();
        assert_eq!(s.error, None);
        assert_eq!(s.active_id(), None, "OK closes the dialog");
        let (name, ext, bytes) = export_request(&mut s);
        assert_eq!(ext, extension);
        assert_eq!(name, "PartBody", "named after the body");
        match format {
            Format::StlBinary => {
                assert_eq!(bytes.len(), 84 + 50 * 12);
                assert_eq!(&bytes[80..84], &12u32.to_le_bytes());
            }
            Format::StlAscii => {
                let text = String::from_utf8(bytes).unwrap();
                assert!(text.starts_with("solid PartBody\n"));
                assert_eq!(text.matches("facet normal").count(), 12);
            }
            Format::Obj => {
                let text = String::from_utf8(bytes).unwrap();
                assert_eq!(text.lines().filter(|l| l.starts_with("v ")).count(), 8);
                assert_eq!(text.lines().filter(|l| l.starts_with("f ")).count(), 12);
            }
            Format::ThreeMf => {
                let entries = zip::read_stored(&bytes).unwrap();
                assert_eq!(entries.len(), 3);
                let model = String::from_utf8(entries[2].data.clone()).unwrap();
                assert!(model.contains("unit=\"millimeter\""));
                assert!(model.contains("name=\"PartBody\""));
            }
            Format::Iges | Format::IgesBrep => {
                // The exact box comes back from the file.
                let m = crate::import::iges::read(&bytes, "PartBody.igs").unwrap();
                assert_eq!(m.solids.len(), 1);
                assert_eq!(m.solids[0].faces.len(), 6);
                let text = String::from_utf8(bytes).unwrap();
                let entity = if format == Format::Iges {
                    "     144"
                } else {
                    "     186"
                };
                assert!(text
                    .lines()
                    .any(|l| l.starts_with(entity) && &l[72..73] == "D"));
            }
            Format::Step | Format::StepAp242 => {
                // The exact box comes back from the file.
                let m = crate::import::step::read(&bytes, "PartBody.stp").unwrap();
                assert_eq!(m.parts.len(), 1);
                assert_eq!(m.parts[0].solid.faces.len(), 6);
            }
            Format::Glb => {
                assert_eq!(&bytes[..4], b"glTF");
                let text = String::from_utf8_lossy(&bytes);
                assert!(text.contains("\"name\":\"PartBody\""));
            }
            Format::Page => {
                let text = String::from_utf8(bytes).unwrap();
                assert!(text.starts_with("<!DOCTYPE html>") && text.contains("id=\"m\""));
            }
        }
    }
    // The document is untouched and there is nothing to undo from exporting.
    assert!(!s.cx.doc.is_modified() || s.cx.doc.can_undo());
}

#[test]
fn export_of_an_empty_part_is_refused_in_the_dialog_without_an_error_state() {
    let mut s = Session::new();
    assert!(s.run("export"));
    s.ok();
    assert_eq!(s.error, Some("err_nothing_to_export"));
    assert_eq!(s.active_id(), Some("export"), "the dialog stays open");
    assert_eq!(s.cx.file_request, None);
    s.cancel();
    assert_eq!(s.cx.file_request, None);
}

#[test]
fn export_takes_the_selected_body_or_the_whole_part_and_the_tolerances_refine_it() {
    let mut s = Session::new();
    pad_of(&mut s, 40.0, 20.0, 10.0, Some((v(20.0, 10.0), 4.0)));
    // A second pad, apart from the first: both are lumps of the one PartBody
    // solid, so they export together.
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(v(100.0, 0.0), 0.0);
    s.point(v(110.0, 10.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.ok();
    let (pad1, pad2) = (id_of(&s, "Pad.1"), id_of(&s, "Pad.2"));

    let body = id_of(&s, "PartBody");
    // Empty the selection: the whole part.
    s.click_empty();
    assert!(s.run("export"));
    let FieldValue::Count(all) = field(&s, "f_triangles") else {
        panic!()
    };
    assert_eq!(
        field(&s, "f_export_body"),
        FieldValue::Slot {
            filled: None,
            active: true
        }
    );
    // Selection -> command: Pad.2 stands for the body that holds it.
    s.cancel();
    s.click(pad2, false);
    assert!(s.run("export"));
    assert_eq!(
        field(&s, "f_export_body"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(body)),
            active: true
        }
    );
    assert_eq!(field(&s, "f_triangles"), FieldValue::Count(all));
    // Picking Pad.1 in the view or tree picks the same body.
    s.click(pad1, false);
    assert_eq!(field(&s, "f_triangles"), FieldValue::Count(all));
    // Emptying the box exports everything again.
    s.set_field(
        "f_export_body",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    assert_eq!(field(&s, "f_triangles"), FieldValue::Count(all));

    // A finer tolerance means more triangles (the hole is a circle).
    s.set_field("f_linear_tolerance", FieldValue::Length(0.001));
    let FieldValue::Count(fine) = field(&s, "f_triangles") else {
        panic!()
    };
    assert!(fine > all, "{fine} <= {all}");
    s.set_field("f_linear_tolerance", FieldValue::Length(1.0));
    s.set_field("f_angular_tolerance", FieldValue::Angle(1.0));
    let FieldValue::Count(coarse) = field(&s, "f_triangles") else {
        panic!()
    };
    assert!(coarse < all, "{coarse} >= {all}");

    // OK exports the part (one body, two lumps) in one ASCII file.
    set_format(&mut s, Format::StlAscii);
    s.ok();
    let (name, _, bytes) = export_request(&mut s);
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(text.matches("endsolid").count(), 1, "one solid per body");
    assert_eq!(text.matches("facet normal").count(), coarse);
    assert_eq!(name, s.cx.doc.state.name);
}

#[test]
fn a_family_button_follows_the_command_run_last() {
    use crate::workbench::family;
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    let arcs = family("fam_arc").unwrap();
    assert_eq!(s.ribbon.current(arcs), "arc");
    assert!(s.run("arc_3pt_limits"));
    assert_eq!(s.ribbon.current(arcs), "arc_3pt_limits");
    // Another family's command, or a single one, changes nothing here.
    assert!(s.run("line"));
    assert!(s.run("circle_3pt"));
    assert_eq!(s.ribbon.current(arcs), "arc_3pt_limits");
    assert_eq!(
        s.ribbon.current(family("fam_circle").unwrap()),
        "circle_3pt"
    );
    assert!(s.run("arc"));
    assert_eq!(s.ribbon.current(arcs), "arc");
    // A command that cannot start (it belongs to another workbench) is not noted.
    assert!(!s.run("pad"));
}

// ---- Measure ---------------------------------------------------------------------

#[track_caller]
fn about(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{a} vs {b}");
}

#[test]
fn measure_item_reads_a_hole_a_face_and_the_body() {
    use crate::naming::SubRef;
    use std::f64::consts::PI;
    let mut s = plate_with_hole();
    let body = id_of(&s, "PartBody");
    let pad = id_of(&s, "Pad.1");
    s.click_empty();
    // The dialog opens at once; an empty selection is not an error.
    assert!(s.run("measure_item"));
    assert_eq!(s.error, None);
    assert_eq!(s.request().pick, Some(SelFilter::Measurable));
    assert!(s.request().dialog);
    assert_eq!(
        field(&s, "f_measure_item"),
        FieldValue::Slot {
            filled: None,
            active: true
        }
    );
    assert_eq!(field(&s, "f_m_note"), FieldValue::Info("m_select_one"));
    assert!(s.overlay().is_empty());

    // The hole: radius and diameter exact, not from the display mesh.
    s.click_sub(body, face_where(&s, is_cylinder), false);
    assert_eq!(field(&s, "f_m_kind"), FieldValue::Info("m_kind_cylinder"));
    about(exact_reading(&s, "f_m_radius"), 10.0);
    about(exact_reading(&s, "f_m_diameter"), 20.0);
    about(exact_reading(&s, "f_m_area"), 2.0 * PI * 10.0 * 20.0);
    assert_eq!(field(&s, "f_m_accuracy"), FieldValue::Info("m_exact"));
    let FieldValue::Slot {
        filled: Some(Pick::Sub(owner, SubRef::Face(_))),
        ..
    } = field(&s, "f_measure_item")
    else {
        panic!("the box holds the face")
    };
    assert_eq!(owner, pad);
    let overlay = s.overlay();
    assert_eq!(overlay.labels.len(), 1);
    assert_eq!(overlay.labels[0].1, "R 10 mm");

    // The top face: a rectangle less the hole.
    let top = plane_face(&s, glam::DVec3::Z, glam::DVec3::new(0.0, 0.0, 20.0));
    s.click_sub(body, top, false);
    assert_eq!(field(&s, "f_m_kind"), FieldValue::Info("m_kind_plane"));
    about(exact_reading(&s, "f_m_area"), 4000.0 - PI * 100.0);
    about(exact_reading(&s, "f_m_perimeter"), 260.0 + 2.0 * PI * 10.0);
    assert_eq!(
        field(&s, "f_m_area_center").reading_text().unwrap(),
        "(40, 25, 20)"
    );

    // A circular edge of the hole.
    let shape = &s.cx.build.shapes[0];
    let edge = (0..shape.solid.edges.len())
        .find(|&e| {
            matches!(
                shape.solid.edges[e].curve,
                kangal_kernel::curve::Curve::Circle(_)
            )
        })
        .unwrap();
    let corner = (0..shape.solid.vertices.len())
        .find(|&i| shape.solid.vertices[i].distance(glam::DVec3::new(80.0, 50.0, 20.0)) < 1e-9)
        .unwrap();
    s.click_sub(body, SubRef::Edge(edge), false);
    assert_eq!(field(&s, "f_m_kind"), FieldValue::Info("m_kind_circle"));
    about(exact_reading(&s, "f_m_radius"), 10.0);
    about(exact_reading(&s, "f_m_length"), 2.0 * PI * 10.0);

    // A vertex: its coordinates.
    s.click_sub(body, SubRef::Vertex(corner), false);
    assert_eq!(
        field(&s, "f_m_coordinates").reading_text().unwrap(),
        "(80, 50, 20)"
    );

    // The body (the pad in the tree stands for it): the exact volume.
    s.click(pad, false);
    assert_eq!(field(&s, "f_m_kind"), FieldValue::Info("m_kind_body"));
    let volume = exact_reading(&s, "f_m_volume");
    about(volume, 80_000.0 - PI * 100.0 * 20.0);
    assert_eq!(format!("{volume:.1}"), "73716.8");
    assert_eq!(field(&s, "f_m_cog").reading_text().unwrap(), "(40, 25, 10)");

    // Emptying the box, then OK: nothing was changed.
    s.set_field(
        "f_measure_item",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    assert_eq!(field(&s, "f_m_note"), FieldValue::Info("m_select_one"));
    let undo = s.cx.doc.can_undo();
    s.ok();
    assert_eq!(s.active_id(), None);
    assert_eq!(s.cx.doc.can_undo(), undo, "measuring adds no undo step");

    // Selection -> command: the selected face is measured at once.
    s.click_sub(body, face_where(&s, is_cylinder), false);
    assert!(s.run("measure_item"));
    about(exact_reading(&s, "f_m_radius"), 10.0);
    s.cancel();
}

#[test]
fn measure_highlights_what_it_measures_while_the_dialog_is_open() {
    use glam::DVec3;
    let mut s = plate_with_hole();
    let body = id_of(&s, "PartBody");
    s.click_empty();
    let lit = |s: &Session| s.cx.highlighted_faces(&s.cx.build.shapes[0]);
    let top = plane_face(&s, DVec3::Z, DVec3::new(0.0, 0.0, 20.0));
    let bottom = plane_face(&s, -DVec3::Z, DVec3::ZERO);
    let (crate::naming::SubRef::Face(top_i), crate::naming::SubRef::Face(bottom_i)) = (top, bottom)
    else {
        panic!("faces");
    };
    // Measure Item: the face is lit while it is held, not after the dialog.
    assert!(s.run("measure_item"));
    assert!(lit(&s).is_empty());
    s.click_sub(body, top, false);
    assert_eq!(lit(&s), vec![top_i]);
    assert!(s.cx.selection.is_empty(), "highlighted, not selected");
    s.click_sub(body, bottom, false);
    assert_eq!(lit(&s), vec![bottom_i], "the box holds one element");
    s.set_field(
        "f_measure_item",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    assert!(lit(&s).is_empty(), "an emptied box lights nothing");
    s.click_sub(body, top, false);
    s.cancel();
    assert!(lit(&s).is_empty(), "closing the dialog clears it");
    // Measure Between: both elements.
    assert!(s.run("measure_between"));
    s.click_sub(body, top, false);
    assert_eq!(lit(&s), vec![top_i]);
    s.click_sub(body, bottom, false);
    let mut both = vec![top_i, bottom_i];
    both.sort_unstable();
    assert_eq!(lit(&s), both);
    s.ok();
    assert!(lit(&s).is_empty(), "OK clears it");
}

#[test]
fn measure_between_two_faces_gives_the_thickness_and_draws_it() {
    use glam::DVec3;
    let mut s = plate_with_hole();
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("measure_between"));
    assert_eq!(s.error, None);
    assert_eq!(s.request().pick, Some(SelFilter::Measurable));
    assert_eq!(field(&s, "f_m_note"), FieldValue::Info("m_select_two"));
    let active = |s: &Session, key| matches!(field(s, key), FieldValue::Slot { active: true, .. });
    assert!(active(&s, "f_m_first") && !active(&s, "f_m_second"));

    let top = plane_face(&s, DVec3::Z, DVec3::new(0.0, 0.0, 20.0));
    let bottom = plane_face(&s, -DVec3::Z, DVec3::ZERO);
    s.click_sub(body, top, false);
    assert!(
        active(&s, "f_m_second"),
        "the second box takes the next pick"
    );
    assert!(s.overlay().is_empty());
    s.click_sub(body, bottom, false);
    about(exact_reading(&s, "f_m_distance"), 20.0);
    about(exact_reading(&s, "f_m_dz"), -20.0);
    about(exact_reading(&s, "f_m_dx"), 0.0);
    about(exact_reading(&s, "f_m_angle"), 0.0);
    let overlay = s.overlay();
    assert_eq!(overlay.points.len(), 2);
    assert_eq!(overlay.lines.len(), 1);
    assert_eq!(overlay.labels[0].1, "20 mm");
    let [a, b] = overlay.lines[0];
    about(a.z, 20.0);
    about(b.z, 0.0);

    // The second box keeps taking picks: the hole against the top face
    // (they touch), then, with a new first element, the left side against
    // the hole (30 mm of wall).
    s.click_sub(body, face_where(&s, is_cylinder), false);
    about(exact_reading(&s, "f_m_distance"), 0.0);
    assert_eq!(field(&s, "f_m_note"), FieldValue::Info("m_intersect"));
    s.set_field(
        "f_m_first",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    assert_eq!(field(&s, "f_m_note"), FieldValue::Info("m_select_two"));
    let left = plane_face(&s, -DVec3::X, DVec3::ZERO);
    s.click_sub(body, left, false);
    about(exact_reading(&s, "f_m_distance"), 30.0);
    about(exact_reading(&s, "f_m_dx"), 30.0);
    // The hole's axis lies parallel to the side face.
    about(exact_reading(&s, "f_m_angle"), 0.0);
    // A plane feature: the zx plane holds the front side of the plate
    // (y = 0), 15 mm from the hole.
    let zx = id_of(&s, "zx plane");
    s.set_field(
        "f_m_first",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(zx, false);
    about(exact_reading(&s, "f_m_distance"), 15.0);
    s.ok();
    assert_eq!(s.active_id(), None);
    assert!(s.overlay().is_empty());
}

#[test]
fn measure_between_works_on_sketch_elements() {
    use crate::sketch::SketchEntity;
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(30.0, 12.0), 0.0);
    let sketch = s.cx.active_sketch.unwrap();
    let horizontal: Vec<_> =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .elements
            .iter()
            .filter(|e| matches!(e.curve, SketchEntity::Line { a, b } if (a.y - b.y).abs() < 1e-9))
            .map(|e| e.id)
            .collect();
    assert_eq!(horizontal.len(), 2);
    assert!(s.run("measure_between"));
    assert_eq!(s.request().pick, Some(SelFilter::SketchGeometry));
    // Two opposite sides of the rectangle.
    s.click_element(horizontal[0], false);
    s.click_element(horizontal[1], false);
    about(exact_reading(&s, "f_m_distance"), 12.0);
    about(exact_reading(&s, "f_m_angle"), 0.0);
    // Measure Item on a side.
    s.cancel();
    assert!(s.run("measure_item"));
    s.click_element(horizontal[0], false);
    about(exact_reading(&s, "f_m_length"), 30.0);
    s.cancel();
}

#[test]
fn measure_modes_switch_in_the_dialog_and_keep_the_element() {
    use crate::session::MODE_ROW;
    use glam::DVec3;
    let mut s = plate_with_hole();
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("measure_item"));
    // The mode row is the first row of the dialog; there is no settings window.
    let rows = s.dialog().unwrap();
    assert_eq!(rows[0].key, MODE_ROW);
    assert_eq!(
        rows[0].value,
        FieldValue::Choice {
            options: &["measure_between", "measure_item"],
            selected: 1
        }
    );
    assert!(s.tool_settings().is_none());
    let top = plane_face(&s, DVec3::Z, DVec3::new(0.0, 0.0, 20.0));
    s.click_sub(body, top, false);
    let filled = |s: &Session, key| {
        matches!(
            field(s, key),
            FieldValue::Slot {
                filled: Some(_),
                ..
            }
        )
    };
    assert!(filled(&s, "f_measure_item"));
    // Between: the element is its first, the second box is active.
    s.set_field(
        MODE_ROW,
        FieldValue::Choice {
            options: &["measure_between", "measure_item"],
            selected: 0,
        },
    );
    assert_eq!(s.active_id(), Some("measure_between"));
    assert!(filled(&s, "f_m_first"));
    assert!(matches!(
        field(&s, "f_m_second"),
        FieldValue::Slot {
            filled: None,
            active: true
        }
    ));
    let bottom = plane_face(&s, -DVec3::Z, DVec3::ZERO);
    s.click_sub(body, bottom, false);
    about(exact_reading(&s, "f_m_distance"), 20.0);
    // Back to Item with M: the first element is the item again.
    assert!(s.cycle_mode());
    assert_eq!(s.active_id(), Some("measure_item"));
    assert!(filled(&s, "f_measure_item"));
    // The command id of the other mode switches too, keeping the element.
    assert!(s.run("measure_between"));
    assert_eq!(s.active_id(), Some("measure_between"));
    assert!(filled(&s, "f_m_first"));
    assert!(!s.switch_mode("pad"));
    s.cancel();
    // Started alone, each id starts Measure in its mode.
    assert!(s.run("measure_between"));
    assert_eq!(s.active_id(), Some("measure_between"));
    s.cancel();
}

#[test]
fn the_sketch_palette_holds_toggles_only() {
    use crate::workbench::tool_options;
    let palette = crate::ribbon::ribbon_group("tb_sketch_tools").unwrap();
    for id in tool_options() {
        assert!(!palette.commands.contains(id), "{id} is in the palette");
    }
    // Element type, Snap to Point, Grid, Geometrical and Dimensional
    // Constraints, Snap to 3D and three of the drawing aids.
    assert_eq!(palette.palette.len(), 9);
    // Agents keep the ids; the search leaves the options out.
    let s = plate_with_hole();
    assert!(s
        .search_tools("profile")
        .iter()
        .all(|h| !tool_options().contains(&h.id)));
}
