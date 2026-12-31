// SPDX-License-Identifier: AGPL-3.0-or-later
//! Assembly constraints (docs/design/assembly.md "Constraints"): a bracket
//! with a shaft in its hole, two bolts in theirs and a lever at an angle,
//! constrained by picks in the view and put in place by Update; an edited
//! offset, a part edit that Update follows, a deleted face that breaks its
//! constraint, an over-constrained product, undo / redo, save and reopen,
//! and Manipulation with respect to constraints.

use crate::asm_constraint::{element_of_sub, Element};
use crate::command::FieldValue;
use crate::common::products::{bolt, circle, id_of, insert, near, pad, rectangle, shaft, Disk};
use crate::compass::Handle;
use crate::doc::FeatureId;
use crate::naming::SubRef;
use crate::product::{component_of, constraint_item, view_id, ComponentId};
use crate::session::Session;
use crate::session_move::Grab;
use crate::workspace::{DocumentId, Workspace};
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Ray;

/// A 60 x 40 x 8 plate with a hole of 10 mm for the shaft at (45, 20) and
/// two of 8 mm for the bolts at (20, 10) and (20, 30), and an 8 x 40 x 30
/// upright at x = 0..8.
pub(super) fn bracket(s: &mut Session) {
    pad(
        s,
        false,
        |s: &mut Session| {
            rectangle(DVec2::ZERO, DVec2::new(60.0, 40.0))(s);
            circle(DVec2::new(45.0, 20.0), 5.0)(s);
            circle(DVec2::new(20.0, 10.0), 4.0)(s);
            circle(DVec2::new(20.0, 30.0), 4.0)(s);
        },
        8.0,
    );
    pad(s, true, rectangle(DVec2::ZERO, DVec2::new(8.0, 40.0)), 30.0);
}

/// A lever: a 50 x 10 x 5 bar.
fn lever(s: &mut Session) {
    pad(
        s,
        false,
        rectangle(DVec2::ZERO, DVec2::new(50.0, 10.0)),
        5.0,
    );
}

pub(super) struct Asm {
    pub(super) ws: Workspace,
    pub(super) disk: Disk,
    pub(super) product: DocumentId,
    pub(super) bracket: ComponentId,
    pub(super) shaft: ComponentId,
    pub(super) bolts: [ComponentId; 2],
    pub(super) lever: ComponentId,
}

/// The parts saved in /work/parts, then a product of them, all where
/// their parts are.
pub(super) fn assembly() -> Asm {
    let mut disk = Disk::new();
    let mut ws = Workspace::empty();
    for (name, make) in [
        ("Bracket", bracket as fn(&mut Session)),
        ("Shaft", shaft),
        ("Bolt", bolt),
        ("Lever", lever),
    ] {
        ws.new_document();
        make(&mut ws);
        disk.save_as.push(format!("/work/parts/{name}.kpart"));
        assert!(ws.run("save"));
        disk.serve(&mut ws);
    }
    assert!(ws.run("new_product"));
    let product = ws.active_document().unwrap();
    let files = [
        "/work/parts/Bracket.kpart",
        "/work/parts/Shaft.kpart",
        "/work/parts/Bolt.kpart",
        "/work/parts/Bolt.kpart",
        "/work/parts/Lever.kpart",
    ];
    assert_eq!(insert(&mut ws, &disk, &files), 5);
    let ids: Vec<ComponentId> = ws.components(product).iter().map(|c| c.id).collect();
    ws.click_empty();
    ws.sync_products();
    Asm {
        ws,
        disk,
        product,
        bracket: ids[0],
        shaft: ids[1],
        bolts: [ids[2], ids[3]],
        lever: ids[4],
    }
}

/// The face of component `c` the view shows that `want` takes.
pub(super) fn face(
    ws: &Workspace,
    c: ComponentId,
    want: impl Fn(&Element) -> bool,
) -> (FeatureId, SubRef) {
    for s in &ws.cx.build.shapes {
        if component_of(s.feature) != c {
            continue;
        }
        for i in 0..s.solid.faces.len() {
            if element_of_sub(s, SubRef::Face(i)).is_some_and(|e| want(&e)) {
                return (s.feature, SubRef::Face(i));
            }
        }
    }
    panic!("no such face on component {c}");
}

pub(super) fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// A cylinder of radius `r` whose axis goes through (x, y).
pub(super) fn cylinder(r: f64, x: f64, y: f64) -> impl Fn(&Element) -> bool {
    move |e| match *e {
        Element::Cylinder {
            origin,
            dir,
            radius,
        } => {
            let d = origin - DVec3::new(x, y, 0.0);
            close(radius, r) && (d - dir * d.dot(dir)).length() < 1e-6
        }
        _ => false,
    }
}

/// A plane with outward normal `n` through a point whose coordinate along
/// `n`'s axis is `at`.
pub(super) fn plane(n: DVec3, at: f64) -> impl Fn(&Element) -> bool {
    move |e| match *e {
        Element::Plane { origin, normal } => {
            normal.abs_diff_eq(n, 1e-9) && close(origin.dot(n.abs()), at)
        }
        _ => false,
    }
}

pub(super) fn pick(ws: &mut Workspace, at: (FeatureId, SubRef)) {
    ws.click_sub(at.0, at.1, false);
    assert!(ws.error.is_none(), "{:?}", ws.error);
}

/// Runs constraint command `id` on two faces, with `set` for its rows,
/// then OK.
pub(super) fn constrain(
    ws: &mut Workspace,
    id: &str,
    a: (FeatureId, SubRef),
    b: (FeatureId, SubRef),
    set: &[(&'static str, FieldValue)],
) {
    ws.click_empty();
    assert!(ws.run(id));
    assert_eq!(
        ws.active_id(),
        Some(id),
        "the dialog opens with nothing selected"
    );
    pick(ws, a);
    pick(ws, b);
    for (k, v) in set {
        ws.set_field(k, *v);
    }
    ws.ok();
    assert!(ws.error.is_none(), "{id}: {:?}", ws.error);
    assert!(ws.active_id().is_none());
}

pub(super) fn bounds(ws: &Workspace, c: ComponentId) -> (DVec3, DVec3) {
    ws.cx
        .build
        .shapes
        .iter()
        .filter(|s| component_of(s.feature) == c)
        .filter_map(|s| s.mesh.bounds())
        .reduce(|(lo, hi), (l, h)| (lo.min(l), hi.max(h)))
        .expect("shown")
}

pub(super) fn state(ws: &Workspace, p: DocumentId, name: &str) -> &'static str {
    ws.constraints(p)
        .iter()
        .find(|k| k.name == name)
        .unwrap_or_else(|| panic!("no constraint {name}"))
        .state
}

pub(super) fn dof(ws: &Workspace, p: DocumentId, c: ComponentId) -> Option<usize> {
    ws.components(p).iter().find(|k| k.id == c).unwrap().dof
}

/// Every constraint of the realistic product: the bracket fixed, the
/// shaft's axis on the hole's and its shoulder on the plate's underside,
/// each bolt's shank in its hole with its head 0.5 above the plate, the
/// lever on the plate at 60 degrees to the upright.
pub(super) fn constrain_all(a: &mut Asm) {
    let ws = &mut a.ws;
    ws.click(view_id(a.bracket, 0), false);
    assert!(ws.run("asm_fix"));
    let hole = face(ws, a.bracket, cylinder(5.0, 45.0, 20.0));
    let shaft_side = face(ws, a.shaft, cylinder(5.0, 0.0, 0.0));
    constrain(ws, "asm_coincidence", shaft_side, hole, &[]);
    let shoulder = face(ws, a.shaft, plane(DVec3::Z, 5.0));
    let underside = face(ws, a.bracket, plane(-DVec3::Z, 0.0));
    constrain(ws, "asm_contact", shoulder, underside, &[]);
    for (bolt, y) in [(a.bolts[0], 10.0), (a.bolts[1], 30.0)] {
        let shank = face(ws, bolt, cylinder(4.0, 0.0, 0.0));
        let hole = face(ws, a.bracket, cylinder(4.0, 20.0, y));
        constrain(ws, "asm_coincidence", shank, hole, &[]);
        let head = face(ws, bolt, plane(DVec3::Z, 6.0));
        let top = face(ws, a.bracket, plane(DVec3::Z, 8.0));
        constrain(
            ws,
            "asm_offset",
            head,
            top,
            &[
                ("f_asm_offset", FieldValue::Length(0.5)),
                (
                    "f_asm_orientation",
                    FieldValue::Choice {
                        options: &[],
                        selected: 2,
                    },
                ),
            ],
        );
    }
    let bottom = face(ws, a.lever, plane(-DVec3::Z, 0.0));
    let top = face(ws, a.bracket, plane(DVec3::Z, 8.0));
    constrain(ws, "asm_contact", bottom, top, &[]);
    let side = face(ws, a.lever, plane(-DVec3::Y, 0.0));
    let upright = face(ws, a.bracket, plane(DVec3::X, 8.0));
    constrain(
        ws,
        "asm_angle",
        side,
        upright,
        &[("f_asm_angle", FieldValue::Angle(60f64.to_radians()))],
    );
}

/// The lever's direction -y, where it is now.
fn lever_side(ws: &Workspace, lever: ComponentId) -> DVec3 {
    let t = ws.cx.doc.product().unwrap().world(lever).unwrap();
    t.direction(-DVec3::Y)
}

fn check_in_place(a: &Asm, gap: f64, plate: f64) {
    let ws = &a.ws;
    // The shaft from below: collar under the plate, through the hole.
    let (lo, hi) = bounds(ws, a.shaft);
    near(lo, DVec3::new(37.0, 12.0, -5.0));
    near(hi, DVec3::new(53.0, 28.0, 80.0));
    // Each bolt upside down in its hole, its head `gap` above the plate.
    for (bolt, y) in [(a.bolts[0], 10.0), (a.bolts[1], 30.0)] {
        let (lo, hi) = bounds(ws, bolt);
        near(lo, DVec3::new(12.0, y - 8.0, plate + gap - 30.0));
        near(hi, DVec3::new(28.0, y + 8.0, plate + gap + 6.0));
    }
    // The lever on the plate, at 60 degrees to the upright.
    let (lo, hi) = bounds(ws, a.lever);
    assert!(close(lo.z, plate) && close(hi.z, plate + 5.0), "{lo} {hi}");
    assert!(close(lever_side(ws, a.lever).dot(DVec3::X), 0.5));
}

#[test]
fn a_shaft_bolts_and_a_lever_take_their_constraints_on_update() {
    let mut a = assembly();
    constrain_all(&mut a);
    let p = a.product;
    let ws = &mut a.ws;
    // Nothing moved yet: the product needs an update and is marked so.
    let names: Vec<String> = ws.constraints(p).iter().map(|k| k.name.clone()).collect();
    assert_eq!(
        names,
        [
            "Fix.1",
            "Coincidence.1",
            "Contact.1",
            "Coincidence.2",
            "Offset.1",
            "Coincidence.3",
            "Offset.2",
            "Contact.2",
            "Angle.1"
        ]
    );
    near(bounds(ws, a.shaft).0, DVec3::new(-8.0, -8.0, 0.0));
    assert_eq!(state(ws, p, "Fix.1"), "satisfied");
    assert_eq!(state(ws, p, "Coincidence.1"), "not_satisfied");
    assert!(ws.needs_update());
    assert!(ws.enabled("update") && ws.enabled("asm_update"));
    // The tree: a Constraints node with a row per constraint.
    let rows = ws.product_tree();
    let node = rows
        .iter()
        .position(|r| r.kind == crate::workspace::assembly::RowKind::Constraints)
        .expect("a Constraints node");
    assert_eq!(rows.len() - node - 1, 9);
    assert!(rows[node + 2]
        .text
        .starts_with("Coincidence.1 (Shaft.1, Bracket.1)"));
    // Update moves everything in one undo step.
    let depth = ws.cx.doc.undo_depth();
    assert!(ws.run("asm_update"));
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    ws.sync_products();
    check_in_place(&a, 0.5, 8.0);
    let ws = &a.ws;
    assert!(!ws.needs_update());
    assert!(ws.constraints(p).iter().all(|k| k.state == "satisfied"));
    // What each component keeps: the shaft and the bolts turn about their
    // axes, the lever slides on the plate.
    assert_eq!(dof(ws, p, a.bracket), Some(0));
    assert_eq!(dof(ws, p, a.shaft), Some(1));
    assert_eq!(dof(ws, p, a.bolts[0]), Some(1));
    assert_eq!(dof(ws, p, a.lever), Some(2));
    // The bracket did not move.
    near(bounds(ws, a.bracket).0, DVec3::ZERO);
}

#[test]
fn an_edited_offset_and_a_moved_face_are_followed_by_update() {
    let mut a = assembly();
    constrain_all(&mut a);
    assert!(a.ws.run("asm_update"));
    a.ws.sync_products();
    let p = a.product;
    // A double-click on Offset.1 edits it: 2 mm under the head.
    let offset = a.ws.constraints(p)[4].id;
    a.ws.click(constraint_item(offset), false);
    assert!(a.ws.run("asm_constraint_edit"));
    assert_eq!(a.ws.active_id(), Some("asm_constraint_edit"));
    let row =
        a.ws.dialog()
            .expect("the dialog is open")
            .into_iter()
            .find(|f| f.key == "f_asm_offset")
            .unwrap();
    assert_eq!(row.value, FieldValue::Length(0.5));
    a.ws.set_field("f_asm_offset", FieldValue::Length(2.0));
    a.ws.ok();
    assert!(a.ws.error.is_none(), "{:?}", a.ws.error);
    a.ws.sync_products();
    assert_eq!(state(&a.ws, p, "Offset.1"), "not_satisfied");
    assert!(a.ws.needs_update());
    assert!(
        a.ws.run("update"),
        "the general Update applies the constraints"
    );
    a.ws.sync_products();
    let (_, hi) = bounds(&a.ws, a.bolts[0]);
    assert!(close(hi.z, 8.0 + 2.0 + 6.0), "{hi}");
    // The plate gets thicker in its part: the faces the constraints use
    // move; Update follows.
    let part = a.ws.components(p)[0].document.unwrap();
    a.ws.activate_document(part);
    let pad1 = id_of(&a.ws, "Pad.1");
    a.ws.activate(pad1);
    a.ws.set_field("f_length", FieldValue::Length(12.0));
    a.ws.ok();
    assert!(a.ws.error.is_none(), "{:?}", a.ws.error);
    a.ws.activate_document(p);
    a.ws.sync_products();
    assert_eq!(state(&a.ws, p, "Offset.2"), "not_satisfied");
    assert!(a.ws.needs_update());
    assert!(a.ws.run("asm_update"));
    a.ws.sync_products();
    let (_, hi) = bounds(&a.ws, a.bolts[1]);
    assert!(close(hi.z, 12.0 + 0.5 + 6.0), "{hi}");
    let (lo, _) = bounds(&a.ws, a.lever);
    assert!(close(lo.z, 12.0), "{lo}");
    assert!(a.ws.constraints(p).iter().all(|k| k.state == "satisfied"));
}

#[test]
fn a_deleted_face_breaks_its_constraint_and_conflicts_are_named() {
    let mut a = assembly();
    constrain_all(&mut a);
    assert!(a.ws.run("asm_update"));
    a.ws.sync_products();
    let p = a.product;
    // Over-constrained: the shaft's shoulder also 3 mm off the underside.
    let shoulder = face(&a.ws, a.shaft, plane(DVec3::Z, 0.0));
    let underside = face(&a.ws, a.bracket, plane(-DVec3::Z, 0.0));
    constrain(
        &mut a.ws,
        "asm_offset",
        shoulder,
        underside,
        &[("f_asm_offset", FieldValue::Length(3.0))],
    );
    let before = a.ws.cx.doc.product().unwrap().clone();
    let depth = a.ws.cx.doc.undo_depth();
    assert!(a.ws.run("asm_update"));
    assert_eq!(a.ws.notice, Some("err_asm_update_conflict"));
    a.ws.notice = None;
    // Nothing moved; the two that disagree are named.
    assert_eq!(a.ws.cx.doc.undo_depth(), depth);
    assert_eq!(a.ws.cx.doc.product().unwrap(), &before);
    let conflicting: Vec<String> =
        a.ws.constraints(p)
            .iter()
            .filter(|k| k.state == "conflicting")
            .map(|k| k.name.clone())
            .collect();
    assert!(
        conflicting.contains(&"Offset.3".to_owned()),
        "{conflicting:?}"
    );
    assert!(
        conflicting.contains(&"Contact.1".to_owned()),
        "{conflicting:?}"
    );
    assert!(
        !conflicting.contains(&"Angle.1".to_owned()),
        "{conflicting:?}"
    );
    assert!(a.ws.constraints(p)[8].problem.is_none());
    // Update Diagnosis opens on them (the update error of a product):
    // Edit, Deactivate and Delete for each constraint.
    assert!(a.ws.update_diagnosis().is_some(), "the window opens");
    let rows = a.ws.diagnosis_rows();
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    assert!(names.contains(&"Offset.3"), "{names:?}");
    assert!(names.contains(&"Contact.1"), "{names:?}");
    assert!(rows.iter().all(|r| r.reason.starts_with("conflicting")
        && r.editable
        && r.deletable
        && r.deactivatable));
    // Deactivated from there, the extra offset is kept and Update goes
    // through; the window closes, nothing left in it.
    let extra = a.ws.constraints(p)[9].id;
    assert!(a.ws.diagnosis_select(constraint_item(extra)));
    assert!(a.ws.diagnosis_deactivate());
    assert!(a.ws.update_diagnosis().is_none());
    assert_eq!(state(&a.ws, p, "Offset.3"), "inactive");
    assert!(a.ws.run("asm_update"));
    assert!(a.ws.notice.is_none(), "{:?}", a.ws.notice);
    // The upright goes from the bracket: the lever's angle loses its face.
    let part = a.ws.components(p)[0].document.unwrap();
    a.ws.activate_document(part);
    let pad2 = id_of(&a.ws, "Pad.2");
    a.ws.click(pad2, false);
    assert!(a.ws.run("delete"));
    assert_eq!(a.ws.active_id(), Some("delete"));
    a.ws.ok();
    assert!(a.ws.cx.doc.feature(pad2).is_none());
    a.ws.activate_document(p);
    a.ws.sync_products();
    let angle =
        a.ws.constraints(p)
            .into_iter()
            .find(|k| k.name == "Angle.1")
            .unwrap();
    assert_eq!(angle.state, "broken");
    assert!(angle.problem.is_some());
    // Broken is not an error: Update applies the others.
    assert!(a.ws.run("asm_update"));
    assert!(a.ws.notice.is_none(), "{:?}", a.ws.notice);
    let row =
        a.ws.product_tree()
            .into_iter()
            .find(|r| r.text.starts_with("Angle.1"))
            .unwrap();
    assert!(row.problem.is_some());
}

#[test]
fn constraints_undo_redo_and_survive_save_and_reopen() {
    let mut a = assembly();
    constrain_all(&mut a);
    let p = a.product;
    assert_eq!(a.ws.constraints(p).len(), 9);
    // Undo takes the Angle back, redo brings it.
    assert!(a.ws.run("undo"));
    assert_eq!(a.ws.constraints(p).len(), 8);
    assert!(a.ws.run("redo"));
    assert_eq!(a.ws.constraints(p).len(), 9);
    assert!(a.ws.run("asm_update"));
    a.ws.sync_products();
    // The update is one step.
    assert!(a.ws.run("undo"));
    a.ws.sync_products();
    near(bounds(&a.ws, a.shaft).0, DVec3::new(-8.0, -8.0, 0.0));
    assert!(a.ws.needs_update());
    assert!(a.ws.run("redo"));
    a.ws.sync_products();
    check_in_place(&a, 0.5, 8.0);
    // Saved and opened again: the constraints, their values and states.
    a.disk.save_as.push("/work/asm/Constrained.kproduct".into());
    assert!(a.ws.run("save"));
    a.disk.serve(&mut a.ws);
    let text = a.disk.files["/work/asm/Constrained.kproduct"].clone();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["version"], crate::product::FORMAT_VERSION);
    assert_eq!(file["document"]["constraints"].as_array().unwrap().len(), 9);
    let ws = &mut a.ws;
    for d in ws.documents() {
        let _ = ws.close_document(d.id, true);
    }
    assert!(ws.opened(&text, Some("/work/asm/Constrained.kproduct".into())));
    let p = ws.active_document().unwrap();
    a.disk.serve(ws);
    ws.sync_products();
    let list = ws.constraints(p);
    assert_eq!(list.len(), 9);
    assert!(list.iter().all(|k| k.state == "satisfied"), "{list:?}");
    assert_eq!(list[4].value, Some(0.5));
    assert!(!ws.needs_update());
    let comps = ws.components(p);
    assert_eq!(comps[4].dof, Some(2));
}

#[test]
fn manipulation_with_respect_to_constraints_moves_only_within_the_freedom() {
    let mut a = assembly();
    constrain_all(&mut a);
    assert!(a.ws.run("asm_update"));
    a.ws.sync_products();
    let ws = &mut a.ws;
    let down = |x: f64, y: f64| Ray {
        origin: DVec3::new(x, y, 500.0),
        dir: -DVec3::Z,
    };
    let lever_at = ws.cx.doc.product().unwrap().world(a.lever).unwrap();
    let on_lever = lever_at.point(DVec3::new(45.0, 5.0, 5.0));
    let shaft_at = ws.cx.doc.product().unwrap().world(a.shaft).unwrap();
    assert!(ws.run("asm_manipulation"));
    assert!(ws.field_enabled("f_with_constraints"));
    // With respect to constraints, a drag in the XY plane slides the
    // lever on the plate.
    ws.set_field("f_with_constraints", FieldValue::Bool(true));
    ws.set_field(
        "f_manip_mode",
        FieldValue::Choice {
            options: &[],
            selected: 4,
        },
    );
    assert!(ws.move_start(Grab::Model, &down(on_lever.x, on_lever.y)));
    ws.move_drag(&down(on_lever.x + 7.0, on_lever.y - 3.0));
    ws.move_end();
    let moved = ws.cx.doc.product().unwrap().world(a.lever).unwrap();
    near(
        moved.translation - lever_at.translation,
        DVec3::new(7.0, -3.0, 0.0),
    );
    // The shaft can only turn about its axis: a slide leaves it where it is.
    ws.sync_products();
    let shaft_top = shaft_at.point(DVec3::new(0.0, 0.0, 85.0));
    assert!(ws.move_start(Grab::Model, &down(shaft_top.x + 2.0, shaft_top.y)));
    ws.move_drag(&down(shaft_top.x + 12.0, shaft_top.y + 6.0));
    ws.move_end();
    let now = ws.cx.doc.product().unwrap().world(a.shaft).unwrap();
    near(now.translation, shaft_at.translation);
    ws.ok();
    ws.sync_products();
    assert!(ws
        .constraints(a.product)
        .iter()
        .all(|k| k.state == "satisfied"));
    // A compass drag with Shift respects the constraints too: the shaft
    // does not leave its hole along x; the lever slides.
    for (c, free) in [(a.shaft, false), (a.lever, true)] {
        let start = ws.cx.doc.product().unwrap().world(c).unwrap();
        // A place on top of the component that nothing else covers.
        let tops: Vec<DVec3> = if free {
            (0..10)
                .map(|i| start.point(DVec3::new(5.0 * i as f64 + 2.5, 5.0, 5.0)))
                .collect()
        } else {
            vec![start.point(DVec3::new(0.0, 0.0, 85.0)) + DVec3::new(2.0, 0.0, 0.0)]
        };
        let on = tops.into_iter().find(|on| {
            ws.drop_compass(Some(&down(on.x, on.y)));
            ws.compass().is_some_and(|k| k.on == vec![c])
        });
        assert!(on.is_some(), "the compass goes on component {c}");
        // Along the compass's first axis, seen from above.
        let o = ws.compass().unwrap().origin;
        let x_axis = ws.compass().unwrap().axes.x_axis;
        let at = |x: f64| Ray {
            origin: o + x_axis * x + DVec3::new(0.0, 0.0, 300.0),
            dir: -DVec3::Z,
        };
        assert!(ws.move_start_with(Grab::Compass(Handle::Axis(0)), &at(1.0), true));
        ws.move_drag(&at(11.0));
        ws.move_end();
        let now = ws.cx.doc.product().unwrap().world(c).unwrap();
        let moved = (now.translation - start.translation).dot(x_axis);
        if free {
            assert!(moved.abs() > 1.0, "{moved}");
        } else {
            assert!(moved.abs() < 1e-6, "{moved}");
        }
        ws.drop_compass(None);
        ws.sync_products();
    }
    // Without it, the same slide moves the shaft out of its hole.
    assert!(ws.run("asm_manipulation"));
    ws.set_field(
        "f_manip_mode",
        FieldValue::Choice {
            options: &[],
            selected: 4,
        },
    );
    assert!(ws.move_start(Grab::Model, &down(shaft_top.x + 2.0, shaft_top.y)));
    ws.move_drag(&down(shaft_top.x + 12.0, shaft_top.y + 6.0));
    ws.move_end();
    ws.ok();
    ws.sync_products();
    assert_eq!(state(ws, a.product, "Coincidence.1"), "not_satisfied");
}

/// Moves component `c` by `v` in the product's frame (as a drag does), one
/// undo step.
fn shift(ws: &mut Workspace, c: ComponentId, v: DVec3) {
    let p = ws.cx.doc.product().unwrap();
    let to = p
        .world(c)
        .unwrap()
        .then(&kangal_kernel::transform::Transform::translation(v));
    ws.cx.doc.checkpoint();
    ws.cx.doc.product_mut().unwrap().set_world(c, &to);
    ws.sync_products();
}

#[test]
fn the_first_pick_moves_and_a_fix_in_space_goes_back_on_update() {
    // An Offset between two free
    // parts moves the one picked first, the other keeps its place.
    let mut a = assembly();
    let p = a.product;
    let ws = &mut a.ws;
    let bottom = face(ws, a.lever, plane(-DVec3::Z, 0.0));
    let shoulder = face(ws, a.shaft, plane(DVec3::Z, 5.0));
    constrain(
        ws,
        "asm_offset",
        bottom,
        shoulder,
        &[("f_asm_offset", FieldValue::Length(10.0))],
    );
    let shaft_before = bounds(ws, a.shaft);
    assert!(ws.run("asm_update"));
    ws.sync_products();
    assert_eq!(bounds(ws, a.shaft), shaft_before, "the second pick stays");
    let (lo, _) = bounds(ws, a.lever);
    assert!(close((lo.z - 5.0).abs(), 10.0), "the lever moved: {lo}");
    assert_eq!(state(ws, p, "Offset.1"), "satisfied");

    // Fix in space (the default): the bracket may be moved away;
    // the Fix then waits for Update, which puts it back.
    ws.click(view_id(a.bracket, 0), false);
    assert!(ws.run("asm_fix"));
    let home = bounds(ws, a.bracket);
    shift(ws, a.bracket, DVec3::new(30.0, 0.0, 0.0));
    assert_eq!(state(ws, p, "Fix.1"), "not_satisfied");
    assert!(ws.needs_update());
    assert!(ws.run("asm_update"));
    ws.sync_products();
    near(bounds(ws, a.bracket).0, home.0);
    assert_eq!(state(ws, p, "Fix.1"), "satisfied");

    // Edited to a relative Fix (Fix in space off): it stays where it was
    // moved to, and Update leaves it there.
    let fix = ws
        .constraints(p)
        .iter()
        .find(|k| k.name == "Fix.1")
        .unwrap()
        .id;
    ws.click(constraint_item(fix), false);
    assert!(ws.run("asm_constraint_edit"));
    let row = ws
        .dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == "f_asm_fix_in_space")
        .expect("the Fix in space box");
    assert_eq!(row.value, FieldValue::Bool(true));
    ws.set_field("f_asm_fix_in_space", FieldValue::Bool(false));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    shift(ws, a.bracket, DVec3::new(30.0, 0.0, 0.0));
    assert_eq!(state(ws, p, "Fix.1"), "satisfied");
    ws.run("asm_update");
    ws.sync_products();
    near(bounds(ws, a.bracket).0, home.0 + DVec3::new(30.0, 0.0, 0.0));
    // Undo brings the Fix in space back.
    assert!(ws.run("undo"));
    assert!(ws.run("undo"));
    let k = ws.cx.doc.product().unwrap().constraint(fix).unwrap().kind;
    assert!(matches!(
        k,
        crate::asm_constraint::ConstraintKind::Fix { at: Some(_), .. }
    ));
}

#[test]
fn a_planar_angle_turns_the_lever_about_the_shaft_hole_and_sectors_keep_it() {
    // Sectors 1 to 4 show 30
    // degrees as 30, 210, 150 and 330 with the same placement.
    let mut a = assembly();
    let p = a.product;
    let ws = &mut a.ws;
    ws.click(view_id(a.bracket, 0), false);
    assert!(ws.run("asm_fix"));
    let bottom = face(ws, a.lever, plane(-DVec3::Z, 0.0));
    let top = face(ws, a.bracket, plane(DVec3::Z, 8.0));
    constrain(ws, "asm_contact", bottom, top, &[]);
    let side = face(ws, a.lever, plane(-DVec3::Y, 0.0));
    let upright = face(ws, a.bracket, plane(DVec3::X, 8.0));
    let hole = face(ws, a.bracket, cylinder(5.0, 45.0, 20.0));
    let choice = |selected| FieldValue::Choice {
        options: &[],
        selected,
    };
    ws.click_empty();
    assert!(ws.run("asm_angle"));
    pick(ws, side);
    pick(ws, upright);
    ws.set_field("f_asm_angle_mode", choice(3));
    // Without the axis, OK is refused.
    ws.ok();
    assert_eq!(ws.error, Some("err_asm_planar_axis"));
    ws.error = None;
    assert_eq!(ws.active_id(), Some("asm_angle"));
    pick(ws, hole);
    ws.set_field("f_asm_angle", FieldValue::Angle(60f64.to_radians()));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert!(ws.run("asm_update"));
    ws.sync_products();
    assert_eq!(state(ws, p, "Angle.1"), "satisfied");
    let first = lever_side(ws, a.lever);
    assert!(close(first.dot(DVec3::X), 0.5), "{first}");
    assert!(close(first.z, 0.0), "{first}");

    // Sector 2 shows the same placement as 240 degrees.
    let id = ws
        .constraints(p)
        .iter()
        .find(|k| k.name == "Angle.1")
        .unwrap()
        .id;
    ws.click(constraint_item(id), false);
    assert!(ws.run("asm_constraint_edit"));
    ws.set_field("f_asm_angle_sector", choice(1));
    let shown = ws
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_asm_angle")
        .unwrap()
        .value;
    let FieldValue::Angle(v) = shown else {
        panic!("{shown:?}")
    };
    assert!(close(v.to_degrees(), 240.0), "{}", v.to_degrees());
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(state(ws, p, "Angle.1"), "satisfied");

    // Signed: 300 degrees in sector 1 turns the other way round.
    ws.click(constraint_item(id), false);
    assert!(ws.run("asm_constraint_edit"));
    ws.set_field("f_asm_angle_sector", choice(0));
    ws.set_field("f_asm_angle", FieldValue::Angle(300f64.to_radians()));
    ws.ok();
    assert!(ws.run("asm_update"));
    ws.sync_products();
    let second = lever_side(ws, a.lever);
    assert!(close(second.dot(DVec3::X), 0.5), "{second}");
    assert!(close(second.y, -first.y), "{first} {second}");
}

#[test]
fn a_double_clicked_sub_product_is_active_and_its_constraints_move_its_children() {
    // A double-click makes a sub-product the active one
    // (underlined); constraints made then belong to it and move the
    // components just below it; at the top it moves as one.
    let mut a = assembly();
    let p = a.product;
    let ws = &mut a.ws;
    ws.click_empty();
    let sub = crate::common::products::new_in(ws, "asm_new_component");
    ws.click(view_id(sub, 0), false);
    let n = insert(
        ws,
        &a.disk,
        &["/work/parts/Shaft.kpart", "/work/parts/Lever.kpart"],
    );
    assert_eq!(n, 2);
    ws.click_empty();
    ws.sync_products();
    let inner: Vec<ComponentId> = ws
        .cx
        .doc
        .product()
        .unwrap()
        .component(sub)
        .unwrap()
        .children()
        .iter()
        .map(|c| c.id)
        .collect();
    let (shaft, lever) = (inner[0], inner[1]);
    let active = |ws: &Workspace| -> Vec<Option<ComponentId>> {
        ws.product_tree()
            .iter()
            .filter(|r| r.active)
            .map(|r| r.component)
            .collect()
    };
    // The open product is the active one.
    assert_eq!(active(ws), [None]);
    assert!(ws.open_component(sub));
    assert_eq!(active(ws), [Some(sub)]);

    // A component outside the active product is not taken.
    ws.click_empty();
    assert!(ws.run("asm_offset"));
    let outside = face(ws, a.bracket, plane(DVec3::Z, 8.0));
    ws.click_sub(outside.0, outside.1, false);
    ws.cancel();
    ws.error = None;
    assert!(ws.constraints(p).is_empty());

    // Inside it: the lever picked first moves, the sub-product stays.
    let bottom = face(ws, lever, plane(-DVec3::Z, 0.0));
    let shoulder = face(ws, shaft, plane(DVec3::Z, 5.0));
    constrain(
        ws,
        "asm_offset",
        bottom,
        shoulder,
        &[("f_asm_offset", FieldValue::Length(10.0))],
    );
    let k = ws.cx.doc.product().unwrap().constraints[0].clone();
    assert_eq!(k.owner, Some(sub));
    let shaft_before = bounds(ws, shaft);
    let bracket_before = bounds(ws, a.bracket);
    assert!(ws.run("asm_update"));
    ws.sync_products();
    assert_eq!(bounds(ws, shaft), shaft_before);
    let (lo, _) = bounds(ws, lever);
    assert!(close((lo.z - 5.0).abs(), 10.0), "the lever moved: {lo}");
    assert_eq!(state(ws, p, "Offset.1"), "satisfied");

    // The top again (a double-click on its row): a constraint from the
    // inner shaft to the bracket moves the sub-product whole.
    assert!(ws.activate_product(None));
    assert_eq!(active(ws), [None]);
    let gap = bounds(ws, lever).0 - bounds(ws, shaft).0;
    let top = face(ws, a.bracket, plane(DVec3::Z, 8.0));
    let shoulder = face(ws, shaft, plane(DVec3::Z, 5.0));
    constrain(
        ws,
        "asm_offset",
        shoulder,
        top,
        &[("f_asm_offset", FieldValue::Length(20.0))],
    );
    assert_eq!(ws.cx.doc.product().unwrap().constraints[1].owner, None);
    assert!(ws.run("asm_update"));
    ws.sync_products();
    assert_eq!(
        bounds(ws, a.bracket),
        bracket_before,
        "the second pick stays"
    );
    assert!(
        !close(bounds(ws, shaft).0.z, shaft_before.0.z),
        "the sub-product moved"
    );
    near(bounds(ws, lever).0 - bounds(ws, shaft).0, gap);
    assert_eq!(state(ws, p, "Offset.1"), "satisfied");
    assert_eq!(state(ws, p, "Offset.2"), "satisfied");

    // Saved with its owner; a deleted sub-product leaves the top active.
    let text = ws.cx.doc.to_json();
    assert!(text.contains("\"owner\""), "{text}");
    assert!(ws.open_component(sub));
    ws.click(view_id(sub, 0), false);
    assert!(ws.run("delete"));
    ws.sync_products();
    assert_eq!(active(ws), [None]);
}

/// A row of the Constraints node selected stays selected while its constraint
/// lives, through the refresh after any change (its id is no feature and no
/// component). Deleted, it goes.
#[test]
fn a_selected_constraint_row_stays_selected_through_a_refresh() {
    use crate::command::SelItem;
    let mut a = assembly();
    let p = a.product;
    let ws = &mut a.ws;
    ws.click(view_id(a.bracket, 0), false);
    assert!(ws.run("asm_fix"));
    ws.sync_products();
    let fix = ws
        .constraints(p)
        .iter()
        .find(|k| k.name == "Fix.1")
        .unwrap()
        .id;
    let row = SelItem::Feature(constraint_item(fix));
    ws.click(constraint_item(fix), false);
    assert_eq!(ws.cx.selection, [row.clone()]);
    ws.refresh();
    assert_eq!(ws.cx.selection, [row.clone()], "kept by the refresh");
    // Edited: the command ends with the row selected, and settling it
    // (which refreshes) keeps it.
    assert!(ws.run("asm_constraint_edit"));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(
        ws.cx.selection,
        [row.clone()],
        "selected when the edit settles"
    );
    // A component selected beside it stays too; the row is no component.
    ws.click(view_id(a.shaft, 0), true);
    ws.refresh();
    assert_eq!(ws.cx.selection.len(), 2);
    assert_eq!(ws.component_name(constraint_item(fix)), None);
    // Deleted: the row goes with it.
    ws.click(constraint_item(fix), false);
    assert!(ws.run("delete"));
    ws.sync_products();
    ws.refresh();
    assert!(!ws.cx.selection.contains(&row));
    assert!(ws.constraints(p).iter().all(|k| k.name != "Fix.1"));
}

/// A product's view holds each moved part shape once: the build shows
/// the same shapes (one more handle each), not deep copies, and a rebuild
/// of the product keeps sharing them.
#[test]
fn a_product_shares_its_shapes_with_its_build() {
    use crate::build::Shape;
    let mut a = assembly();
    let ws = &mut a.ws;
    let shared = |ws: &Workspace| {
        let (view, build) = (&ws.assembly.shapes, &ws.cx.build.shapes);
        assert!(!view.is_empty());
        assert_eq!(view.len(), build.len());
        view.iter().zip(build).all(|(v, b)| Shape::ptr_eq(v, b))
    };
    assert!(shared(ws));
    ws.rebuild();
    assert!(shared(ws), "a rebuild of the product shares them too");
}

// ---- axes on rotated and moved components -------------------------------------------------

/// Puts component `c` at `rot` then `t` in the product's frame (as the
/// compass does), one undo step.
fn place(ws: &mut Workspace, c: ComponentId, rot: glam::DMat3, t: DVec3) {
    use kangal_kernel::transform::Transform;
    ws.cx.doc.checkpoint();
    ws.cx.doc.product_mut().unwrap().set_world(
        c,
        &Transform {
            rot,
            translation: t,
        },
    );
    ws.sync_products();
}

/// The circular edge of radius `r` of component `c` whose centre is
/// `center` (where the part has it: placed at the origin).
fn circle_edge(ws: &Workspace, c: ComponentId, r: f64, center: DVec3) -> (FeatureId, usize) {
    for s in &ws.cx.build.shapes {
        if component_of(s.feature) != c {
            continue;
        }
        for (i, e) in s.solid.edges.iter().enumerate() {
            if let kangal_kernel::curve::Curve::Circle(k) = &e.curve {
                if close(k.radius, r) && k.center.distance(center) < 1e-6 {
                    return (s.feature, i);
                }
            }
        }
    }
    panic!("no circle of radius {r} at {center} on component {c}");
}

/// The circular edge at the free end of the shaft's 10 mm pin.
fn pin_end(ws: &Workspace, c: ComponentId) -> (FeatureId, usize) {
    let mut best: Option<(f64, FeatureId, usize)> = None;
    for s in &ws.cx.build.shapes {
        if component_of(s.feature) != c {
            continue;
        }
        for (i, e) in s.solid.edges.iter().enumerate() {
            if let kangal_kernel::curve::Curve::Circle(k) = &e.curve {
                let on_axis = k.center.truncate().length() < 1e-6;
                if close(k.radius, 5.0) && on_axis && best.is_none_or(|b| k.center.z > b.0) {
                    best = Some((k.center.z, s.feature, i));
                }
            }
        }
    }
    let (_, f, i) = best.expect("the pin's end");
    (f, i)
}

fn residual(ws: &Workspace, p: DocumentId, name: &str) -> f64 {
    let id = ws
        .constraints(p)
        .iter()
        .find(|k| k.name == name)
        .unwrap()
        .id;
    ws.cx.constraints.status.residual(id).expect("solved")
}

/// The distance between the line through `a` along `da` and the line
/// through `b` along `db`, and the sine of their angle.
fn line_gap(a: DVec3, da: DVec3, b: DVec3, db: DVec3) -> (f64, f64) {
    let (da, db) = (da.normalize(), db.normalize());
    let d = b - a;
    ((d - da * d.dot(da)).length(), da.cross(db).length())
}

/// The front wheel's axle made coincident with the fork's dropout hole. A click
/// on the hole's edge in a zoomed-out view is near the vertex where the kernel
/// starts the circle (within the vertex pick radius of the whole small circle).
/// That vertex is no corner: a constraint does not take it, so the pick passes
/// on to the edge, and Update puts the axes on one line.
#[test]
fn an_axle_on_a_turned_dropout_hole_lies_on_its_axis_after_update() {
    let mut a = assembly();
    let p = a.product;
    let ws = &mut a.ws;
    // At the origin still: the hole's top edge, the pin's end edge.
    let hole = circle_edge(ws, a.bracket, 5.0, DVec3::new(45.0, 20.0, 8.0));
    let pin_end = pin_end(ws, a.shaft);
    // The dropout turned by the fork's rake (-18 degrees about y) and
    // moved to the head tube; the axle turned across it (along y, as a
    // wheel's) and left off to one side.
    let fork = glam::DMat3::from_rotation_y((-18f64).to_radians());
    place(ws, a.bracket, fork, DVec3::new(445.0, 0.0, 455.0));
    ws.click(view_id(a.bracket, 0), false);
    assert!(ws.run("asm_fix"));
    let wheel = glam::DMat3::from_rotation_x(90f64.to_radians());
    place(ws, a.shaft, wheel, DVec3::new(632.4, 15.0, 80.0));

    let shape = ws.cx.build.shape(hole.0).unwrap().clone();
    let seam = shape.solid.edges[hole.1].start;
    assert!(!crate::asm_constraint::is_corner(&shape, seam));
    let item = |sub: SubRef| crate::command::SelItem::Sub {
        feature: hole.0,
        name: shape.name_of(sub),
    };
    // A corner of the plate is one.
    let corner = (0..shape.solid.vertices.len())
        .find(|&v| crate::asm_constraint::is_corner(&shape, v))
        .expect("a corner");
    ws.click_empty();
    assert!(ws.run("asm_coincidence"));
    assert!(
        !ws.pickable(&item(SubRef::Vertex(seam))),
        "the start of the hole's circle is no element"
    );
    assert!(ws.pickable(&item(SubRef::Edge(hole.1))));
    assert!(ws.pickable(&item(SubRef::Vertex(corner))));
    // A click on it leaves the box empty.
    ws.click_sub(hole.0, SubRef::Vertex(seam), false);
    assert!(ws.error.is_none(), "{:?}", ws.error);
    pick(ws, (pin_end.0, SubRef::Edge(pin_end.1)));
    pick(ws, (hole.0, SubRef::Edge(hole.1)));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(state(ws, p, "Coincidence.1"), "not_satisfied");
    assert!(residual(ws, p, "Coincidence.1") > 1.0);

    assert!(ws.run("asm_update"));
    assert!(ws.notice.is_none(), "{:?}", ws.notice);
    ws.sync_products();
    assert_eq!(state(ws, p, "Coincidence.1"), "satisfied");
    assert!(residual(ws, p, "Coincidence.1") < 1e-6);
    let product = ws.cx.doc.product().unwrap();
    let (axle, drop) = (
        product.world(a.shaft).unwrap(),
        product.world(a.bracket).unwrap(),
    );
    let (gap, sine) = line_gap(
        axle.point(DVec3::ZERO),
        axle.direction(DVec3::Z),
        drop.point(DVec3::new(45.0, 20.0, 0.0)),
        drop.direction(DVec3::Z),
    );
    assert!(gap < 1e-6 && sine < 1e-6, "{gap} off, sine {sine}");
    // The dropout stayed where it is fixed.
    assert!(drop.rot.abs_diff_eq(fork, 1e-12));
}

/// Every kind of constraint on components turned and moved before
/// Update: Coincidence of two axes (cylinders), Contact of planes, Offset,
/// Angle, then Coincidence of two planes and of two points with a Fix
/// Together; each holds to 1e-6 after Update.
#[test]
fn constraints_on_turned_and_moved_components_hold_after_update() {
    let mut a = assembly();
    let p = a.product;
    let turn = |x: f64, y: f64, z: f64| {
        glam::DMat3::from_rotation_z(z.to_radians())
            * glam::DMat3::from_rotation_y(y.to_radians())
            * glam::DMat3::from_rotation_x(x.to_radians())
    };
    constrain_all(&mut a);
    let ws = &mut a.ws;
    place(
        ws,
        a.bracket,
        turn(10.0, -25.0, 40.0),
        DVec3::new(120.0, -40.0, 30.0),
    );
    place(
        ws,
        a.shaft,
        turn(70.0, 15.0, -30.0),
        DVec3::new(-60.0, 90.0, 10.0),
    );
    place(
        ws,
        a.bolts[0],
        turn(-40.0, 0.0, 120.0),
        DVec3::new(30.0, 30.0, -50.0),
    );
    place(
        ws,
        a.bolts[1],
        turn(5.0, 80.0, 0.0),
        DVec3::new(0.0, -70.0, 25.0),
    );
    place(
        ws,
        a.lever,
        turn(0.0, 30.0, 200.0),
        DVec3::new(-20.0, 15.0, 60.0),
    );
    assert!(ws.run("asm_update"));
    assert!(ws.notice.is_none(), "{:?}", ws.notice);
    ws.sync_products();
    for k in ws.constraints(p) {
        assert_eq!(k.state, "satisfied", "{}", k.name);
        if k.name != "Fix.1" {
            let r = residual(ws, p, &k.name);
            assert!(r < 1e-6, "{}: {r}", k.name);
        }
    }
    // The shaft on the hole's axis, in the turned bracket.
    let product = ws.cx.doc.product().unwrap();
    let (shaft, bracket) = (
        product.world(a.shaft).unwrap(),
        product.world(a.bracket).unwrap(),
    );
    let (gap, sine) = line_gap(
        shaft.point(DVec3::ZERO),
        shaft.direction(DVec3::Z),
        bracket.point(DVec3::new(45.0, 20.0, 0.0)),
        bracket.direction(DVec3::Z),
    );
    assert!(gap < 1e-6 && sine < 1e-6, "{gap} off, sine {sine}");

    // Plane on plane and point on point: the lever's end face on the
    // upright, its corner on the plate's, the second bolt welded to it.
    drop_constraints(ws, &["Contact.2", "Angle.1"]);
    let side = local_face(ws, a.lever, plane(-DVec3::Y, 0.0));
    let wall = local_face(ws, a.bracket, plane(-DVec3::Y, 0.0));
    constrain(ws, "asm_coincidence", side, wall, &[]);
    let lever_corner = vertex_at(ws, a.lever, DVec3::new(50.0, 0.0, 5.0));
    let plate_corner = vertex_at(ws, a.bracket, DVec3::new(60.0, 0.0, 8.0));
    constrain(ws, "asm_coincidence", lever_corner, plate_corner, &[]);
    ws.click_empty();
    ws.click(view_id(a.lever, 0), false);
    ws.click(view_id(a.bolts[1], 0), true);
    assert!(ws.run("asm_fix_together"));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    // The weld holds the bolt to the lever where they are now, so its own
    // constraints go: it follows the lever.
    drop_constraints(ws, &["Coincidence.3", "Offset.2"]);
    let before = {
        let product = ws.cx.doc.product().unwrap();
        // The bolt in the lever's frame.
        product
            .world(a.bolts[1])
            .unwrap()
            .then(&product.world(a.lever).unwrap().inverse())
    };
    place(
        ws,
        a.lever,
        turn(45.0, 45.0, 45.0),
        DVec3::new(-100.0, 0.0, 0.0),
    );
    assert!(ws.run("asm_update"));
    assert!(ws.notice.is_none(), "{:?}", ws.notice);
    ws.sync_products();
    for k in ws.constraints(p) {
        assert_eq!(k.state, "satisfied", "{}", k.name);
        if k.name != "Fix.1" {
            let r = residual(ws, p, &k.name);
            assert!(r < 1e-6, "{}: {r}", k.name);
        }
    }
    let product = ws.cx.doc.product().unwrap();
    let (lever, bracket) = (
        product.world(a.lever).unwrap(),
        product.world(a.bracket).unwrap(),
    );
    near(
        lever.point(DVec3::new(50.0, 0.0, 5.0)),
        bracket.point(DVec3::new(60.0, 0.0, 8.0)),
    );
    let after = product.world(a.bolts[1]).unwrap().then(&lever.inverse());
    assert!(
        after.rot.abs_diff_eq(before.rot, 1e-9),
        "{after:?} {before:?}"
    );
    near(after.translation, before.translation);
}

/// Takes the constraints named `names` out of the product (one undo step).
fn drop_constraints(ws: &mut Workspace, names: &[&str]) {
    ws.cx.doc.checkpoint();
    let product = ws.cx.doc.product_mut().unwrap();
    let before = product.constraints.len();
    product
        .constraints
        .retain(|k| !names.contains(&k.name.as_str()));
    assert_eq!(product.constraints.len(), before - names.len());
    ws.sync_products();
}

/// [`face`] of component `c` where it is placed now, `want` judged where
/// its part has it.
fn local_face(
    ws: &Workspace,
    c: ComponentId,
    want: impl Fn(&Element) -> bool,
) -> (FeatureId, SubRef) {
    let back = ws.cx.doc.product().unwrap().world(c).unwrap().inverse();
    face(ws, c, |e| want(&e.moved(&back)))
}

/// The vertex of component `c` at `at` (where the part has it).
fn vertex_at(ws: &Workspace, c: ComponentId, at: DVec3) -> (FeatureId, SubRef) {
    for s in &ws.cx.build.shapes {
        if component_of(s.feature) != c {
            continue;
        }
        let world = ws.cx.doc.product().unwrap().world(c).unwrap();
        for (i, v) in s.solid.vertices.iter().enumerate() {
            if v.distance(world.point(at)) < 1e-6 {
                return (s.feature, SubRef::Vertex(i));
            }
        }
    }
    panic!("no vertex at {at} on component {c}");
}

/// Update names the constraints it leaves unsatisfied with their
/// residual: the gap, in mm, of an axis off its hole.
#[test]
fn unsatisfied_constraints_are_named_with_their_residual() {
    let mut a = assembly();
    let p = a.product;
    let ws = &mut a.ws;
    let hole = face(ws, a.bracket, cylinder(5.0, 45.0, 20.0));
    let side = face(ws, a.shaft, cylinder(5.0, 0.0, 0.0));
    constrain(ws, "asm_coincidence", side, hole, &[]);
    // The shaft at the origin: its axis 49.244 mm (|(45, 20)|) off; the
    // residual is that gap, however the solver splits it in two.
    assert_eq!(state(ws, p, "Coincidence.1"), "not_satisfied");
    let text = crate::asm_constraint::unsatisfied(&ws.cx);
    let r = residual(ws, p, "Coincidence.1");
    let gap = DVec2::new(45.0, 20.0).length();
    assert!((r - gap).abs() < 1e-9, "{r}");
    assert_eq!(text, format!("Coincidence.1 ({r:.6})"));
    assert!(ws.run("asm_update"));
    assert!(ws.notice.is_none());
    assert_eq!(crate::asm_constraint::unsatisfied(&ws.cx), "");
}

/// Whether the dialog's box `key` holds a pick.
fn filled(ws: &Workspace, key: &str) -> bool {
    let row = ws
        .dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .expect("the box");
    matches!(
        row.value,
        FieldValue::Slot {
            filled: Some(_),
            ..
        }
    )
}

/// Contact and Angle: a click the open box cannot take (a second element on the
/// same component, a vertex) says at once why it is refused, not only at OK;
/// the box stays empty, and the right element makes the constraint.
#[test]
fn contact_and_angle_say_why_a_click_is_refused_and_are_made_by_the_right_one() {
    let mut a = assembly();
    let p = a.product;
    let ws = &mut a.ws;
    let bottom = face(ws, a.lever, plane(-DVec3::Z, 0.0));
    let lever_top = face(ws, a.lever, plane(DVec3::Z, 5.0));
    let plate_top = face(ws, a.bracket, plane(DVec3::Z, 8.0));
    let corner = vertex_at(ws, a.bracket, DVec3::new(60.0, 0.0, 8.0));
    let hole = face(ws, a.bracket, cylinder(5.0, 45.0, 20.0));

    ws.click_empty();
    assert!(ws.run("asm_contact"));
    pick(ws, bottom);
    // The lever's own top: the same component.
    ws.click_sub(lever_top.0, lever_top.1, false);
    assert_eq!(ws.error, Some("err_asm_same_component"));
    assert!(!filled(ws, "f_asm_second"));
    // A corner of the plate: no contact of a plane with a point.
    ws.click_sub(corner.0, corner.1, false);
    assert_eq!(ws.error, Some("err_asm_contact_types"));
    assert!(!filled(ws, "f_asm_second"));
    assert_eq!(ws.active_id(), Some("asm_contact"));
    // The plate's top: taken, OK makes it.
    ws.error = None;
    pick(ws, plate_top);
    assert!(filled(ws, "f_asm_second"));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    assert_eq!(state(ws, p, "Contact.1"), "not_satisfied");

    ws.click_empty();
    assert!(ws.run("asm_angle"));
    let side = face(ws, a.lever, plane(-DVec3::Y, 0.0));
    pick(ws, side);
    ws.click_sub(corner.0, corner.1, false);
    assert_eq!(ws.error, Some("err_asm_angle_types"));
    assert!(!filled(ws, "f_asm_second"));
    // An axis does: the hole's.
    ws.error = None;
    pick(ws, hole);
    ws.set_field("f_asm_angle", FieldValue::Angle(90f64.to_radians()));
    ws.ok();
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let names: Vec<String> = ws.constraints(p).iter().map(|k| k.name.clone()).collect();
    assert_eq!(names, ["Contact.1", "Angle.1"]);
    assert!(ws.run("asm_update"));
    assert!(ws.notice.is_none(), "{:?}", ws.notice);
    for name in ["Contact.1", "Angle.1"] {
        assert_eq!(state(ws, p, name), "satisfied", "{name}");
        assert!(residual(ws, p, name) < 1e-6);
    }
}
