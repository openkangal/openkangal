// SPDX-License-Identifier: AGPL-3.0-or-later
//! Realistic parts built through the same commands a user or an MCP agent uses,
//! checked against hand-computed values, edited, saved, replayed and exported. A
//! test of what the program cannot do yet is ignored with the reason.

#[path = "support/complex.rs"]
mod complex;
#[path = "support/parts.rs"]
mod parts;

use complex::*;
use kangal_core::session::Session;
use parts::*;
use std::time::Instant;

kangal_commands::install_for_tests!();

fn timed<T>(what: &str, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let r = f();
    eprintln!("[time] {what}: {:.3} s", t.elapsed().as_secs_f64());
    r
}

// ---- 1. L-bracket ----------------------------------------------------------------

#[test]
fn bracket_builds_and_measures() {
    let mut s = Session::new();
    let b = timed("bracket build", || bracket(&mut s));
    assert!(b.refusals.is_empty(), "{:?}", b.refusals);
    let body = s.cx.doc.main_body().unwrap();
    assert_valid(&s, body);
    eprintln!("bracket counts {:?}", counts(solid(&s, body)));
    assert_volume(&s, body, bracket_volume(), 1e-6);
    assert_box(&s, body, v3(0.0, 0.0, 0.0), v3(80.0, 60.0, 40.0), 1e-6);
    if let Err(d) = deep_check(&s, body) {
        panic!("deep check: {d}");
    }
    // The holes sit where their dimensions put them.
    let axes = cylinder_axes(&s, body, 4.0);
    for want in [v3(30.0, 0.0, 20.0), v3(60.0, 0.0, 20.0)] {
        assert!(
            axes.iter().any(|(o, d)| {
                let q = *o + *d * (want.y - o.y) / d.y;
                q.distance(want) < 1e-6
            }),
            "a hole wall through {want}: {axes:?}"
        );
    }
}

/// (origin, direction) of every cylindrical face of radius `r`.
fn cylinder_axes(
    s: &Session,
    body: kangal_core::doc::FeatureId,
    r: f64,
) -> Vec<(kangal_core::DVec3, kangal_core::DVec3)> {
    use kangal_core::kernel::surface::Surface;
    solid(s, body)
        .faces
        .iter()
        .filter_map(|f| match f.surface {
            Surface::Cylinder(c) if (c.radius - r).abs() < 1e-9 => {
                Some((c.frame.origin, c.frame.z))
            }
            _ => None,
        })
        .collect()
}

fn hole_dimension(
    s: &Session,
    hole: kangal_core::doc::FeatureId,
    value: f64,
) -> (
    kangal_core::doc::FeatureId,
    kangal_core::sketch::ConstraintId,
) {
    let sk =
        s.cx.doc
            .feature(hole)
            .unwrap()
            .kind
            .profile_sketch()
            .unwrap();
    let c =
        s.cx.doc
            .sketch(sk)
            .unwrap()
            .constraints
            .iter()
            .find(|c| c.kind.value().is_some_and(|v| (v - value).abs() < 1e-9))
            .expect("the dimension")
            .id;
    (sk, c)
}

#[test]
fn bracket_edit_chain() {
    let mut s = Session::new();
    let b = bracket(&mut s);
    let body = main_body(&s);
    let fillet_area = 25.0 * (1.0 - std::f64::consts::PI / 4.0);
    let mut trail = vec![mark(&s)];
    assert!(rel_close(trail[0].1, bracket_volume(), 1e-6));

    // 1. A sketch dimension: hole 1 moves 5 mm towards the end.
    let (sk, c) = hole_dimension(&s, b.holes[0], 50.0);
    timed("edit hole dimension", || {
        s.click_empty();
        s.activate(sk);
        set_dimension(&mut s, c, 45.0);
        exit(&mut s);
    });
    assert_valid(&s, body);
    assert!(cylinder_axes(&s, body, 4.0)
        .iter()
        .any(|(o, _)| (o.x - 35.0).abs() < 1e-6 && (o.z - 20.0).abs() < 1e-6));
    trail.push(mark(&s));
    assert!(rel_close(trail[1].1, trail[0].1, 1e-6));

    // 2. A feature value: the pad 40 -> 50 long.
    timed("edit pad length", || {
        s.click_empty();
        s.activate(b.pad);
        length(&mut s, "f_length", 50.0);
        ok(&mut s, "pad redefinition");
    });
    assert_valid(&s, body);
    let v2 = 1056.0 * 50.0 - 2.0 * BRACKET_HOLE - BRACKET_SLOT + BRACKET_RIB + 44.0 * fillet_area
        - 2.0 * 2.0 * 50.0;
    assert_volume(&s, body, v2, 1e-6);
    trail.push(mark(&s));

    // 3. Reorder: the chamfer before the fillet.
    let (fillet, chamfer) = (b.fillet.unwrap(), b.chamfer.unwrap());
    reorder(&mut s, chamfer, b.rib).expect("the chamfer moves before the fillet");
    assert_valid(&s, body);
    assert!(s.cx.doc.index(chamfer).unwrap() < s.cx.doc.index(fillet).unwrap());
    assert_volume(&s, body, v2, 1e-6);
    trail.push(mark(&s));

    // 4. Deactivate the slot in the middle, then activate it again.
    toggle(&mut s, "deactivate", b.slot);
    assert_valid(&s, body);
    assert_volume(&s, body, v2 + BRACKET_SLOT, 1e-6);
    trail.push(mark(&s));
    toggle(&mut s, "activate", b.slot);
    assert_volume(&s, body, v2, 1e-6);
    trail.push(mark(&s));

    // 5. In Work Object on the slot; a plain hole goes in there.
    in_work_on(&mut s, b.slot);
    assert_volume(
        &s,
        body,
        1056.0 * 50.0 - 2.0 * BRACKET_HOLE - BRACKET_SLOT,
        1e-6,
    );
    trail.push(mark(&s));
    // The bracket's counterbored holes are remembered for the next Hole;
    // this one is a plain hole with the defaults.
    s.cx.memory.hole = None;
    let small = hole(&mut s, v3(70.0, 8.0, 10.0), |s| {
        choose(s, "f_hole_extension", "lt_up_to_last");
        length(s, "f_hole_diameter", 5.0);
    });
    assert!(s.cx.doc.index(small).unwrap() < s.cx.doc.index(b.rib).unwrap());
    let hole5 = std::f64::consts::PI * 6.25 * 8.0;
    trail.push(mark(&s));
    in_work_on(&mut s, body);
    assert_valid(&s, body);
    assert_volume(&s, body, v2 - hole5, 1e-6);
    trail.push(mark(&s));

    // 6. Delete the rib's sketch with its child (the rib): the fillet now
    // runs along the whole corner.
    let rib_sketch =
        s.cx.doc
            .feature(b.rib)
            .unwrap()
            .kind
            .profile_sketch()
            .unwrap();
    s.click_empty();
    s.click(rib_sketch, false);
    run(&mut s, "delete");
    if s.active_id().is_some() {
        ok(&mut s, "delete with children");
    }
    assert!(
        s.cx.doc.feature(b.rib).is_none(),
        "the rib went with its sketch"
    );
    assert_valid(&s, body);
    assert_volume(&s, body, v2 - hole5 - BRACKET_RIB + 6.0 * fillet_area, 1e-6);
    trail.push(mark(&s));

    // 7. Undo every step back to the start, then redo them.
    timed("undo / redo trail", || undo_redo_trail(&mut s, &trail));
}

#[test]
fn bracket_round_trips() {
    let mut s = Session::new();
    bracket(&mut s);
    let v = bracket_volume();
    check_reopen(&s, v);
    check_replay(&s, v);
    check_exports(&mut s, v, 2e-3);
}

// ---- shared checks ---------------------------------------------------------------

fn main_body(s: &Session) -> kangal_core::doc::FeatureId {
    s.cx.doc.main_body().unwrap()
}

/// Save (format text) and reopen: same features, same volume, same counts.
fn check_reopen(s: &Session, expected: f64) {
    let t = timed("reopen", || reopen(s));
    assert_eq!(t.cx.doc.state.features.len(), s.cx.doc.state.features.len());
    let (b, c) = (main_body(s), main_body(&t));
    assert_valid(&t, c);
    assert_volume(&t, c, expected, 1e-6);
    assert_eq!(counts(solid(&t, c)), counts(solid(s, b)));
    // Saved at one and the same time.
    let text = |s: &Session| s.cx.doc.to_json_at(Some("2026-01-01T00:00:00Z"));
    assert_eq!(text(&t), text(s), "save is stable");
}

/// The journal replayed on an empty document builds the same part.
fn check_replay(s: &Session, expected: f64) {
    let (t, r) = timed("replay", || replayed(s));
    assert_eq!(r, Ok(()), "the journal replays");
    let c = main_body(&t);
    assert_valid(&t, c);
    assert_volume(&t, c, expected, 1e-6);
    assert_eq!(counts(solid(&t, c)), counts(solid(s, main_body(s))));
}

/// STL, OBJ and 3MF exports are closed meshes of about the right volume.
fn check_exports(s: &mut Session, expected: f64, rel: f64) {
    use kangal_core::export::Format;
    let stl = timed("export stl", || export(s, Format::StlBinary));
    // Binary STL holds f32: weld at 1e-4 mm.
    let (vol, open) = mesh_closure(&stl_triangles(&stl), 1e-4);
    assert_eq!(open, 0, "STL: open edges");
    assert!(
        rel_close(vol, expected, rel),
        "STL volume {vol} vs {expected}"
    );
    let obj = export(s, Format::Obj);
    let (vol, open) = mesh_closure(&obj_triangles(&String::from_utf8(obj).unwrap()), 1e-7);
    assert_eq!(open, 0, "OBJ: open edges");
    assert!(
        rel_close(vol, expected, rel),
        "OBJ volume {vol} vs {expected}"
    );
    let mf = export(s, Format::ThreeMf);
    let (vol, open) = mesh_closure(&threemf_triangles(&mf), 1e-7);
    assert_eq!(open, 0, "3MF: open edges");
    assert!(
        rel_close(vol, expected, rel),
        "3MF volume {vol} vs {expected}"
    );
}

fn threemf_triangles(bytes: &[u8]) -> Vec<[kangal_core::DVec3; 3]> {
    let entries = kangal_core::export::zip::read_stored(bytes).unwrap();
    let model = entries
        .iter()
        .find(|e| e.name.ends_with(".model"))
        .expect("a model part");
    let xml = String::from_utf8(model.data.clone()).unwrap();
    let attr = |tag: &str, k: &str| -> f64 {
        let i = tag.find(&format!("{k}=\"")).unwrap() + k.len() + 2;
        let j = tag[i..].find('"').unwrap();
        tag[i..i + j].parse().unwrap()
    };
    let mut out = Vec::new();
    for object in xml.split("<object ").skip(1) {
        let vs: Vec<_> = object
            .split("<vertex ")
            .skip(1)
            .map(|t| v3(attr(t, "x"), attr(t, "y"), attr(t, "z")))
            .collect();
        for t in object.split("<triangle ").skip(1) {
            out.push([attr(t, "v1"), attr(t, "v2"), attr(t, "v3")].map(|x| vs[x as usize]));
        }
    }
    out
}

fn undo(s: &mut Session) {
    assert!(s.run("undo"), "undo");
}

fn redo(s: &mut Session) {
    assert!(s.run("redo"), "redo");
}

/// The volume of the main body, or 0 without material.
fn vol(s: &Session) -> f64 {
    s.cx.doc
        .main_body()
        .and_then(|b| s.cx.build.shapes.iter().find(|sh| sh.feature == b))
        .and_then(|sh| kangal_core::measure::solid_properties(&sh.solid))
        .map_or(0.0, |p| p.volume)
}

fn in_work_on(s: &mut Session, f: kangal_core::doc::FeatureId) {
    s.click_empty();
    s.click(f, false);
    run(s, "define_in_work_object");
}

fn reorder(
    s: &mut Session,
    feature: kangal_core::doc::FeatureId,
    after: kangal_core::doc::FeatureId,
) -> Result<(), String> {
    use kangal_core::command::{FieldValue, Pick};
    s.click_empty();
    run(s, "reorder");
    let slot = |id| FieldValue::Slot {
        filled: Some(Pick::Feature(id)),
        active: false,
    };
    s.set_field("f_reorder_feature", slot(feature));
    s.set_field("f_reorder_after", slot(after));
    let n = note(s, "f_reorder_state");
    try_ok(s).map_err(|e| {
        s.cancel();
        format!("{e}; note {n:?}")
    })
}

/// Deactivate / activate with the feature selected first (children too).
fn toggle(s: &mut Session, command: &str, f: kangal_core::doc::FeatureId) {
    s.click_empty();
    s.click(f, false);
    run(s, command);
    if s.active_id().is_some() {
        ok(s, command);
    }
}

/// (undo depth, volume) now.
fn mark(s: &Session) -> (usize, f64) {
    (s.cx.doc.undo_depth(), vol(s))
}

/// Undo back through `trail` ((undo depth, volume) after each step),
/// checking the volume at every recorded depth, then redo forwards.
fn undo_redo_trail(s: &mut Session, trail: &[(usize, f64)]) {
    for i in (0..trail.len() - 1).rev() {
        while s.cx.doc.undo_depth() > trail[i].0 {
            undo(s);
        }
        let got = vol(s);
        assert!(
            rel_close(got, trail[i].1, 1e-6),
            "undo to step {i}: {got} vs {}",
            trail[i].1
        );
    }
    for (i, want) in trail.iter().enumerate().skip(1) {
        while s.cx.doc.undo_depth() < want.0 {
            redo(s);
        }
        let got = vol(s);
        assert!(
            rel_close(got, want.1, 1e-6),
            "redo to step {i}: {got} vs {}",
            want.1
        );
    }
}

// ---- 2. Flange -------------------------------------------------------------------

#[test]
fn flange_builds_and_measures() {
    let mut s = Session::new();
    let f = timed("flange build", || flange(&mut s));
    assert!(f.refusals.is_empty(), "{:?}", f.refusals);
    let body = main_body(&s);
    assert_valid(&s, body);
    eprintln!("flange counts {:?}", counts(solid(&s, body)));
    assert_volume(&s, body, flange_volume(), 1e-6);
    assert_box(&s, body, v3(-60.0, 0.0, -60.0), v3(60.0, 40.0, 60.0), 1e-6);
    if let Err(d) = deep_check(&s, body) {
        panic!("deep check: {d}");
    }
    // Six bolt holes on the 45 mm circle.
    let holes = cylinder_axes(&s, body, 4.5);
    assert_eq!(holes.len(), 6, "{holes:?}");
    for (o, _) in &holes {
        assert!((v3(o.x, 0.0, o.z).length() - 45.0).abs() < 1e-6);
    }
}

#[test]
fn flange_edit_chain() {
    use kangal_core::sketch::Ref;
    let mut s = Session::new();
    let f = flange(&mut s);
    let body = main_body(&s);
    let pi = std::f64::consts::PI;
    let mut trail = vec![mark(&s)];

    // 1. A sketch dimension: the disk's radius 60 -> 55, by a dimension from
    // the axis to the disk's lower outer corner.
    timed("edit flange profile", || {
        s.click_empty();
        s.activate(f.profile);
        let first = elements(&s)[0];
        dimension(&mut s, 0, Ref::end(first), Ref::V_AXIS, 55.0);
        exit(&mut s);
    });
    assert_valid(&s, body);
    let disk = |r: f64| pi * ((r * r - 100.0) * 12.0 + 525.0 * 28.0);
    let rest = -FLANGE_GROOVE + ring_fillet(3.0, 25.0, 1.0) - ring_chamfer(1.0, 10.0, 1.0);
    let v1 = disk(55.0) - 6.0 * FLANGE_HOLE + rest;
    assert_volume(&s, body, v1, 1e-6);
    assert_box(&s, body, v3(-55.0, 0.0, -55.0), v3(55.0, 40.0, 55.0), 1e-6);
    trail.push(mark(&s));

    // 2. A feature value: eight bolt holes instead of six.
    timed("edit pattern count", || {
        s.click_empty();
        s.activate(f.pattern);
        integer(&mut s, "f_cp_instances", 8);
        ok(&mut s, "pattern redefinition");
    });
    assert_valid(&s, body);
    let v2 = v1 - 2.0 * FLANGE_HOLE;
    assert_volume(&s, body, v2, 1e-6);
    trail.push(mark(&s));

    // 3. Reorder: the chamfer before the fillet.
    reorder(&mut s, f.chamfer.unwrap(), f.groove).expect("reorder");
    assert_valid(&s, body);
    assert_volume(&s, body, v2, 1e-6);
    trail.push(mark(&s));

    // 4. Deactivate the pattern; activate it again.
    toggle(&mut s, "deactivate", f.pattern);
    assert_valid(&s, body);
    assert_volume(&s, body, v2 + 7.0 * FLANGE_HOLE, 1e-6);
    trail.push(mark(&s));
    toggle(&mut s, "activate", f.pattern);
    assert_volume(&s, body, v2, 1e-6);
    trail.push(mark(&s));

    // 5. In Work Object on the first hole: a small hole is added there.
    in_work_on(&mut s, f.hole);
    trail.push(mark(&s));
    hole(&mut s, on_ring(35.0, 12.0, 90.0), |s| {
        choose(s, "f_hole_extension", "lt_up_to_last");
        length(s, "f_hole_diameter", 4.0);
    });
    trail.push(mark(&s));
    in_work_on(&mut s, body);
    assert_valid(&s, body);
    let v5 = v2 - pi * 4.0 * 12.0;
    assert_volume(&s, body, v5, 1e-6);
    trail.push(mark(&s));

    // 6. Delete the groove's sketch with the groove.
    let groove_sketch =
        s.cx.doc
            .feature(f.groove)
            .unwrap()
            .kind
            .profile_sketch()
            .unwrap();
    s.click_empty();
    s.click(groove_sketch, false);
    run(&mut s, "delete");
    if s.active_id().is_some() {
        ok(&mut s, "delete with children");
    }
    assert!(s.cx.doc.feature(f.groove).is_none());
    assert_valid(&s, body);
    assert_volume(&s, body, v5 + FLANGE_GROOVE, 1e-6);
    trail.push(mark(&s));

    timed("flange undo / redo", || undo_redo_trail(&mut s, &trail));
}

#[test]
fn flange_round_trips() {
    let mut s = Session::new();
    flange(&mut s);
    let v = flange_volume();
    check_reopen(&s, v);
    check_replay(&s, v);
    check_exports(&mut s, v, 2e-3);
}

/// A seal groove whose outer side lies exactly on the hub's cylinder (a
/// coincident face in the boolean).
#[test]
fn flange_groove_flush_with_the_hub() {
    let mut s = Session::new();
    flange_body(&mut s);
    let sk = sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(22.0, 25.0), v2(25.0, 29.0));
    axis(&mut s, v2(0.0, -10.0), v2(0.0, 50.0));
    exit(&mut s);
    groove(&mut s, sk);
    let body = main_body(&s);
    assert_valid(&s, body);
    assert_volume(&s, body, FLANGE_SHAFT - FLANGE_GROOVE, 1e-6);
}

// ---- 4. Housing ------------------------------------------------------------------

#[test]
fn housing_builds_and_measures() {
    let mut s = Session::new();
    let h = timed("housing build", || housing(&mut s));
    assert!(h.refusals.is_empty(), "{:?}", h.refusals);
    let body = main_body(&s);
    assert_valid(&s, body);
    eprintln!("housing counts {:?}", counts(solid(&s, body)));
    assert_volume(&s, body, housing_volume() + HOUSING_LID, 1e-6);
    assert_box(&s, body, v3(0.0, 0.0, 0.0), v3(100.0, 60.0, 44.0), 1e-6);
    if let Err(d) = deep_check(&s, body) {
        panic!("deep check: {d}");
    }
    // Four bolt holes, one in each boss.
    let holes = cylinder_axes(&s, body, 1.5);
    assert_eq!(holes.len(), 4, "{holes:?}");
    // The lid's body is drawn only inside PartBody now.
    assert_eq!(s.cx.build.shapes.len(), 1);
}

#[test]
fn housing_shell_alone_measures() {
    let mut s = Session::new();
    let h = housing_shell(&mut s);
    assert!(h.refusals.is_empty(), "{:?}", h.refusals);
    let body = main_body(&s);
    assert_valid(&s, body);
    assert_volume(&s, body, housing_volume(), 1e-6);
}

/// Remove of the lid from the housing: they only touch (plate on the rim)
/// and the lip stands free in the opening, so nothing is removed, and the
/// Remove says so.
#[test]
fn housing_remove_of_a_touching_lid_leaves_the_housing() {
    let mut s = Session::new();
    housing_shell(&mut s);
    let lid = housing_lid(&mut s);
    let part_body = id(&s, "PartBody");
    in_work_body(&mut s, part_body);
    boolean(&mut s, "boolean_remove", lid).expect("remove");
    let body = main_body(&s);
    let said = [("Remove.1".to_owned(), "warn_removes_nothing")];
    assert_eq!(errors(&s), said);
    assert!(!s.cx.build.any_failed());
    assert_solid(&s, body);
    assert_volume(&s, body, housing_volume(), 1e-6);
}

#[test]
fn housing_edit_chain() {
    let mut s = Session::new();
    let h = housing(&mut s);
    assert!(h.refusals.is_empty(), "{:?}", h.refusals);
    let body = main_body(&s);
    let full = housing_volume() + HOUSING_LID;
    let mut trail = vec![mark(&s)];

    // 1. A feature value: the cavity 34 -> 30 deep (floor 10): the bosses
    // start on the floor, so they are 4 shorter... but their pad keeps its
    // 30 mm, so they grow 4 higher (z 10..40) and meet the lid's plate.
    timed("edit cavity depth", || {
        s.click_empty();
        s.activate(h.pocket);
        length(&mut s, "f_length", 30.0);
        ok(&mut s, "pocket redefinition");
    });
    assert_valid(&s, body);
    let pi = std::f64::consts::PI;
    // The cavity is 4 shallower; bosses (z 10..40), holes still 12 deep from
    // their tops; the lid's lip (z 37..40) overlaps the boss tops? No: the
    // lip covers x 4.5..95.5, the bosses reach z 40 under it: 3 mm overlap.
    let overlap = 4.0 * pi * 25.0 * 3.0 - 4.0 * pi * 2.25 * 3.0;
    let v1 = full + 92.0 * 52.0 * 4.0 - overlap;
    assert_volume(&s, body, v1, 1e-6);
    trail.push(mark(&s));

    // 2. Reorder: the window before the fillet.
    reorder(&mut s, h.window, h.hole_pattern).expect("reorder");
    assert_valid(&s, body);
    assert_volume(&s, body, v1, 1e-6);
    trail.push(mark(&s));

    // 3. Deactivate the boss pattern (its children: none; the holes of the
    // user pattern then go into the floor and walls? No: into empty space).
    toggle(&mut s, "deactivate", h.boss_pattern);
    trail.push(mark(&s));
    eprintln!(
        "after deactivating the boss pattern: errors {:?}, volume {}",
        errors(&s),
        vol(&s)
    );
    toggle(&mut s, "activate", h.boss_pattern);
    assert_valid(&s, body);
    assert_volume(&s, body, v1, 1e-6);
    trail.push(mark(&s));

    // 4. Delete the boss with its children (the pattern, the hole, the
    // user pattern).
    s.click_empty();
    s.click(h.boss, false);
    run(&mut s, "delete");
    if s.active_id().is_some() {
        ok(&mut s, "delete with children");
    }
    assert!(s.cx.doc.feature(h.hole_pattern).is_none());
    assert_valid(&s, body);
    trail.push(mark(&s));

    timed("housing undo / redo", || undo_redo_trail(&mut s, &trail));
    assert!(rel_close(vol(&s), trail.last().unwrap().1, 1e-9));
}

#[test]
fn housing_round_trips() {
    let mut s = Session::new();
    housing(&mut s);
    let v = housing_volume() + HOUSING_LID;
    check_reopen(&s, v);
    check_replay(&s, v);
    check_exports(&mut s, v, 2e-3);
}

/// The features of `body`, by name.
fn member_names(s: &Session, body: kangal_core::doc::FeatureId) -> Vec<String> {
    s.cx.doc.members(body).iter().map(|&m| name(s, m)).collect()
}

/// Copy the lid's body: a body is copied and pasted as a new body. The
/// copy holds copies of the lid's sketches and pads; its first sketch stays on
/// the housing's rim (outside the copy, kept in the same document), the second
/// follows the copied plate.
#[test]
fn housing_lid_body_can_be_copied() {
    let mut s = Session::new();
    housing_shell(&mut s);
    let lid = housing_lid(&mut s);
    s.click_empty();
    s.click(lid, false);
    assert!(s.enabled("copy"), "a body can be copied");
    assert!(s.run("copy"), "a body can be copied");
    assert_eq!(
        s.cx.clipboard.features.len(),
        5,
        "the body and its four features"
    );
    // Paste with the housing selected: a new body all the same.
    s.click_empty();
    s.click(id(&s, "PartBody"), false);
    assert!(s.run("paste"));
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
    let bodies = s.cx.doc.bodies();
    assert_eq!(bodies.len(), 3, "a third body");
    let copy = bodies[2];
    assert_eq!(name(&s, copy), "Body.3");
    assert_eq!(
        member_names(&s, copy).len(),
        4,
        "{:?}",
        member_names(&s, copy)
    );
    assert_valid(&s, copy);
    assert_volume(&s, copy, HOUSING_LID, 1e-6);
    // The housing is unchanged; the original lid too.
    assert_volume(&s, lid, HOUSING_LID, 1e-6);
    assert_volume(&s, main_body(&s), housing_volume(), 1e-6);
    // The copy's second sketch is on the copy's plate, not the original's.
    let second = s.cx.doc.members(copy)[2];
    let support = s.cx.doc.sketch(second).unwrap().support.feature();
    assert!(
        s.cx.doc.members(copy).contains(&support),
        "on the copied plate: {}",
        name(&s, support)
    );
    // One undo step.
    undo(&mut s);
    assert_eq!(s.cx.doc.bodies().len(), 2);
    redo(&mut s);
    assert_eq!(s.cx.doc.bodies().len(), 3);
    // Save and reopen.
    let t = reopen(&s);
    assert_volume(&t, t.cx.doc.bodies()[2], HOUSING_LID, 1e-6);
}

/// Cut of a body: Copy, then Delete of the body with its features; Paste
/// puts it back as a new body.
#[test]
fn housing_lid_body_cut_and_paste() {
    let mut s = Session::new();
    housing_shell(&mut s);
    let lid = housing_lid(&mut s);
    s.click_empty();
    s.click(lid, false);
    assert!(s.enabled("cut"));
    assert!(s.run("cut"));
    if s.active_id().is_some() {
        ok(&mut s, "delete with children");
    }
    assert!(s.cx.doc.feature(lid).is_none(), "the lid is gone");
    assert_eq!(s.cx.doc.bodies().len(), 1);
    assert!(s.run("paste"));
    let bodies = s.cx.doc.bodies();
    assert_eq!(bodies.len(), 2);
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
    assert_volume(&s, bodies[1], HOUSING_LID, 1e-6);
}

/// The lid's body pasted into another document: a new body there; its first
/// sketch was on the housing's rim (another document), so it fails with a
/// missing reference and the update stops there: the rest is not updated, with
/// no failure of its own.
#[test]
fn housing_lid_body_pasted_into_another_document() {
    use kangal_core::workspace::Workspace;
    let mut ws = Workspace::new();
    housing_shell(&mut ws);
    let lid = housing_lid(&mut ws);
    ws.click_empty();
    ws.click(lid, false);
    assert!(ws.run("copy"));
    assert!(ws.run("new"));
    assert!(ws.run("paste"), "paste in the new document");
    let s: &Session = &ws;
    let bodies = s.cx.doc.bodies();
    assert_eq!(bodies.len(), 2, "PartBody and the pasted body");
    assert_eq!(name(s, bodies[1]), "Body.2");
    let members = s.cx.doc.members(bodies[1]);
    assert_eq!(members.len(), 4);
    assert_eq!(s.cx.build.error(members[0]), Some("err_ref_missing"));
    for &m in &members[1..] {
        assert_eq!(s.cx.build.error(m), None, "{:?}", errors(s));
        assert!(s.cx.build.not_updated.contains(&m), "{}", name(s, m));
    }
}

/// Copy / Paste of the plate's body in the same document carries the
/// formulas of the copied features: the copy follows the parameters too,
/// and its sketch's dimension formulas drive the copy's own dimensions.
#[test]
fn plate_body_copy_carries_its_formulas() {
    let mut s = Session::new();
    let p = plate(&mut s);
    let relations = s.cx.doc.state.parameters.relations.len();
    s.click_empty();
    s.click(main_body(&s), false);
    assert!(s.run("copy"));
    assert!(s.run("paste"));
    assert!(s.cx.build.errors.is_empty(), "{:?}", errors(&s));
    assert_eq!(
        s.cx.doc.state.parameters.relations.len(),
        2 * relations,
        "every formula of the copied features is copied"
    );
    let copy = s.cx.doc.bodies()[1];
    assert_volume(&s, copy, plate_volume(PLATE), 1e-6);
    // The copied sketch's formula reads the user parameter, not the
    // original sketch.
    let pad_copy = s.cx.doc.members(copy)[1];
    assert_eq!(
        s.cx.doc
            .formula_of(&kangal_core::params::ParamRef::feature(
                pad_copy,
                "FirstLimit\\Length"
            ))
            .as_deref(),
        Some("T")
    );
    set_param(&mut s, "T", "16").unwrap();
    set_param(&mut s, "W", "200").unwrap();
    let mut q = PLATE;
    q.t = 16.0;
    q.w = 200.0;
    assert!(s.cx.build.errors.is_empty(), "{}", update_state(&s));
    assert_volume(&s, main_body(&s), plate_volume(q), 1e-6);
    assert_volume(&s, copy, plate_volume(q), 1e-6);
    let _ = p;
}

/// The lid's two pads copied and pasted into a second document.
#[test]
fn housing_lid_features_pasted_into_another_document() {
    use kangal_core::workspace::Workspace;
    let mut ws = Workspace::new();
    housing_shell(&mut ws);
    housing_lid(&mut ws);
    let (plate, lip) = (id(&ws, "Pad.3"), id(&ws, "Pad.4"));
    ws.click_empty();
    ws.click(plate, false);
    ws.click(lip, true);
    assert!(ws.run("copy"));
    assert!(ws.run("new"));
    assert!(ws.run("paste"), "paste in the new document");
    let s: &Session = &ws;
    let names: Vec<String> =
        s.cx.doc
            .state
            .features
            .iter()
            .map(|f| f.name.clone())
            .collect();
    eprintln!("pasted: {names:?}; errors {:?}", errors(s));
    // Two sketches and two pads arrive; their sketches were on faces of the
    // other document, so they fail with a missing reference (workspace.md).
    assert_eq!(names.len(), 4 + 4, "{names:?}");
    assert!(
        !s.cx.build.errors.is_empty(),
        "the outside references break"
    );
}

// ---- 6. Parametric plate ---------------------------------------------------------

fn set_param(s: &mut Session, name: &str, text: &str) -> Result<(), String> {
    let r = s.resolve_param(name).expect("the parameter");
    s.set_parameter(&r, text).map_err(|e| format!("{e:?}"))
}

/// The update's state for messages: errors, formula failures, diagnosis.
fn update_state(s: &Session) -> String {
    format!(
        "errors {:?}; formula failures {:?}; diagnosis rows {}",
        errors(s),
        s.cx.doc
            .formula_failures()
            .iter()
            .map(|(f, e)| (name(s, *f), format!("{e:?}")))
            .collect::<Vec<_>>(),
        s.diagnosis_rows().len()
    )
}

#[test]
fn plate_builds_and_measures() {
    let mut s = Session::new();
    let p = timed("plate build", || plate(&mut s));
    let body = main_body(&s);
    assert_valid(&s, body);
    eprintln!("plate counts {:?}", counts(solid(&s, body)));
    assert_volume(&s, body, plate_volume(PLATE), 1e-6);
    assert_box(&s, body, v3(0.0, 0.0, 0.0), v3(120.0, 80.0, 10.0), 1e-6);
    let holes = cylinder_axes(&s, body, 4.0);
    assert_eq!(holes.len(), 8, "{holes:?}");
    let _ = p;
}

/// A change of W moves the edges the pocket's sketch projects; undo and redo
/// find the results made before (the sketch is keyed as the update moved it,
/// features.md §14). Only that sketch is solved again on the first visit of
/// each state; no pad, pocket, hole or pattern runs.
#[test]
fn plate_undo_and_redo_reuse_the_update() {
    let mut s = Session::new();
    plate(&mut s);
    set_param(&mut s, "W", "200").unwrap();
    set_param(&mut s, "H", "100").unwrap();
    let runs = s.update_runs();
    for _ in 0..2 {
        undo(&mut s);
    }
    for _ in 0..2 {
        redo(&mut s);
    }
    let ran = s.update_runs() - runs;
    assert!(ran <= 2, "{ran} features ran again");
    let mut p = PLATE;
    p.w = 200.0;
    p.h = 100.0;
    assert_volume(&s, main_body(&s), plate_volume(p), 1e-6);
}

#[test]
fn plate_follows_its_parameters() {
    let mut s = Session::new();
    plate(&mut s);
    let body = main_body(&s);
    let mut p = PLATE;
    let mut trail = vec![mark(&s)];
    for (name, text, change) in [
        (
            "N",
            "6",
            (|p: &mut PlateParams| p.n = 6.0) as fn(&mut PlateParams),
        ),
        ("W", "200", |p| p.w = 200.0),
        ("H", "100", |p| p.h = 100.0),
        ("T", "16", |p| p.t = 16.0),
        ("D", "12", |p| p.d = 12.0),
    ] {
        timed(&format!("parameter {name} = {text}"), || {
            set_param(&mut s, name, text).unwrap()
        });
        change(&mut p);
        assert!(
            s.cx.build.errors.is_empty(),
            "{name} = {text}: {}",
            update_state(&s)
        );
        assert_valid(&s, body);
        assert_volume(&s, body, plate_volume(p), 1e-6);
        assert_box(&s, body, v3(0.0, 0.0, 0.0), v3(p.w, p.h, p.t), 1e-6);
        trail.push(mark(&s));
    }
    timed("plate undo / redo", || undo_redo_trail(&mut s, &trail));
}

/// Values that break a feature, then good ones again: the part comes back
/// and the update says what failed in between.
#[test]
fn plate_survives_bad_parameter_values() {
    let mut s = Session::new();
    plate(&mut s);
    let body = main_body(&s);
    let good = plate_volume(PLATE);

    // N = 1: the spacing formula divides by zero.
    let r = set_param(&mut s, "N", "1");
    eprintln!("N = 1: {r:?}; {}", update_state(&s));
    assert!(
        r.is_err() || !s.cx.doc.formula_failures().is_empty() || !s.cx.build.errors.is_empty(),
        "N = 1 is not silently accepted"
    );
    if r.is_ok() {
        set_param(&mut s, "N", "4").unwrap();
    }
    assert!(s.cx.build.errors.is_empty(), "{}", update_state(&s));
    assert_volume(&s, body, good, 1e-6);

    // T = 0: the pad has no length.
    let r = set_param(&mut s, "T", "0");
    eprintln!("T = 0: {r:?}; {}", update_state(&s));
    assert!(
        r.is_err() || !s.cx.build.errors.is_empty(),
        "T = 0 fails somewhere"
    );
    if r.is_ok() {
        set_param(&mut s, "T", "10").unwrap();
    }
    assert!(s.cx.build.errors.is_empty(), "{}", update_state(&s));
    assert_volume(&s, body, good, 1e-6);

    // D = 90: the holes overlap the pocket and each other and the edges.
    let r = set_param(&mut s, "D", "90");
    eprintln!("D = 90: {r:?}; {}; volume {}", update_state(&s), vol(&s));
    set_param(&mut s, "D", "8").unwrap();
    assert!(s.cx.build.errors.is_empty(), "{}", update_state(&s));
    assert_volume(&s, body, good, 1e-6);

    // H = 300 against W = 120: the pocket r 75 is wider than the plate.
    let r = set_param(&mut s, "H", "300");
    eprintln!("H = 300: {r:?}; {}; volume {}", update_state(&s), vol(&s));
    set_param(&mut s, "H", "80").unwrap();
    assert!(s.cx.build.errors.is_empty(), "{}", update_state(&s));
    assert_volume(&s, body, good, 1e-6);
}

#[test]
fn plate_in_inches_and_back() {
    let mut s = Session::new();
    plate(&mut s);
    let body = main_body(&s);
    let mut o = s.options().clone();
    o.length_unit = kangal_core::units::LengthUnit::Inch;
    s.set_options(o.clone());
    let w = s
        .param_rows()
        .into_iter()
        .find(|r| r.name == "W")
        .expect("W is listed");
    let text = s.param_value_text(w.kind, w.value);
    eprintln!("W in inches: {text}");
    assert!(text.contains("in"), "{text}");
    // Typed in inches: 5 in = 127 mm; bare numbers are inches now.
    set_param(&mut s, "W", "5").unwrap();
    let mut p = PLATE;
    p.w = 127.0;
    assert_volume(&s, body, plate_volume(p), 1e-6);
    o.length_unit = kangal_core::units::LengthUnit::Mm;
    s.set_options(o);
    set_param(&mut s, "W", "120").unwrap();
    assert_volume(&s, body, plate_volume(PLATE), 1e-6);
}

#[test]
fn plate_round_trips() {
    let mut s = Session::new();
    plate(&mut s);
    let v = plate_volume(PLATE);
    check_reopen(&s, v);
    check_replay(&s, v);
    check_exports(&mut s, v, 2e-3);
    // The reopened and the replayed parts still follow the parameters.
    let mut t = reopen(&s);
    set_param(&mut t, "N", "6").unwrap();
    let mut p = PLATE;
    p.n = 6.0;
    assert_volume(&t, main_body(&t), plate_volume(p), 1e-6);
    let (mut t, _) = replayed(&s);
    set_param(&mut t, "N", "6").unwrap();
    assert_volume(&t, main_body(&t), plate_volume(p), 1e-6);
}

/// A circle drawn with a typed radius already carries a radius dimension; a
/// second dimension on it (the Diameter the Constraint tool gives a full
/// circle) repeats it. Such a size is read-only by itself
/// (`session_surplus_tests.rs`); wanted as a size, the Sketcher accepts it
/// (purple), but the update fails
/// on the sketch at once, equal values or not: an update error
/// naming the repeated dimension. Deleting the second dimension mends the
/// sketch. (A sketch a formula makes inconsistent: `unsolved_sketches.rs`.)
#[test]
fn plate_with_two_radius_dimensions_reports_the_conflict() {
    let mut s = Session::new();
    let sk = sketch_on(&mut s, "xy plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(100.0, 60.0));
    let circle = circle(&mut s, v2(50.0, 30.0), 20.0);
    let typed = radius_of(&s, circle).expect("the typed radius is dimensioned");
    let second = surplus_dimension(&mut s, circle);
    assert_ne!(typed, second);
    assert_eq!(
        format!("{:?}", s.sketch_solved.as_ref().map(|x| x.status)),
        "Some(Over)"
    );
    exit(&mut s);
    assert_eq!(
        s.cx.build.error(sk),
        Some("err_sketch_over"),
        "{}",
        update_state(&s)
    );
    let why = s.cx.build.error_text(s.lang, sk).unwrap();
    assert!(why.contains(&format!("Diameter.{}", second.0)), "{why}");
    assert!(s.diagnosis_rows().iter().any(|r| r.feature == sk));
    // The second dimension deleted: the sketch updates and pads.
    s.click_empty();
    s.activate(sk);
    s.click_constraint(second, false);
    run(&mut s, "delete");
    exit(&mut s);
    assert!(s.cx.build.errors.is_empty(), "{}", update_state(&s));
    pad(&mut s, sk, 10.0);
    let body = main_body(&s);
    let ring = (6000.0 - std::f64::consts::PI * 400.0) * 10.0;
    assert_volume(&s, body, ring, 1e-6);
}

// ---- 3. Stepped shaft ------------------------------------------------------------

#[test]
fn shaft_builds_and_measures() {
    let mut s = Session::new();
    let sh = timed("shaft build", || stepped_shaft(&mut s));
    assert!(sh.refusals.is_empty(), "{:?}", sh.refusals);
    let body = main_body(&s);
    assert_valid(&s, body);
    eprintln!("shaft counts {:?}", counts(solid(&s, body)));
    assert_volume(&s, body, shaft_volume(), 1e-5);
    assert_box(&s, body, v3(0.0, -15.0, -15.0), v3(120.0, 15.0, 15.0), 1e-6);
    if let Err(d) = deep_check(&s, body) {
        panic!("deep check: {d}");
    }
}

#[test]
fn shaft_edit_chain() {
    let mut s = Session::new();
    let sh = stepped_shaft(&mut s);
    let body = main_body(&s);
    let mut trail = vec![mark(&s)];
    let v0 = shaft_volume();

    // 1. The keyway plane 15 -> 14: the pocket now cuts z 10..14 and leaves
    // a thin roof of material above z = 14 (an inner void under it).
    timed("edit key plane offset", || {
        s.click_empty();
        s.activate(sh.key_plane);
        length(&mut s, "f_pl_offset", 14.0);
        ok(&mut s, "plane redefinition");
    });
    assert_valid(&s, body);
    assert_volume(
        &s,
        body,
        v0 + shaft_keyway() - complex::keyway_between(10.0, 14.0),
        1e-5,
    );
    trail.push(mark(&s));

    // 2. Deactivate the first circlip groove and activate it again.
    toggle(&mut s, "deactivate", sh.grooves[0]);
    assert_valid(&s, body);
    trail.push(mark(&s));
    toggle(&mut s, "activate", sh.grooves[0]);
    trail.push(mark(&s));

    // 3. Reorder the cross hole before the keyway.
    reorder(&mut s, sh.cross, sh.grooves[1]).expect("reorder");
    assert_valid(&s, body);
    trail.push(mark(&s));

    // 4. Delete the key plane with its children (sketch, keyway).
    s.click_empty();
    s.click(sh.key_plane, false);
    run(&mut s, "delete");
    if s.active_id().is_some() {
        ok(&mut s, "delete with children");
    }
    assert!(s.cx.doc.feature(sh.keyway).is_none());
    assert_valid(&s, body);
    assert_volume(&s, body, v0 + shaft_keyway(), 1e-5);
    trail.push(mark(&s));

    timed("shaft undo / redo", || undo_redo_trail(&mut s, &trail));
}

#[test]
fn shaft_round_trips() {
    let mut s = Session::new();
    stepped_shaft(&mut s);
    let v = shaft_volume();
    check_reopen(&s, v);
    check_replay(&s, v);
    check_exports(&mut s, v, 3e-3);
}

// ---- 5. Multi-body boolean piece -------------------------------------------------

fn body_volume(s: &Session, body: kangal_core::doc::FeatureId) -> f64 {
    assert_valid(s, body);
    volume(s, body)
}

#[test]
fn multibody_bodies_alone_measure() {
    let mut s = Session::new();
    let block = mb_block(&mut s);
    let _ = block;
    let cyl = mb_cylinder(&mut s);
    let bic = mb_bicone(&mut s);
    let part = id(&s, "PartBody");
    assert!(rel_close(body_volume(&s, part), MB_BLOCK, 1e-9));
    assert!(
        rel_close(body_volume(&s, cyl), MB_CYLINDER, 1e-6),
        "{}",
        volume(&s, cyl)
    );
    assert!(
        rel_close(body_volume(&s, bic), MB_BICONE, 1e-6),
        "{}",
        volume(&s, bic)
    );
    // The cylinder is tilted 30 degrees about y: its axis leans in x.
    let axes = cylinder_axes(&s, cyl, 8.0);
    assert_eq!(axes.len(), 1);
    let d = axes[0].1;
    assert!((d.x.abs() - 0.5).abs() < 1e-9 && d.y.abs() < 1e-12, "{d}");
}

#[test]
fn multibody_booleans_are_consistent() {
    let mut s = Session::new();
    let m = timed("multibody build", || multi_body(&mut s));
    let part = main_body(&s);
    assert!(m.remove.is_ok(), "remove: {:?}", m.remove);
    assert!(m.add.is_ok(), "add: {:?}", m.add);
    assert_valid(&s, part);
    let full = vol(&s);
    // The same with the cylinder only removed, and only intersected.
    let removed = {
        let mut t = Session::new();
        mb_block(&mut t);
        let cyl = mb_cylinder(&mut t);
        let part = id(&t, "PartBody");
        in_work_body(&mut t, part);
        boolean(&mut t, "boolean_remove", cyl).unwrap();
        body_volume(&t, part)
    };
    let common = {
        let mut t = Session::new();
        mb_block(&mut t);
        let cyl = mb_cylinder(&mut t);
        let part = id(&t, "PartBody");
        in_work_body(&mut t, part);
        boolean(&mut t, "boolean_intersect", cyl).unwrap();
        body_volume(&t, part)
    };
    let united = {
        let mut t = Session::new();
        mb_block(&mut t);
        let cyl = mb_cylinder(&mut t);
        let part = id(&t, "PartBody");
        in_work_body(&mut t, part);
        boolean(&mut t, "boolean_add", cyl).unwrap();
        body_volume(&t, part)
    };
    eprintln!("multibody: removed {removed}, common {common}, united {united}, full {full}");
    assert!(
        rel_close(removed + common, MB_BLOCK, 1e-6),
        "remove + intersect = block"
    );
    assert!(
        rel_close(united + common, MB_BLOCK + MB_CYLINDER, 1e-6),
        "add + intersect = both"
    );
    // The bicone's half below z = 30 lies in the block (its axis on x = 60).
    let inside = PI * (500.0 / 3.0 + 3640.0 / 3.0) / 2.0;
    assert!(
        rel_close(full, removed + MB_BICONE - inside, 1e-6),
        "full {full} vs {}",
        removed + MB_BICONE - inside
    );
}

const PI: f64 = std::f64::consts::PI;

#[test]
fn multibody_transformed() {
    let mut s = Session::new();
    multi_body(&mut s);
    let part = main_body(&s);
    let v = vol(&s);
    let (lo, hi) = bbox(solid(&s, part));
    let mut trail = vec![mark(&s)];

    translate(&mut s, v3(10.0, 0.0, 0.0)).expect("translation");
    assert_valid(&s, part);
    assert!(rel_close(vol(&s), v, 1e-9));
    let (a, b) = bbox(solid(&s, part));
    assert!(
        a.distance(lo + v3(10.0, 0.0, 0.0)) < 1e-6 && b.distance(hi + v3(10.0, 0.0, 0.0)) < 1e-6
    );
    trail.push(mark(&s));

    s.click_empty();
    run(&mut s, "part_symmetry");
    activate_box(&mut s, "f_sym_reference");
    click_named(&mut s, "yz plane");
    ok(&mut s, "symmetry");
    assert_valid(&s, part);
    assert!(rel_close(vol(&s), v, 1e-9));
    let (a, b) = bbox(solid(&s, part));
    assert!(
        (a.x + hi.x + 10.0).abs() < 1e-6 && (b.x + lo.x + 10.0).abs() < 1e-6,
        "{a} {b}"
    );
    trail.push(mark(&s));

    s.click_empty();
    run(&mut s, "part_scaling");
    activate_box(&mut s, "f_scale_reference");
    click_vertex(&mut s, v3(-10.0, 0.0, 0.0), false);
    s.set_field(
        "f_scale_ratio",
        kangal_core::command::FieldValue::Number(2.0),
    );
    let n = note(&s, "f_transform_state");
    match try_ok(&mut s) {
        Ok(()) => {
            assert_valid(&s, part);
            assert!(
                rel_close(vol(&s), 8.0 * v, 1e-6),
                "{} vs {}",
                vol(&s),
                8.0 * v
            );
            trail.push(mark(&s));
        }
        Err(e) => panic!("scaling refused: {e}; note {n:?}"),
    }
    undo_redo_trail(&mut s, &trail);
}

#[test]
fn multibody_round_trips() {
    let mut s = Session::new();
    multi_body(&mut s);
    let v = vol(&s);
    check_reopen(&s, v);
    check_replay(&s, v);
    check_exports(&mut s, v, 3e-3);
}

/// A sphere: a half disk revolved about its diameter. It works, and the Shaft
/// help says so.
#[test]
fn multibody_sphere_by_shaft() {
    let mut s = Session::new();
    let sk = sketch_on(&mut s, "xy plane");
    run(&mut s, "arc");
    s.point(v2(0.0, 0.0), SNAP);
    s.point(v2(0.0, -15.0), SNAP);
    s.point(v2(0.0, 15.0), SNAP);
    line(&mut s, v2(0.0, 15.0), v2(0.0, -15.0));
    axis(&mut s, v2(0.0, -20.0), v2(0.0, 20.0));
    exit(&mut s);
    start_on(&mut s, "shaft", sk);
    let n = note(&s, "f_revolve_state");
    assert!(try_ok(&mut s).is_ok(), "the half disk revolves: {n:?}");
    let body = main_body(&s);
    assert_valid(&s, body);
    assert_volume(&s, body, 4.0 / 3.0 * PI * 15f64.powi(3), 1e-6);
}

// ---- 7. Reference-driven part ----------------------------------------------------

/// The Reading rows of the open dialog: (key, value).
fn readings(s: &Session) -> Vec<(&'static str, f64)> {
    s.dialog()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|f| match f.value {
            kangal_core::command::FieldValue::Reading { value, .. } => Some((f.key, value)),
            _ => None,
        })
        .collect()
}

fn ref_volume(height: f64) -> f64 {
    80.0 * 60.0 * height - 10.0 * 60.0 * height - PI * 25.0 * height
}

#[test]
fn reference_part_builds_and_measures() {
    let mut s = Session::new();
    let r = timed("reference part build", || reference_part(&mut s));
    assert!(r.remove.is_ok(), "{:?}", r.remove);
    let body = main_body(&s);
    assert_valid(&s, body);
    eprintln!(
        "reference part counts {:?}, lumps {}",
        counts(solid(&s, body)),
        solid(&s, body).lumps.len()
    );
    assert_volume(&s, body, REF_VOLUME, 1e-6);
    assert_box(&s, body, v3(0.0, 0.0, 0.0), v3(80.0, 60.0, 70.0), 1e-6);
    assert_eq!(
        solid(&s, body).lumps.len(),
        2,
        "the slab cuts the block in two"
    );

    // Measure Between: the tilted plane and the xy plane are 30 degrees apart.
    s.click_empty();
    run(&mut s, "measure_between");
    s.click(r.tilted, false);
    let xy = id(&s, "xy plane");
    s.click(xy, false);
    let m = readings(&s);
    eprintln!("measure between tilted / xy: {m:?}");
    assert!(
        m.iter().any(|(_, v)| (v - 30f64.to_radians()).abs() < 1e-9),
        "an angle of 30 degrees: {m:?}"
    );
    s.cancel();
    // Measure Item on the bore: radius 5.
    s.click_empty();
    run(&mut s, "measure_item");
    click_face(&mut s, v3(25.0, 30.0, 35.0), false);
    let m = readings(&s);
    eprintln!("measure item bore: {m:?}");
    assert!(
        m.iter().any(|(_, v)| (v - 5.0).abs() < 1e-9),
        "radius 5: {m:?}"
    );
    s.cancel();
}

#[test]
fn reference_part_follows_its_references() {
    let mut s = Session::new();
    let r = reference_part(&mut s);
    let body = main_body(&s);
    let mut trail = vec![mark(&s)];
    // The point the upper plane goes through: z 70 -> 80. The raise, the
    // intersected section of the slab follow; the bore starts at the axis
    // system (z = 70, Point.4), so it stays 70 deep and leaves a roof.
    let p5 = id(&s, "Point.5");
    timed("edit point", || {
        s.click_empty();
        s.activate(p5);
        length(&mut s, "f_pt_z", 80.0);
        ok(&mut s, "point redefinition");
    });
    eprintln!("after P5 z = 80: {:?}, volume {}", errors(&s), vol(&s));
    assert_valid(&s, body);
    assert_volume(&s, body, ref_volume(80.0) + PI * 25.0 * 10.0, 1e-6);
    trail.push(mark(&s));
    // Deactivate the Remove: the slab is back.
    let remove = r.remove.clone().unwrap();
    toggle(&mut s, "deactivate", remove);
    assert_valid(&s, body);
    assert_volume(&s, body, 80.0 * 60.0 * 80.0 - PI * 25.0 * 70.0, 1e-6);
    trail.push(mark(&s));
    toggle(&mut s, "activate", remove);
    trail.push(mark(&s));
    undo_redo_trail(&mut s, &trail);
}

#[test]
fn reference_part_round_trips() {
    let mut s = Session::new();
    reference_part(&mut s);
    check_reopen(&s, REF_VOLUME);
    check_replay(&s, REF_VOLUME);
    check_exports(&mut s, REF_VOLUME, 2e-3);
}

// ---- dress-ups on the finished parts ---------------------------------------------

/// A dress-up on a finished part must be made (or refused with a reason in
/// the dialog) and leave a valid solid whose volume changed the right way.
fn dress(
    s: &mut Session,
    result: Result<kangal_core::doc::FeatureId, String>,
    before: f64,
    grows: bool,
) {
    let body = main_body(s);
    match result {
        Ok(_) => {
            assert_valid(s, body);
            let after = vol(s);
            assert!(
                if grows {
                    after > before
                } else {
                    after < before
                },
                "volume {before} -> {after}"
            );
        }
        Err(e) => panic!("refused: {e}"),
    }
}

#[test]
fn bracket_fillets_on_the_counterbores() {
    let mut s = Session::new();
    bracket(&mut s);
    let v = vol(&s);
    let r = fillet(
        &mut s,
        &[
            complex::on_ring_at(v3(30.0, 8.0, 20.0), 7.0, 30.0),
            complex::on_ring_at(v3(60.0, 8.0, 20.0), 7.0, 30.0),
        ],
        1.0,
    );
    dress(&mut s, r, v, false);
}

#[test]
fn bracket_fillet_around_the_slot() {
    let mut s = Session::new();
    bracket(&mut s);
    let v = vol(&s);
    // One edge of the slot's rim on x = 0: tangency takes the whole rim.
    let r = fillet(&mut s, &[v3(0.0, 31.0, 20.0)], 1.0);
    dress(&mut s, r, v, false);
}

#[test]
fn bracket_chamfer_of_the_rib_edges() {
    let mut s = Session::new();
    bracket(&mut s);
    let v = vol(&s);
    // The rib's sloping face meets its z = 6 face along the hypotenuse.
    let r = chamfer(&mut s, &[v3(24.0, 24.0, 6.0)], 1.0);
    dress(&mut s, r, v, false);
}

#[test]
fn bracket_fillet_of_the_outer_corner() {
    let mut s = Session::new();
    bracket(&mut s);
    let v = vol(&s);
    let r = fillet(&mut s, &[v3(0.0, 0.0, 20.0)], 10.0);
    dress(&mut s, r, v, false);
    let pi = std::f64::consts::PI;
    assert_volume(&s, main_body(&s), v - 40.0 * 100.0 * (1.0 - pi / 4.0), 1e-6);
}

#[test]
fn flange_rim_fillets() {
    let mut s = Session::new();
    flange(&mut s);
    let v = vol(&s);
    let r = fillet(
        &mut s,
        &[on_ring(60.0, 0.0, 100.0), on_ring(60.0, 12.0, 100.0)],
        2.0,
    );
    dress(&mut s, r, v, false);
    let removed = 2.0 * complex::ring_fillet(2.0, 60.0, -1.0);
    assert_volume(&s, main_body(&s), v - removed, 1e-6);
}

#[test]
fn flange_bolt_hole_chamfers() {
    let mut s = Session::new();
    flange(&mut s);
    let v = vol(&s);
    let pts: Vec<_> = (0..6)
        .map(|k| {
            let a = (k as f64 * 60.0).to_radians();
            let c = v3(45.0 * a.cos(), 12.0, 45.0 * a.sin());
            complex::on_ring_at(c, 4.5, 30.0)
        })
        .collect();
    let r = chamfer(&mut s, &pts, 0.5);
    dress(&mut s, r, v, false);
    let one = complex::ring_chamfer(0.5, 4.5, 1.0);
    assert_volume(&s, main_body(&s), v - 6.0 * one, 1e-6);
}

#[test]
fn housing_inner_corner_fillets() {
    let mut s = Session::new();
    housing_shell(&mut s);
    let v = vol(&s);
    // The cavity's vertical inner edges (concave): material is added.
    let r = fillet(
        &mut s,
        &[
            v3(4.0, 4.0, 25.0),
            v3(96.0, 4.0, 25.0),
            v3(96.0, 56.0, 25.0),
            v3(4.0, 56.0, 25.0),
        ],
        3.0,
    );
    dress(&mut s, r, v, true);
}

/// The kernel's fillet does not trim against a face it runs into (a boss 1 mm
/// from the wall); a full fillet would end on the boss. Refused with a clear reason
/// in the dialog.
#[test]
#[ignore = "not built yet: a fillet that runs into a neighbouring boss is refused"]
fn housing_floor_fillet_next_to_a_boss() {
    let mut s = Session::new();
    housing_shell(&mut s);
    let v = vol(&s);
    // The floor's edge along the back wall (y = 56): the bosses stand 1 mm
    // from the walls, closer than the radius.
    let r = fillet(&mut s, &[v3(50.0, 56.0, 6.0)], 2.0);
    dress(&mut s, r, v, true);
}

/// A lens profile: an arc centred 5 mm from the axis, radius 10, from -60 to
/// +60 degrees (the arc stays 10..15 mm from the axis), closed by a line.
/// Returns the sketch.
fn lens_profile(s: &mut Session) -> kangal_core::doc::FeatureId {
    sketch_on(s, "xy plane");
    let h = 10.0 * (60f64).to_radians().sin();
    run(s, "arc");
    s.point(v2(5.0, 0.0), SNAP);
    s.point(v2(10.0, -h), SNAP);
    s.point(v2(10.0, h), SNAP);
    line(s, v2(10.0, h), v2(10.0, -h));
    axis(s, v2(0.0, -20.0), v2(0.0, 20.0));
    exit(s)
}

/// Only a circle that touches the axis is refused, and the dialog says what is
/// wrong with it.
#[test]
fn shaft_of_a_circle_that_touches_the_axis_is_refused_with_the_reason() {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane");
    run(&mut s, "circle");
    s.point(v2(10.0, 0.0), SNAP);
    s.point(v2(20.0, 0.0), SNAP);
    axis(&mut s, v2(0.0, -20.0), v2(0.0, 20.0));
    let sk = exit(&mut s);
    start_on(&mut s, "shaft", sk);
    let n = note(&s, "f_revolve_state").expect("the dialog explains");
    for words in ["touches the axis", "pinched"] {
        assert!(n.contains(words), "{words:?} in {n}");
    }
    assert!(try_ok(&mut s).is_err());
}

/// A lens profile whose arc stays on one side of the axis but whose circle
/// crosses it (centre 5 mm from the axis, radius 10): a barrel-like ring that
/// revolves to an exact free-form face.
#[test]
fn shaft_of_an_arc_whose_circle_crosses_the_axis() {
    let mut s = Session::new();
    let sk = lens_profile(&mut s);
    start_on(&mut s, "shaft", sk);
    let n = note(&s, "f_revolve_state");
    assert!(try_ok(&mut s).is_ok(), "refused: {n:?}");
    let theta = 120f64.to_radians();
    let area = 50.0 * (theta - theta.sin());
    let xbar = 5.0 + 40.0 * (theta / 2.0).sin().powi(3) / (3.0 * (theta - theta.sin()));
    let body = main_body(&s);
    assert_valid(&s, body);
    assert_volume(&s, body, 2.0 * PI * xbar * area, 1e-6);
}
