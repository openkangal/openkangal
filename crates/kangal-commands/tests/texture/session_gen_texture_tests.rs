// SPDX-License-Identifier: AGPL-3.0-or-later
//! Generative Texture (docs/design/implicit-core.md §11), driven like a
//! user: a bracket filled with a gyroid, a shell field, an expression typed
//! in, Convert to Mesh to a watertight STL, the limits, save and reopen.

use crate::command::{FieldValue, FileRequest, Pick};
use crate::common::plates::{field, id_of, pad_of, v};
use crate::doc::{FeatureId, FeatureKind};
use crate::export::Format;
use crate::implicit::{Generator, Tpms};
use crate::session::Session;
use std::collections::HashMap;

/// The bracket: a 60 x 30 plate 20 thick with a bore of radius 5.
fn bracket() -> Session {
    let mut s = Session::new();
    pad_of(&mut s, 60.0, 30.0, 20.0, Some((v(15.0, 15.0), 5.0)));
    assert_eq!(s.cx.build.errors, vec![]);
    s
}

const BRACKET_VOLUME: f64 = 60.0 * 30.0 * 20.0 - std::f64::consts::PI * 25.0 * 20.0;

fn length(s: &mut Session, key: &str, value: f64) {
    s.set_field(key, FieldValue::Length(value));
}

fn choose(s: &mut Session, key: &str, selected: usize) {
    s.set_field(
        key,
        FieldValue::Choice {
            options: &[],
            selected,
        },
    );
}

/// The volume of the mesh `feature` shows.
fn mesh_volume(s: &Session, feature: FeatureId) -> f64 {
    let shape = s.cx.build.shape(feature).expect("shown");
    assert!(shape.is_mesh(), "a mesh result");
    shape.mesh.volume()
}

/// Sets parameter `path` of feature `name` (mm) as the tree would.
fn set(s: &mut Session, name: &str, path: &str, value: f64) {
    let target = crate::params::ParamRef::feature(id_of(s, name), path.to_string());
    s.set_parameter_value(&target, value).unwrap();
    assert_eq!(s.error, None);
}

/// The last feature of the tree.
fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

/// Fills the bracket with a gyroid of cell 10, wall 1, skin 2 through the
/// TPMS Fill dialog; returns the fill.
fn gyroid_fill(s: &mut Session) -> FeatureId {
    let body = id_of(s, "PartBody");
    // The pad just made is selected: the dialog takes its body at once.
    assert!(s.run("gt_tpms_fill"));
    assert_eq!(
        field(s, "f_gt_input"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(body)),
            active: true
        }
    );
    s.cancel();
    // With nothing selected the dialog opens at once with its empty box:
    // no error.
    s.click_empty();
    assert!(s.run("gt_tpms_fill"));
    assert_eq!(s.error, None);
    assert_eq!(
        field(s, "f_gt_input"),
        FieldValue::Slot {
            filled: None,
            active: true
        }
    );
    s.click(body, false);
    assert_eq!(
        field(s, "f_gt_input"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(body)),
            active: true
        }
    );
    choose(s, "f_gt_type", 0);
    length(s, "f_gt_cell", 10.0);
    length(s, "f_gt_wall", 1.0);
    length(s, "f_gt_skin", 2.0);
    s.ok();
    assert_eq!(s.error, None);
    let fill = id_of(s, "TPMS Fill.1");
    assert_eq!(last(s), fill);
    fill
}

#[test]
fn a_gyroid_filled_bracket_is_built_through_session_commands() {
    let mut s = bracket();
    let fill = gyroid_fill(&mut s);
    let Some(FeatureKind::Implicit(x)) = s.cx.doc.feature(fill).map(|f| &f.kind) else {
        panic!("not an implicit body");
    };
    assert_eq!(x.generator, Generator::TpmsFill(Tpms::Gyroid));
    assert_eq!(x.param("Cell"), Some(10.0));
    assert_eq!(s.cx.build.errors, vec![]);
    // Lighter than the bracket, heavier than its skin alone.
    let filled = mesh_volume(&s, fill);
    let skin = BRACKET_VOLUME - (56.0 * 26.0 * 16.0 - std::f64::consts::PI * 49.0 * 16.0);
    assert!(
        filled < 0.8 * BRACKET_VOLUME && filled > skin,
        "{filled} of {BRACKET_VOLUME}"
    );
    let made = crate::implicit::made_of(&s.cx.build, fill).unwrap();
    assert!(made.topology.is_watertight(), "{:?}", made.topology);
    // A parameter of the tree: a finer cell, more triangles.
    let before = made.mesh.triangles.len();
    set(&mut s, "TPMS Fill.1", "Cell", 8.0);
    let after = crate::implicit::made_of(&s.cx.build, fill).unwrap();
    assert!(after.mesh.triangles.len() > before);
    // Double click: the dialog again, its values kept.
    s.activate(fill);
    assert_eq!(s.active_id(), Some("gt_tpms_fill"));
    assert_eq!(field(&s, "f_gt_cell"), FieldValue::Length(8.0));
    s.cancel();
}

#[test]
fn a_shell_field_of_a_body_is_a_hollow_wall() {
    let mut s = Session::new();
    pad_of(&mut s, 60.0, 30.0, 20.0, None);
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("gt_shell_field"));
    s.click(body, false);
    choose(&mut s, "f_gt_type", 0);
    length(&mut s, "f_gt_thickness", 2.0);
    // The preview reads the volume before OK.
    assert!(matches!(
        field(&s, "f_gt_volume"),
        FieldValue::Reading { .. }
    ));
    s.ok();
    assert_eq!(s.error, None);
    let shell = id_of(&s, "Shell Field.1");
    let wall = 60.0 * 30.0 * 20.0 - 56.0 * 26.0 * 16.0;
    let got = mesh_volume(&s, shell);
    assert!((got - wall).abs() < 0.05 * wall, "{got} for {wall}");
    // Offset instead: the block grown by 1 all round (rounded edges).
    s.activate(shell);
    choose(&mut s, "f_gt_type", 1);
    length(&mut s, "f_gt_offset", 1.0);
    s.ok();
    let grown = mesh_volume(&s, shell);
    assert!(
        grown > 60.0 * 30.0 * 20.0 && grown < 62.0 * 32.0 * 22.0,
        "{grown}"
    );
}

#[test]
fn an_expression_typed_in_is_read_or_refused_in_words() {
    let mut s = bracket();
    assert!(s.run("gt_graph"));
    // Not JSON: refused with the reader's words, the row keeps its text.
    let before = s.field_text("f_gt_graph");
    s.set_field_text("f_gt_graph", "{ not json");
    assert_eq!(s.error, Some("err_gt_graph"));
    assert!(s.field_text("f_gt_state").contains("not JSON"));
    assert_eq!(s.field_text("f_gt_graph"), before);
    // An unknown node: refused, the reader names it.
    s.set_field_text(
        "f_gt_graph",
        r#"{"format":"kangal-implicit","version":1,"root":0,"nodes":[{"op":"teapot@1"}]}"#,
    );
    assert_eq!(s.error, Some("err_gt_graph"));
    assert!(!s.field_text("f_gt_state").is_empty());
    // A parameter that is never given: refused.
    s.set_field_text(
        "f_gt_graph",
        r#"{"format":"kangal-implicit","version":1,"root":0,"nodes":[{"op":"sphere@1","radius":{"param":"R"}}]}"#,
    );
    assert_eq!(s.error, Some("err_gt_graph"));
    // A ball of radius R = 6 at the origin: read and made.
    s.set_field_text(
        "f_gt_graph",
        r#"{"format":"kangal-implicit","version":1,"root":0,"nodes":[{"op":"sphere@1","radius":{"param":"R"}}],"params":{"R":6}}"#,
    );
    assert_eq!(s.error, None);
    s.ok();
    assert_eq!(s.error, None);
    let ball = id_of(&s, "Implicit.1");
    let want = 4.0 / 3.0 * std::f64::consts::PI * 216.0;
    let got = mesh_volume(&s, ball);
    assert!((got - want).abs() < 0.03 * want, "{got}");
    // Its parameter is a parameter of the tree.
    set(&mut s, "Implicit.1", "R", 8.0);
    let bigger = mesh_volume(&s, ball);
    assert!(bigger > 2.0 * got, "{bigger}");
}

/// The triangle count of a binary STL, and whether it is watertight: its
/// corners welded where they are the same point, every edge is used once
/// each way.
fn watertight_stl(bytes: &[u8]) -> (usize, bool) {
    let n = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
    assert_eq!(bytes.len(), 84 + 50 * n);
    let mut ids: HashMap<[u32; 3], usize> = HashMap::new();
    let mut directed: HashMap<(usize, usize), usize> = HashMap::new();
    for t in 0..n {
        let rec = &bytes[84 + 50 * t..84 + 50 * (t + 1)];
        let mut c = [0usize; 3];
        for (k, corner) in c.iter_mut().enumerate() {
            let at = 12 + 12 * k;
            let key = [0, 1, 2]
                .map(|i| u32::from_le_bytes(rec[at + 4 * i..at + 4 * i + 4].try_into().unwrap()));
            let next = ids.len();
            *corner = *ids.entry(key).or_insert(next);
        }
        for k in 0..3 {
            *directed.entry((c[k], c[(k + 1) % 3])).or_default() += 1;
        }
    }
    let closed = directed
        .iter()
        .all(|(&(a, b), &uses)| uses == 1 && directed.get(&(b, a)) == Some(&1));
    (n, closed)
}

#[test]
fn a_converted_mesh_exports_a_watertight_stl() {
    let mut s = bracket();
    let fill = gyroid_fill(&mut s);
    // The fill just made is selected: Convert to Mesh takes it at once.
    assert!(s.run("gt_convert_mesh"));
    assert_eq!(
        field(&s, "f_gt_source"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(fill)),
            active: true
        }
    );
    s.cancel();
    s.click_empty();
    assert!(s.run("gt_convert_mesh"));
    assert_eq!(s.error, None, "opens with an empty box");
    s.click(fill, false);
    length(&mut s, "f_gt_tolerance", 0.2);
    choose(&mut s, "f_gt_method", 0);
    // A conversion this large is previewed coarser while the values change:
    // Closed is read on OK.
    assert_eq!(
        field(&s, "f_gt_closed"),
        FieldValue::Info("gt_closed_on_ok")
    );
    assert!(s.field_text("f_gt_state").starts_with("Quick preview"));
    s.ok();
    assert_eq!(s.error, None);
    let conv = id_of(&s, "Mesh Conversion.1");
    let made = crate::implicit::made_of(&s.cx.build, conv).unwrap();
    assert!(made.topology.is_watertight(), "{:?}", made.topology);
    assert!(made.deviation <= 0.2 + 1e-9, "{}", made.deviation);
    // The fill's volume, closely.
    let (a, b) = (mesh_volume(&s, fill), mesh_volume(&s, conv));
    assert!((a - b).abs() < 0.05 * a, "{a} {b}");

    // Export: the conversion as binary STL.
    assert!(s.run("export"));
    if field(&s, "f_export_body")
        != (FieldValue::Slot {
            filled: Some(Pick::Feature(conv)),
            active: true,
        })
    {
        s.click(conv, false);
    }
    let index = Format::ALL
        .iter()
        .position(|f| *f == Format::StlBinary)
        .unwrap();
    choose(&mut s, "f_format", index);
    s.ok();
    assert_eq!(s.error, None);
    let Some(FileRequest::Export { name, bytes, .. }) = s.cx.file_request.take() else {
        panic!("no export");
    };
    assert_eq!(
        name, "Mesh Conversion.1",
        "named after the generator's feature"
    );
    let (triangles, closed) = watertight_stl(&bytes);
    assert_eq!(triangles, made.mesh.triangles.len());
    assert!(closed, "the STL is watertight");

    // Bake: a static copy, named from its source, that stays when the
    // fill changes.
    s.click_empty();
    assert!(s.run("gt_bake"));
    s.click(conv, false);
    s.ok();
    assert_eq!(s.error, None);
    let baked = last(&s);
    let Some(FeatureKind::Mesh(m)) = s.cx.doc.feature(baked).map(|f| &f.kind) else {
        panic!("not a mesh");
    };
    assert_eq!(m.source, "Bake of Mesh Conversion.1");
    let kept = mesh_volume(&s, baked);
    set(&mut s, "TPMS Fill.1", "Wall", 1.5);
    assert_eq!(mesh_volume(&s, baked), kept);
    assert!(mesh_volume(&s, conv) > b, "the conversion follows");
}

/// Exports `feature` as binary STL through the Export dialog.
fn export_stl(s: &mut Session, feature: FeatureId) -> Vec<u8> {
    s.click_empty();
    assert!(s.run("export"));
    if field(s, "f_export_body")
        != (FieldValue::Slot {
            filled: Some(Pick::Feature(feature)),
            active: true,
        })
    {
        s.click(feature, false);
    }
    let index = Format::ALL
        .iter()
        .position(|f| *f == Format::StlBinary)
        .unwrap();
    choose(s, "f_format", index);
    s.ok();
    assert_eq!(s.error, None);
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no export");
    };
    bytes
}

/// The inner face of a skin on a plane of the meshing grid: the gyroid's
/// walls meet it in sharp corners whose dual-contouring vertices lie a few
/// micrometres apart, the same number once written as f32. The STL, welded
/// by its bytes as a printer's slicer does, stays a closed 2-manifold, and
/// the readings say what is written.
#[test]
fn a_skin_on_the_grid_exports_a_watertight_stl_by_its_bytes() {
    let mut s = Session::new();
    pad_of(&mut s, 24.0, 16.0, 16.0, None);
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("gt_tpms_fill"));
    s.click(body, false);
    choose(&mut s, "f_gt_type", 0);
    length(&mut s, "f_gt_cell", 8.0);
    length(&mut s, "f_gt_wall", 1.0);
    length(&mut s, "f_gt_skin", 1.5);
    s.ok();
    assert_eq!(s.error, None);
    let fill = id_of(&s, "TPMS Fill.1");
    for (method, name) in [(0, "Mesh Conversion.1"), (1, "Mesh Conversion.2")] {
        s.click_empty();
        assert!(s.run("gt_convert_mesh"));
        s.click(fill, false);
        length(&mut s, "f_gt_tolerance", 0.25);
        choose(&mut s, "f_gt_method", method);
        s.ok();
        assert_eq!(s.error, None);
        let conv = id_of(&s, name);
        let made = crate::implicit::made_of(&s.cx.build, conv).unwrap();
        // The inner skin plane x = 22.5 lies on a plane of the grid, to the
        // hundred-thousandth of a millimetre the bounds are grown by.
        let lo = made.bounds.0.x - 2.0 * made.cell;
        let k = (22.5 - lo) / made.cell;
        assert!(
            (k - k.round()).abs() < 1e-3,
            "the grid misses the skin: {lo}"
        );
        assert!(made.topology.is_manifold(), "{:?}", made.topology);
        let (triangles, closed) = watertight_stl(&export_stl(&mut s, conv));
        assert_eq!(triangles, made.mesh.triangles.len());
        assert!(closed, "{name}: the STL welded by its bytes is watertight");
    }
}

/// A thin lattice: the preview is meshed at half its thinnest wall, so its
/// volume is the part's (within 20 % of a fine conversion); a preview cell
/// set coarser than that says so, naming both sizes, in the dialog and on
/// the result.
#[test]
fn a_thin_lattice_previews_as_the_part_or_says_it_is_coarser() {
    let mut s = Session::new();
    pad_of(&mut s, 24.0, 16.0, 12.0, None);
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("gt_tpms_fill"));
    s.click(body, false);
    choose(&mut s, "f_gt_type", 0);
    length(&mut s, "f_gt_cell", 6.0);
    length(&mut s, "f_gt_wall", 0.6);
    length(&mut s, "f_gt_skin", 0.0);
    s.ok();
    assert_eq!(s.error, None);
    let fill = id_of(&s, "TPMS Fill.1");
    let made = crate::implicit::made_of(&s.cx.build, fill).unwrap();
    assert!(made.cell <= 0.3 + 1e-9, "{}", made.cell);
    assert_eq!(made.coarse_for, None);
    let preview = mesh_volume(&s, fill);
    s.click_empty();
    assert!(s.run("gt_convert_mesh"));
    s.click(fill, false);
    length(&mut s, "f_gt_tolerance", 0.1);
    s.ok();
    assert_eq!(s.error, None);
    let fine = mesh_volume(&s, id_of(&s, "Mesh Conversion.1"));
    assert!((preview - fine).abs() < 0.2 * fine, "{preview} {fine}");
    // A preview cell of 2 on 0.6 walls: warned, both sizes named.
    s.activate(fill);
    length(&mut s, "f_gt_preview_cell", 2.0);
    let note = s.field_text("f_gt_state");
    assert!(note.starts_with("Preview coarser than the walls"), "{note}");
    assert!(note.contains("cell 2 mm, thinnest wall 0.6 mm"), "{note}");
    s.ok();
    let made = crate::implicit::made_of(&s.cx.build, fill).unwrap();
    assert_eq!(made.coarse_for, Some(0.6));
}

#[test]
fn a_conversion_too_fine_for_the_limits_is_refused_in_words() {
    let mut s = bracket();
    let fill = gyroid_fill(&mut s);
    s.click_empty();
    assert!(s.run("gt_convert_mesh"));
    s.click(fill, false);
    // A tolerance of 0: refused, not a panic.
    length(&mut s, "f_gt_tolerance", 0.0);
    s.ok();
    assert_eq!(s.error, Some("err_gt_tolerance"));
    // A micrometre on a 60 mm part: far more cells than the limits allow.
    length(&mut s, "f_gt_tolerance", 0.001);
    s.ok();
    assert_eq!(s.error, Some("err_gt_too_fine"));
    assert!(s
        .field_text("f_gt_state")
        .starts_with("Too fine for the limits"));
    assert_eq!(s.active_id(), Some("gt_convert_mesh"), "the dialog stays");
    s.cancel();
    assert!(s
        .cx
        .doc
        .state
        .features
        .iter()
        .all(|f| !f.name.starts_with("Mesh Conversion")));
}

#[test]
fn a_gyroid_bracket_and_its_conversion_are_saved_and_reopened() {
    let mut s = bracket();
    let fill = gyroid_fill(&mut s);
    s.click_empty();
    assert!(s.run("gt_convert_mesh"));
    s.click(fill, false);
    length(&mut s, "f_gt_tolerance", 0.25);
    s.ok();
    let conv = id_of(&s, "Mesh Conversion.1");
    let (a, b) = (mesh_volume(&s, fill), mesh_volume(&s, conv));
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(t.cx.doc.state.features, s.cx.doc.state.features);
    assert!((mesh_volume(&t, id_of(&t, "TPMS Fill.1")) - a).abs() < 1e-6);
    assert!((mesh_volume(&t, id_of(&t, "Mesh Conversion.1")) - b).abs() < 1e-6);
}

/// The sample (written by hand: the bracket, a gyroid fill
/// in a geometrical set and its conversion) opens with both meshes made.
#[test]
fn the_sample_fills_its_bracket() {
    let text = include_str!("../../../kangal-core/tests/samples/implicit_fill.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    assert_eq!(s.cx.build.errors, vec![]);
    let fill = mesh_volume(&s, id_of(&s, "TPMS Fill.1"));
    assert!(
        fill < 0.8 * BRACKET_VOLUME && fill > 0.2 * BRACKET_VOLUME,
        "{fill}"
    );
    let conv = crate::implicit::made_of(&s.cx.build, id_of(&s, "Mesh Conversion.1")).unwrap();
    assert!(conv.topology.is_watertight(), "{:?}", conv.topology);
    // A 2-manifold whose vertices are all distinct points: welded by position
    // (as an STL is read) it stays one. The inner skin planes lie on grid
    // planes here, where two sheets must not run along one edge.
    assert!(conv.topology.is_manifold(), "{:?}", conv.topology);
    let soup: Vec<[glam::DVec3; 3]> = conv
        .mesh
        .triangles
        .iter()
        .map(|t| conv.mesh.corners(t).unwrap())
        .collect();
    let welded = kangal_mesh::weld(&soup, 1e-9);
    assert_eq!(welded.positions.len(), conv.mesh.positions.len());
    assert!(welded.topology().is_manifold(), "{:?}", welded.topology());
    assert!(conv.deviation <= 0.25, "{}", conv.deviation);
}
