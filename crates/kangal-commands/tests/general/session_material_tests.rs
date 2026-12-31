// SPDX-License-Identifier: AGPL-3.0-or-later
//! Materials and Measure Inertia (docs/design/materials.md), through the
//! session as a user drives them: a steel flange with a hole pattern, an
//! aluminium housing with fillets and a shell, a part of two bodies of
//! two materials, a box and a cylinder against their closed forms, and a
//! product of two instances.

use crate::command::{FieldValue, Unit, ViewMode};
use crate::common::products::{circle, pad, rectangle};
use crate::doc::FeatureId;
use crate::material::{builtin, Family};
use crate::naming::SubRef;
use crate::session::Session;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

const STEEL: f64 = 7850.0e-9;
/// Of the built-in ABS, kg/m³.
const ABS: f64 = 1040.0;
const ALUMINIUM: f64 = 2700.0e-9;
const WATER: f64 = 1000.0e-9;

fn row(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

fn has_row(s: &Session, key: &str) -> bool {
    s.dialog()
        .is_some_and(|rows| rows.iter().any(|f| f.key == key))
}

fn reading(s: &Session, key: &str) -> f64 {
    match row(s, key) {
        FieldValue::Reading { value, .. } => value,
        v => panic!("{key} is {v:?}"),
    }
}

fn point(s: &Session, key: &str) -> DVec3 {
    match row(s, key) {
        FieldValue::ReadingPoint { v, .. } => DVec3::from_array(v),
        v => panic!("{key} is {v:?}"),
    }
}

fn near(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1e-300)
}

fn assert_near(what: &str, a: f64, b: f64, rel: f64) {
    assert!(near(a, b, rel), "{what}: {a} against {b}");
}

/// Applies the catalogue material `name` to `body` (`None`: the part)
/// through the dialog.
fn apply(s: &mut Session, body: Option<FeatureId>, name: &str) {
    s.click_empty();
    assert!(s.run("apply_material"));
    assert_eq!(s.error, None);
    if let Some(b) = body {
        s.click(b, false);
    }
    let family = builtin(name).expect("a catalogue material").family;
    s.set_field(
        "f_mat_family",
        FieldValue::Choice {
            options: crate::material::FAMILY_KEYS,
            selected: family.index(),
        },
    );
    let rows = s.list_rows("f_mat_list");
    let i = rows
        .iter()
        .position(|r| r.text.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("{name} is not listed"));
    s.set_field(
        "f_mat_list",
        FieldValue::List {
            rows: rows.len(),
            selected: Some(i),
        },
    );
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
}

/// Opens Measure Inertia on `target` (`None`: everything shown).
fn inertia(s: &mut Session, target: Option<FeatureId>) {
    s.click_empty();
    assert!(s.run("measure_inertia"));
    assert_eq!(s.error, None);
    if let Some(t) = target {
        s.click(t, false);
    }
}

fn main_body(s: &Session) -> FeatureId {
    s.cx.doc.main_body().unwrap()
}

/// A flange: a disk of radius 50 and 12 thick with a bore of radius 15 and
/// six holes of radius 5 on a circle of radius 35.
fn flange(s: &mut Session) {
    pad(
        s,
        false,
        |s: &mut Session| {
            circle(DVec2::ZERO, 50.0)(s);
            circle(DVec2::ZERO, 15.0)(s);
            for k in 0..6 {
                let a = k as f64 * PI / 3.0;
                circle(DVec2::new(35.0 * a.cos(), 35.0 * a.sin()), 5.0)(s);
            }
        },
        12.0,
    );
}

#[test]
fn a_steel_flange_with_a_hole_pattern_weighs_its_exact_volume_times_the_density() {
    let mut s = Session::new();
    flange(&mut s);
    apply(&mut s, None, "Steel");
    assert_eq!(s.cx.doc.state.properties.material.as_deref(), Some("Steel"));
    inertia(&mut s, None);
    let (h, r_out, r_in, r, d) = (12.0, 50.0, 15.0, 5.0, 35.0);
    let volume = PI * h * (r_out * r_out - r_in * r_in - 6.0 * r * r);
    assert_near("volume", reading(&s, "f_mi_volume"), volume, 1e-9);
    assert_near("mass", reading(&s, "f_mi_mass"), volume * STEEL, 1e-9);
    assert_eq!(reading(&s, "f_mi_density"), 7850.0);
    assert!(!has_row(&s, "f_mi_material"), "a material: no note");
    let g = point(&s, "f_mi_cog");
    assert!(
        g.truncate().length() < 1e-9 && (g.z - 6.0).abs() < 1e-9,
        "{g}"
    );
    // Izz: the annulus less the holes (each by the parallel axis rule);
    // Ixx about the centre of gravity: the six holes' y² add up to 3 d².
    let rho = STEEL;
    let izz =
        rho * PI * h * ((r_out.powi(4) - r_in.powi(4)) / 2.0 - 6.0 * r * r * (r * r / 2.0 + d * d));
    let ixx = rho
        * PI
        * h
        * ((r_out.powi(4) - r_in.powi(4)) / 4.0 + h * h * (r_out * r_out - r_in * r_in) / 12.0
            - r * r * (6.0 * (r * r / 4.0 + h * h / 12.0) + 3.0 * d * d));
    assert_near("Izz", reading(&s, "f_mi_izz"), izz, 1e-9);
    assert_near("Ixx", reading(&s, "f_mi_ixx"), ixx, 1e-9);
    assert_near("Iyy", reading(&s, "f_mi_iyy"), ixx, 1e-9);
    for key in ["f_mi_ixy", "f_mi_iyz", "f_mi_ixz"] {
        assert!(reading(&s, key).abs() < 1e-9 * izz, "{key}");
    }
    // The view shows the centre of gravity and three principal axes.
    let o = s.overlay();
    assert!(o.points.iter().any(|p| p.abs_diff_eq(g, 1e-9)));
    assert_eq!(o.curves.len(), 3);
    s.ok();
    assert_eq!(s.active_id(), None);
}

/// The edge of the main body from `a` to `b` (either way).
fn edge(s: &Session, a: DVec3, b: DVec3) -> SubRef {
    let solid = &s.cx.build.shapes[0].solid;
    let e = solid
        .edges
        .iter()
        .position(|e| {
            let (p, q) = (e.eval(e.t0), e.eval(e.t1));
            (p.abs_diff_eq(a, 1e-9) && q.abs_diff_eq(b, 1e-9))
                || (p.abs_diff_eq(b, 1e-9) && q.abs_diff_eq(a, 1e-9))
        })
        .unwrap_or_else(|| panic!("no edge {a} {b}"));
    SubRef::Edge(e)
}

#[test]
fn an_aluminium_housing_with_fillets_and_a_shell_measures_exactly() {
    let mut s = Session::new();
    pad(
        &mut s,
        false,
        rectangle(DVec2::ZERO, DVec2::new(60.0, 40.0)),
        30.0,
    );
    let body = main_body(&s);
    // Round the four vertical edges, radius 5.
    let feature = s.cx.build.shapes[0].feature;
    let edges: Vec<SubRef> = [(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)]
        .iter()
        .map(|&(x, y)| edge(&s, DVec3::new(x, y, 0.0), DVec3::new(x, y, 30.0)))
        .collect();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(5.0));
    for e in edges {
        s.click_sub(feature, e, true);
    }
    s.ok();
    assert_eq!(s.error, None);
    // Hollow it 2 mm inside, open at the top.
    let (f, top) = crate::common::products::top_face(&s);
    assert!(s.run("shell"));
    s.set_field("f_shell_inside", FieldValue::Length(2.0));
    s.click_sub(f, SubRef::Face(top), false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    apply(&mut s, Some(body), "Aluminium 6061-T6");
    inertia(&mut s, None);
    // Outside: 60 x 40 with corners of radius 5, 30 high. Inside: 56 x 36
    // with corners of radius 3, from z = 2 to 30.
    let outside = (60.0 * 40.0 - (4.0 - PI) * 25.0) * 30.0;
    let inside = (56.0 * 36.0 - (4.0 - PI) * 9.0) * 28.0;
    let volume = outside - inside;
    assert_near("volume", reading(&s, "f_mi_volume"), volume, 1e-9);
    assert_near("mass", reading(&s, "f_mi_mass"), volume * ALUMINIUM, 1e-9);
    let g = point(&s, "f_mi_cog");
    let z = (outside * 15.0 - inside * 16.0) / volume;
    assert!(
        (g.x - 30.0).abs() < 1e-8 && (g.y - 20.0).abs() < 1e-8,
        "{g}"
    );
    assert_near("cog z", g.z, z, 1e-9);
}

#[test]
fn a_body_material_overrides_the_part_and_two_bodies_add_up() {
    let mut s = Session::new();
    pad(
        &mut s,
        false,
        rectangle(DVec2::ZERO, DVec2::new(40.0, 20.0)),
        10.0,
    );
    let part_body = main_body(&s);
    assert!(s.run("insert_body"));
    let body2 = s.cx.doc.state.in_work.expect("Body.2 in work");
    pad(
        &mut s,
        false,
        rectangle(DVec2::new(100.0, 0.0), DVec2::new(110.0, 10.0)),
        50.0,
    );
    // No material: water's density, with the note.
    inertia(&mut s, None);
    assert!(has_row(&s, "f_mi_material"));
    assert_near("mass", reading(&s, "f_mi_mass"), 13000.0 * WATER, 1e-12);
    s.ok();
    apply(&mut s, None, "Steel");
    apply(&mut s, Some(body2), "ABS");
    let m = &s.cx.doc.state.materials;
    assert_eq!(m.of_body(part_body).unwrap().name, "Steel");
    assert_eq!(m.of_body(body2).unwrap().name, "ABS");
    // The whole part: the sum, and the centre of gravity of the masses.
    inertia(&mut s, None);
    let (m1, m2) = (8000.0 * STEEL, 5000.0 * ABS * 1e-9);
    assert_near("mass", reading(&s, "f_mi_mass"), m1 + m2, 1e-12);
    assert!(!has_row(&s, "f_mi_density"), "two densities");
    let g = point(&s, "f_mi_cog");
    let expect = (DVec3::new(20.0, 10.0, 5.0) * m1 + DVec3::new(105.0, 5.0, 25.0) * m2) / (m1 + m2);
    assert!(
        g.abs_diff_eq(expect, 1e-9 * expect.length()),
        "{g} {expect}"
    );
    // One body: its own.
    s.set_field(
        "f_mi_target",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(body2, false);
    assert_near("mass", reading(&s, "f_mi_mass"), m2, 1e-12);
    assert_eq!(reading(&s, "f_mi_density"), ABS);
    s.ok();
    // Removing the body's material: the part's again.
    s.click_empty();
    assert!(s.run("apply_material"));
    s.click(body2, false);
    let rows = s.list_rows("f_mat_list");
    assert_eq!(rows[0].key, "mat_none");
    s.set_field(
        "f_mat_list",
        FieldValue::List {
            rows: rows.len(),
            selected: Some(0),
        },
    );
    s.ok();
    assert_eq!(
        s.cx.doc.state.materials.of_body(body2).unwrap().name,
        "Steel"
    );
}

#[test]
fn a_box_and_a_cylinder_have_the_closed_form_inertia() {
    // A 60 x 40 x 30 box, no material: 1000 kg/m3.
    let mut s = Session::new();
    pad(
        &mut s,
        false,
        rectangle(DVec2::new(10.0, 20.0), DVec2::new(70.0, 60.0)),
        30.0,
    );
    inertia(&mut s, None);
    let (a, b, c) = (60.0, 40.0, 30.0);
    let m = a * b * c * WATER;
    assert_near("mass", reading(&s, "f_mi_mass"), m, 1e-12);
    assert_near(
        "Ixx",
        reading(&s, "f_mi_ixx"),
        m * (b * b + c * c) / 12.0,
        1e-9,
    );
    assert_near(
        "Iyy",
        reading(&s, "f_mi_iyy"),
        m * (a * a + c * c) / 12.0,
        1e-9,
    );
    assert_near(
        "Izz",
        reading(&s, "f_mi_izz"),
        m * (a * a + b * b) / 12.0,
        1e-9,
    );
    assert!(point(&s, "f_mi_cog").abs_diff_eq(DVec3::new(40.0, 40.0, 15.0), 1e-9));
    assert_near(
        "M1",
        reading(&s, "f_mi_m1"),
        m * (b * b + c * c) / 12.0,
        1e-9,
    );
    assert_near(
        "M3",
        reading(&s, "f_mi_m3"),
        m * (a * a + b * b) / 12.0,
        1e-9,
    );
    assert!(point(&s, "f_mi_a1").abs_diff_eq(DVec3::X, 1e-9));
    assert!(point(&s, "f_mi_a3").abs_diff_eq(DVec3::Z, 1e-9));
    assert!(matches!(
        row(&s, "f_mi_ixx"),
        FieldValue::Reading {
            unit: Unit::Inertia,
            approx: false,
            ..
        }
    ));
    // A steel cylinder of radius 10, 40 long.
    let mut s = Session::new();
    pad(&mut s, false, circle(DVec2::ZERO, 10.0), 40.0);
    apply(&mut s, None, "Steel");
    inertia(&mut s, None);
    let (r, h) = (10.0, 40.0);
    let m = PI * r * r * h * STEEL;
    assert_near("mass", reading(&s, "f_mi_mass"), m, 1e-9);
    assert_near("Izz", reading(&s, "f_mi_izz"), m * r * r / 2.0, 1e-9);
    let side = m * (3.0 * r * r + h * h) / 12.0;
    assert_near("Ixx", reading(&s, "f_mi_ixx"), side, 1e-9);
    assert_near("Iyy", reading(&s, "f_mi_iyy"), side, 1e-9);
}

#[test]
fn applying_a_material_rebuilds_nothing_and_undoes_saves_and_reads_back() {
    let mut s = Session::new();
    flange(&mut s);
    let before = s.cx.doc.state.clone();
    let runs = s.update_runs();
    apply(&mut s, None, "Brass CuZn37");
    assert_eq!(
        s.update_runs(),
        runs,
        "a material is not a reason to rebuild"
    );
    assert!(s.cx.doc.is_modified());
    // Save and open: the material is in the file.
    let text = s.cx.doc.to_json();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["version"], crate::doc::FORMAT_VERSION);
    assert_eq!(
        file["document"]["materials"]["part"]["name"],
        "Brass CuZn37"
    );
    let errs = crate::test_support::schema_errors(&text);
    assert!(errs.is_empty(), "{errs:#?}");
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.doc.state.materials, s.cx.doc.state.materials);
    // One undo step takes it away again.
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.state, before);
    // The export hook names it.
    assert!(s.run("redo"));
    let body = main_body(&s);
    let (name, colour) = crate::material::export_material(&s.cx.doc, body).unwrap();
    assert_eq!(name, "Brass CuZn37");
    assert_eq!(colour, builtin("Brass CuZn37").unwrap().color);
}

#[test]
fn shading_with_material_shows_the_material_colour_unless_a_graphic_colour_is_set() {
    let mut s = Session::new();
    flange(&mut s);
    let copper = builtin("Copper Cu-ETP").unwrap().color;
    apply(&mut s, None, "Copper Cu-ETP");
    let colours = |s: &Session| -> Vec<Option<[u8; 3]>> {
        s.visible().solid_looks[0].iter().map(|l| l.color).collect()
    };
    // Shading with Edges: the default colour.
    assert!(colours(&s).iter().all(Option::is_none));
    assert!(s.run("view_shading_material"));
    assert_eq!(s.cx.display.mode, ViewMode::ShadingWithMaterial);
    assert_eq!(s.checked("view_shading_material"), Some(true));
    assert!(colours(&s).iter().all(|c| *c == Some(copper)));
    // A body colour (Properties) wins over the material.
    let body = main_body(&s);
    let mut g = s.cx.doc.state.graphics.clone();
    g.set(
        body,
        crate::graphics::Graphics {
            fill: Some([10, 200, 10]),
            ..Default::default()
        },
    );
    s.cx.doc.state.graphics = g;
    assert!(colours(&s).iter().all(|c| *c == Some([10, 200, 10])));
}

#[test]
fn properties_edits_the_standard_and_custom_properties_in_one_step() {
    let mut s = Session::new();
    flange(&mut s);
    let steps = s.cx.doc.undo_steps();
    assert!(s.run("properties"));
    assert_eq!(row(&s, "f_prop_description"), FieldValue::Edit);
    s.set_field_text("f_prop_description", "Flange DN50");
    s.set_field_text("f_prop_nomenclature", "Flange");
    s.set_field_text("f_prop_revision", "C");
    s.set_field_text("f_prop_custom_key", "Supplier");
    s.set_field_text("f_prop_custom_value", "Acme");
    s.set_field("f_prop_custom_set", FieldValue::Button { enabled: true });
    assert_eq!(s.error, None);
    assert_eq!(s.list_rows("f_prop_custom").len(), 1);
    s.ok();
    assert_eq!(s.error, None);
    let p = &s.cx.doc.state.properties;
    assert_eq!(p.description.as_deref(), Some("Flange DN50"));
    assert_eq!(p.nomenclature.as_deref(), Some("Flange"));
    assert_eq!(p.revision.as_deref(), Some("C"));
    assert_eq!(p.custom.get("Supplier").map(String::as_str), Some("Acme"));
    assert_eq!(s.cx.doc.undo_steps(), steps + 1);
    // The material button opens Apply Material.
    assert!(s.run("properties"));
    s.set_field(
        "f_prop_apply_material",
        FieldValue::Button { enabled: true },
    );
    assert_eq!(s.active_id(), Some("apply_material"));
    s.cancel();
}

#[test]
fn a_product_adds_up_its_instances_where_they_are_placed() {
    fn steel_block(s: &mut Session) {
        crate::common::products::block(s);
        apply(s, None, "Steel");
    }
    let (mut ws, ids) = crate::common::products::product_of(
        &[("blockm", steel_block)],
        &["/work/parts/blockm.kpart", "/work/parts/blockm.kpart"],
        &[DVec3::ZERO, DVec3::new(100.0, 0.0, 0.0)],
    );
    // The whole product: two 20 x 20 x 10 steel blocks, at x 0 and x 100.
    inertia(&mut ws, None);
    let m = 4000.0 * STEEL;
    assert_near("mass", reading(&ws, "f_mi_mass"), 2.0 * m, 1e-12);
    let g = point(&ws, "f_mi_cog");
    assert!(g.abs_diff_eq(DVec3::new(60.0, 10.0, 5.0), 1e-9), "{g}");
    // Their Izz about the common centre: each block's own plus m 50².
    let own = m * (400.0 + 400.0) / 12.0;
    assert_near(
        "Izz",
        reading(&ws, "f_mi_izz"),
        2.0 * (own + m * 2500.0),
        1e-9,
    );
    // One instance alone.
    ws.set_field(
        "f_mi_target",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    ws.click(crate::product::view_id(ids[1], 0), false);
    assert_near("mass", reading(&ws, "f_mi_mass"), m, 1e-12);
    let g = point(&ws, "f_mi_cog");
    assert!(g.abs_diff_eq(DVec3::new(110.0, 10.0, 5.0), 1e-9), "{g}");
    ws.ok();
}

#[test]
fn a_new_material_goes_into_the_library_and_can_be_applied() {
    let mut s = Session::new();
    pad(&mut s, false, circle(DVec2::ZERO, 10.0), 20.0);
    assert!(s.run("material_new"));
    // OK without a name says why.
    s.ok();
    assert_eq!(s.error, Some("err_material_name_empty"));
    s.set_field_text("f_mat_name", "Steel");
    s.ok();
    assert_eq!(s.error, Some("err_material_name_builtin"));
    s.set_field_text("f_mat_name", "PA12 grey");
    s.set_field(
        "f_mat_family",
        FieldValue::Choice {
            options: crate::material::FAMILY_KEYS,
            selected: Family::Plastic.index(),
        },
    );
    s.set_field("f_mat_density_kg", FieldValue::Number(930.0));
    s.set_field("f_mat_poisson", FieldValue::Number(0.39));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    // The front end stores it once.
    let stored = s.take_material_library_change().expect("changed");
    assert_eq!(stored.user()[0].name, "PA12 grey");
    assert!(s.take_material_library_change().is_none());
    // Apply Material lists it under its family.
    let mut t = Session::new();
    pad(&mut t, false, circle(DVec2::ZERO, 10.0), 20.0);
    t.set_material_library(crate::material::Library::from_json(&stored.to_json()));
    t.click_empty();
    assert!(t.run("apply_material"));
    t.set_field(
        "f_mat_family",
        FieldValue::Choice {
            options: crate::material::FAMILY_KEYS,
            selected: Family::Plastic.index(),
        },
    );
    let rows = t.list_rows("f_mat_list");
    let i = rows
        .iter()
        .position(|r| r.text.as_deref() == Some("PA12 grey"))
        .expect("listed");
    t.set_field(
        "f_mat_list",
        FieldValue::List {
            rows: rows.len(),
            selected: Some(i),
        },
    );
    assert!(t.field_text("f_mat_density").starts_with("930 "));
    t.ok();
    inertia(&mut t, None);
    assert_near(
        "mass",
        reading(&t, "f_mi_mass"),
        PI * 100.0 * 20.0 * 930.0e-9,
        1e-9,
    );
}

#[test]
fn the_sample_keeps_its_materials_and_properties() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../kangal-core/tests/samples/materials.kpart");
    let mut s = Session::new();
    assert!(s.opened(&std::fs::read_to_string(path).unwrap(), None));
    let m = &s.cx.doc.state.materials;
    assert_eq!(m.part.as_ref().unwrap().name, "Steel");
    let body2 =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == "Body.2")
            .unwrap()
            .id;
    assert_eq!(m.of_body(body2).unwrap().name, "ABS");
    assert_eq!(m.of_body(main_body(&s)).unwrap().name, "Steel");
    let p = &s.cx.doc.state.properties;
    assert_eq!(p.nomenclature.as_deref(), Some("Bracket"));
    assert_eq!(p.revision.as_deref(), Some("B"));
    inertia(&mut s, None);
    // The density the file was saved with, not the one of the catalogue today.
    let mass = 8000.0 * STEEL + 5000.0 * 1050.0 * 1e-9;
    assert_near("mass", reading(&s, "f_mi_mass"), mass, 1e-12);
}
