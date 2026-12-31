// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > Import and File > Open of STL, STEP and IGES files, driven like a user
//! (docs/design/import.md).

use crate::command::FieldValue;
use crate::common::plates::{id_of, pad_of};
use crate::doc::FeatureKind;
use crate::import::LengthUnit;
use crate::session::Session;
use crate::test_support::cube;
use crate::workspace::{DocumentKind, Workspace};

fn step_file(name: &str) -> Vec<u8> {
    let dir =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../kangal-core/tests/step");
    std::fs::read(dir.join(name)).unwrap()
}

/// The unit cube as an ASCII STL file.
fn cube_stl() -> Vec<u8> {
    let m = cube();
    let mut text = String::from("solid cube\n");
    for t in &m.triangles {
        text.push_str("facet normal 0 0 0\nouter loop\n");
        for &k in t {
            let p = m.vertices[k as usize];
            text.push_str(&format!("vertex {} {} {}\n", p.x, p.y, p.z));
        }
        text.push_str("endloop\nendfacet\n");
    }
    text.push_str("endsolid cube\n");
    text.into_bytes()
}

fn volume(s: &Session) -> f64 {
    s.cx.build
        .shapes
        .iter()
        .filter_map(|b| kangal_kernel::measure::solid_properties(&b.solid))
        .map(|p| p.volume)
        .sum()
}

#[test]
fn an_stl_file_becomes_a_mesh_in_its_unit() {
    let mut s = Session::new();
    assert!(s.import_file("cube.stl", &cube_stl()));
    // The Import Mesh dialog asks for the unit: inch.
    assert!(s.dialog().is_some());
    let inch = LengthUnit::ALL.iter().position(|u| *u == LengthUnit::Inch);
    s.set_field(
        "f_mesh_unit",
        FieldValue::Choice {
            options: &[],
            selected: inch.unwrap(),
        },
    );
    s.ok();
    assert_eq!(s.error, None);
    let mesh = id_of(&s, "Mesh.1");
    let Some(FeatureKind::Mesh(m)) = s.cx.doc.feature(mesh).map(|f| &f.kind) else {
        panic!("not a mesh");
    };
    assert_eq!(m.unit, LengthUnit::Inch);
    assert_eq!(m.source, "cube.stl");
    let p = m.properties();
    assert!((p.volume.unwrap() - 25.4f64.powi(3)).abs() < 1e-6);
    // Shown, and picked as a whole.
    let shape = s.cx.build.shape(mesh).expect("shown");
    assert!(shape.is_mesh());
    assert_eq!(shape.mesh.tris.len(), 12);
    assert_eq!(
        s.sub_item(mesh, crate::naming::SubRef::Face(0)),
        Some(crate::command::SelItem::Feature(mesh))
    );
    // It goes to an export with its own triangles.
    assert!(s.run("export"));
    s.ok();
    assert!(matches!(
        s.cx.file_request,
        Some(crate::command::FileRequest::Export { .. })
    ));
}

#[test]
fn a_step_file_adds_dead_solids_that_are_modelled_on() {
    let mut s = Session::new();
    assert!(s.import_file("block_hole.stp", &step_file("block_hole.stp")));
    let solid = id_of(&s, "Solid.1");
    assert!(matches!(
        s.cx.doc.feature(solid).map(|f| &f.kind),
        Some(FeatureKind::DatumSolid(_))
    ));
    assert_eq!(s.cx.build.errors, vec![]);
    let before = volume(&s);
    assert!((before - 45834.8673793324).abs() < 1e-3, "{before}");
    // One undo takes the import back; redo brings it again.
    assert!(s.run("undo"));
    assert!(s.cx.doc.state.features.iter().all(|f| f.name != "Solid.1"));
    assert!(s.run("redo"));
    assert!((volume(&s) - before).abs() < 1e-6);
    // A pad from inside the block (z 0 to 10) to 5 above it: 500 more.
    pad_of(&mut s, 10.0, 10.0, 15.0, None);
    assert_eq!(s.cx.build.errors, vec![]);
    assert!((volume(&s) - before - 500.0).abs() < 1e-3);
}

/// An IGES file of two solids (one written as trimmed surfaces) adds two
/// dead solids, one undo step; File > Open makes a part of them.
#[test]
fn an_iges_file_adds_dead_solids() {
    use kangal_kernel::geom::Frame;
    let a = kangal_kernel::primitive::make_box(&Frame::WORLD, 20.0, 10.0, 5.0).unwrap();
    let b = kangal_kernel::primitive::make_cylinder(
        &Frame::new(
            glam::DVec3::new(40.0, 0.0, 0.0),
            glam::DVec3::Z,
            glam::DVec3::X,
        )
        .unwrap(),
        4.0,
        10.0,
    )
    .unwrap();
    let bytes = crate::export::iges::write(
        &[("Box".into(), a), ("Pin".into(), b)],
        crate::export::iges::Style::Trimmed,
        "two.igs",
        1e-3,
    )
    .unwrap();
    let expected = 1000.0 + 160.0 * std::f64::consts::PI;
    let mut s = Session::new();
    assert!(s.import_file("two.igs", &bytes));
    assert!(matches!(
        s.cx.doc.feature(id_of(&s, "Solid.2")).map(|f| &f.kind),
        Some(FeatureKind::DatumSolid(_))
    ));
    assert_eq!(s.cx.build.errors, vec![]);
    assert!((volume(&s) - expected).abs() < 1e-2, "{}", volume(&s));
    assert!(s.run("undo"));
    assert!(s.cx.doc.state.features.iter().all(|f| f.name != "Solid.1"));
    let mut ws = Workspace::new();
    assert!(ws.open_foreign("two.igs", &bytes));
    let part = ws.active().unwrap();
    assert!((volume(part) - expected).abs() < 1e-2);
    // A file that is no IGES file imports nothing.
    assert!(!s.import_file("bad.igs", b"not an iges file"));
}

#[test]
fn a_step_assembly_opens_as_a_product_with_parts() {
    // A fresh workspace: its untouched Part1 gives way to the file.
    let mut ws = Workspace::new();
    assert!(ws.open_foreign("two_part_product.stp", &step_file("two_part_product.stp")));
    let docs = ws.documents();
    let names: Vec<&str> = docs.iter().map(|d| d.name.as_str()).collect();
    assert!(!names.contains(&"Part1"), "{names:?}");
    assert_eq!(
        docs.iter().filter(|d| d.kind == DocumentKind::Part).count(),
        2
    );
    let product = docs
        .iter()
        .find(|d| d.active)
        .expect("the product is active");
    assert_eq!(product.kind, DocumentKind::Product);
    assert_eq!(product.name, "Fixture");
    let s = ws.active().unwrap();
    let p = s.cx.doc.product().unwrap();
    let names: Vec<&str> = p.all().iter().map(|c| c.instance.as_str()).collect();
    assert_eq!(names.len(), 3, "{names:?}");
    for n in ["Plate.1", "Pin.1", "Pin.2"] {
        assert!(names.contains(&n), "{names:?}");
    }
}

const BOARD: &str = "\
.HEADER
BOARD_FILE 3.0 by_hand 2026/12/26 1
controller MM
.END_HEADER
.BOARD_OUTLINE UNOWNED
1.6
0 0 0 0
0 60 0 0
0 60 40 0
0 0 40 0
0 0 0 0
.END_BOARD_OUTLINE
.PLACEMENT
so8 amp U1
20 20 0 0 TOP PLACED
so8 amp U2
40 20 0 90 BOTTOM PLACED
.END_PLACEMENT
";

const PARTS: &str = "\
.HEADER
LIBRARY_FILE 3.0 by_hand 2026/12/26 1
.END_HEADER
.ELECTRICAL
so8 amp MM 1.75
0 -2.5 -2 0
0 2.5 -2 0
0 2.5 2 0
0 -2.5 2 0
0 -2.5 -2 0
.END_ELECTRICAL
";

/// A circuit board opens as a product, its parts from the file beside it.
#[test]
fn a_board_file_opens_as_a_product_with_its_parts() {
    let beside = |name: &str| (name == "b.emp").then(|| PARTS.as_bytes().to_vec());
    let bytes = crate::import::with_companion("b.emn", BOARD.into(), beside);
    let mut ws = Workspace::new();
    assert!(ws.open_foreign("b.emn", &bytes));
    let docs = ws.documents();
    let parts = docs.iter().filter(|d| d.kind == DocumentKind::Part);
    assert_eq!(parts.count(), 2);
    let s = ws.active().unwrap();
    assert_eq!(s.cx.doc.state.name, "controller");
    let all = s.cx.doc.product().unwrap().all();
    let names: Vec<&str> = all.iter().map(|c| c.instance.as_str()).collect();
    assert_eq!(names, ["controller.1", "U1", "U2"]);
    // Into a part: the board alone, and the notice says what is missing.
    let mut s = Session::new();
    assert!(s.import_file("b.emn", BOARD.as_bytes()));
    assert_eq!(s.notice, Some("note_idf_left_out"));
    assert!((volume(&s) - 60.0 * 40.0 * 1.6).abs() < 1e-6);
}

/// Opening a foreign file replaces only the untouched start part: a
/// changed one stays, and so does Part1 when nothing could be read.
#[test]
fn a_foreign_open_replaces_only_the_untouched_start_part() {
    let mut ws = Workspace::new();
    assert!(ws.open_foreign("block_hole.stp", &step_file("block_hole.stp")));
    assert_eq!(ws.documents().len(), 1);
    let mut ws = Workspace::new();
    assert!(!ws.open_foreign("bad.stp", b"not a step file"));
    assert_eq!(ws.documents().len(), 1);
    assert_eq!(ws.documents()[0].name, "Part1");
    let mut ws = Workspace::new();
    pad_of(ws.active_mut().unwrap(), 10.0, 10.0, 5.0, None);
    assert!(ws.open_foreign("cube.stl", &cube_stl()));
    assert_eq!(ws.documents().len(), 2);
}

/// The path file of a printer comes in as the beads it lays, with what came
/// out of the nozzle told in a notice.
#[test]
fn a_path_file_becomes_its_beads() {
    let path = b"G21\nG90\nM83\nG1 X0 Y0 Z0.2 F600\nG1 X40 E1.6\nG1 Y20 E0.8\n";
    let mut s = Session::new();
    assert!(s.import_file("part.gcode", path));
    assert_eq!(s.notice, Some("note_path_read"));
    s.dismiss_notice();
    s.ok();
    assert_eq!(s.error, None);
    let mesh = id_of(&s, "Mesh.1");
    let Some(FeatureKind::Mesh(m)) = s.cx.doc.feature(mesh).map(|f| &f.kind) else {
        panic!("not a mesh");
    };
    // 2.4 mm of a thread of 1.75 mm.
    let volume = m.mesh.properties(1.0).volume.unwrap();
    assert!((volume - 5.772_677).abs() < 1e-5, "{volume}");
    let mut s = Session::new();
    assert!(!s.import_file("empty.gcode", b"G28\nG1 X5\n"));
    assert_eq!(s.notice, Some("err_path_no_beads"));
    let mut ws = Workspace::new();
    assert!(ws.open_foreign("part.gcode", path));
    assert_eq!(ws.documents().len(), 1);
}

/// The colours a STEP file styles its solid and faces with become the dead
/// solid's colour and face overrides (a face by its place in the stored solid:
/// #115 is the shell's second face).
#[test]
fn step_colours_paint_the_solid_and_its_faces() {
    let text = String::from_utf8(step_file("block_hole.stp")).unwrap();
    let styles = "#9001=COLOUR_RGB('',0.2,0.4,0.6);\n\
        #9002=FILL_AREA_STYLE_COLOUR('',#9001);\n\
        #9003=FILL_AREA_STYLE('',(#9002));\n\
        #9004=SURFACE_STYLE_FILL_AREA(#9003);\n\
        #9005=SURFACE_SIDE_STYLE('',(#9004));\n\
        #9006=SURFACE_STYLE_USAGE(.BOTH.,#9005);\n\
        #9007=PRESENTATION_STYLE_ASSIGNMENT((#9006));\n\
        #9008=STYLED_ITEM('color',(#9007),#304);\n\
        #9011=DRAUGHTING_PRE_DEFINED_COLOUR('red');\n\
        #9012=FILL_AREA_STYLE_COLOUR('',#9011);\n\
        #9013=FILL_AREA_STYLE('',(#9012));\n\
        #9014=SURFACE_STYLE_FILL_AREA(#9013);\n\
        #9015=SURFACE_SIDE_STYLE('',(#9014));\n\
        #9016=SURFACE_STYLE_USAGE(.BOTH.,#9015);\n\
        #9017=CURVE_STYLE('',#9018,POSITIVE_LENGTH_MEASURE(0.1),#9019);\n\
        #9018=DRAUGHTING_PRE_DEFINED_CURVE_FONT('continuous');\n\
        #9019=DRAUGHTING_PRE_DEFINED_COLOUR('green');\n\
        #9020=PRESENTATION_STYLE_ASSIGNMENT((#9017,#9016));\n\
        #9021=OVER_RIDING_STYLED_ITEM('color',(#9020),#115,#9008);\n";
    let at = text.rfind("ENDSEC;").unwrap();
    let painted = format!("{}{styles}{}", &text[..at], &text[at..]);
    let mut s = Session::new();
    assert!(s.import_file("block_hole.stp", painted.as_bytes()));
    let solid = id_of(&s, "Solid.1");
    let g = &s.cx.doc.state.graphics;
    assert_eq!(g.of(solid).fill, Some([51, 102, 153]));
    let face = |k: u32| {
        crate::naming::FaceName::new(
            solid,
            crate::naming::Role::Imported,
            crate::sketch::ElementId(k),
            0,
        )
    };
    let shape = &s.cx.build.shapes[0];
    let looks = g.looks(solid, &shape.named());
    let look = |k| looks[shape.faces.iter().position(|f| *f == face(k)).unwrap()];
    assert_eq!(look(2).color, Some([255, 0, 0]));
    assert_eq!(look(1).color, Some([51, 102, 153]));
    assert_eq!(g.faces.len(), 1);
    // A file with no styles paints nothing.
    assert!(s.import_file("block_hole.stp", &step_file("block_hole.stp")));
    let plain = id_of(&s, "Solid.2");
    assert!(s.cx.doc.state.graphics.of(plain).is_empty());
}

/// Replace from File reads a new version of the STEP file into the selected
/// Solid.n; the pad on it follows, one undo brings the old solid back.
#[test]
fn replace_from_file_reads_a_new_version_into_the_solid() {
    let mut s = Session::new();
    assert!(!s.enabled("replace_solid"), "nothing selected");
    assert!(s.import_file("block_hole.stp", &step_file("block_hole.stp")));
    let solid = id_of(&s, "Solid.1");
    pad_of(&mut s, 10.0, 10.0, 15.0, None);
    let before = volume(&s);
    s.cx.select_only(solid);
    assert!(s.enabled("replace_solid"));
    assert!(s.run("replace_solid"));
    assert_eq!(
        s.cx.file_request.take(),
        Some(crate::command::FileRequest::Import)
    );
    // An STL file cannot replace it.
    assert!(!s.import_file("cube.stl", &cube_stl()));
    assert_eq!(s.notice, Some("err_replace_solid_kind"));
    s.dismiss_notice();
    // The new version: the revolved part of the same series.
    s.cx.select_only(solid);
    assert!(s.run("replace_solid"));
    s.cx.file_request = None;
    assert!(s.import_file("revolved.stp", &step_file("revolved.stp")));
    assert_eq!(id_of(&s, "Solid.1"), solid);
    assert!(s.cx.doc.state.features.iter().all(|f| f.name != "Solid.2"));
    assert!((volume(&s) - before).abs() > 1.0, "the solid changed");
    assert!(s.run("undo"));
    assert!((volume(&s) - before).abs() < 1e-6);
    // Without Replace, Import adds a new solid again.
    assert!(s.import_file("block_hole.stp", &step_file("block_hole.stp")));
    id_of(&s, "Solid.2");
}

/// Another version of the file may give the same faces in another order: a
/// face is not whichever has its number now.
#[test]
fn faces_in_another_order_keep_what_stands_on_them() {
    let mut s = Session::new();
    assert!(s.import_file("block_hole.stp", &step_file("block_hole.stp")));
    let solid = id_of(&s, "Solid.1");
    pad_of(&mut s, 10.0, 10.0, 15.0, None);
    let before = volume(&s);
    let kind = s.cx.doc.feature(solid).unwrap().kind.clone();
    let FeatureKind::DatumSolid(mut turned) = kind else {
        panic!("not a stored solid");
    };
    let many = turned.solid.faces.len();
    turned.solid.faces.rotate_left(1);
    for f in turned.solid.shells.iter_mut().flatten() {
        *f = (*f + many - 1) % many;
    }
    let turned = FeatureKind::DatumSolid(turned);
    assert_eq!(s.cx.doc.replace_solid(solid, turned), Ok(0));
    s.refresh();
    assert_eq!(s.cx.build.errors, vec![]);
    assert!((volume(&s) - before).abs() < 1e-6);
}

#[test]
fn unmapped_step_entities_are_refused_by_name_and_count() {
    let text = String::from_utf8(step_file("block_hole.stp")).unwrap();
    // The unclamped uniform form is not read.
    let text = text.replace("CYLINDRICAL_SURFACE", "UNIFORM_SURFACE");
    let mut s = Session::new();
    let features = s.cx.doc.state.features.len();
    assert!(!s.import_file("spline.stp", text.as_bytes()));
    assert_eq!(s.notice, Some("err_step_unmapped"));
    match &s.notice_problem {
        Some(crate::doc::Problem::Product { detail, .. }) => {
            assert!(detail.contains("UNIFORM_SURFACE (2)"), "{detail}");
        }
        other => panic!("{other:?}"),
    }
    // Said once, where the message has its place for it.
    let said = s.notice_text().unwrap();
    assert_eq!(said.matches("UNIFORM_SURFACE (2)").count(), 1, "{said}");
    assert!(!said.contains("{}"), "{said}");
    assert_eq!(s.cx.doc.state.features.len(), features);
}

/// A whole part: a dead solid from an imported block with a pad on
/// it, and a mesh in inches.
fn whole_part() -> Session {
    let mut s = Session::new();
    assert!(s.import_file("block_hole.stp", &step_file("block_hole.stp")));
    pad_of(&mut s, 10.0, 10.0, 15.0, None);
    assert!(s.import_file("cube.stl", &cube_stl()));
    s.set_field(
        "f_mesh_unit",
        FieldValue::Choice {
            options: &[],
            selected: 2,
        },
    );
    s.ok();
    s
}

#[test]
fn a_saved_part_keeps_its_imports() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
}

/// An imported sweep along a spline, a dead solid of
/// rational B-spline faces and edges, with a pad through its start.
fn spline_part() -> Session {
    let mut s = Session::new();
    assert!(s.import_file("sweep.stp", &step_file("sweep.stp")));
    pad_of(&mut s, 6.0, 6.0, 3.0, None);
    assert_eq!(s.cx.build.errors, vec![]);
    s
}

#[test]
fn a_saved_part_keeps_its_b_spline_solid() {
    let t = spline_part();
    let text = t.document_text();
    assert!(text.contains("\"Bspline\""), "B-splines are stored");
    let mut s = Session::new();
    assert!(s.opened(&text, None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    assert!((volume(&s) - volume(&t)).abs() < 1e-6);
}

/// The unit of a file that names none is chosen in the options, and the
/// notice says where.
#[test]
fn a_step_file_without_a_unit_is_taken_in_the_unit_of_the_options() {
    use crate::options::{table::IMPORT_UNIT, RowValue};
    let text = String::from_utf8(step_file("block_hole.stp")).unwrap();
    let text = text
        .replace("LENGTH_UNIT()", "")
        .replace("LENGTH_UNIT ( )", "");
    let mut s = Session::new();
    assert!(s.import_file("a.stp", text.as_bytes()));
    let said = s.notice_text().unwrap();
    assert!(
        said.contains("taken as mm") && said.contains("Options"),
        "{said}"
    );
    let small = volume(&s);
    let mut s = Session::new();
    s.cx.options
        .set(&IMPORT_UNIT, &RowValue::Choice(3))
        .unwrap();
    assert!(s.import_file("a.stp", text.as_bytes()));
    assert!(s.notice_text().unwrap().contains("taken as cm"));
    assert!((volume(&s) / small / 1000.0 - 1.0).abs() < 1e-9);
}

/// Three kilometres: said when the unit is chosen, not at the first fillet.
#[test]
fn a_mesh_too_large_in_its_unit_asks_for_a_smaller_one() {
    let mut s = Session::new();
    let far = String::from_utf8(cube_stl())
        .unwrap()
        .replace("vertex 1 ", "vertex 3000 ");
    assert!(s.import_file("cube.stl", far.as_bytes()));
    let unit = |s: &mut Session, u: LengthUnit| {
        let selected = LengthUnit::ALL.iter().position(|x| *x == u).unwrap();
        s.set_field(
            "f_mesh_unit",
            FieldValue::Choice {
                options: &[],
                selected,
            },
        );
    };
    unit(&mut s, LengthUnit::M);
    s.ok();
    assert_eq!(s.error, Some("err_mesh_too_large"));
    unit(&mut s, LengthUnit::Mm);
    s.ok();
    assert_eq!(s.error, None);
    id_of(&s, "Mesh.1");
}
