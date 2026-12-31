// SPDX-License-Identifier: AGPL-3.0-or-later
//! The third Assembly Design block (docs/design/assembly-structure.md):
//! constraint values as parameters driven by formulas, the product's
//! standard properties, Generate Numbering, Graph Tree Reordering, Define
//! and Fast Multi Instantiation, and Distance and Band Analysis, on a
//! bracket with its shaft and bolts and on a clamp's two jaws, all driven
//! like a user through the workspace.

use super::constraint_tests::{bounds, bracket, constrain, cylinder, face, plane, state};
use crate::command::FieldValue;
use crate::common::products::{bolt, insert, rectangle, shaft, Disk};
use crate::params::{ParamKind, ParamRef};
use crate::product::{self, constraint_item, view_id, ComponentId, SourceKind};
use crate::session::Session;
use crate::workspace::{DocumentId, Workspace};
use glam::{DVec2, DVec3};

/// A clamp jaw: a 40 x 20 x 10 block.
pub(super) fn jaw(s: &mut Session) {
    crate::common::products::pad(
        s,
        false,
        rectangle(DVec2::ZERO, DVec2::new(40.0, 20.0)),
        10.0,
    );
}

/// The parts saved in /work/parts, then a product of `files`; the
/// components in order.
pub(super) fn product(
    parts: &[(&str, fn(&mut Session))],
    files: &[&str],
) -> (Workspace, DocumentId, Vec<ComponentId>) {
    let mut disk = Disk::new();
    let mut ws = Workspace::empty();
    for (name, make) in parts {
        ws.new_document();
        make(&mut ws);
        disk.save_as.push(format!("/work/parts/{name}.kpart"));
        assert!(ws.run("save"));
        disk.serve(&mut ws);
    }
    assert!(ws.run("new_product"));
    let p = ws.active_document().unwrap();
    let paths: Vec<String> = files
        .iter()
        .map(|f| format!("/work/parts/{f}.kpart"))
        .collect();
    let refs: Vec<&str> = paths.iter().map(|s| s.as_str()).collect();
    assert_eq!(insert(&mut ws, &disk, &refs), files.len());
    let ids = ws.components(p).iter().map(|c| c.id).collect();
    ws.click_empty();
    ws.sync_products();
    (ws, p, ids)
}

pub(super) fn fix(ws: &mut Workspace, c: ComponentId) {
    ws.click_empty();
    ws.click(view_id(c, 0), false);
    assert!(ws.run("asm_fix"));
    assert!(ws.error.is_none(), "{:?}", ws.error);
}

pub(super) fn update(ws: &mut Workspace) {
    assert!(ws.run("asm_update"));
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.sync_products();
}

fn names(ws: &Workspace, p: DocumentId) -> Vec<String> {
    ws.components(p)
        .iter()
        .map(|c| c.instance.clone())
        .collect()
}

fn numbers(ws: &Workspace) -> Vec<Option<String>> {
    ws.cx
        .doc
        .product()
        .unwrap()
        .components
        .iter()
        .map(|c| c.number.clone())
        .collect()
}

fn choice(options: &'static [&'static str], selected: usize) -> FieldValue {
    FieldValue::Choice { options, selected }
}

fn reading(ws: &Workspace, key: &str) -> Option<f64> {
    ws.dialog()?.iter().find_map(|f| match f.value {
        FieldValue::Reading { value, .. } if f.key == key => Some(value),
        _ => None,
    })
}

/// The product written and read back, as File > Save and Open do.
fn reopened(ws: &Workspace) -> crate::doc::Document {
    let text = product::to_json_at(&ws.cx.doc, None);
    product::read(&text).expect("the product reads back")
}

#[test]
fn constraint_values_are_parameters_driven_by_formulas_and_saved() {
    let (mut ws, p, ids) = product(
        &[("Bracket", bracket as fn(&mut Session)), ("Bolt", bolt)],
        &["Bracket", "Bolt"],
    );
    let (frame, bolt_c) = (ids[0], ids[1]);
    fix(&mut ws, frame);
    // The bolt on the hole's axis, its head's ring 4 mm below the plate.
    let shank = face(&ws, bolt_c, cylinder(4.0, 0.0, 0.0));
    let hole = face(&ws, frame, cylinder(4.0, 20.0, 10.0));
    constrain(&mut ws, "asm_coincidence", shank, hole, &[]);
    let ring = face(&ws, bolt_c, plane(DVec3::Z, 6.0));
    let underside = face(&ws, frame, plane(-DVec3::Z, 0.0));
    constrain(
        &mut ws,
        "asm_offset",
        ring,
        underside,
        &[("f_asm_offset", FieldValue::Length(4.0))],
    );
    update(&mut ws);
    assert_eq!(state(&ws, p, "Offset.1"), "satisfied");
    let head_bottom = |ws: &Workspace| bounds(ws, bolt_c).0.z;
    assert!(
        (head_bottom(&ws) + 10.0).abs() < 1e-6,
        "{}",
        head_bottom(&ws)
    );

    // The offset is a parameter of the product, addressed by its path.
    let offset_id = ws.cx.doc.product().unwrap().constraints[2].id;
    let target = ParamRef::feature(constraint_item(offset_id), "Offset");
    let row = ws
        .param_rows()
        .into_iter()
        .find(|r| r.target == target)
        .expect("the offset is a parameter");
    assert_eq!(row.name, "Constraints\\Offset.1\\Offset");
    assert_eq!(row.kind, ParamKind::Length);
    assert!((row.value - 4.0).abs() < 1e-12);
    assert_eq!(
        ws.cx.doc.resolve_param("Constraints\\Offset.1\\Offset"),
        Some(target.clone())
    );
    assert_eq!(
        ws.cx.doc.resolve_param("Offset.1\\Offset"),
        Some(target.clone())
    );

    // A user parameter and a formula drive it: Gap * 2.
    ws.add_parameter(ParamKind::Length, Some("Gap"), Some("5mm"))
        .unwrap();
    ws.set_formula(&target, "Gap * 2").unwrap();
    let distance = |ws: &Workspace| {
        ws.cx
            .doc
            .product()
            .unwrap()
            .constraint(offset_id)
            .and_then(|k| k.value())
            .unwrap()
    };
    assert!((distance(&ws) - 10.0).abs() < 1e-12);
    // The constraint is not satisfied until Update, as after an edit.
    update(&mut ws);
    assert!(
        (head_bottom(&ws) + 16.0).abs() < 1e-6,
        "{}",
        head_bottom(&ws)
    );
    // Gap changes: the offset follows.
    let gap = ws.resolve_param("Gap").unwrap();
    ws.set_parameter(&gap, "3mm").unwrap();
    assert!((distance(&ws) - 6.0).abs() < 1e-12);
    // A driven value refuses a typed one.
    assert!(ws.set_parameter_value(&target, 1.0).is_err());

    // The Edit Constraint dialog shows the formula on its value row.
    ws.click_empty();
    ws.click(constraint_item(offset_id), false);
    assert!(ws.run("asm_constraint_edit"));
    assert!(ws.field_takes_formula("f_asm_offset"));
    assert_eq!(ws.field_formula("f_asm_offset").as_deref(), Some("Gap * 2"));
    ws.cancel();

    // Save and open: the formula keeps the constraint by its id.
    let back = reopened(&ws);
    assert_eq!(
        back.formula_of(&target).as_deref(),
        Some("Gap * 2"),
        "{:?}",
        back.state.parameters
    );
    let text = product::to_json_at(&ws.cx.doc, None);
    assert!(
        !text.contains(&constraint_item(offset_id).0.to_string()),
        "the file names the constraint by its own id"
    );

    // Undo takes the parameter change back.
    assert!(ws.run("undo"));
    assert!((distance(&ws) - 10.0).abs() < 1e-12);

    // Deleting the constraint drops the formula that drove it.
    ws.click_empty();
    ws.click(constraint_item(offset_id), false);
    assert!(ws.run("delete"));
    ws.sync_products();
    assert!(ws.cx.doc.state.parameters.relations.is_empty());
    assert!(ws.cx.doc.state.parameters.user.len() == 1);

    // A formula typed in a new Offset's dialog drives the one OK makes.
    ws.click_empty();
    assert!(ws.run("asm_offset"));
    super::constraint_tests::pick(&mut ws, ring);
    super::constraint_tests::pick(&mut ws, underside);
    ws.set_field_formula("f_asm_offset", "Gap + 1mm").unwrap();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let made = ws.cx.doc.product().unwrap().constraints.last().unwrap().id;
    let target = ParamRef::feature(constraint_item(made), "Offset");
    let formula = ws.cx.doc.formula_of(&target).expect("a formula drives it");
    assert!(formula.starts_with("Gap +"), "{formula}");
    let value = ws
        .cx
        .doc
        .product()
        .unwrap()
        .constraint(made)
        .unwrap()
        .value();
    assert!((value.unwrap() - 6.0).abs() < 1e-9, "{value:?}");
    update(&mut ws);
    assert!(
        (head_bottom(&ws) + 12.0).abs() < 1e-6,
        "{}",
        head_bottom(&ws)
    );
}

#[test]
fn product_properties_round_trip() {
    let (mut ws, _p, _ids) = product(&[("Jaw", jaw as fn(&mut Session))], &["Jaw"]);
    assert!(ws.run("properties"));
    let keys: Vec<&str> = ws.dialog().unwrap().iter().map(|f| f.key).collect();
    assert!(keys.contains(&"f_prop_definition") && keys.contains(&"f_prop_source"));
    ws.set_field_text("f_prop_description", "Vice of the test bench");
    ws.set_field_text("f_prop_nomenclature", "Vice");
    ws.set_field_text("f_prop_revision", "B");
    ws.set_field_text("f_prop_definition", "Clamp assembly");
    ws.set_field("f_prop_source", choice(SourceKind::KEYS, 2));
    let depth = ws.cx.doc.undo_depth();
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    let back = reopened(&ws);
    let props = &back.state.properties;
    assert_eq!(props.description.as_deref(), Some("Vice of the test bench"));
    assert_eq!(props.nomenclature.as_deref(), Some("Vice"));
    assert_eq!(props.revision.as_deref(), Some("B"));
    let p = back.product().unwrap();
    assert_eq!(p.definition.as_deref(), Some("Clamp assembly"));
    assert_eq!(p.source, SourceKind::Bought);
    // The dialog shows them again.
    assert!(ws.run("properties"));
    assert_eq!(ws.field_text("f_prop_definition"), "Clamp assembly");
    ws.cancel();
    assert!(ws.run("undo"));
    assert_eq!(ws.cx.doc.product().unwrap().source, SourceKind::Unknown);
}

#[test]
fn numbering_reorder_and_multi_instantiation_on_a_bolted_bracket() {
    let (mut ws, p, ids) = product(
        &[
            ("Bracket", bracket as fn(&mut Session)),
            ("Bolt", bolt),
            ("Shaft", shaft),
        ],
        &["Bracket", "Bolt", "Bolt", "Shaft"],
    );
    // Generate Numbering, the empty box: the product itself.
    ws.click_empty();
    assert!(ws.run("asm_generate_numbering"));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let n = |v: &[&str]| v.iter().map(|s| Some(s.to_string())).collect::<Vec<_>>();
    assert_eq!(numbers(&ws), n(&["1", "2", "2", "3"]));

    // Graph Tree Reordering: the shaft up to second place.
    assert!(ws.run("asm_tree_reorder"));
    assert_eq!(ws.list_rows("f_asm_reorder_list").len(), 4);
    ws.set_field(
        "f_asm_reorder_list",
        FieldValue::List {
            rows: 4,
            selected: Some(3),
        },
    );
    ws.press("f_asm_reorder_up");
    ws.press("f_asm_reorder_up");
    let depth = ws.cx.doc.undo_depth();
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    assert_eq!(names(&ws, p), ["Bracket.1", "Shaft.1", "Bolt.1", "Bolt.2"]);

    // Numbering again, letters, replacing: tree order now.
    assert!(ws.run("asm_generate_numbering"));
    ws.set_field(
        "f_asm_numbering_mode",
        choice(crate::commands::asm_structure::NUMBERING_MODES, 1),
    );
    ws.set_field(
        "f_asm_numbering_existing",
        choice(crate::commands::asm_structure::NUMBERING_EXISTING, 1),
    );
    ws.ok();
    assert_eq!(numbers(&ws), n(&["A", "B", "C", "C"]));
    // From 100 with a prefix, replacing; then a kept one is followed.
    assert!(ws.run("asm_generate_numbering"));
    ws.set_field("f_asm_numbering_existing", choice(&[], 1));
    let first = FieldValue::Integer {
        value: 100,
        min: 1,
        max: 1_000_000,
    };
    ws.set_field("f_asm_numbering_first", first);
    ws.set_field_text("f_asm_numbering_prefix", "P-");
    ws.ok();
    assert_eq!(numbers(&ws), n(&["P-100", "P-101", "P-102", "P-102"]));
    // Sorted by name, and back by undo.
    assert!(ws.run("asm_tree_reorder"));
    ws.press("f_asm_reorder_sort");
    ws.ok();
    assert_eq!(names(&ws, p), ["Bolt.1", "Bolt.2", "Bracket.1", "Shaft.1"]);
    assert!(ws.run("undo"));
    assert_eq!(names(&ws, p), ["Bracket.1", "Shaft.1", "Bolt.1", "Bolt.2"]);

    // Define Multi Instantiation: three more bolts 20 mm apart along Y,
    // kept as the default.
    let first_bolt = ids[1];
    let (lo0, _) = bounds(&ws, first_bolt);
    ws.click_empty();
    ws.click(view_id(first_bolt, 0), false);
    assert!(ws.run("asm_multi_instantiation"));
    ws.set_field(
        "f_asm_mi_count",
        FieldValue::Integer {
            value: 3,
            min: 1,
            max: 1000,
        },
    );
    ws.set_field("f_asm_mi_spacing", FieldValue::Length(20.0));
    ws.set_field(
        "f_asm_mi_axis",
        choice(crate::commands::asm_multi::MI_AXES, 1),
    );
    ws.set_field("f_asm_mi_default", FieldValue::Bool(true));
    let depth = ws.cx.doc.undo_depth();
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    ws.sync_products();
    let all = ws.components(p);
    let made: Vec<&crate::workspace::assembly::ComponentInfo> = all
        .iter()
        .filter(|c| c.instance.starts_with("Bolt."))
        .collect();
    assert_eq!(
        made.iter().map(|c| c.instance.as_str()).collect::<Vec<_>>(),
        ["Bolt.1", "Bolt.2", "Bolt.3", "Bolt.4", "Bolt.5"]
    );
    for (k, c) in made[2..].iter().enumerate() {
        let (lo, _) = bounds(&ws, c.id);
        let want = lo0 + DVec3::Y * 20.0 * (k + 1) as f64;
        assert!((lo - want).length() < 1e-6, "{} {lo} {want}", c.instance);
        assert_eq!(c.document_id, made[0].document_id);
    }
    // The copies carry the bolt's number.
    assert_eq!(
        ws.cx
            .doc
            .product()
            .unwrap()
            .component(made[4].id)
            .unwrap()
            .number
            .as_deref(),
        Some("P-102")
    );

    // Fast Multi Instantiation on the shaft: the default, at once.
    let shaft_c = ids[3];
    ws.click_empty();
    ws.click(view_id(shaft_c, 0), false);
    assert!(ws.run("asm_fast_multi_instantiation"));
    assert!(ws.active_id().is_none(), "made at once");
    ws.sync_products();
    let shafts: Vec<String> = names(&ws, p)
        .into_iter()
        .filter(|n| n.starts_with("Shaft."))
        .collect();
    assert_eq!(shafts, ["Shaft.1", "Shaft.2", "Shaft.3", "Shaft.4"]);
    // One undo step takes them all back.
    assert!(ws.run("undo"));
    ws.sync_products();
    assert_eq!(
        names(&ws, p)
            .iter()
            .filter(|n| n.starts_with("Shaft."))
            .count(),
        1
    );
    // Saved and read back: order, numbers, the new instances.
    let back = reopened(&ws);
    let bp = back.product().unwrap();
    assert_eq!(bp.components.len(), 7);
    assert_eq!(bp.components[1].number.as_deref(), Some("P-101"));
    // An empty Multi Instantiation box is no error until OK.
    ws.click_empty();
    assert!(ws.run("asm_multi_instantiation"));
    assert!(ws.error.is_none());
    ws.ok();
    assert_eq!(ws.error, Some("err_asm_mi_component"));
    ws.cancel();
}

#[test]
fn distance_and_band_analysis_between_a_bolt_and_its_bracket() {
    let (mut ws, p, ids) = product(&[("Jaw", jaw as fn(&mut Session))], &["Jaw", "Jaw"]);
    let (fixed, moving) = (ids[0], ids[1]);
    // Before any constraint both jaws are in the same place: they overlap.
    ws.click_empty();
    assert!(ws.run("asm_distance"));
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.click(view_id(fixed, 0), false);
    ws.click(view_id(moving, 0), false);
    assert_eq!(reading(&ws, "f_dist_value"), Some(0.0));
    ws.cancel();
    // The second jaw 15 mm beyond the first along +Y.
    fix(&mut ws, fixed);
    let back_face = face(&ws, moving, plane(-DVec3::Y, 0.0));
    let front_face = face(&ws, fixed, plane(DVec3::Y, 20.0));
    constrain(
        &mut ws,
        "asm_offset",
        back_face,
        front_face,
        &[("f_asm_offset", FieldValue::Length(15.0))],
    );
    update(&mut ws);
    assert_eq!(state(&ws, p, "Offset.1"), "satisfied");
    assert!((bounds(&ws, moving).0.y - 35.0).abs() < 1e-6);

    // Minimum distance between the two: 15, the points on the facing faces.
    ws.click_empty();
    assert!(ws.run("asm_distance"));
    ws.click(view_id(fixed, 0), false);
    ws.click(view_id(moving, 0), false);
    let d = reading(&ws, "f_dist_value").expect("a distance");
    assert!((d - 15.0).abs() < 1e-9, "{d}");
    let points: Vec<[f64; 3]> = ws
        .dialog()
        .unwrap()
        .iter()
        .filter_map(|f| match f.value {
            FieldValue::ReadingPoint { v, .. } => Some(v),
            _ => None,
        })
        .collect();
    assert_eq!(points.len(), 2);
    assert!((points[0][1] - 20.0).abs() < 1e-9 && (points[1][1] - 35.0).abs() < 1e-9);
    assert_eq!(ws.list_rows("f_dist_list").len(), 1);
    assert!(ws.overlay().lines.len() == 1);

    // Band analysis 0 to 16 mm: the jaw's front face, 40 x 10, is in it.
    ws.set_field(
        "f_dist_type",
        choice(crate::commands::asm_distance::TYPES, 1),
    );
    ws.set_field("f_dist_min", FieldValue::Length(0.0));
    ws.set_field("f_dist_max", FieldValue::Length(16.0));
    let area = reading(&ws, "f_dist_area").expect("an area");
    assert!((area - 400.0).abs() < 1e-6, "{area}");
    assert!(!ws.overlay().shaded.is_empty());
    // A band that stops short of the gap holds nothing.
    ws.set_field("f_dist_max", FieldValue::Length(14.0));
    assert_eq!(reading(&ws, "f_dist_area"), Some(0.0));
    ws.ok();
    assert!(ws.error.is_none());
}
