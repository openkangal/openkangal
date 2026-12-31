// SPDX-License-Identifier: AGPL-3.0-or-later
//! Graded fills and Lattice Fill (docs/design/implicit-core.md §12),
//! driven like a user: a TPMS fill graded along a direction and by the
//! distance from a bore, and the acceptance part, a bracket with two bores
//! filled with an octet lattice that is thicker near them, exported as 3MF
//! beams.

use crate::command::{FieldValue, FileRequest, Pick};
use crate::common::plates::{field, id_of, pad_of, v};
use crate::doc::FeatureId;
use crate::export::Format;
use crate::implicit::{Generator, Grade, Lattice};
use crate::naming::SubRef;
use crate::session::Session;
use glam::DVec3;
use std::time::Instant;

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

fn activate_box(s: &mut Session, key: &str) {
    s.set_field(
        key,
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
}

fn has_field(s: &Session, key: &str) -> bool {
    s.dialog().unwrap().iter().any(|f| f.key == key)
}

fn implicit(s: &Session, id: FeatureId) -> crate::implicit::ImplicitBody {
    match s.cx.doc.feature(id).map(|f| &f.kind) {
        Some(crate::doc::FeatureKind::Implicit(x)) => x.clone(),
        _ => panic!("not an implicit body"),
    }
}

fn volume(s: &Session, id: FeatureId) -> f64 {
    crate::implicit::made_of(&s.cx.build, id).unwrap().volume()
}

/// The cylindrical faces (the bores) of the pad's solid.
fn bores(s: &Session, pad: FeatureId) -> Vec<usize> {
    let shape = s.cx.build.shape(pad).unwrap();
    shape
        .solid
        .faces
        .iter()
        .enumerate()
        .filter(|(_, f)| matches!(f.surface, kangal_kernel::surface::Surface::Cylinder(_)))
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn a_tpms_fill_is_graded_along_a_direction_and_by_a_bore() {
    let mut s = Session::new();
    pad_of(&mut s, 60.0, 30.0, 20.0, Some((v(15.0, 15.0), 5.0)));
    let body = id_of(&s, "PartBody");
    let pad = id_of(&s, "Pad.1");
    s.click_empty();
    assert!(s.run("gt_tpms_fill"));
    s.click(body, false);
    length(&mut s, "f_gt_cell", 10.0);
    length(&mut s, "f_gt_wall", 0.8);
    length(&mut s, "f_gt_skin", 1.5);
    // Constant: no grading rows but the choices.
    assert!(!has_field(&s, "f_gt_direction"));
    // Linear: the end value and the direction box, empty (the part's Z):
    // no error.
    choose(&mut s, "f_gt_grade", 1);
    assert!(has_field(&s, "f_gt_wall_end"));
    assert_eq!(
        field(&s, "f_gt_direction"),
        FieldValue::Slot {
            filled: None,
            active: false
        }
    );
    assert_eq!(s.error, None);
    length(&mut s, "f_gt_wall_end", 1.6);
    choose(&mut s, "f_gt_cell_grade", 1);
    length(&mut s, "f_gt_cell_end", 14.0);
    // Along X: the yz plane's normal.
    activate_box(&mut s, "f_gt_direction");
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    assert_eq!(
        field(&s, "f_gt_direction"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(yz)),
            active: true
        }
    );
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    let fill = id_of(&s, "TPMS Fill.1");
    let x = implicit(&s, fill);
    assert_eq!(x.grading.thickness, Grade::Linear);
    assert_eq!(x.grading.cell, Grade::Linear);
    assert_eq!(x.param("WallEnd"), Some(1.6));
    assert_eq!(x.param("CellEnd"), Some(14.0));
    assert!(x.graph.contains("tpms_graded@1"), "{}", x.graph);
    let made = crate::implicit::made_of(&s.cx.build, fill).unwrap();
    assert!(made.topology.is_watertight(), "{:?}", made.topology);
    // The wall grows along X: the end's wall is a parameter of the tree.
    let graded = volume(&s, fill);
    let target = crate::params::ParamRef::feature(fill, "WallEnd".to_string());
    s.set_parameter_value(&target, 0.8).unwrap();
    assert!(volume(&s, fill) < graded);

    // By the bore: the faces box opens, active and empty (no error), then
    // takes the bore's face.
    s.activate(fill);
    choose(&mut s, "f_gt_grade", 2);
    assert_eq!(
        field(&s, "f_gt_faces"),
        FieldValue::Slot {
            filled: None,
            active: true
        }
    );
    assert_eq!(s.error, None);
    let bore = bores(&s, pad);
    assert_eq!(bore.len(), 1);
    s.click_sub(pad, SubRef::Face(bore[0]), false);
    assert!(matches!(
        field(&s, "f_gt_faces"),
        FieldValue::Slot {
            filled: Some(Pick::Face(_)),
            ..
        }
    ));
    length(&mut s, "f_gt_wall", 1.6);
    length(&mut s, "f_gt_wall_far", 0.6);
    length(&mut s, "f_gt_range", 8.0);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    let x = implicit(&s, fill);
    assert_eq!(x.grading.thickness, Grade::Faces);
    assert_eq!(x.grading.faces.len(), 1);
    let near = volume(&s, fill);
    let target = crate::params::ParamRef::feature(fill, "Wall".to_string());
    s.set_parameter_value(&target, 0.6).unwrap();
    let uniform = volume(&s, fill);
    assert!(near > uniform, "{near} vs {uniform}");

    // Saved and reopened as it is.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(t.cx.doc.state.features, s.cx.doc.state.features);
    assert!((volume(&t, id_of(&t, "TPMS Fill.1")) - uniform).abs() < 1e-6);
}

/// A bracket 80 x 40 x 16 with two bores of radius 5.
fn two_bore_bracket() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(80.0, 40.0), 0.0);
    for c in [v(18.0, 20.0), v(62.0, 20.0)] {
        assert!(s.run("circle"));
        s.point(c, 0.0);
        s.point(c + v(5.0, 0.0), 0.0);
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(16.0));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    s
}

/// The 3MF model part of an export.
fn model_of(bytes: &[u8]) -> String {
    let entries = crate::export::zip::read_stored(bytes).unwrap();
    String::from_utf8(entries[2].data.clone()).unwrap()
}

fn attr(line: &str, name: &str) -> Option<f64> {
    let key = format!(" {name}=\"");
    let start = line.find(&key)? + key.len();
    let end = line[start..].find('"')?;
    line[start..start + end].parse().ok()
}

/// The acceptance part: an octet lattice in a bracket, struts of radius
/// 1.1 at the bores falling to 0.5 from 10 mm away, a skin of 1.5; the
/// preview is a closed mesh and the 3MF holds its beams with those radii.
#[test]
fn a_bracket_with_two_bores_gets_a_lattice_denser_near_them() {
    let mut s = two_bore_bracket();
    let body = id_of(&s, "PartBody");
    let pad = id_of(&s, "Pad.1");
    s.click_empty();
    assert!(s.run("gt_lattice_fill"));
    assert_eq!(s.error, None, "opens with an empty box");
    s.click(body, false);
    choose(&mut s, "f_gt_type", 3);
    length(&mut s, "f_gt_cell", 8.0);
    length(&mut s, "f_gt_radius", 1.1);
    length(&mut s, "f_gt_blend", 0.0);
    length(&mut s, "f_gt_skin", 1.5);
    choose(&mut s, "f_gt_grade", 2);
    for f in bores(&s, pad) {
        s.click_sub(pad, SubRef::Face(f), false);
    }
    assert_eq!(
        field(&s, "f_gt_faces"),
        FieldValue::Slot {
            filled: Some(Pick::Several(2)),
            active: true
        }
    );
    length(&mut s, "f_gt_radius_far", 0.5);
    length(&mut s, "f_gt_range", 10.0);
    let t0 = Instant::now();
    s.ok();
    let preview_time = t0.elapsed();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![]);
    let fill = id_of(&s, "Lattice Fill.1");
    let x = implicit(&s, fill);
    assert_eq!(x.generator, Generator::LatticeFill(Lattice::Octet));
    let made = crate::implicit::made_of(&s.cx.build, fill).unwrap();
    assert!(made.topology.is_watertight(), "{:?}", made.topology);
    let solid = 80.0 * 40.0 * 16.0 - 2.0 * std::f64::consts::PI * 25.0 * 16.0;
    let vol = made.volume();
    assert!(vol < 0.7 * solid && vol > 0.15 * solid, "{vol} of {solid}");

    // 3MF: beams clipped to the body inside the skin, radii from the field.
    s.click_empty();
    assert!(s.run("export"));
    s.click(fill, false);
    let index = Format::ALL
        .iter()
        .position(|f| *f == Format::ThreeMf)
        .unwrap();
    choose(&mut s, "f_format", index);
    let t1 = Instant::now();
    s.ok();
    let export_time = t1.elapsed();
    assert_eq!(s.error, None);
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no export");
    };
    let model = model_of(&bytes);
    assert!(model.contains("requiredextensions=\"b\""));
    let vertices: Vec<DVec3> = model
        .lines()
        .filter(|l| l.starts_with("<vertex "))
        .map(|l| {
            DVec3::new(
                attr(l, "x").unwrap(),
                attr(l, "y").unwrap(),
                attr(l, "z").unwrap(),
            )
        })
        .collect();
    let skin = model.matches("<triangle ").count();
    let beams: Vec<(DVec3, DVec3, f64, f64)> = model
        .lines()
        .filter(|l| l.starts_with("<b:beam "))
        .map(|l| {
            let r1 = attr(l, "r1").unwrap();
            (
                vertices[attr(l, "v1").unwrap() as usize],
                vertices[attr(l, "v2").unwrap() as usize],
                r1,
                attr(l, "r2").unwrap_or(r1),
            )
        })
        .collect();
    assert!(beams.len() > 500, "{}", beams.len());
    assert!(skin > 1000, "{skin}");
    let bore_axis = |p: DVec3| {
        [DVec3::new(18.0, 20.0, p.z), DVec3::new(62.0, 20.0, p.z)]
            .iter()
            .map(|c| (p - *c).length() - 5.0)
            .fold(f64::INFINITY, f64::min)
    };
    for (a, b, r1, r2) in &beams {
        for (p, r) in [(a, r1), (b, r2)] {
            // Inside the plate, to the middle of the skin.
            assert!(p.x >= 0.75 - 1e-6 && p.x <= 79.25 + 1e-6, "{p}");
            assert!(p.z >= 0.75 - 1e-6 && p.z <= 15.25 + 1e-6, "{p}");
            assert!(bore_axis(*p) >= 0.75 - 1e-6, "{p} in a bore");
            let d = bore_axis(*p);
            let want = 1.1 + (0.5 - 1.1) * (d / 10.0).clamp(0.0, 1.0);
            assert!((r - want).abs() < 1e-6, "{p}: {r} vs {want}");
        }
    }
    let thick = beams.iter().filter(|b| b.2 > 1.0).count();
    let thin = beams.iter().filter(|b| b.2 <= 0.5 + 1e-9).count();
    assert!(thick > 0 && thin > thick, "{thick} thick, {thin} thin");
    eprintln!(
        "acceptance: {} triangles, volume {:.0} mm3 of {:.0}, watertight, preview {:.2?}; \
         3MF {} beams, {} skin triangles, {} bytes, {:.2?}",
        made.mesh.triangles.len(),
        vol,
        solid,
        preview_time,
        beams.len(),
        skin,
        bytes.len(),
        export_time
    );
    // STL still writes the meshed lattice.
    s.click_empty();
    assert!(s.run("export"));
    s.click(fill, false);
    let index = Format::ALL
        .iter()
        .position(|f| *f == Format::StlBinary)
        .unwrap();
    choose(&mut s, "f_format", index);
    s.ok();
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no export");
    };
    let n = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
    assert_eq!(n, made.mesh.triangles.len());
}

/// The cell type, kept values and grading carry over a type change; a
/// constant radius over a quarter of the cell is refused in words.
#[test]
fn a_lattice_fill_changes_type_and_refuses_a_radius_too_large() {
    let mut s = Session::new();
    pad_of(&mut s, 40.0, 30.0, 20.0, None);
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("gt_lattice_fill"));
    s.click(body, false);
    choose(&mut s, "f_gt_grade", 1);
    length(&mut s, "f_gt_radius_end", 0.6);
    for (i, _) in Lattice::ALL.iter().enumerate() {
        choose(&mut s, "f_gt_type", i);
        assert!(has_field(&s, "f_gt_radius_end"));
        assert_eq!(field(&s, "f_gt_radius_end"), FieldValue::Length(0.6));
    }
    choose(&mut s, "f_gt_grade", 0);
    length(&mut s, "f_gt_cell", 8.0);
    length(&mut s, "f_gt_radius", 2.5);
    s.ok();
    assert!(s.error.is_some());
    assert!(s.field_text("f_gt_state").contains("radius"));
    length(&mut s, "f_gt_radius", 0.8);
    s.ok();
    assert_eq!(s.error, None);
    let fill = id_of(&s, "Lattice Fill.1");
    let made = crate::implicit::made_of(&s.cx.build, fill).unwrap();
    assert!(made.topology.is_watertight(), "{:?}", made.topology);
}

/// The sample opens with both graded fills made, closed.
#[test]
fn the_sample_fills_its_bracket() {
    let text = include_str!("../../../kangal-core/tests/samples/graded_fill.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    assert_eq!(s.cx.build.errors, vec![]);
    for name in ["Lattice Fill.1", "TPMS Fill.1"] {
        let x = implicit(&s, id_of(&s, name));
        assert!(!x.grading.is_constant(), "{name}");
        let made = crate::implicit::made_of(&s.cx.build, id_of(&s, name)).unwrap();
        assert!(made.topology.is_watertight(), "{name}: {:?}", made.topology);
    }
}
