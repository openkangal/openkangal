// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cutting-surface tools, driven through the session like a user: Split
//! and Trim of Surface Design, Split, Thick Surface and Close Surface
//! of Part Design. The numbers are reference values for the same inputs
//! (docs/design/cutting-tools.md).

use crate::command::{FieldValue, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::BodyKind;
use kangal_kernel::measure::sheet_properties;
use kangal_kernel::tess::tessellate;

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn last(s: &Session) -> FeatureId {
    match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    }
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

#[track_caller]
fn near(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * (1.0 + b.abs()), "{a} vs {b}");
}

/// OK, accepted; the new feature.
#[track_caller]
fn ok(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None, "OK accepted");
    assert!(s.active_id().is_none(), "the dialog closed");
    let id = last(s);
    s.click_empty();
    id
}

/// A sketch on `plane` holding `curves`.
fn sketch_of(s: &mut Session, plane: &str, curves: &[SketchEntity]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let p = id_of(s, plane);
    s.click(p, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    s.click_empty();
    id
}

/// The line from `a` to `b` on the xy plane extruded 20 up: a sheet whose
/// normal is the line's direction crossed with z.
fn wall(s: &mut Session, a: DVec2, b: DVec2) -> FeatureId {
    let sketch = sketch_of(s, "xy plane", &[SketchEntity::Line { a, b }]);
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(20.0));
    ok(s)
}

fn area(s: &Session, feature: FeatureId) -> f64 {
    let shape = s.cx.build.shape(feature).expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Sheet));
    sheet_properties(&shape.solid).unwrap().area
}

/// The volume of the body's solid.
fn volume(s: &Session) -> f64 {
    let body = id_of(s, "PartBody");
    tessellate(&s.cx.build.body(body).expect("a solid").solid).volume()
}

/// A 40 x 20 x 10 block padded from a sketch on the xy plane.
fn block(s: &mut Session) {
    let p = [v(0.0, 0.0), v(40.0, 0.0), v(40.0, 20.0), v(0.0, 20.0)];
    let lines: Vec<SketchEntity> = (0..4)
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect();
    let sketch = sketch_of(s, "xy plane", &lines);
    s.click(sketch, false);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    ok(s);
}

#[test]
fn every_dialog_opens_empty_and_ok_says_what_is_missing() {
    for (command, missing) in [
        ("gsd_split", "err_gsd_split_no_element"),
        ("gsd_trim", "err_gsd_trim_no_first"),
        ("pd_split", "err_pd_split_no_cutter"),
        ("pd_thick_surface", "err_pd_thick_surface_no_surface"),
        ("pd_close_surface", "err_pd_close_surface_no_surface"),
    ] {
        let mut s = Session::new();
        if command == "pd_split" {
            block(&mut s);
        }
        s.click_empty();
        assert!(s.run(command), "{command}");
        assert!(s.dialog().is_some(), "{command}: the dialog is open");
        assert_eq!(s.error, None, "{command}: an empty box is no error");
        s.ok();
        assert_eq!(s.error, Some(missing), "{command}");
        assert!(s.dialog().is_some(), "{command}: the dialog stays open");
        s.cancel();
    }
}

/// The face of `feature`'s solid whose plane has normal `n` and holds `p`.
fn face_at(s: &Session, feature: FeatureId, n: DVec3, p: DVec3) -> SubRef {
    let shape = s.cx.build.shape(feature).unwrap();
    let f = shape
        .solid
        .faces
        .iter()
        .position(|f| {
            f.plane().is_some_and(|q| {
                (q.normal() - n).length() < 1e-9 && q.normal().dot(p - q.origin).abs() < 1e-9
            })
        })
        .expect("a face");
    SubRef::Face(f)
}

/// A pick that fills a box hands
/// over to the next empty box, and the cutting element box takes a plane,
/// a planar face of a solid and a face of a surface (standing for the
/// whole surface).
#[test]
fn a_filled_box_hands_over_and_the_cutter_takes_a_plane_a_face_or_a_surface() {
    let mut s = Session::new();
    block(&mut s);
    let pad = id_of(&s, "Pad.1");
    // A wall at y = 10 from x = -10 to 50, normal -y, through the block.
    let element = wall(&mut s, v(-10.0, 10.0), v(50.0, 10.0));
    let across = wall(&mut s, v(15.0, 0.0), v(15.0, 20.0));
    let yz = id_of(&s, "yz plane");
    let face = face_at(&s, pad, DVec3::X, DVec3::new(40.0, 10.0, 5.0));
    // The kept side is the cutter's normal side (+x each time).
    let picks: [(&dyn Fn(&mut Session), f64); 3] = [
        (&|s: &mut Session| s.click(yz, false), 1000.0),
        (&|s: &mut Session| s.click_sub(pad, face, false), 200.0),
        (
            &|s: &mut Session| s.click_sub(across, SubRef::Face(0), false),
            700.0,
        ),
    ];
    for (pick, kept) in picks {
        assert!(s.run("gsd_split"));
        s.click(element, false);
        pick(&mut s);
        let split = ok(&mut s);
        near(area(&s, split), kept, 1e-6);
    }
    // Trim: the second pick fills the second box.
    assert!(s.run("gsd_trim"));
    s.click(element, false);
    s.click_sub(across, SubRef::Face(0), false);
    let trim = ok(&mut s);
    match &s.cx.doc.feature(trim).unwrap().kind {
        crate::doc::FeatureKind::Trim(t) => {
            assert_eq!(t.first, Some(crate::doc::Reference::Plane(element)));
            assert_eq!(t.second, Some(crate::doc::Reference::Plane(across)));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_surface_split_by_a_surface_keeps_either_side() {
    let mut s = Session::new();
    // Reference: a wall of 800 mm² cut by a wall across it at x = 15 (normal
    // +x): 500 on the cutter's side, 300 on the other.
    let element = wall(&mut s, v(0.0, 0.0), v(40.0, 0.0));
    let cutter = wall(&mut s, v(15.0, -10.0), v(15.0, 10.0));
    assert!(s.run("gsd_split"));
    s.click(element, false);
    s.click(cutter, false);
    assert!(s.preview.is_some(), "the kept piece is previewed");
    let split = ok(&mut s);
    assert_eq!(s.cx.doc.feature(split).unwrap().name, "Split.1");
    near(area(&s, split), 500.0, 1e-6);
    assert!(
        s.cx.doc.feature(element).unwrap().hidden,
        "the element is hidden"
    );
    assert!(!s.cx.doc.feature(cutter).unwrap().hidden);
    // Redefined to the other side.
    s.activate(split);
    s.set_field("f_gsd_split_other", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    near(area(&s, split), 300.0, 1e-6);
    // Saved and opened, it is the same.
    let json = s.cx.doc.to_json_at(None);
    let mut t = Session::new();
    assert!(t.opened(&json, None));
    near(area(&t, split), 300.0, 1e-6);
}

/// A list of cutting elements, each keeping its own side; Keep both sides makes
/// a second Split of the other side.
#[test]
fn a_split_by_two_planes_and_keep_both_sides() {
    let mut s = Session::new();
    let element = wall(&mut s, v(0.0, 0.0), v(40.0, 0.0));
    let first = wall(&mut s, v(15.0, -10.0), v(15.0, 10.0));
    let second = wall(&mut s, v(30.0, -10.0), v(30.0, 10.0));
    assert!(s.run("gsd_split"));
    s.click(element, false);
    s.click(first, false);
    s.click(second, false);
    // Other side acts on the last cutting element clicked: the strip
    // between the two walls stays, 15 by 20.
    s.set_field("f_gsd_split_other", FieldValue::Bool(true));
    let split = ok(&mut s);
    near(area(&s, split), 300.0, 1e-6);
    let FeatureKind::SurfaceSplit(x) = &s.cx.doc.feature(split).unwrap().kind else {
        panic!("a Split");
    };
    assert_eq!(x.more.len(), 1);
    assert!(!x.other_side && x.more[0].other_side);
    // Keep both sides: Split.2 and Split.3, the two sides of one wall.
    let other = wall(&mut s, v(0.0, 5.0), v(40.0, 5.0));
    assert!(s.run("gsd_split"));
    s.click(other, false);
    s.click(first, false);
    s.set_field("f_gsd_split_both", FieldValue::Bool(true));
    // The Split the dialog made is the one selected; the other side
    // follows it.
    let front = ok(&mut s);
    assert_eq!(s.cx.doc.feature(front).unwrap().name, "Split.2");
    near(area(&s, front), 500.0, 1e-6);
    let back = id_of(&s, "Split.3");
    near(area(&s, back), 300.0, 1e-6);
}

#[test]
fn two_surfaces_trimmed_by_each_other_make_one_surface() {
    let mut s = Session::new();
    let first = wall(&mut s, v(0.0, 0.0), v(40.0, 0.0));
    let second = wall(&mut s, v(15.0, -10.0), v(15.0, 10.0));
    assert!(s.run("gsd_trim"));
    s.click(first, false);
    s.click(second, false);
    let trim = ok(&mut s);
    assert_eq!(s.cx.doc.feature(trim).unwrap().name, "Trim.1");
    // Reference (orientations 1, 1): 500 of the first and 200 of the second.
    near(area(&s, trim), 700.0, 1e-6);
    let shape = s.cx.build.shape(trim).unwrap();
    assert_eq!(shape.solid.shells.len(), 1, "joined into one surface");
    // Both others: 300 + 200.
    s.activate(trim);
    s.set_field("f_gsd_trim_other_first", FieldValue::Bool(true));
    s.set_field("f_gsd_trim_other_second", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    near(area(&s, trim), 500.0, 1e-6);
    assert!(s.cx.doc.feature(first).unwrap().hidden);
    assert!(s.cx.doc.feature(second).unwrap().hidden);
}

#[test]
fn a_block_split_by_a_plane_keeps_the_positive_side_then_the_other() {
    let mut s = Session::new();
    block(&mut s);
    // A plane 15 from the yz plane.
    let yz = id_of(&s, "yz plane");
    assert!(s.run("ref_plane"));
    s.click(yz, false);
    s.set_field("f_pl_offset", FieldValue::Length(15.0));
    let plane = ok(&mut s);
    assert!(s.run("pd_split"));
    s.click(plane, false);
    let split = ok(&mut s);
    assert_eq!(s.cx.doc.feature(split).unwrap().name, "Split.1");
    // Reference: 5000 on the side of the plane's normal, 3000 on the other.
    near(volume(&s), 5000.0, 1e-6);
    s.activate(split);
    s.set_field("f_pd_split_other", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    near(volume(&s), 3000.0, 1e-6);
    // Undo goes back to the first side.
    assert!(s.run("undo"));
    near(volume(&s), 5000.0, 1e-6);
}

/// The length of a curve result.
fn length(s: &Session, feature: FeatureId) -> f64 {
    let shape = s.cx.build.shape(feature).expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Wire));
    shape
        .solid
        .edges
        .iter()
        .map(|e| kangal_kernel::measure::curve_length(&e.curve, e.t0, e.t1).value)
        .sum()
}

/// A curve split by a point, a curve or several points keeps the piece from its
/// start to the first cut, Other side the piece from the last cut to its end
/// (for example, a line 30 long cut at 10 keeps 10 or 20; cut at 10 and 20
/// it keeps 0-10 or 20-30).
#[test]
fn a_curve_split_by_points_or_a_curve_keeps_the_start_or_the_end() {
    let mut s = Session::new();
    let line = |a: DVec2, b: DVec2| SketchEntity::Line { a, b };
    let element = sketch_of(&mut s, "xy plane", &[line(v(0.0, 0.0), v(30.0, 0.0))]);
    let point = sketch_of(
        &mut s,
        "xy plane",
        &[SketchEntity::Point { p: v(10.0, 0.0) }],
    );
    assert!(s.run("gsd_split"));
    s.click(element, false);
    s.click(point, false);
    let split = ok(&mut s);
    near(length(&s, split), 10.0, 1e-9);
    s.activate(split);
    s.set_field("f_gsd_split_other", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    near(length(&s, split), 20.0, 1e-9);
    // Cut by a slanted line crossing at x = 15.
    let across = sketch_of(&mut s, "xy plane", &[line(v(10.0, -5.0), v(20.0, 5.0))]);
    assert!(s.run("gsd_split"));
    s.click(element, false);
    s.click(across, false);
    let by_curve = ok(&mut s);
    near(length(&s, by_curve), 15.0, 1e-9);
    // Two points: the middle piece goes.
    let two = sketch_of(
        &mut s,
        "xy plane",
        &[
            SketchEntity::Point { p: v(10.0, 0.0) },
            SketchEntity::Point { p: v(20.0, 0.0) },
        ],
    );
    assert!(s.run("gsd_split"));
    s.click(element, false);
    s.click(two, false);
    let by_two = ok(&mut s);
    near(length(&s, by_two), 10.0, 1e-9);
    let shape = s.cx.build.shape(by_two).unwrap();
    let e = &shape.solid.edges[0];
    assert!(e.eval(e.t1).distance(DVec3::new(10.0, 0.0, 0.0)) < 1e-9);
    s.activate(by_two);
    s.set_field("f_gsd_split_other", FieldValue::Bool(true));
    s.ok();
    let shape = s.cx.build.shape(by_two).unwrap();
    let e = &shape.solid.edges[0];
    assert!(e.eval(e.t0).distance(DVec3::new(20.0, 0.0, 0.0)) < 1e-9);
    // A curve the cutter does not reach is refused.
    let far = sketch_of(&mut s, "xy plane", &[line(v(40.0, -5.0), v(40.0, 5.0))]);
    assert!(s.run("gsd_split"));
    s.click(element, false);
    s.click(far, false);
    s.ok();
    assert_eq!(s.error, Some("err_cut_no_intersection"));
}

/// Two crossing curves trimmed by each other: each keeps the piece from its
/// start (orientation 1) or, with Other side, to its end, joined into one curve
/// (reference: 20, 30, 30, 40).
#[test]
fn two_curves_trimmed_by_each_other_make_one_curve() {
    let mut s = Session::new();
    let line = |a: DVec2, b: DVec2| SketchEntity::Line { a, b };
    let first = sketch_of(&mut s, "xy plane", &[line(v(0.0, 0.0), v(30.0, 0.0))]);
    let second = sketch_of(&mut s, "xy plane", &[line(v(10.0, -10.0), v(10.0, 20.0))]);
    assert!(s.run("gsd_trim"));
    s.click(first, false);
    s.click(second, false);
    let trim = ok(&mut s);
    near(length(&s, trim), 20.0, 1e-9);
    let shape = s.cx.build.shape(trim).unwrap();
    assert!(kangal_kernel::check::check_wire(&shape.solid).is_ok());
    for (other_first, other_second, want) in
        [(true, false, 30.0), (false, true, 30.0), (true, true, 40.0)]
    {
        s.activate(trim);
        s.set_field("f_gsd_trim_other_first", FieldValue::Bool(other_first));
        s.set_field("f_gsd_trim_other_second", FieldValue::Bool(other_second));
        s.ok();
        assert_eq!(s.error, None);
        near(length(&s, trim), want, 1e-9);
    }
}

/// The Part Design and the surface Split are counted apart, so a surface Split after a
/// Part Design Split is `Split.1` too; the next of each kind goes on
/// from its own number.
#[test]
fn part_design_and_gsd_splits_count_apart() {
    let mut s = Session::new();
    block(&mut s);
    let yz = id_of(&s, "yz plane");
    assert!(s.run("ref_plane"));
    s.click(yz, false);
    s.set_field("f_pl_offset", FieldValue::Length(15.0));
    let plane = ok(&mut s);
    assert!(s.run("pd_split"));
    s.click(plane, false);
    let pd = ok(&mut s);
    assert_eq!(s.cx.doc.feature(pd).unwrap().name, "Split.1");
    let element = wall(&mut s, v(0.0, 40.0), v(40.0, 40.0));
    let cutter = wall(&mut s, v(15.0, 30.0), v(15.0, 50.0));
    assert!(s.run("gsd_split"));
    s.click(element, false);
    s.click(cutter, false);
    let gsd = ok(&mut s);
    assert_eq!(s.cx.doc.feature(gsd).unwrap().name, "Split.1");
    assert!(s.run("gsd_split"));
    s.click(cutter, false);
    s.click(element, false);
    let next = ok(&mut s);
    assert_eq!(s.cx.doc.feature(next).unwrap().name, "Split.2");
}

#[test]
fn a_wall_thickened_two_and_one_is_a_slab_of_three() {
    let mut s = Session::new();
    let surface = wall(&mut s, v(0.0, 0.0), v(40.0, 0.0));
    assert!(s.run("pd_thick_surface"));
    s.click(surface, false);
    s.set_field("f_pd_thick_surface_first", FieldValue::Length(2.0));
    s.set_field("f_pd_thick_surface_second", FieldValue::Length(1.0));
    let thick = ok(&mut s);
    assert_eq!(s.cx.doc.feature(thick).unwrap().name, "ThickSurface.1");
    // Reference: 2400 mm³.
    near(volume(&s), 2400.0, 1e-6);
}

/// A bent wall, 40 and 30 long: 2 thick, its second face 4 by offsets of
/// its own, which the file keeps.
#[test]
fn a_bent_wall_with_one_thicker_face() {
    let mut s = Session::new();
    let run = [
        SketchEntity::Line {
            a: v(0.0, 0.0),
            b: v(40.0, 0.0),
        },
        SketchEntity::Line {
            a: v(40.0, 0.0),
            b: v(40.0, 30.0),
        },
    ];
    let sketch = sketch_of(&mut s, "xy plane", &run);
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(20.0));
    let walls = ok(&mut s);
    assert!(s.run("pd_thick_surface"));
    s.click(walls, false);
    s.set_field("f_pd_thick_surface_first", FieldValue::Length(1.0));
    s.set_field("f_pd_thick_surface_second", FieldValue::Length(1.0));
    s.set_field(
        "f_pd_thick_surface_others",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    let shape = s.cx.build.shape(walls).unwrap().clone();
    let across = (0..shape.solid.faces.len())
        .find(|&f| shape.solid.faces[f].normal(DVec2::ZERO).x.abs() > 0.5)
        .expect("the second wall");
    s.click_sub(walls, SubRef::Face(across), false);
    s.set_field("f_pd_thick_surface_other_first", FieldValue::Length(2.0));
    s.set_field("f_pd_thick_surface_other_second", FieldValue::Length(2.0));
    let thick = ok(&mut s);
    println!("volume {}", volume(&s));
    // Less the 2 x 1 they share, and the outer corner of 2 x 1.
    near(volume(&s), 20.0 * (80.0 + 120.0), 1e-6);
    let own = |s: &Session| match &s.cx.doc.feature(thick).unwrap().kind {
        FeatureKind::ThickSurface(x) => x.others.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(own(&s).len(), 1);
    let mut t = Session::new();
    assert!(t.opened(&s.document_text(), None));
    assert_eq!(own(&t), own(&s));
    near(volume(&t), 4000.0, 1e-6);
}

/// Two walls at a right angle, 1 thick each way: the outer corner is a square of
/// 1 or a quarter of a circle, or missing.
#[test]
fn a_bent_wall_has_its_outer_corner() {
    // Of the solid itself: triangles of a round corner lie inside it.
    let volume = |s: &Session| {
        let body = s.cx.build.body(id_of(s, "PartBody")).expect("a solid");
        let exact = crate::measure::solid_properties(&body.solid);
        exact.expect("measurable").volume
    };
    let mut s = Session::new();
    let run = [
        SketchEntity::Line {
            a: v(0.0, 0.0),
            b: v(40.0, 0.0),
        },
        SketchEntity::Line {
            a: v(40.0, 0.0),
            b: v(40.0, 30.0),
        },
    ];
    let sketch = sketch_of(&mut s, "xy plane", &run);
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(20.0));
    let walls = ok(&mut s);
    assert!(s.run("pd_thick_surface"));
    s.click(walls, false);
    s.set_field("f_pd_thick_surface_first", FieldValue::Length(1.0));
    s.set_field("f_pd_thick_surface_second", FieldValue::Length(1.0));
    let thick = ok(&mut s);
    // 40 x 2 and 30 x 2, less the 1 x 1 they share, 20 high.
    let open = 20.0 * (80.0 + 60.0 - 1.0);
    // A new one begins mitred.
    near(volume(&s), open + 20.0, 1e-6);
    let quarter = std::f64::consts::FRAC_PI_4;
    for (selected, corner) in [(2, quarter), (0, 0.0), (1, 1.0)] {
        s.activate(thick);
        let options = &[
            "w_thick_corners_open",
            "w_thick_corners_mitred",
            "w_thick_corners_round",
        ];
        s.set_field(
            "f_pd_thick_surface_corners",
            FieldValue::Choice { options, selected },
        );
        ok(&mut s);
        near(volume(&s), open + 20.0 * corner, 1e-6);
        let mut t = Session::new();
        assert!(t.opened(&s.document_text(), None));
        near(volume(&t), volume(&s), 1e-9);
    }
}

/// The blades of a wheel are thick surfaces: a pattern takes the last one made,
/// and the volume is that of all copies, also with the specifications kept.
#[test]
fn a_thick_surface_is_copied_by_a_circular_pattern() {
    for keep in [false, true] {
        let mut s = Session::new();
        let surface = wall(&mut s, v(10.0, 0.0), v(40.0, 0.0));
        assert!(s.run("pd_thick_surface"));
        s.click(surface, false);
        s.set_field("f_pd_thick_surface_first", FieldValue::Length(2.0));
        s.set_field("f_pd_thick_surface_second", FieldValue::Length(1.0));
        let thick = ok(&mut s);
        assert!(s.run("circ_pattern"));
        s.click_frame(
            crate::reference::FrameRef::origin(crate::reference::FramePart::Z),
            false,
        );
        s.set_field(
            "f_cp_mode",
            FieldValue::Choice {
                options: crate::commands::ANGULAR_MODES,
                selected: crate::doc::AngularMode::ALL
                    .iter()
                    .position(|m| *m == crate::doc::AngularMode::CompleteCrown)
                    .unwrap(),
            },
        );
        s.set_field(
            "f_cp_instances",
            FieldValue::Integer {
                value: 4,
                min: 1,
                max: 1000,
            },
        );
        s.set_field("f_pat_keep_specs", FieldValue::Bool(keep));
        let crown = ok(&mut s);
        let kind = &s.cx.doc.feature(crown).unwrap().kind;
        assert_eq!(kind.pattern_objects(), [thick]);
        near(volume(&s), 4.0 * 30.0 * 20.0 * 3.0, 1e-6);
    }
}

#[test]
fn a_tube_closed_into_a_cylinder() {
    let mut s = Session::new();
    let circle = sketch_of(
        &mut s,
        "xy plane",
        &[SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 5.0,
        }],
    );
    s.click(circle, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(20.0));
    let tube = ok(&mut s);
    assert!(s.run("pd_close_surface"));
    s.click(tube, false);
    let close = ok(&mut s);
    assert_eq!(s.cx.doc.feature(close).unwrap().name, "CloseSurface.1");
    // The two openings are capped: 1570.80 mm³.
    near(volume(&s), 1570.80, 2e-3);
}

/// A body begun with a Close Surface holds positive material, so a Pocket after
/// it removes (it was taken for a body begun with a pocket, and the pocket was
/// added).
#[test]
fn a_pocket_after_a_close_surface_removes_material() {
    let mut s = Session::new();
    let circle = sketch_of(
        &mut s,
        "xy plane",
        &[SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 5.0,
        }],
    );
    s.click(circle, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(20.0));
    let tube = ok(&mut s);
    assert!(s.run("pd_close_surface"));
    s.click(tube, false);
    ok(&mut s);
    let hole = sketch_of(
        &mut s,
        "xy plane",
        &[SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 2.0,
        }],
    );
    s.click(hole, false);
    assert!(s.run("pocket"));
    s.set_field("f_length", FieldValue::Length(5.0));
    s.set_field("f_reversed", FieldValue::Bool(true));
    ok(&mut s);
    near(volume(&s), 1570.80 - std::f64::consts::PI * 4.0 * 5.0, 2e-3);
}

/// A whole part: a block split by a plane (the other side
/// kept), a wall split by a wall, two walls trimmed and a wall thickened
/// the other way.
fn cutting_part() -> Session {
    let mut s = Session::new();
    block(&mut s);
    let yz = id_of(&s, "yz plane");
    assert!(s.run("ref_plane"));
    s.click(yz, false);
    s.set_field("f_pl_offset", FieldValue::Length(15.0));
    let plane = ok(&mut s);
    assert!(s.run("pd_split"));
    s.click(plane, false);
    s.set_field("f_pd_split_other", FieldValue::Bool(true));
    ok(&mut s);
    let a = wall(&mut s, v(0.0, 40.0), v(40.0, 40.0));
    let b = wall(&mut s, v(15.0, 30.0), v(15.0, 50.0));
    assert!(s.run("gsd_split"));
    s.click(a, false);
    s.click(b, false);
    ok(&mut s);
    let c = wall(&mut s, v(0.0, 80.0), v(40.0, 80.0));
    let d = wall(&mut s, v(15.0, 70.0), v(15.0, 90.0));
    assert!(s.run("gsd_trim"));
    s.click(c, false);
    s.click(d, false);
    ok(&mut s);
    let e = wall(&mut s, v(0.0, -40.0), v(40.0, -40.0));
    assert!(s.run("pd_thick_surface"));
    s.click(e, false);
    s.set_field("f_pd_thick_surface_first", FieldValue::Length(2.0));
    s.set_field("f_pd_thick_surface_second", FieldValue::Length(1.0));
    s.set_field("f_pd_thick_surface_flip", FieldValue::Bool(true));
    ok(&mut s);
    s
}

#[test]
fn a_saved_part_keeps_the_cutting_features() {
    let t = cutting_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
}
