// SPDX-License-Identifier: AGPL-3.0-or-later
//! Defeaturing and more sketch-based features: realistic parts built step by
//! step through the session like a user, with picks by points in the view. A
//! cast housing loses its bosses and their root fillets to Remove Face and gets
//! them back; a bracket's top is replaced by an extruded surface; a pocket cuts
//! a block in two and Remove Lump drops one piece; an imported dead solid is
//! defeatured.

#[path = "support/parts.rs"]
mod parts;

use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureKind;
use kangal_core::session::Session;
use parts::*;

kangal_commands::install_for_tests!();

fn errors_none(s: &Session) {
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(s));
}

/// The cast housing: a plate 80 x 50 x 12 with two round bosses (radius 8,
/// tops at z = 22) whose roots are filleted with radius 2. Returns the
/// session, the body and the plate's volume.
fn housing() -> (Session, kangal_core::doc::FeatureId, f64) {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(80.0, 50.0));
    let sk = exit(&mut s);
    pad(&mut s, sk, 12.0);
    let body = s.cx.build.shapes[0].feature;
    let plate = volume(&s, body);
    sketch_on(&mut s, "xy plane");
    circle(&mut s, v2(20.0, 25.0), 8.0);
    circle(&mut s, v2(60.0, 25.0), 8.0);
    let sk = exit(&mut s);
    pad(&mut s, sk, 22.0);
    // Picked at the back of each root circle, away from the seam at +x.
    fillet(&mut s, &[v3(20.0, 33.0, 12.0), v3(60.0, 33.0, 12.0)], 2.0)
        .expect("the boss roots fillet");
    errors_none(&s);
    (s, body, plate)
}

/// A point on the root fillet of the boss at x = `cx`, toward +y (off the
/// seam): the fillet's circle of centres runs at radius 10, height 14.
fn on_fillet(cx: f64) -> kangal_core::DVec3 {
    let a = std::f64::consts::FRAC_PI_4;
    v3(cx, 25.0 + 10.0 - 2.0 * a.cos(), 14.0 - 2.0 * a.sin())
}

/// Remove Face with the faces through `pts`; `keep` into the second box.
fn remove_face(s: &mut Session, pts: &[kangal_core::DVec3]) -> Result<(), String> {
    s.click_empty();
    run(s, "remove_face");
    for p in pts {
        click_face(s, *p, false);
    }
    try_ok(s)
}

#[test]
fn a_cast_housing_loses_its_bosses_and_gets_them_back() {
    let (mut s, body, plate) = housing();
    let full = volume(&s, body);
    assert!(full > plate + 2.0 * 64.0 * std::f64::consts::PI * 10.0);
    // Both bosses with their fillets: side, top, fillet of each.
    let mut pts = Vec::new();
    for cx in [20.0, 60.0] {
        pts.extend([v3(cx, 33.0, 18.0), v3(cx, 25.0, 22.0), on_fillet(cx)]);
    }
    remove_face(&mut s, &pts).expect("Remove Face takes both bosses");
    errors_none(&s);
    let rf = last(&s);
    assert!(matches!(
        s.cx.doc.feature(rf).map(|f| &f.kind),
        Some(FeatureKind::RemoveFace(_))
    ));
    assert_valid(&s, body);
    assert_volume(&s, body, plate, 1e-9);
    assert_eq!(counts(solid(&s, body)).0, 6, "the plate's six faces");

    // Undo / redo; save and open again.
    assert!(s.run("undo"));
    assert_volume(&s, body, full, 1e-9);
    assert!(s.run("redo"));
    assert_volume(&s, body, plate, 1e-9);
    let t = reopen(&s);
    errors_none(&t);
    assert_volume(&t, body, plate, 1e-9);

    // One boss only, the other kept: undo and remove the first boss's
    // three faces. (While a Remove Face is redefined the view shows its
    // result, so removed faces cannot be picked again there.)
    assert!(s.run("undo"));
    remove_face(&mut s, &pts[..3]).expect("Remove Face of one boss");
    errors_none(&s);
    assert_valid(&s, body);
    let one = volume(&s, body);
    assert!(
        rel_close(one - plate, (full - plate) / 2.0, 1e-9),
        "{one} vs {}",
        plate + (full - plate) / 2.0
    );

    // A taller boss upstream: the removed boss stays removed, the kept one
    // grows (the names hold through the edit).
    let pad2 =
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| matches!(f.kind, FeatureKind::Pad(_)))
            .nth(1)
            .unwrap()
            .id;
    s.activate(pad2);
    length(&mut s, "f_length", 30.0);
    ok(&mut s, "taller bosses");
    errors_none(&s);
    assert_volume(&s, body, one + 64.0 * std::f64::consts::PI * 8.0, 1e-9);
}

#[test]
fn remove_face_keeps_what_the_keep_box_holds_and_refuses_in_words() {
    let (mut s, body, _plate) = housing();
    let before = volume(&s, body);
    // The side alone: the top cannot close the hole it leaves (refused,
    // as recorded in pd1_remove_face_boss_side).
    assert!(remove_face(&mut s, &[v3(20.0, 33.0, 18.0)]).is_err());
    s.cancel();
    errors_none(&s);
    assert_volume(&s, body, before, 1e-12);
    // The fillet of the first boss only, its top kept: the fillet goes,
    // the boss stays.
    s.click_empty();
    run(&mut s, "remove_face");
    click_face(&mut s, on_fillet(20.0), false);
    activate_box(&mut s, "f_remove_face_keep");
    click_face(&mut s, v3(20.0, 25.0, 22.0), false);
    ok(&mut s, "Remove Face of one fillet");
    errors_none(&s);
    assert_valid(&s, body);
    let fillet_only = before - volume(&s, body);
    assert!(fillet_only > 0.0 && fillet_only < 2.0 * std::f64::consts::PI * 10.0 * 4.0);
}

#[test]
fn a_bracket_top_follows_a_gsd_surface() {
    let mut s = Session::new();
    // An L bracket: foot 60 x 40 x 10, upright 10 x 40 x 40 at x 0..10.
    sketch_on(&mut s, "zx plane");
    let plane = plane(&s);
    let pts: Vec<_> = [
        v3(0.0, 0.0, 0.0),
        v3(60.0, 0.0, 0.0),
        v3(60.0, 0.0, 10.0),
        v3(10.0, 0.0, 10.0),
        v3(10.0, 0.0, 40.0),
        v3(0.0, 0.0, 40.0),
    ]
    .iter()
    .map(|p| plane.project(*p))
    .collect();
    polygon(&mut s, &pts);
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    length(&mut s, "f_length", 40.0);
    flag(&mut s, "f_reversed", plane.normal().y < 0.0);
    ok(&mut s, "bracket");
    let body = s.cx.build.shapes[0].feature;
    errors_none(&s);
    let before = volume(&s, body);
    assert!(rel_close(
        before,
        60.0 * 40.0 * 10.0 + 10.0 * 40.0 * 30.0,
        1e-9
    ));
    // A sloped surface over the foot: a line from (10, 25) to (60, 15) in
    // the zx plane, extruded across the bracket.
    sketch_on(&mut s, "zx plane");
    let a = plane.project(v3(5.0, 0.0, 25.0));
    let b = plane.project(v3(65.0, 0.0, 13.0));
    line(&mut s, a, b);
    let sk = exit(&mut s);
    s.click_empty();
    s.click(sk, false);
    run(&mut s, "gsd_extrude");
    length(&mut s, "f_gsd_limit1", 50.0);
    length(&mut s, "f_gsd_limit2", 50.0);
    ok(&mut s, "surface");
    let surface = last(&s);
    // Replace Face: the foot's top runs up to the surface.
    s.click_empty();
    run(&mut s, "replace_face");
    s.click(surface, false);
    click_face(&mut s, v3(35.0, 20.0, 10.0), false);
    ok(&mut s, "Replace Face");
    errors_none(&s);
    assert_valid(&s, body);
    // Over x 10..60 the top rises from 23 to 13 (the line z = 26 - x/5).
    let z = |x: f64| 26.0 - x / 5.0;
    let added = 40.0 * 50.0 * ((z(10.0) + z(60.0)) / 2.0 - 10.0);
    assert_volume(&s, body, before + added, 1e-9);
    // Save, open; undo takes it back.
    let t = reopen(&s);
    errors_none(&t);
    assert_volume(&t, body, before + added, 1e-9);
    assert!(s.run("undo"));
    assert_volume(&s, body, before, 1e-12);
}

#[test]
fn a_two_body_part_keeps_one_lump() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(60.0, 20.0));
    let sk = exit(&mut s);
    pad(&mut s, sk, 10.0);
    let body = s.cx.build.shapes[0].feature;
    // A slot across the top, wider than the block, through it all.
    sketch_on_face(&mut s, v3(10.0, 10.0, 10.0));
    let (a, b) = (at(&s, v3(20.0, -5.0, 10.0)), at(&s, v3(30.0, 25.0, 10.0)));
    rectangle(&mut s, a, b);
    let sk = exit(&mut s);
    pocket_through(&mut s, sk);
    errors_none(&s);
    assert_volume(&s, body, 50.0 * 20.0 * 10.0, 1e-9);
    // The right piece (x 30..60) goes.
    s.click_empty();
    run(&mut s, "remove_lump");
    click_face(&mut s, v3(45.0, 10.0, 10.0), false);
    ok(&mut s, "Remove Lump");
    errors_none(&s);
    assert_valid(&s, body);
    assert_volume(&s, body, 20.0 * 20.0 * 10.0, 1e-9);
    // Undone, then the right piece kept instead: every other lump goes.
    assert!(s.run("undo"));
    s.click_empty();
    run(&mut s, "remove_lump");
    activate_box(&mut s, "f_remove_lump_keep");
    click_face(&mut s, v3(45.0, 10.0, 10.0), false);
    ok(&mut s, "Remove Lump keeping one");
    errors_none(&s);
    assert_volume(&s, body, 30.0 * 20.0 * 10.0, 1e-9);
    let t = reopen(&s);
    errors_none(&t);
    assert_volume(&t, body, 30.0 * 20.0 * 10.0, 1e-9);
}

#[test]
fn an_imported_dead_solid_loses_a_boss_to_remove_face() {
    use kangal_core::kernel::geom::Frame;
    use kangal_core::DVec3;
    let block = kangal_core::kernel::primitive::make_box(&Frame::WORLD, 60.0, 40.0, 10.0).unwrap();
    let pin = kangal_core::kernel::primitive::make_cylinder(
        &Frame::new(DVec3::new(30.0, 20.0, 10.0), DVec3::Z, DVec3::X).unwrap(),
        6.0,
        15.0,
    )
    .unwrap();
    let cast = match kangal_core::kernel::boolean::unite(&block, &pin).unwrap() {
        kangal_core::kernel::boolean::BooleanResult::Solid { solid, .. } => solid,
        _ => unreachable!(),
    };
    let bytes = kangal_core::export::iges::write(
        &[("Cast".into(), cast)],
        kangal_core::export::iges::Style::Trimmed,
        "cast.igs",
        1e-3,
    )
    .unwrap();
    let mut s = Session::new();
    assert!(s.import_file("cast.igs", &bytes));
    errors_none(&s);
    let body = s.cx.build.shapes[0].feature;
    remove_face(&mut s, &[v3(30.0, 26.0, 18.0), v3(30.0, 20.0, 25.0)])
        .expect("the pin of a dead solid is removed");
    errors_none(&s);
    assert_valid(&s, body);
    assert_volume(&s, body, 60.0 * 40.0 * 10.0, 1e-6);
    let t = reopen(&s);
    errors_none(&t);
    assert_volume(&t, body, 60.0 * 40.0 * 10.0, 1e-6);
}

/// A reference line from the origin along `d`, through two points.
fn line_along(s: &mut Session, d: kangal_core::DVec3) -> kangal_core::doc::FeatureId {
    let mut points = Vec::new();
    for p in [v3(0.0, 0.0, 0.0), d] {
        s.click_empty();
        run(s, "ref_point");
        length(s, "f_pt_x", p.x);
        length(s, "f_pt_y", p.y);
        length(s, "f_pt_z", p.z);
        ok(s, "point");
        points.push(last(s));
    }
    s.click_empty();
    run(s, "ref_line");
    for p in points {
        s.click(p, false);
    }
    ok(s, "line");
    last(s)
}

#[test]
fn an_oblique_boss_and_an_oblique_hole_along_a_line() {
    use std::f64::consts::{FRAC_1_SQRT_2, PI};
    let mut s = Session::new();
    // A base plate 60 x 40 x 10.
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(60.0, 40.0));
    let sk = exit(&mut s);
    pad(&mut s, sk, 10.0);
    let body = s.cx.build.shapes[0].feature;
    let line = line_along(&mut s, v3(1.0, 0.0, 1.0));
    // A round boss on the top, leaning 45 degrees along the line: 20 long
    // along it, so 20 cos 45 high.
    let top = sketch_on_face(&mut s, v3(20.0, 20.0, 10.0));
    let _ = top;
    let c = at(&s, v3(20.0, 20.0, 10.0));
    circle(&mut s, c, 6.0);
    let sk = exit(&mut s);
    start_on(&mut s, "pad", sk);
    length(&mut s, "f_length", 20.0);
    activate_box(&mut s, "f_direction");
    s.click(line, false);
    ok(&mut s, "oblique boss");
    errors_none(&s);
    assert_valid(&s, body);
    let boss = 36.0 * PI * 20.0 * FRAC_1_SQRT_2;
    assert_volume(&s, body, 24000.0 + boss, 1e-9);
    // An oblique rectangular pocket through the plate's far end, 8 deep
    // along the line (the reference case k3_pad_oblique_direction
    // has the same shape as a pad).
    sketch_on_face(&mut s, v3(50.0, 20.0, 10.0));
    let (a, b) = (at(&s, v3(40.0, 10.0, 10.0)), at(&s, v3(50.0, 30.0, 10.0)));
    rectangle(&mut s, a, b);
    let sk = exit(&mut s);
    start_on(&mut s, "pocket", sk);
    length(&mut s, "f_length", 8.0);
    activate_box(&mut s, "f_direction");
    s.click(line, false);
    ok(&mut s, "oblique pocket");
    errors_none(&s);
    assert_valid(&s, body);
    let pocket = 200.0 * 8.0 * FRAC_1_SQRT_2;
    assert_volume(&s, body, 24000.0 + boss - pocket, 1e-9);
    // Up to next goes along the direction too: through the plate.
    let pocket_id = last(&s);
    s.activate(pocket_id);
    choose(&mut s, "f_type", "lt_up_to_next");
    ok(&mut s, "oblique pocket up to next");
    assert_volume(&s, body, 24000.0 + boss - 2000.0, 1e-9);
    s.activate(pocket_id);
    choose(&mut s, "f_type", "lt_dimension");
    length(&mut s, "f_length", 8.0);
    ok(&mut s, "oblique pocket again");
    // Save, open; undo; the direction emptied again is the normal.
    let t = reopen(&s);
    errors_none(&t);
    assert_volume(&t, body, 24000.0 + boss - pocket, 1e-9);
    s.activate(pocket_id);
    s.set_field(
        "f_direction",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    ok(&mut s, "pocket normal again");
    assert_volume(&s, body, 24000.0 + boss - 1600.0, 1e-9);
}

#[test]
fn solid_combine_makes_a_wedge_from_a_plan_and_a_side_view() {
    // Reference pd2_solid_combine, 6000 (5 faces).
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(40.0, 20.0));
    let plan = exit(&mut s);
    sketch_on(&mut s, "zx plane");
    let p = plane(&s);
    let pts: Vec<_> = [v3(0.0, 0.0, 0.0), v3(40.0, 0.0, 0.0), v3(0.0, 0.0, 15.0)]
        .iter()
        .map(|q| p.project(*q))
        .collect();
    polygon(&mut s, &pts);
    let side = exit(&mut s);
    s.click_empty();
    run(&mut s, "solid_combine");
    // The dialog opens with both boxes empty: not an error.
    assert_eq!(slot(&s, "f_solid_combine_first"), None);
    s.click(plan, false);
    s.click(side, false);
    ok(&mut s, "Solid Combine");
    errors_none(&s);
    let body = s.cx.build.shapes[0].feature;
    assert_valid(&s, body);
    assert_volume(&s, body, 6000.0, 1e-9);
    assert_eq!(counts(solid(&s, body)).0, 5);
    // Both sketches go to the hidden space; undo, save and open.
    let t = reopen(&s);
    errors_none(&t);
    assert_volume(&t, body, 6000.0, 1e-9);
    assert!(s.run("undo"));
    assert!(s.cx.build.shapes.is_empty() || volume(&s, body) == 0.0);
    // Two parallel profiles are refused in words.
    s.click_empty();
    run(&mut s, "solid_combine");
    s.click(plan, false);
    s.click(plan, false);
    assert!(try_ok(&mut s).is_err());
    s.cancel();
}
