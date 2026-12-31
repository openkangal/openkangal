// SPDX-License-Identifier: AGPL-3.0-or-later
//! Draft Angle, the Part Design dress-up (docs/design/draft_angle.md),
//! driven through the session like a user.

use crate::command::{FieldValue, Pick};
use crate::doc::{DraftAngle, FeatureId, FeatureKind, Reference};
use crate::naming::{FaceName, Role, SubName};
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity};
use glam::DVec2;
use std::f64::consts::PI;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

/// The xy plane.
fn xy(s: &Session) -> FeatureId {
    s.cx.doc.state.features[0].id
}

/// A sketch on the xy plane with `curves` (element ids 1, 2, ...), padded
/// by `height`. Returns the pad.
fn pad(s: &mut Session, curves: &[SketchEntity], height: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = xy(s);
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(height));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// A 40 x 20 x 10 block: sides 1..4 at y = 0, x = 40, y = 20, x = 0; the
/// top is EndCap 1, the bottom StartCap 1.
fn block() -> (Session, FeatureId) {
    let mut s = Session::new();
    let p = [v(0.0, 0.0), v(40.0, 0.0), v(40.0, 20.0), v(0.0, 20.0)];
    let curves: Vec<SketchEntity> = (0..4)
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect();
    let pad = pad(&mut s, &curves, 10.0);
    (s, pad)
}

/// The block with a round boss of radius 8 at (20, 10), 25 high from the
/// xy plane (15 above the block's top). Returns the block and the boss.
fn housing() -> (Session, FeatureId, FeatureId) {
    let (mut s, block) = block();
    let boss = pad(
        &mut s,
        &[SketchEntity::Circle {
            center: v(20.0, 10.0),
            radius: 8.0,
        }],
        25.0,
    );
    (s, block, boss)
}

fn face(feature: FeatureId, role: Role, element: u32) -> FaceName {
    FaceName {
        feature,
        role,
        element: ElementId(element),
        piece: 0,
        instance: None,
        seen: None,
    }
}

fn side(pad: FeatureId, element: u32) -> FaceName {
    face(pad, Role::Side, element)
}

fn click(s: &mut Session, name: FaceName) {
    let name = SubName::Face(name);
    let shape = &s.cx.build.shapes[0];
    let sub = shape.resolve(&name).expect("the name resolves");
    let feature = shape.owner(&name);
    s.click_sub(feature, sub, false);
}

/// Makes the box `key` the active one (it is empty).
fn activate_box(s: &mut Session, key: &str) {
    s.set_field(
        key,
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
}

/// The exact volume of the body.
fn volume(s: &Session) -> f64 {
    kangal_kernel::measure::solid_properties(&s.cx.build.shapes[0].solid)
        .expect("measurable")
        .volume
}

fn row(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

/// How many objects the box `key` holds, and whether it is active.
fn slot(s: &Session, key: &str) -> (usize, bool) {
    match row(s, key) {
        FieldValue::Slot { filled, active } => (
            match filled {
                None => 0,
                Some(Pick::Several(n)) => n,
                Some(_) => 1,
            },
            active,
        ),
        v => panic!("not a box: {v:?}"),
    }
}

fn data(s: &Session, id: FeatureId) -> DraftAngle {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::DraftAngle(d) => d.clone(),
        k => panic!("not a draft: {k:?}"),
    }
}

fn assert_valid(s: &Session) {
    for shape in &s.cx.build.shapes {
        assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    }
}

fn close(got: f64, expected: f64) {
    assert!(
        (got - expected).abs() < 1e-6 * expected.abs().max(1.0),
        "{got} vs {expected}"
    );
}

/// `∫ (dx − 2tz)(dy − 2tz) dz` from `z0` to `z1`.
fn tapered(dx: f64, dy: f64, t: f64, z0: f64, z1: f64) -> f64 {
    let f = |z: f64| dx * dy * z - t * (dx + dy) * z * z + 4.0 * t * t * z * z * z / 3.0;
    f(z1) - f(z0)
}

/// `∫ π (r0 − t h)² dh` from `h0` to `h1`.
fn cone(r0: f64, t: f64, h0: f64, h1: f64) -> f64 {
    let f = |h: f64| PI * (r0 * r0 * h - r0 * t * h * h + t * t * h * h * h / 3.0);
    f(h1) - f(h0)
}

/// Opens the dialog, picks the xy plane as neutral element and the four
/// sides of the block as faces.
fn draft_block_sides(s: &mut Session, block: FeatureId) {
    s.click_empty();
    assert!(s.run("draft_angle"));
    activate_box(s, "f_draft_angle_neutral");
    let xy = xy(s);
    s.click(xy, false);
    // The neutral picked: the faces box is active again.
    assert_eq!(slot(s, "f_draft_angle_faces"), (0, true));
    for e in 1..=4 {
        click(s, side(block, e));
    }
}

#[test]
fn the_dialog_opens_with_its_rows_and_waits_for_input() {
    let (mut s, _) = block();
    s.click_empty();
    assert!(s.run("draft_angle"));
    let rows: Vec<&str> = s
        .dialog()
        .expect("the dialog is open")
        .iter()
        .map(|f| f.key)
        .collect();
    for key in [
        "f_draft_angle_type",
        "f_draft_angle_angle",
        "f_draft_angle_faces",
        "f_draft_angle_by_neutral",
        "f_draft_angle_neutral",
        "f_draft_angle_propagation",
        "f_draft_angle_pulling",
        "f_draft_angle_reverse",
        "f_draft_angle_parting_neutral",
        "f_draft_angle_both_sides",
        "f_draft_angle_define_parting",
    ] {
        assert!(rows.contains(&key), "no row {key}");
    }
    // The parting box shows only once Define parting element is checked.
    assert!(!rows.contains(&"f_draft_angle_parting"));
    assert_eq!(
        row(&s, "f_draft_angle_angle"),
        FieldValue::Angle(5f64.to_radians())
    );
    // An empty dialog is not an error; OK says what is missing.
    assert_eq!(s.error, None);
    s.ok();
    assert_eq!(s.error, Some("err_draft_angle_no_faces"));
    assert!(s.dialog().is_some());
    s.set_field("f_draft_angle_define_parting", FieldValue::Bool(true));
    assert_eq!(slot(&s, "f_draft_angle_parting"), (0, true));
}

#[test]
fn the_sides_of_a_block_lean_in() {
    let (mut s, block) = block();
    draft_block_sides(&mut s, block);
    assert_eq!(slot(&s, "f_draft_angle_faces"), (4, true));
    assert!(s.preview.is_some());
    let names_before = s.cx.build.shapes[0].faces.clone();
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    let t = 5f64.to_radians().tan();
    close(volume(&s), tapered(40.0, 20.0, t, 0.0, 10.0));
    // Every face keeps its name.
    let mut after = s.cx.build.shapes[0].faces.clone();
    let mut before = names_before;
    after.sort();
    before.sort();
    assert_eq!(after, before);
    assert_valid(&s);
}

#[test]
fn faces_selected_first_fill_the_faces_box() {
    let (mut s, block) = block();
    s.click_empty();
    click(&mut s, side(block, 2));
    assert!(s.run("draft_angle"));
    assert_eq!(slot(&s, "f_draft_angle_faces"), (1, true));
    // Without a neutral element OK says so.
    s.ok();
    assert_eq!(s.error, Some("err_draft_angle_no_neutral"));
}

#[test]
fn reverse_and_a_negative_angle() {
    let (mut s, block) = block();
    draft_block_sides(&mut s, block);
    s.set_field("f_draft_angle_reverse", FieldValue::Bool(true));
    s.ok();
    let t = 5f64.to_radians().tan();
    close(volume(&s), tapered(40.0, 20.0, -t, 0.0, 10.0));
    let id = last(&s);
    s.activate(id);
    s.set_field("f_draft_angle_reverse", FieldValue::Bool(false));
    s.set_field("f_draft_angle_angle", FieldValue::Angle(-3f64.to_radians()));
    s.ok();
    close(
        volume(&s),
        tapered(40.0, 20.0, -(3f64.to_radians().tan()), 0.0, 10.0),
    );
}

/// With a face of the part as neutral element and no pulling direction the part
/// narrows away from it, as a casting from its parting face: the bottom face
/// pulls up, the top face down, and the dialog's arrow shows that direction.
#[test]
fn a_face_neutral_pulls_toward_the_faces_to_draft() {
    let t = 5f64.to_radians().tan();
    // Either way the neutral face keeps its 40 x 20 and the far end is the
    // narrow one: the same volume, by symmetry.
    let narrowing = tapered(40.0, 20.0, t, 0.0, 10.0);
    let widening = tapered(40.0, 20.0, -t, 0.0, 10.0);
    for neutral in [Role::StartCap, Role::EndCap] {
        let (mut s, block) = block();
        s.click_empty();
        assert!(s.run("draft_angle"));
        activate_box(&mut s, "f_draft_angle_neutral");
        click(&mut s, face(block, neutral, 1));
        for e in 1..=4 {
            click(&mut s, side(block, e));
        }
        s.ok();
        assert_eq!(s.error, None);
        close(volume(&s), narrowing);
        // The direction the dialog's arrow shows (`frame_of`).
        let id = last(&s);
        let up = if neutral == Role::StartCap { 1.0 } else { -1.0 };
        let input = s.cx.build.input(&s.cx.doc, Some(id)).unwrap();
        let (_, pull, _) =
            crate::draft_angle::frame_of(&s.cx.doc, &s.cx.build, &input, Some(id), &data(&s, id))
                .unwrap();
        assert!(pull.abs_diff_eq(glam::DVec3::Z * up, 1e-12), "{pull}");
        // Reverse direction gives the other taper.
        s.activate(id);
        s.set_field("f_draft_angle_reverse", FieldValue::Bool(true));
        s.ok();
        close(volume(&s), widening);
    }
}

#[test]
fn a_pulling_direction_of_its_own() {
    let (mut s, block) = block();
    draft_block_sides(&mut s, block);
    // The bottom face's normal points down: the part is pulled downwards.
    activate_box(&mut s, "f_draft_angle_pulling");
    click(&mut s, face(block, Role::StartCap, 1));
    assert_eq!(slot(&s, "f_draft_angle_pulling"), (1, true));
    s.ok();
    assert_eq!(s.error, None);
    let t = 5f64.to_radians().tan();
    close(volume(&s), tapered(40.0, 20.0, -t, 0.0, 10.0));
    let first = last(&s);
    assert_eq!(s.cx.doc.feature(first).unwrap().name, "Draft.1");
    // A new draft starts from the first draft's pulling direction and Reverse;
    // Controlled by reference is off, the direction being an element of its
    // own.
    s.click_empty();
    assert!(s.run("draft_angle"));
    assert_eq!(slot(&s, "f_draft_angle_pulling").0, 1);
    assert_eq!(row(&s, "f_draft_angle_controlled"), FieldValue::Bool(false));
    // On: the box is emptied, the direction follows the neutral element.
    s.set_field("f_draft_angle_controlled", FieldValue::Bool(true));
    assert_eq!(slot(&s, "f_draft_angle_pulling").0, 0);
    s.cancel();
    assert!(data(&s, first).pulling.is_some());
}

#[test]
fn a_draft_without_a_pulling_direction_is_controlled_by_reference() {
    let (mut s, block) = block();
    draft_block_sides(&mut s, block);
    assert_eq!(row(&s, "f_draft_angle_controlled"), FieldValue::Bool(true));
    // Off: the neutral element is put in the pulling box.
    s.set_field("f_draft_angle_controlled", FieldValue::Bool(false));
    assert_eq!(slot(&s, "f_draft_angle_pulling").0, 1);
    s.set_field("f_draft_angle_controlled", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let first = last(&s);
    assert_eq!(data(&s, first).pulling, None);
    // The first draft has no direction of its own: the next one is
    // controlled by reference too, following its own neutral element.
    s.click_empty();
    assert!(s.run("draft_angle"));
    assert_eq!(slot(&s, "f_draft_angle_pulling").0, 0);
    assert_eq!(row(&s, "f_draft_angle_controlled"), FieldValue::Bool(true));
    s.cancel();
}

#[test]
fn selection_by_neutral_face_drafts_the_faces_around_it() {
    let (mut s, block) = block();
    s.click_empty();
    assert!(s.run("draft_angle"));
    s.set_field("f_draft_angle_by_neutral", FieldValue::Bool(true));
    // The bottom face: the four sides around it, pulled up into the material
    // by default, so the block narrows upward.
    click(&mut s, face(block, Role::StartCap, 1));
    assert_eq!(slot(&s, "f_draft_angle_faces"), (4, true));
    assert_eq!(slot(&s, "f_draft_angle_neutral"), (1, false));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    let d = data(&s, id);
    assert!(d.by_neutral && d.faces.is_empty());
    let t = 5f64.to_radians().tan();
    close(volume(&s), tapered(40.0, 20.0, t, 0.0, 10.0));
}

#[test]
fn a_boss_becomes_a_cone_and_the_block_sides_lean() {
    let (mut s, block, boss) = housing();
    draft_block_sides(&mut s, block);
    click(&mut s, side(boss, 1));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    let t = 5f64.to_radians().tan();
    close(
        volume(&s),
        tapered(40.0, 20.0, t, 0.0, 10.0) + cone(8.0, t, 10.0, 25.0),
    );
    assert_valid(&s);
}

#[test]
fn both_sides_of_the_block_top() {
    let (mut s, block, boss) = housing();
    s.click_empty();
    assert!(s.run("draft_angle"));
    activate_box(&mut s, "f_draft_angle_neutral");
    let top = face(block, Role::EndCap, 1);
    click(&mut s, top);
    for e in 1..=4 {
        click(&mut s, side(block, e));
    }
    click(&mut s, side(boss, 1));
    s.set_field("f_draft_angle_both_sides", FieldValue::Bool(true));
    assert_eq!(
        row(&s, "f_draft_angle_parting_neutral"),
        FieldValue::Bool(true)
    );
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    // Above the top the boss narrows upwards; below it the block narrows
    // downwards.
    let t = 5f64.to_radians().tan();
    close(
        volume(&s),
        tapered(40.0, 20.0, t, 0.0, 10.0) + cone(8.0, t, 0.0, 15.0),
    );
    // Parting = Neutral alone: the block below is kept.
    s.activate(id);
    s.set_field("f_draft_angle_both_sides", FieldValue::Bool(false));
    s.ok();
    close(volume(&s), 8000.0 + cone(8.0, t, 0.0, 15.0));
    assert_valid(&s);
}

#[test]
fn a_draft_that_cannot_be_made_is_refused_in_words() {
    let (mut s, block) = block();
    draft_block_sides(&mut s, block);
    let features = s.cx.doc.state.features.len();
    s.set_field("f_draft_angle_angle", FieldValue::Angle(60f64.to_radians()));
    assert!(s.preview.is_none());
    let note = s.field_text("f_draft_angle_state");
    assert!(note.contains("does not fit"), "{note}");
    s.ok();
    assert_eq!(s.error, Some("err_draft_angle_fit"));
    assert_eq!(s.cx.doc.state.features.len(), features);
    // An angle of 0 drafts nothing.
    s.set_field("f_draft_angle_angle", FieldValue::Angle(0.0));
    let note = s.field_text("f_draft_angle_state");
    assert!(note.contains("must not be 0"), "{note}");
    // The top is parallel to the neutral element.
    s.set_field("f_draft_angle_angle", FieldValue::Angle(5f64.to_radians()));
    click(&mut s, face(block, Role::EndCap, 1));
    let note = s.field_text("f_draft_angle_state");
    assert!(note.contains("parallel to the neutral"), "{note}");
    assert!(note.contains("Pad.1"), "{note}");
}

#[test]
fn undo_redo_save_open_and_redefine() {
    let (mut s, block) = block();
    draft_block_sides(&mut s, block);
    s.ok();
    let id = last(&s);
    let t = 5f64.to_radians().tan();
    let drafted = tapered(40.0, 20.0, t, 0.0, 10.0);
    close(volume(&s), drafted);
    // One undo step.
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(id).is_none());
    close(volume(&s), 8000.0);
    assert!(s.run("redo"));
    close(volume(&s), drafted);

    // Save and open: the same draft, the same face names.
    let text = s.document_text();
    let mut o = Session::new();
    assert!(o.opened(&text, None));
    assert_eq!(o.cx.build.errors, vec![]);
    assert_eq!(data(&o, id), data(&s, id));
    close(volume(&o), drafted);
    assert_eq!(o.cx.build.shapes[0].faces, s.cx.build.shapes[0].faces);

    // Redefinition: the boxes hold what was picked; one side leaves.
    s.activate(id);
    assert_eq!(s.active_id(), Some("draft_angle"));
    assert_eq!(slot(&s, "f_draft_angle_faces"), (4, true));
    assert_eq!(slot(&s, "f_draft_angle_neutral"), (1, false));
    assert!(matches!(data(&s, id).neutral, Some(Reference::Plane(_))));
    s.set_field("f_draft_angle_angle", FieldValue::Angle(2f64.to_radians()));
    s.ok();
    assert_eq!(s.error, None);
    close(
        volume(&s),
        tapered(40.0, 20.0, 2f64.to_radians().tan(), 0.0, 10.0),
    );
    // Cancel leaves it as it was.
    s.activate(id);
    s.set_field("f_draft_angle_angle", FieldValue::Angle(1.0));
    s.cancel();
    assert_eq!(data(&s, id).angle, 2f64.to_radians());
    assert_valid(&s);
}

#[test]
fn an_upstream_edit_keeps_the_draft() {
    let (mut s, block) = block();
    draft_block_sides(&mut s, block);
    s.ok();
    let id = last(&s);
    s.activate(block);
    s.set_field("f_length", FieldValue::Length(20.0));
    s.ok();
    assert_eq!(s.cx.build.error(id), None);
    let t = 5f64.to_radians().tan();
    close(volume(&s), tapered(40.0, 20.0, t, 0.0, 20.0));
}

#[test]
fn a_draft_is_not_a_pattern_object() {
    let (mut s, block) = block();
    draft_block_sides(&mut s, block);
    s.ok();
    let id = last(&s);
    assert!(s.cx.doc.feature(id).unwrap().kind.is_face_dress_up());
    assert!(!s.cx.doc.feature(id).unwrap().kind.is_tool_feature());
}

/// A whole part: the housing with the block's sides and
/// the boss drafted by 3 degrees about the block's top, both sides.
fn whole_part() -> Session {
    let (mut s, block, boss) = housing();
    s.click_empty();
    assert!(s.run("draft_angle"));
    s.set_field("f_draft_angle_angle", FieldValue::Angle(3f64.to_radians()));
    activate_box(&mut s, "f_draft_angle_neutral");
    click(&mut s, face(block, Role::EndCap, 1));
    for e in 1..=4 {
        click(&mut s, side(block, e));
    }
    click(&mut s, side(boss, 1));
    s.set_field("f_draft_angle_both_sides", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    s
}

fn whole_volume() -> f64 {
    let t = 3f64.to_radians().tan();
    tapered(40.0, 20.0, t, 0.0, 10.0) + cone(8.0, t, 0.0, 15.0)
}

#[test]
fn a_saved_part_keeps_its_draft() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    close(volume(&s), whole_volume());
}

// ---- the hub of a shaft with a root round -------------

/// A pump cover's shaft: on the yz plane a half profile turned about the
/// sketch's vertical axis (world z): flange Ø130 × 12, hub Ø60 up to z = 45, an
/// R5 round in the corner. Elements: 1 bottom, 2 rim, 3 flange top, 4 round, 5
/// hub, 6 hub top, 7 closing line on the axis, 8 axis.
fn round_shaft() -> (Session, FeatureId) {
    use crate::sketch::ElementRole;
    let mut s = Session::new();
    s.click_empty();
    assert!(s.run("sketch"));
    let yz =
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == "yz plane")
            .unwrap()
            .id;
    s.click(yz, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    let line = |a: DVec2, b: DVec2| SketchEntity::Line { a, b };
    for c in [
        line(v(0.0, 0.0), v(65.0, 0.0)),
        line(v(65.0, 0.0), v(65.0, 12.0)),
        line(v(65.0, 12.0), v(35.0, 12.0)),
        SketchEntity::Arc {
            center: v(35.0, 17.0),
            start: v(30.0, 17.0),
            end: v(35.0, 12.0),
        },
        line(v(30.0, 17.0), v(30.0, 45.0)),
        line(v(30.0, 45.0), v(0.0, 45.0)),
        line(v(0.0, 45.0), v(0.0, 0.0)),
    ] {
        sk.add(c);
    }
    let axis = sk.add(line(v(0.0, -10.0), v(0.0, 60.0)));
    sk.set_role(axis, ElementRole::Axis);
    assert!(s.run("exit_sketch"));
    assert!(s.run("shaft"));
    s.ok();
    assert_eq!(s.error, None);
    let shaft = last(&s);
    let (lo, hi) = s.cx.build.shapes[0].mesh.bounds().unwrap();
    assert!(
        lo.z.abs() < 1e-6 && (hi.z - 45.0).abs() < 1e-6,
        "turned about z"
    );
    (s, shaft)
}

/// `2π ∮ r²/2 dh` over the drafted profile (Pappus with Green's theorem):
/// the hub r(h) = 30 − (h − zn)·tan a, the R5 round moved to touch it and
/// the flange top again (centre 5 above the flange top, 5 / cos a off the
/// hub's generator). Arcs by Simpson's rule in fine steps.
fn drafted_round_shaft(a: f64, zn: f64) -> f64 {
    let t = a.tan();
    let r_at = |h: f64| 30.0 - (h - zn) * t;
    let (cr, ch) = (r_at(17.0) + 5.0 / a.cos(), 17.0);
    let foot = v(cr - 5.0 * a.cos(), ch - 5.0 * a.sin());
    let line = |p: DVec2, q: DVec2| (q.y - p.y) * (p.x * p.x + p.x * q.x + q.x * q.x) / 6.0;
    let arc = |t0: f64, t1: f64| {
        let f = |u: f64| {
            let r = cr + 5.0 * u.cos();
            0.5 * r * r * 5.0 * u.cos()
        };
        let n = 2000;
        let h = (t1 - t0) / n as f64;
        let mut sum = f(t0) + f(t1);
        for k in 1..n {
            sum += f(t0 + h * k as f64) * if k % 2 == 1 { 4.0 } else { 2.0 };
        }
        sum * h / 3.0
    };
    let m = line(v(0.0, 0.0), v(65.0, 0.0))
        + line(v(65.0, 0.0), v(65.0, 12.0))
        + line(v(65.0, 12.0), v(cr, 12.0))
        + arc(-PI / 2.0, -PI + a)
        + line(foot, v(r_at(45.0), 45.0))
        + line(v(r_at(45.0), 45.0), v(0.0, 45.0));
    2.0 * PI * m
}

/// Opens Draft Angle, picks the neutral `neutral` (a face name or a
/// plane feature) and the hub, then OK.
fn draft_hub(s: &mut Session, shaft: FeatureId, neutral: Result<FaceName, FeatureId>) {
    s.click_empty();
    assert!(s.run("draft_angle"));
    s.set_field("f_draft_angle_angle", FieldValue::Angle(1f64.to_radians()));
    activate_box(s, "f_draft_angle_neutral");
    match neutral {
        Ok(face) => click(s, face),
        Err(plane) => s.click(plane, false),
    }
    click(s, side(shaft, 5));
    s.ok();
}

#[test]
fn the_hub_drafts_about_the_flange_top_and_the_round_follows() {
    let (mut s, shaft) = round_shaft();
    draft_hub(&mut s, shaft, Ok(side(shaft, 3)));
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    close(volume(&s), drafted_round_shaft(1f64.to_radians(), 12.0));
    assert_valid(&s);
}

#[test]
fn the_hub_drafts_about_its_top_and_the_xy_plane() {
    // Neutral = the hub top (z = 45): the hub is below it, so the default pull
    // is down and the hub narrows toward the flange; Reverse direction pulls
    // up, the hub narrowing toward its top.
    let (mut s, shaft) = round_shaft();
    let plain = volume(&s);
    draft_hub(&mut s, shaft, Ok(side(shaft, 6)));
    assert_eq!(s.error, None);
    let id = last(&s);
    assert!(volume(&s) < plain);
    s.activate(id);
    s.set_field("f_draft_angle_reverse", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.cx.build.error(id), None);
    close(volume(&s), drafted_round_shaft(1f64.to_radians(), 45.0));
    // Neutral = the xy plane (z = 0).
    let (mut s, shaft) = round_shaft();
    let xy = xy(&s);
    draft_hub(&mut s, shaft, Err(xy));
    assert_eq!(s.error, None);
    close(volume(&s), drafted_round_shaft(1f64.to_radians(), 0.0));
    assert_valid(&s);
}

/// A limiting element drafts the faces on one side of it only. The block's
/// sides drafted about the xy plane, limited by a plane 6 above it: above the
/// plane they lean in from where they would be without the limit (a step of 6
/// tan 5° at the plane), below it they stay straight; Reverse limit side drafts
/// the part below instead.
#[test]
fn a_limiting_plane_drafts_one_side_only() {
    let (mut s, block) = block();
    s.click_empty();
    assert!(s.run("ref_plane"));
    let xy = xy(&s);
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(6.0));
    s.ok();
    assert_eq!(s.error, None);
    let limit = last(&s);
    draft_block_sides(&mut s, block);
    activate_box(&mut s, "f_draft_angle_limit");
    assert_eq!(slot(&s, "f_draft_angle_limit"), (0, true));
    s.click(limit, false);
    assert_eq!(slot(&s, "f_draft_angle_limit").0, 1);
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    assert!(data(&s, id).limit.is_some());
    let t = 5f64.to_radians().tan();
    close(volume(&s), 800.0 * 6.0 + tapered(40.0, 20.0, t, 6.0, 10.0));
    assert_valid(&s);
    s.activate(id);
    s.set_field("f_draft_angle_limit_reverse", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.cx.build.error(id), None);
    close(volume(&s), tapered(40.0, 20.0, t, 0.0, 6.0) + 800.0 * 4.0);
    assert_valid(&s);
}

/// Two limiting elements: the sides lean in between them only.
#[test]
fn two_limiting_planes_draft_what_lies_between() {
    let (mut s, block) = block();
    let xy = xy(&s);
    let planes = [3.0, 8.0].map(|z| {
        s.click_empty();
        assert!(s.run("ref_plane"));
        s.click(xy, false);
        s.set_field("f_pl_offset", FieldValue::Length(z));
        s.ok();
        assert_eq!(s.error, None);
        last(&s)
    });
    draft_block_sides(&mut s, block);
    let rows = |s: &Session| -> Vec<&str> { s.dialog().unwrap().iter().map(|f| f.key).collect() };
    assert!(!rows(&s).contains(&"f_draft_angle_second_limit"));
    activate_box(&mut s, "f_draft_angle_limit");
    s.click(planes[0], false);
    activate_box(&mut s, "f_draft_angle_second_limit");
    s.click(planes[1], false);
    s.set_field("f_draft_angle_second_limit_reverse", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    assert_eq!(s.cx.build.error(id), None);
    let t = 5f64.to_radians().tan();
    close(volume(&s), 800.0 * 5.0 + tapered(40.0, 20.0, t, 3.0, 8.0));
    assert_valid(&s);
    let read = crate::doc::Document::from_json(&s.cx.doc.to_json()).expect("it reads");
    assert_eq!(read.state.features, s.cx.doc.state.features);
}

/// Draft both sides with an angle of its own below the parting.
#[test]
fn the_other_side_has_its_own_angle() {
    let (mut s, block, boss) = housing();
    s.click_empty();
    assert!(s.run("draft_angle"));
    activate_box(&mut s, "f_draft_angle_neutral");
    click(&mut s, face(block, Role::EndCap, 1));
    for e in 1..=4 {
        click(&mut s, side(block, e));
    }
    click(&mut s, side(boss, 1));
    s.set_field("f_draft_angle_both_sides", FieldValue::Bool(true));
    // The first angle until it is typed.
    assert_eq!(
        row(&s, "f_draft_angle_other_angle"),
        FieldValue::Angle(5f64.to_radians())
    );
    let other = 2f64.to_radians();
    s.set_field("f_draft_angle_other_angle", FieldValue::Angle(other));
    s.ok();
    assert_eq!(s.error, None);
    let below = tapered(40.0, 20.0, other.tan(), 0.0, 10.0);
    let above = cone(8.0, 5f64.to_radians().tan(), 0.0, 15.0);
    close(volume(&s), below + above);
    assert_valid(&s);
}

/// The four sides of the block are found, and those of a block made taller
/// afterwards too; what leans enough is left.
#[test]
fn all_walls_that_need_it_are_found_at_every_update() {
    let (mut s, block) = block();
    s.click_empty();
    assert!(s.run("draft_angle"));
    s.set_field("f_draft_angle_all_walls", FieldValue::Bool(true));
    click(&mut s, face(block, Role::StartCap, 1));
    assert_eq!(slot(&s, "f_draft_angle_faces").0, 4);
    let angle = 2f64.to_radians();
    s.set_field("f_draft_angle_angle", FieldValue::Angle(angle));
    s.ok();
    assert_eq!(s.error, None);
    let draft = last(&s);
    // The integral of (40 - 2 h t)(20 - 2 h t) over the height.
    let volume_of = |high: f64| {
        let t = angle.tan();
        800.0 * high - 60.0 * t * high.powi(2) + 4.0 * t * t * high.powi(3) / 3.0
    };
    assert!((volume(&s) - volume_of(10.0)).abs() < 1e-6 * 8000.0);
    s.activate(block);
    s.set_field("f_length", FieldValue::Length(15.0));
    s.ok();
    assert_eq!(s.cx.build.error(draft), None);
    assert!((volume(&s) - volume_of(15.0)).abs() < 1e-6 * 12000.0);
    // A second one finds nothing left to do.
    assert!(s.run("draft_angle"));
    s.set_field("f_draft_angle_all_walls", FieldValue::Bool(true));
    click(&mut s, face(block, Role::StartCap, 1));
    s.set_field("f_draft_angle_angle", FieldValue::Angle(angle));
    s.ok();
    assert_eq!(s.error, Some("err_draft_angle_none_needed"));
}
