// SPDX-License-Identifier: AGPL-3.0-or-later
//! Part Design solids, second round: Axis To Axis and Affinity, driven through
//! the session like a user on a realistic part
//! (docs/design/axis-to-axis-affinity.md).

use crate::command::FieldValue;
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::reference::{FramePart, FrameRef, Resolved};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};

const EPS: f64 = 1e-6;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn p3(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn same(a: DVec3, b: DVec3) -> bool {
    a.abs_diff_eq(b, EPS)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.iter().map(|f| f.id).max().unwrap()
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<SketchEntity> {
    let p = [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)];
    (0..4)
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect()
}

fn circle(x: f64, y: f64, r: f64) -> SketchEntity {
    SketchEntity::Circle {
        center: v(x, y),
        radius: r,
    }
}

/// A sketch on what `click` picks, holding `curves`.
fn sketch_with(
    s: &mut Session,
    click: impl FnOnce(&mut Session),
    curves: &[SketchEntity],
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    click(s);
    let id = s.cx.active_sketch.expect("the support was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    id
}

fn sketch_on(s: &mut Session, plane: &str, curves: &[SketchEntity]) -> FeatureId {
    let p = id_of(s, plane);
    sketch_with(s, |s| s.click(p, false), curves)
}

fn pad_by(s: &mut Session, length: f64) -> FeatureId {
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

fn ok(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None, "OK accepted");
    assert!(s.active_id().is_none(), "the dialog closed");
    last(s)
}

fn solid_of(s: &Session, feature: FeatureId) -> &kangal_kernel::brep::Solid {
    &s.cx.build.shape(feature).unwrap().solid
}

fn volume(s: &Session, feature: FeatureId) -> f64 {
    let solid = solid_of(s, feature);
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    crate::measure::solid_properties(solid).unwrap().volume
}

fn bounds(s: &Session, feature: FeatureId) -> (DVec3, DVec3) {
    crate::body::bounds(solid_of(s, feature)).unwrap()
}

fn face_names(s: &Session, feature: FeatureId) -> Vec<crate::naming::FaceName> {
    s.cx.build.shape(feature).unwrap().faces.clone()
}

/// A mounting flange: a 60 x 40 x 8 plate with a Ø20 boss 12 high on it
/// and a Ø10 bore through the boss and the plate. Returns the session,
/// the last feature (the bore) and the exact volume.
fn flange() -> (Session, FeatureId, f64) {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane", &rect(-30.0, -20.0, 30.0, 20.0));
    pad_by(&mut s, 8.0);
    sketch_on(&mut s, "xy plane", &[circle(0.0, 0.0, 10.0)]);
    pad_by(&mut s, 20.0);
    sketch_on(&mut s, "xy plane", &[circle(0.0, 0.0, 5.0)]);
    // The bore, reversed to cut up through the plate and the boss.
    assert!(s.run("pocket"));
    s.set_field("f_length", FieldValue::Length(30.0));
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let bore = last(&s);
    let pi = std::f64::consts::PI;
    let expected = 60.0 * 40.0 * 8.0 + pi * 100.0 * 12.0 - pi * 25.0 * 20.0;
    assert!(
        (volume(&s, bore) - expected).abs() < 1e-6 * expected,
        "{} {expected}",
        volume(&s, bore)
    );
    (s, bore, expected)
}

fn point_at(s: &mut Session, p: DVec3) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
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

/// An axis system at `origin` turned a quarter about z: X = +y, Y = -x.
fn turned_system(s: &mut Session, origin: DVec3) -> FeatureId {
    let o = point_at(s, origin);
    s.click_empty();
    assert!(s.run("axis_system"));
    activate_box(s, "f_as_origin");
    s.click(o, false);
    activate_box(s, "f_as_x");
    s.click_frame(FrameRef::origin(FramePart::Y), false);
    activate_box(s, "f_as_y");
    s.click_frame(FrameRef::origin(FramePart::X), false);
    s.set_field("f_as_y_reversed", FieldValue::Bool(true));
    let sys = ok(s);
    match s.cx.build.resolved(sys) {
        Some(Resolved::Frame { origin: o, x, y, z }) => {
            assert!(same(o, origin) && same(x, DVec3::Y) && same(y, -DVec3::X) && same(z, DVec3::Z))
        }
        other => panic!("not a frame: {other:?}"),
    }
    sys
}

// ---- Axis To Axis --------------------------------------------------------------

#[test]
fn axis_to_axis_moves_the_flange_onto_a_turned_axis_system_and_follows_it() {
    let (mut s, bore, expected) = flange();
    let names = face_names(&s, bore);
    let sys = turned_system(&mut s, p3(100.0, 0.0, 50.0));
    s.click_empty();
    assert!(s.run("part_axis_to_axis"));
    // The dialog opens with both boxes empty: no error, OK says what is
    // missing.
    assert!(
        s.prompt().contains("reference axis system"),
        "{}",
        s.prompt()
    );
    s.ok();
    assert!(s.active_id().is_some(), "OK refused while empty");
    // Reference: the part origin (its X arrow stands for the part axes);
    // the target box becomes active by itself.
    s.click_frame(FrameRef::origin(FramePart::X), false);
    assert!(s.prompt().contains("target axis system"), "{}", s.prompt());
    // A plane is no axis system: the box stays empty.
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    assert!(s.prompt().contains("target axis system"), "{}", s.prompt());
    s.click(sys, false);
    assert!(s.visible().preview.is_some(), "the moved body previews");
    let a2a = ok(&mut s);
    assert_eq!(s.cx.doc.feature(a2a).unwrap().name, "Axis To Axis.1");
    // The plate [-30, 30] x [-20, 20] x [0, 8] (boss to z = 20) turned a
    // quarter about z and moved to (100, 0, 50).
    let (lo, hi) = bounds(&s, a2a);
    assert!(
        same(lo, p3(80.0, -30.0, 50.0)) && same(hi, p3(120.0, 30.0, 70.0)),
        "{lo} {hi}"
    );
    assert!((volume(&s, a2a) - expected).abs() < 1e-6 * expected);
    assert_eq!(face_names(&s, a2a), names, "every face keeps its name");
    // The body follows the target: its origin point moves.
    let o = id_of(&s, "Point.1");
    s.activate(o);
    s.set_field("f_pt_z", FieldValue::Length(10.0));
    ok(&mut s);
    let (lo, _) = bounds(&s, a2a);
    assert!(same(lo, p3(80.0, -30.0, 10.0)), "{lo}");
    // Redefine: swap reference and target, the body goes the other way.
    s.activate(a2a);
    assert_eq!(s.field_text("f_transform_element"), "PartBody");
    activate_box(&mut s, "f_a2a_reference");
    s.click(sys, false);
    activate_box(&mut s, "f_a2a_target");
    s.click_frame(FrameRef::origin(FramePart::Z), false);
    ok(&mut s);
    let FeatureKind::AxisToAxis(data) = &s.cx.doc.feature(a2a).unwrap().kind else {
        panic!()
    };
    assert_eq!(data.reference, Reference::Plane(sys));
    assert_eq!(
        data.target,
        Reference::Frame(FrameRef::origin(FramePart::Z))
    );
    // Undo, redo, save and open.
    assert!(s.run("undo"));
    let (lo, _) = bounds(&s, a2a);
    assert!(same(lo, p3(80.0, -30.0, 10.0)), "{lo}");
    assert!(s.run("redo"));
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(t.cx.build.errors.is_empty(), "{:?}", t.cx.build.errors);
    assert_eq!(bounds(&t, a2a), bounds(&s, a2a));
}

#[test]
fn the_target_axis_system_lists_axis_to_axis_among_its_users() {
    let (mut s, _, _) = flange();
    let sys = turned_system(&mut s, p3(0.0, 0.0, 30.0));
    s.click_empty();
    assert!(s.run("part_axis_to_axis"));
    s.click_frame(FrameRef::origin(FramePart::Origin), false);
    s.click_frame(FrameRef::of(sys, FramePart::Xy), false);
    let a2a = ok(&mut s);
    assert!(s.cx.doc.users_of(sys).contains(&a2a));
}

// ---- Affinity --------------------------------------------------------------------

fn affinity(s: &mut Session, ratios: [f64; 3]) {
    s.click_empty();
    assert!(s.run("part_affinity"));
    for (key, r) in ["f_aff_x", "f_aff_y", "f_aff_z"].into_iter().zip(ratios) {
        s.set_field(key, FieldValue::Number(r));
    }
}

#[test]
fn affinity_with_equal_x_and_y_keeps_the_boss_and_bore_round() {
    let (mut s, bore, expected) = flange();
    let names = face_names(&s, bore);
    // Empty origin, plane and axis: the part's own axes.
    affinity(&mut s, [1.5, 1.5, 0.5]);
    assert!(s.prompt().contains("ratios"), "{}", s.prompt());
    let aff = ok(&mut s);
    assert_eq!(s.cx.doc.feature(aff).unwrap().name, "Affinity.1");
    let (lo, hi) = bounds(&s, aff);
    assert!(
        same(lo, p3(-45.0, -30.0, 0.0)) && same(hi, p3(45.0, 30.0, 10.0)),
        "{lo} {hi}"
    );
    let k = 1.5 * 1.5 * 0.5;
    assert!((volume(&s, aff) - expected * k).abs() < 1e-6 * expected);
    assert_eq!(face_names(&s, aff), names);
    // The ratios are parameters.
    s.activate(aff);
    s.set_field("f_aff_z", FieldValue::Number(2.0));
    ok(&mut s);
    assert!((volume(&s, aff) - expected * 4.5).abs() < 1e-6 * expected);
    // Save and open.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!((volume(&t, aff) - expected * 4.5).abs() < 1e-6 * expected);
}

#[test]
fn affinity_across_the_bore_is_refused_with_the_face_named_and_a_turned_frame_works() {
    let (mut s, _, _) = flange();
    affinity(&mut s, [2.0, 1.0, 1.0]);
    s.ok();
    assert!(s.active_id().is_some(), "OK refused");
    let note = s.field_text("f_transform_state");
    assert!(
        note.contains("cannot hold") && note.contains("Pad.2"),
        "{note}"
    );
    // A ratio of 0 is refused with its reason.
    s.set_field("f_aff_x", FieldValue::Number(0.0));
    assert!(s.field_text("f_transform_state").contains("above 0"));
    s.cancel();
    // A plain plate with a slot: stretched along a turned X axis (the
    // plate's diagonal is not needed: X along the part's Y).
    let mut t = Session::new();
    sketch_on(&mut t, "xy plane", &rect(0.0, 0.0, 40.0, 20.0));
    let plate = pad_by(&mut t, 10.0);
    sketch_on(&mut t, "xy plane", &rect(10.0, 5.0, 30.0, 15.0));
    // The slot, reversed to cut up through the plate (a pocket goes
    // against the sketch normal: from the xy plane, away from the plate).
    assert!(t.run("pocket"));
    t.set_field("f_length", FieldValue::Length(30.0));
    t.set_field("f_reversed", FieldValue::Bool(true));
    let slot = ok(&mut t);
    assert!((volume(&t, slot) - 6000.0).abs() < 1e-6 * 6000.0);
    let o = point_at(&mut t, p3(0.0, 20.0, 0.0));
    affinity(&mut t, [3.0, 1.0, 1.0]);
    t.click(o, false);
    // The plane box is next: the part's xy plane.
    let xy = id_of(&t, "xy plane");
    t.click(xy, false);
    // The X axis: the part's Y arrow.
    t.click_frame(FrameRef::origin(FramePart::Y), false);
    let aff = ok(&mut t);
    // Along y about y = 20, ratio 3: y in [0, 20] goes to [-40, 20].
    let (lo, hi) = bounds(&t, aff);
    assert!(
        same(lo, p3(0.0, -40.0, 0.0)) && same(hi, p3(40.0, 20.0, 10.0)),
        "{lo} {hi}"
    );
    let v = volume(&t, aff);
    assert!((v - 18000.0).abs() < 1e-6 * 18000.0, "{v}");
    let _ = plate;
    let FeatureKind::Affinity(data) = &t.cx.doc.feature(aff).unwrap().kind else {
        panic!()
    };
    assert_eq!(data.plane, Some(Reference::Plane(xy)));
    assert_eq!(
        data.axis,
        Some(Reference::Frame(FrameRef::origin(FramePart::Y)))
    );
}

// ---- Drafted Filleted Pad / Pocket ------------------------------------------

/// A 100 x 80 plate 10 thick under the xy plane (z from -10 to 0), so
/// sketches on the xy plane stand on its top face.
fn base_plate() -> Session {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane", &rect(-50.0, -40.0, 50.0, 40.0));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    s
}

/// The volume of a W x D rectangle extruded H with its walls drafted
/// inward by `angle` from the full section.
fn frustum(w: f64, d: f64, h: f64, angle: f64) -> f64 {
    let t = angle.tan();
    w * d * h - (w + d) * t * h * h + 4.0 / 3.0 * t * t * h * h * h
}

fn feature_names(s: &Session) -> Vec<String> {
    s.cx.doc
        .state
        .features
        .iter()
        .map(|f| f.name.clone())
        .collect()
}

fn drafted(s: &mut Session, command: &str, length: f64, radii: [f64; 3]) {
    s.click_empty();
    assert!(s.run(command));
    let sketch =
        s.cx.doc
            .state
            .features
            .iter()
            .rev()
            .find(|f| matches!(f.kind, FeatureKind::Sketch(_)))
            .unwrap()
            .id;
    s.click(sketch, false);
    s.set_field("f_length", FieldValue::Length(length));
    s.set_field("f_dfp_angle", FieldValue::Angle(5f64.to_radians()));
    for (key, r) in ["f_dfp_lateral", "f_dfp_first_radius", "f_dfp_second_radius"]
        .into_iter()
        .zip(radii)
    {
        s.set_field(key, FieldValue::Length(r));
    }
}

#[test]
fn drafted_filleted_pad_makes_a_tapered_rounded_boss_in_one_undo_step() {
    let mut s = base_plate();
    let plate = last(&s);
    let plate_volume = volume(&s, plate);
    sketch_on(&mut s, "xy plane", &rect(-20.0, -15.0, 20.0, 15.0));
    // The dialog opens with the Profile box waiting; OK without a profile
    // is refused, nothing is added.
    s.click_empty();
    assert!(s.run("pad_drafted_filleted"));
    let before = feature_names(&s);
    s.ok();
    assert!(s.active_id().is_some(), "OK refused without a profile");
    s.cancel();
    assert_eq!(feature_names(&s), before);
    // No radii first: the exact frustum on the plate.
    drafted(&mut s, "pad_drafted_filleted", 15.0, [0.0; 3]);
    assert!(s.visible().preview.is_some(), "the pad previews");
    let pad = ok(&mut s);
    let names = feature_names(&s);
    assert!(
        names.ends_with(&["Pad.2".to_string(), "Draft.1".to_string()]),
        "{names:?}"
    );
    let boss = volume(&s, pad) - plate_volume;
    let exact = frustum(40.0, 30.0, 15.0, 5f64.to_radians());
    assert!((boss - exact).abs() < 1e-6 * exact, "{boss} {exact}");
    let (_, hi) = bounds(&s, pad);
    assert!((hi.z - 15.0).abs() < EPS, "{hi}");
    // One undo takes the pad and its draft away together.
    assert!(s.run("undo"));
    assert_eq!(feature_names(&s), before);
    // Now with lateral and top radii of 2 (no round at the foot, a closed
    // concave loop the kernel refuses, fillet-corners.md section 5).
    drafted(&mut s, "pad_drafted_filleted", 15.0, [2.0, 2.0, 0.0]);
    ok(&mut s);
    let pad = id_of(&s, "Pad.2");
    // Equal radii make one fillet, so the corners blend.
    let names = feature_names(&s);
    let tail: Vec<&str> = names[names.len() - 3..]
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(tail, ["Pad.2", "Draft.1", "EdgeFillet.1"]);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let fillets: Vec<f64> =
        s.cx.doc
            .state
            .features
            .iter()
            .filter_map(|f| match &f.kind {
                FeatureKind::EdgeFillet(e) => Some(e.radius),
                _ => None,
            })
            .collect();
    assert_eq!(fillets, [2.0]);
    let last_fillet = last(&s);
    let rounded = volume(&s, last_fillet) - plate_volume;
    // The rounds take a little off the frustum.
    assert!(
        rounded < exact - 1.0 && rounded > 0.95 * exact,
        "{rounded} {exact}"
    );
    // Each made feature is an ordinary one: the pad redefines alone.
    s.activate(pad);
    assert_eq!(s.active_id(), Some("pad"));
    s.set_field("f_length", FieldValue::Length(18.0));
    ok(&mut s);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let (_, hi) = bounds(&s, last_fillet);
    assert!((hi.z - 18.0).abs() < EPS, "{hi}");
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(t.cx.build.errors.is_empty(), "{:?}", t.cx.build.errors);
}

#[test]
fn drafted_filleted_pocket_tapers_toward_its_floor_and_a_failing_round_adds_nothing() {
    let mut s = base_plate();
    let plate = last(&s);
    let plate_volume = volume(&s, plate);
    sketch_on(&mut s, "xy plane", &rect(-30.0, -20.0, 30.0, 20.0));
    drafted(&mut s, "pocket_drafted_filleted", 6.0, [0.0; 3]);
    ok(&mut s);
    let names = feature_names(&s);
    assert!(
        names.ends_with(&["Pocket.1".to_string(), "Draft.1".to_string()]),
        "{names:?}"
    );
    let removed = plate_volume - volume(&s, last(&s));
    let exact = frustum(60.0, 40.0, 6.0, 5f64.to_radians());
    assert!((removed - exact).abs() < 1e-6 * exact, "{removed} {exact}");
    assert!(s.run("undo"));
    // A floor radius larger than the pocket is deep cannot be made: the
    // dialog stays open, names the failure, and the tree is unchanged.
    let before = feature_names(&s);
    drafted(&mut s, "pocket_drafted_filleted", 6.0, [2.0, 40.0, 1.0]);
    s.ok();
    assert!(s.active_id().is_some(), "OK refused");
    assert!(s.error.is_some());
    assert_eq!(feature_names(&s), before);
    // Smaller radii work: walls and floor 2, no round at the rim.
    s.set_field("f_dfp_first_radius", FieldValue::Length(2.0));
    s.set_field("f_dfp_second_radius", FieldValue::Length(0.0));
    ok(&mut s);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let removed = plate_volume - volume(&s, last(&s));
    assert!((removed - exact).abs() < 0.05 * exact, "{removed} {exact}");
}

// ---- A saved part --------------------------------------------------------------

/// The sample opens with its transformations built.
#[test]
fn the_sample_keeps_axis_to_axis_and_affinity() {
    let text = include_str!("../../../kangal-core/tests/samples/affinity.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    assert_eq!(s.cx.build.errors, vec![]);
    let aff = id_of(&s, "Affinity.1");
    assert!(matches!(
        s.cx.doc.feature(id_of(&s, "Axis To Axis.1")).unwrap().kind,
        FeatureKind::AxisToAxis(_)
    ));
    assert_eq!(domain_lengths(&s, id_of(&s, "MultiPad.1")).len(), 2);
    // The lugs reach x = -41 and 42 before the quarter turn, which puts
    // them along y; the affinity takes x and y by 1.5, z by 0.5.
    let (lo, hi) = bounds(&s, aff);
    assert!(
        same(lo, p3(120.0, -61.5, 25.0)) && same(hi, p3(180.0, 63.0, 35.0)),
        "{lo} {hi}"
    );
}

// ---- Multi-Pad / Multi-Pocket -------------------------------------------

fn field_of(s: &Session, key: &str) -> Option<FieldValue> {
    s.dialog()?
        .into_iter()
        .find(|f| f.key == key)
        .map(|f| f.value)
}

/// The lengths of a Multi-Pad's regions by their cap element.
fn domain_lengths(s: &Session, feature: FeatureId) -> Vec<(crate::sketch::ElementId, f64, f64)> {
    match &s.cx.doc.feature(feature).unwrap().kind {
        FeatureKind::Pad(e) | FeatureKind::Pocket(e) => e
            .domains
            .iter()
            .map(|d| (d.region, d.first, d.second))
            .collect(),
        _ => panic!("no extrusion"),
    }
}

#[test]
fn multi_pad_extrudes_a_plate_an_island_and_a_lug_to_their_own_heights() {
    let mut s = Session::new();
    // A plate 80 x 50 with a Ø20 hole, a Ø10 island in the hole, and a
    // separate 20 x 20 lug beside the plate: three domains.
    let mut curves = rect(-40.0, -25.0, 40.0, 25.0);
    curves.push(circle(-15.0, 0.0, 10.0));
    curves.push(circle(-15.0, 0.0, 5.0));
    curves.extend(rect(50.0, -10.0, 70.0, 10.0));
    let sketch = sketch_on(&mut s, "xy plane", &curves);
    let ids: Vec<_> =
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .elements
            .iter()
            .map(|e| e.id)
            .collect();
    let (plate, island, lug) = (ids[0], ids[5], ids[6]);
    // Selection first: the sketch stays selected after Finish Sketch.
    assert!(s.run("multi_pad"));
    assert_eq!(field_of(&s, "f_mp_count"), Some(FieldValue::Count(3)));
    let lengths = [10.0, 25.0, 5.0];
    for (i, l) in lengths.into_iter().enumerate() {
        s.set_field(
            "f_mp_domain",
            FieldValue::Choice {
                options: &[],
                selected: i,
            },
        );
        s.set_field("f_length", FieldValue::Length(l));
    }
    assert!(s.visible().preview.is_some());
    let mp = ok(&mut s);
    assert_eq!(s.cx.doc.feature(mp).unwrap().name, "MultiPad.1");
    let domains = domain_lengths(&s, mp);
    assert_eq!(domains.len(), 3);
    let first_of = |region| domains.iter().find(|d| d.0 == region).unwrap().1;
    let pi = std::f64::consts::PI;
    let expected = (80.0 * 50.0 - pi * 100.0) * first_of(plate)
        + pi * 25.0 * first_of(island)
        + 400.0 * first_of(lug);
    assert!(
        (volume(&s, mp) - expected).abs() < 1e-6 * expected,
        "{} {expected}",
        volume(&s, mp)
    );
    let mut sorted: Vec<f64> = domains.iter().map(|d| d.1).collect();
    sorted.sort_by(f64::total_cmp);
    assert_eq!(sorted, [5.0, 10.0, 25.0]);
    let (_, hi) = bounds(&s, mp);
    assert!((hi.z - 25.0).abs() < EPS);
    // Definition opens the Multi-Pad dialog again, the list in the same
    // order: the plate 10, the island 15 with 3 below the sketch, the lug 5.
    s.activate(mp);
    assert_eq!(s.active_id(), Some("multi_pad"));
    for (region, first, second) in [(plate, 10.0, 0.0), (island, 15.0, 3.0), (lug, 5.0, 0.0)] {
        let at = domains.iter().position(|d| d.0 == region).unwrap();
        s.set_field(
            "f_mp_domain",
            FieldValue::Choice {
                options: &[],
                selected: at,
            },
        );
        assert_eq!(
            field_of(&s, "f_length"),
            Some(FieldValue::Length(first_of(region)))
        );
        s.set_field("f_length", FieldValue::Length(first));
        s.set_field("f_length2", FieldValue::Length(second));
    }
    ok(&mut s);
    let (lo, hi) = bounds(&s, mp);
    assert!(
        (hi.z - 15.0).abs() < EPS && (lo.z + 3.0).abs() < EPS,
        "{lo} {hi}"
    );
    // Save and open keep the domains.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(t.cx.build.errors.is_empty(), "{:?}", t.cx.build.errors);
    assert_eq!(domain_lengths(&t, mp), domain_lengths(&s, mp));
}

#[test]
fn multi_pocket_cuts_two_pockets_of_different_depths_into_a_block() {
    let mut s = base_plate();
    let plate = last(&s);
    let before = volume(&s, plate);
    let mut curves = rect(-40.0, -30.0, -10.0, 30.0);
    curves.push(circle(25.0, 0.0, 12.0));
    let sketch = sketch_on(&mut s, "xy plane", &curves);
    let pocket_rect = s.cx.doc.sketch(sketch).unwrap().elements[0].id;
    s.click_empty();
    assert!(s.run("multi_pocket"));
    // Empty profile: no error, OK says what is missing.
    s.ok();
    assert!(s.active_id().is_some());
    s.click(sketch, false);
    assert_eq!(field_of(&s, "f_mp_count"), Some(FieldValue::Count(2)));
    for (i, l) in [4.0, 8.0].into_iter().enumerate() {
        s.set_field(
            "f_mp_domain",
            FieldValue::Choice {
                options: &[],
                selected: i,
            },
        );
        s.set_field("f_length", FieldValue::Length(l));
    }
    let mp = ok(&mut s);
    assert_eq!(s.cx.doc.feature(mp).unwrap().name, "MultiPocket.1");
    let domains = domain_lengths(&s, mp);
    let depth_rect = domains.iter().find(|d| d.0 == pocket_rect).unwrap().1;
    let depth_disk = 12.0 - depth_rect;
    let removed = before - volume(&s, mp);
    let expected = 30.0 * 60.0 * depth_rect + std::f64::consts::PI * 144.0 * depth_disk;
    assert!(
        (removed - expected).abs() < 1e-6 * expected,
        "{removed} {expected}"
    );
}

/// The top face of a block with a bore as the profile: one domain, the bore
/// stays open.
#[test]
fn multi_pad_takes_a_face_as_its_profile() {
    let mut s = Session::new();
    let mut curves = rect(0.0, 0.0, 40.0, 30.0);
    curves.push(circle(20.0, 15.0, 5.0));
    sketch_on(&mut s, "xy plane", &curves);
    let block = pad_by(&mut s, 10.0);
    let area = 40.0 * 30.0 - std::f64::consts::PI * 25.0;
    s.click_empty();
    assert!(s.run("multi_pad"));
    let top = top_face(&s, block, 10.0);
    s.click_sub(block, top, false);
    assert_eq!(field_of(&s, "f_mp_count"), Some(FieldValue::Count(1)));
    s.set_field("f_length", FieldValue::Length(4.0));
    ok(&mut s);
    assert!((volume(&s, block) - area * 14.0).abs() < 1e-6 * area);
}

/// A whole face with drafted walls: a frustum on the block. The walls cannot
/// keep their size at its end.
#[test]
fn drafted_filleted_pad_starts_on_a_face() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane", &rect(0.0, 0.0, 40.0, 30.0));
    let block = pad_by(&mut s, 10.0);
    s.click_empty();
    assert!(s.run("pad_drafted_filleted"));
    let top = top_face(&s, block, 10.0);
    s.click_sub(block, top, false);
    s.set_field("f_length", FieldValue::Length(12.0));
    let neutral = |selected| FieldValue::Choice {
        options: &[],
        selected,
    };
    s.set_field("f_dfp_neutral", neutral(0));
    s.ok();
    assert_eq!(s.error, Some("err_dfp_face_neutral"));
    s.set_field("f_dfp_neutral", neutral(1));
    for radius in ["f_dfp_lateral", "f_dfp_first_radius", "f_dfp_second_radius"] {
        s.set_field(radius, FieldValue::Length(0.0));
    }
    s.ok();
    assert_eq!(s.error, None);
    let expected = 12000.0 + frustum(40.0, 30.0, 12.0, 5f64.to_radians());
    assert!((volume(&s, block) - expected).abs() < 1e-6 * expected);
}

/// The planar face of `feature` at height `z` that looks up.
fn top_face(s: &Session, feature: FeatureId, z: f64) -> crate::naming::SubRef {
    let up = |f: &kangal_kernel::brep::Face| {
        let plane = f.plane();
        plane.is_some_and(|p| p.normal().z > 0.9 && (p.origin.z - z).abs() < 1e-9)
    };
    let faces = &solid_of(s, feature).faces;
    crate::naming::SubRef::Face(faces.iter().position(up).expect("a face up there"))
}
