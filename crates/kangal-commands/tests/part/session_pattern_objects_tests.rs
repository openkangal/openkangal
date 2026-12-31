// SPDX-License-Identifier: AGPL-3.0-or-later
//! Patterns and dress-ups as the objects of a Mirror or pattern, and dress-ups
//! a Delete keeps, driven through the session like a user: volumes against
//! hand values, undo / redo, save / open, an edit the copies follow
//! (docs/design/features.md §13 and §15).

use crate::command::{FieldValue, Pick};
use crate::doc::{ChamferMode, FeatureId, FeatureKind, LimitType};
use crate::naming::SubRef;
use crate::params::{ParamKind, ParamRef};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec3;
use kangal_kernel::brep::Curve;
use kangal_kernel::geom::Plane;
use std::f64::consts::PI;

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
    s.cx.doc.state.features.last().unwrap().id
}

fn body(s: &Session) -> FeatureId {
    s.cx.build.shapes[0].feature
}

/// The exact volume of the single solid, which must be valid.
fn volume(s: &Session) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    solid_volume(s)
}

fn solid_volume(s: &Session) -> f64 {
    assert_eq!(s.cx.build.shapes.len(), 1);
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    crate::measure::solid_properties(solid)
        .expect("measurable")
        .volume
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1.0)
}

/// A sketch on the plane feature `on` with `curves`, left at once.
fn sketch(
    s: &mut Session,
    on: FeatureId,
    curves: impl Fn(&Plane) -> Vec<SketchEntity>,
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(on, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let plane = s.cx.sketch_plane(id).unwrap();
    for c in curves(&plane) {
        s.cx.doc.sketch_mut(id).unwrap().add(c);
    }
    assert!(s.run("exit_sketch"));
    id
}

fn circle(p: &Plane, center: DVec3, radius: f64) -> SketchEntity {
    SketchEntity::Circle {
        center: p.project(center),
        radius,
    }
}

fn rect(p: &Plane, a: DVec3, b: DVec3) -> Vec<SketchEntity> {
    let (a, b) = (p.project(a), p.project(b));
    let q = [a, glam::DVec2::new(b.x, a.y), b, glam::DVec2::new(a.x, b.y)];
    (0..4)
        .map(|i| SketchEntity::Line {
            a: q[i],
            b: q[(i + 1) % 4],
        })
        .collect()
}

/// Runs `command` on the sketch just made with these fields, then OK.
fn extrude(s: &mut Session, command: &str, fields: &[(&str, FieldValue)]) -> FeatureId {
    assert!(s.run(command));
    for (key, value) in fields {
        s.set_field(key, *value);
    }
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    last(s)
}

fn offset_plane(s: &mut Session, base: FeatureId, offset: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(base, false);
    s.set_field("f_pl_offset", FieldValue::Length(offset));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

fn extension(kind: LimitType) -> FieldValue {
    FieldValue::Choice {
        options: crate::commands::HOLE_EXTENSIONS,
        selected: LimitType::ALL.iter().position(|k| *k == kind).unwrap(),
    }
}

/// The face of the body through the point `p`.
fn face_at(s: &Session, p: DVec3) -> usize {
    use kangal_kernel::measure::{closest, Target};
    let solid = &s.cx.build.shapes[0].solid;
    (0..solid.faces.len())
        .find(|&face| {
            closest(&Target::Point(p), &Target::Face { solid, face })
                .is_some_and(|c| c.distance < 1e-6)
        })
        .unwrap_or_else(|| panic!("no face at {p}"))
}

/// The circular edges of the body of radius `r` about the x axis at `x`.
fn ring(s: &Session, x: f64, r: f64) -> Vec<usize> {
    let solid = &s.cx.build.shapes[0].solid;
    (0..solid.edges.len())
        .filter(|&e| match &solid.edges[e].curve {
            Curve::Circle(c) => {
                (c.center - DVec3::new(x, 0.0, 0.0)).length() < 1e-6 && (c.radius - r).abs() < 1e-6
            }
            _ => false,
        })
        .collect()
}

// ---- Hand values (Dn = 25) ---------

const CUBE: f64 = 70.0 * 70.0 * 70.0;
const BOSS_R: f64 = 27.5;
const FLANGE_R: f64 = 45.0;

fn boss() -> f64 {
    PI * BOSS_R * BOSS_R * 30.0
}

fn flange() -> f64 {
    PI * FLANGE_R * FLANGE_R * 12.0
}

/// One bolt hole Ø11 through the 12 mm flange.
fn bolt() -> f64 {
    PI * 5.5 * 5.5 * 12.0
}

/// What a concave root fillet `f` adds around a boss of radius `a` on a
/// plane: the section f²(1 − π/4) turned about the axis (Pappus).
fn root_ring(a: f64, f: f64) -> f64 {
    let square = f * f * (a + f / 2.0);
    let quarter = PI * f * f / 4.0 * (a + f - 4.0 * f / (3.0 * PI));
    2.0 * PI * (square - quarter)
}

/// What a convex fillet `f` removes along the outer rim (radius `r`) of a
/// disc's end face: the corner section turned about the axis.
fn rim_fillet(r: f64, f: f64) -> f64 {
    let area = f * f * (1.0 - PI / 4.0);
    let c = f * (5.0 / 6.0 - PI / 4.0) / (1.0 - PI / 4.0);
    2.0 * PI * (r - c) * area
}

/// What a chamfer of legs `a` (radial, on the end face) and `b` (along the
/// bore) removes at the mouth of a bore of radius `r`.
fn mouth_chamfer(r: f64, a: f64, b: f64) -> f64 {
    2.0 * PI * (r + a / 3.0) * a * b / 2.0
}

/// The valve's +x port with Dn = 25: the 70 cube centred on the origin, the
/// boss Ø55 x 30 (Pad.2), the flange Ø90 x 12 (Pad.3), one bolt hole Ø11 on PCD
/// 70 (Hole.1), Circular Pattern 4 of it about the X axis (CircPattern.1), the
/// bore Ø25 Up to next through the cube (Hole.2).
fn valve_port() -> Session {
    let mut s = Session::new();
    let (xy, yz) = (id_of(&s, "xy plane"), id_of(&s, "yz plane"));
    sketch(&mut s, xy, |p| {
        rect(
            p,
            DVec3::new(-35.0, -35.0, 0.0),
            DVec3::new(35.0, 35.0, 0.0),
        )
    });
    extrude(
        &mut s,
        "pad",
        &[
            ("f_length", FieldValue::Length(35.0)),
            ("f_mirrored", FieldValue::Bool(true)),
        ],
    );
    let p35 = offset_plane(&mut s, yz, 35.0);
    sketch(&mut s, p35, |p| {
        vec![circle(p, DVec3::new(35.0, 0.0, 0.0), BOSS_R)]
    });
    extrude(&mut s, "pad", &[("f_length", FieldValue::Length(30.0))]);
    let p65 = offset_plane(&mut s, yz, 65.0);
    sketch(&mut s, p65, |p| {
        vec![circle(p, DVec3::new(65.0, 0.0, 0.0), FLANGE_R)]
    });
    extrude(&mut s, "pad", &[("f_length", FieldValue::Length(12.0))]);
    assert!(close(volume(&s), CUBE + boss() + flange(), 1e-12));
    // The bolt hole on the flange face at PCD 70, 15 deep (out past the
    // flange's back face into the air).
    s.click_empty();
    assert!(s.run("hole"));
    let at = DVec3::new(77.0, 0.0, 35.0);
    let (b, face) = (body(&s), face_at(&s, at));
    s.click_sub_at(b, SubRef::Face(face), at, false);
    s.set_field("f_hole_diameter", FieldValue::Length(11.0));
    s.set_field("f_hole_depth", FieldValue::Length(15.0));
    s.ok();
    assert_eq!(s.error, None, "the bolt hole was refused");
    let hole = last(&s);
    assert_eq!(s.cx.doc.feature(hole).unwrap().name, "Hole.1");
    assert!(close(volume(&s), CUBE + boss() + flange() - bolt(), 1e-9));
    s.click(hole, false);
    assert!(s.run("circ_pattern"));
    s.click_frame(
        crate::reference::FrameRef::origin(crate::reference::FramePart::X),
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
    s.ok();
    assert_eq!(s.error, None, "the bolt circle was refused");
    assert!(close(
        volume(&s),
        CUBE + boss() + flange() - 4.0 * bolt(),
        1e-9
    ));
    // The bore Up to next from the flange face: through the whole cube.
    let p77 = offset_plane(&mut s, yz, 77.0);
    s.click_empty();
    assert!(s.run("hole"));
    s.click(p77, false);
    s.set_field("f_hole_diameter", FieldValue::Length(25.0));
    s.set_field("f_hole_extension", extension(LimitType::UpToNext));
    s.ok();
    assert_eq!(s.error, None, "the bore was refused");
    assert_eq!(s.cx.doc.feature(last(&s)).unwrap().name, "Hole.2");
    s
}

/// The port of [`valve_port`] with the bore of radius `r`: before the
/// mirror (`sides` 1) or with its mirror (`sides` 2: both bores make one
/// through bore from x = −77 to 77).
fn port_volume(sides: f64, r: f64) -> f64 {
    let bore = if sides == 1.0 { 112.0 } else { 154.0 };
    CUBE + sides * (boss() + flange() - 4.0 * bolt()) - PI * r * r * bore
}

/// The valve's −x port made by a Mirror of the +x port's features about yz, a
/// circular pattern and dress-ups among them: every bolt hole and every
/// dress-up is mirrored; the order of the picks does not matter; undo / redo,
/// save / open and an edit of Dn that both bores follow.
#[test]
fn a_mirror_of_a_port_with_its_pattern_and_dress_ups() {
    let mut s = valve_port();
    let r = 12.5;
    assert!(close(volume(&s), port_volume(1.0, r), 1e-9));
    // The root fillet R4 (between the cube and the boss), R1 on the
    // flange's outer front edge, a chamfer 2 x 1 at the bore's mouth.
    let b = body(&s);
    let mut deltas = 0.0;
    for (x, radius, value) in [(35.0, BOSS_R, 4.0), (77.0, FLANGE_R, 1.0)] {
        let edges = ring(&s, x, radius);
        assert_eq!(edges.len(), 1, "the ring at x = {x}");
        let before = volume(&s);
        s.click_empty();
        assert!(s.run("edge_fillet"));
        s.set_field("f_fillet_radius", FieldValue::Length(value));
        s.click_sub(b, SubRef::Edge(edges[0]), false);
        s.ok();
        assert_eq!(s.error, None, "the fillet at x = {x} was refused");
        let delta = volume(&s) - before;
        let want = if x == 35.0 {
            root_ring(BOSS_R, 4.0)
        } else {
            -rim_fillet(FLANGE_R, 1.0)
        };
        assert!(close(delta, want, 1e-9), "{delta} vs {want}");
        deltas += delta;
    }
    let mouth = ring(&s, 77.0, r);
    assert_eq!(mouth.len(), 1);
    let before = volume(&s);
    s.click_empty();
    assert!(s.run("edge_chamfer"));
    s.click_sub(b, SubRef::Edge(mouth[0]), false);
    s.set_field(
        "f_chamfer_mode",
        FieldValue::Choice {
            options: crate::commands::CHAMFER_MODES,
            selected: 1,
        },
    );
    s.set_field("f_chamfer_length1", FieldValue::Length(2.0));
    s.set_field("f_chamfer_length2", FieldValue::Length(1.0));
    s.ok();
    assert_eq!(s.error, None, "the chamfer was refused");
    let chamfer = last(&s);
    assert!(matches!(
        &s.cx.doc.feature(chamfer).unwrap().kind,
        FeatureKind::Chamfer(c) if c.mode == ChamferMode::TwoLengths
    ));
    let cut = before - volume(&s);
    // Length 1 on the end face or along the bore: either way, the mirrored
    // chamfer must put it on the same face.
    let (wide, deep) = (mouth_chamfer(r, 2.0, 1.0), mouth_chamfer(r, 1.0, 2.0));
    assert!(
        close(cut, wide, 1e-9) || close(cut, deep, 1e-9),
        "{cut} vs {wide} / {deep}"
    );
    deltas -= cut;
    let single = volume(&s);
    assert!(close(single, port_volume(1.0, r) + deltas, 1e-9));

    // The Mirror: the features picked in another order than the tree's,
    // the hole and its pattern both.
    let names = [
        "Chamfer.1",
        "EdgeFillet.2",
        "Hole.2",
        "CircPattern.1",
        "Hole.1",
        "Pad.3",
        "Pad.2",
        "EdgeFillet.1",
    ];
    s.click_empty();
    for (k, name) in names.iter().enumerate() {
        s.click(id_of(&s, name), k > 0);
    }
    assert!(s.run("part_mirror"));
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    assert_eq!(s.field_text("f_pattern_state"), "");
    s.ok();
    assert_eq!(s.error, None, "the mirror was refused");
    let mirror = last(&s);
    let FeatureKind::Mirror(m) = &s.cx.doc.feature(mirror).unwrap().kind else {
        panic!("not a mirror")
    };
    assert_eq!(m.objects.len(), names.len());
    let both = volume(&s);
    let want = port_volume(2.0, r) + 2.0 * deltas;
    assert!(close(both, want, 1e-9), "{both} vs {want}");
    // The mirrored dress-ups are there: the root, rim and mouth rings at
    // −x are gone (filleted or chamfered), as at +x.
    for (x, radius) in [(35.0, BOSS_R), (77.0, FLANGE_R), (77.0, r)] {
        assert!(ring(&s, x, radius).is_empty(), "+x ring {radius} left");
        assert!(ring(&s, -x, radius).is_empty(), "−x ring {radius} left");
    }

    // Undo / redo, save / open.
    assert!(s.run("undo"));
    assert!(close(volume(&s), single, 1e-12));
    assert!(s.run("redo"));
    assert!(close(volume(&s), both, 1e-12));
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(close(volume(&t), both, 1e-12));

    // Dn drives the bore: 25 to 30, both bores and both mouth chamfers
    // follow.
    s.add_parameter(ParamKind::Length, Some("Dn"), Some("25"))
        .unwrap();
    let hole2 = id_of(&s, "Hole.2");
    s.set_formula(&ParamRef::feature(hole2, "Diameter"), "Dn")
        .unwrap();
    assert!(close(volume(&s), both, 1e-12));
    let dn = s.resolve_param("Dn").unwrap();
    s.set_parameter(&dn, "30").unwrap();
    let r2 = 15.0;
    let mouth2 = if close(cut, wide, 1e-9) {
        mouth_chamfer(r2, 2.0, 1.0)
    } else {
        mouth_chamfer(r2, 1.0, 2.0)
    };
    let fillets = deltas + cut;
    let want = port_volume(2.0, r2) + 2.0 * (fillets - mouth2);
    let edited = volume(&s);
    assert!(close(edited, want, 1e-9), "{edited} vs {want}");
    assert!(s.run("undo"));
    assert!(close(volume(&s), both, 1e-12));
}

/// A plain block with a boss on its top whose edge fillet sits at the
/// block's +x end: the mirror of the boss and the fillet about yz finds no
/// edge at −x (the block is not symmetric), so the copy of the fillet is
/// left out with a reason; the boss is still mirrored.
#[test]
fn a_mirrored_dress_up_without_its_edge_is_left_out_with_a_reason() {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    sketch(&mut s, xy, |p| {
        rect(p, DVec3::new(-10.0, 0.0, 0.0), DVec3::new(20.0, 10.0, 0.0))
    });
    extrude(&mut s, "pad", &[("f_length", FieldValue::Length(10.0))]);
    let top = offset_plane(&mut s, xy, 10.0);
    sketch(&mut s, top, |p| {
        rect(p, DVec3::new(5.0, 2.0, 10.0), DVec3::new(8.0, 8.0, 10.0))
    });
    let boss = extrude(&mut s, "pad", &[("f_length", FieldValue::Length(4.0))]);
    let base = volume(&s);
    assert!(close(base, 30.0 * 10.0 * 10.0 + 3.0 * 6.0 * 4.0, 1e-12));
    // The block's top edge at x = 20.
    let solid = &s.cx.build.shapes[0].solid;
    let edge = (0..solid.edges.len())
        .find(|&e| {
            let ed = &solid.edges[e];
            let (a, b) = (ed.eval(ed.t0), ed.eval(ed.t1));
            (a.x - 20.0).abs() < 1e-9
                && (b.x - 20.0).abs() < 1e-9
                && (a.z - 10.0).abs() < 1e-9
                && (b.z - 10.0).abs() < 1e-9
        })
        .unwrap();
    let b = body(&s);
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    s.click_sub(b, SubRef::Edge(edge), false);
    s.ok();
    assert_eq!(s.error, None);
    let fillet = last(&s);
    let filleted = volume(&s);
    assert!(close(base - filleted, 4.0 * (1.0 - PI / 4.0) * 10.0, 1e-9));
    s.click(boss, false);
    s.click(fillet, true);
    assert!(s.run("part_mirror"));
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    let note = s.field_text("f_pattern_state");
    assert_eq!(
        note,
        concat!(
            "Made without a copy of a fillet or chamfer (EdgeFillet.1 #2: ",
            "no edge of the copy lies where its edge would be)"
        )
    );
    s.ok();
    assert_eq!(s.error, None, "the mirror is made");
    let mirror = last(&s);
    // The boss is mirrored; the fillet's copy is not.
    assert!(close(solid_volume(&s), filleted + 3.0 * 6.0 * 4.0, 1e-9));
    assert_eq!(
        s.cx.build.error(mirror),
        Some("err_pattern_dress_up_left_out")
    );
    assert_eq!(s.cx.build.errors.len(), 1);
}

/// A copy of a pattern copies all its instances: a Rectangular Pattern of
/// a Mirror copies both sides.
#[test]
fn a_pattern_of_a_mirror_copies_both_sides() {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    sketch(&mut s, xy, |p| {
        rect(p, DVec3::new(-20.0, 0.0, 0.0), DVec3::new(20.0, 10.0, 0.0))
    });
    extrude(&mut s, "pad", &[("f_length", FieldValue::Length(10.0))]);
    let top = offset_plane(&mut s, xy, 10.0);
    sketch(&mut s, top, |p| {
        vec![circle(p, DVec3::new(5.0, 3.0, 10.0), 1.0)]
    });
    let pocket = extrude(&mut s, "pocket", &[("f_length", FieldValue::Length(4.0))]);
    let hole = PI * 4.0;
    s.click(pocket, false);
    assert!(s.run("part_mirror"));
    s.click(id_of(&s, "yz plane"), false);
    s.ok();
    assert_eq!(s.error, None);
    let mirror = last(&s);
    let block = 40.0 * 10.0 * 10.0;
    assert!(close(volume(&s), block - 2.0 * hole, 1e-12));
    // Two rows: the mirror (both holes) copied 4 along y.
    s.click(mirror, false);
    assert!(s.run("rect_pattern"));
    s.click_frame(
        crate::reference::FrameRef::origin(crate::reference::FramePart::Y),
        false,
    );
    let objects = s
        .dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == "f_pat_objects")
        .map(|f| f.value);
    assert!(matches!(
        objects,
        Some(FieldValue::Slot { filled: Some(Pick::Feature(m)), .. }) if m == mirror
    ));
    s.set_field(
        "f_pat_instances1",
        FieldValue::Integer {
            value: 2,
            min: 1,
            max: 1000,
        },
    );
    s.set_field("f_pat_spacing1", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, None, "the pattern of the mirror was refused");
    assert!(close(volume(&s), block - 4.0 * hole, 1e-12));
}

// ---- Delete keeps dress-ups that also hold other edges -----------

/// A block 30 x 10 x 10 (Pad.1) with a boss 3 x 6 x 4 on its top (Pad.2).
fn block_with_boss() -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    sketch(&mut s, xy, |p| {
        rect(p, DVec3::new(0.0, 0.0, 0.0), DVec3::new(30.0, 10.0, 0.0))
    });
    let block = extrude(&mut s, "pad", &[("f_length", FieldValue::Length(10.0))]);
    let top = offset_plane(&mut s, xy, 10.0);
    sketch(&mut s, top, |p| {
        rect(p, DVec3::new(5.0, 2.0, 10.0), DVec3::new(8.0, 8.0, 10.0))
    });
    let boss = extrude(&mut s, "pad", &[("f_length", FieldValue::Length(4.0))]);
    assert!(close(volume(&s), 3000.0 + 72.0, 1e-12));
    (s, block, boss)
}

/// The straight edge of the body at x = `x`, z = `z` along y.
fn edge_along_y(s: &Session, x: f64, z: f64) -> usize {
    let solid = &s.cx.build.shapes[0].solid;
    (0..solid.edges.len())
        .find(|&e| {
            let ed = &solid.edges[e];
            let (a, b) = (ed.eval(ed.t0), ed.eval(ed.t1));
            [a, b]
                .iter()
                .all(|p| (p.x - x).abs() < 1e-9 && (p.z - z).abs() < 1e-9)
        })
        .unwrap_or_else(|| panic!("no edge at x = {x}, z = {z}"))
}

fn fillet_edges(s: &mut Session, edges: &[usize], radius: f64) -> FeatureId {
    let b = body(s);
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(radius));
    for (k, &e) in edges.iter().enumerate() {
        s.click_sub(b, SubRef::Edge(e), k > 0);
    }
    s.ok();
    assert_eq!(s.error, None, "the fillet was refused");
    last(s)
}

fn rows(s: &Session, key: &str) -> Vec<String> {
    s.list_rows(key)
        .iter()
        .map(|r| s.list_row_text(r))
        .collect()
}

/// A fillet on an edge of the block and an edge of the boss stays when the boss
/// is deleted with its children, without the boss's edge; one undo step brings
/// both back exactly; the part saves and opens.
#[test]
fn delete_keeps_a_fillet_that_also_holds_an_edge_of_another_feature() {
    let (mut s, block, boss) = block_with_boss();
    let quarter = 1.0 - PI / 4.0;
    let edges = [edge_along_y(&s, 30.0, 10.0), edge_along_y(&s, 8.0, 14.0)];
    let fillet = fillet_edges(&mut s, &edges, 1.0);
    let both = volume(&s);
    assert!(close(both, 3072.0 - quarter * (10.0 + 6.0), 1e-9));
    s.click_empty();
    s.click(boss, false);
    assert!(s.run("delete"));
    assert_eq!(s.active_id(), Some("delete"));
    assert_eq!(rows(&s, "f_delete_kept"), ["Kept: EdgeFillet.1"]);
    assert!(!rows(&s, "f_delete_children")
        .iter()
        .any(|r| r.contains("EdgeFillet")));
    s.ok();
    assert!(s.cx.doc.feature(boss).is_none());
    let FeatureKind::EdgeFillet(f) = &s.cx.doc.feature(fillet).unwrap().kind else {
        panic!("not a fillet")
    };
    assert_eq!(f.objects.len(), 1, "the boss's edge is gone");
    assert!(f.objects[0].features().iter().all(|&d| d == block));
    assert!(close(volume(&s), 3000.0 - quarter * 10.0, 1e-9));
    let mut t = Session::new();
    assert!(t.opened(&s.document_text(), None));
    assert!(close(volume(&t), 3000.0 - quarter * 10.0, 1e-9));
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(boss).is_some());
    assert!(close(volume(&s), both, 1e-12));
    let FeatureKind::EdgeFillet(f) = &s.cx.doc.feature(fillet).unwrap().kind else {
        panic!("not a fillet")
    };
    assert_eq!(f.objects.len(), 2);
}

/// A fillet only on the root edge between the block and the boss names
/// faces of both: it stays when the boss is deleted, keeps its edge and
/// fails with the reason; a fillet only on the boss's edges goes with it.
#[test]
fn a_kept_dress_up_that_loses_every_edge_fails_and_one_on_the_deleted_feature_goes() {
    let (mut s, _, boss) = block_with_boss();
    let root = edge_along_y(&s, 8.0, 10.0);
    let fillet = fillet_edges(&mut s, &[root], 1.0);
    s.click_empty();
    s.click(boss, false);
    assert!(s.run("delete"));
    assert_eq!(rows(&s, "f_delete_kept"), ["Kept: EdgeFillet.1"]);
    s.ok();
    assert!(s.cx.doc.feature(boss).is_none());
    assert!(s.cx.doc.feature(fillet).is_some());
    assert_eq!(s.cx.build.error(fillet), Some("err_dress_up_edges_lost"));
    assert!(close(solid_volume(&s), 3000.0, 1e-12));
    assert!(s.run("undo"));
    assert!(s.cx.build.errors.is_empty());

    // On the boss's top edge only: a child, deleted with it.
    s.click_empty();
    s.click(fillet, false);
    assert!(s.run("delete"));
    if s.active_id() == Some("delete") {
        s.ok();
    }
    assert!(s.cx.doc.feature(fillet).is_none());
    let top = edge_along_y(&s, 8.0, 14.0);
    let fillet = fillet_edges(&mut s, &[top], 1.0);
    s.click_empty();
    s.click(boss, false);
    assert!(s.run("delete"));
    assert_eq!(rows(&s, "f_delete_children"), ["Child: EdgeFillet.2"]);
    assert!(s.dialog().unwrap().iter().all(|f| f.key != "f_delete_kept"));
    s.ok();
    assert!(s.cx.doc.feature(fillet).is_none());
    assert!(close(volume(&s), 3000.0, 1e-12));
}

/// A shell of the block with the boss: the block's bottom and the boss's
/// top removed, the block's end at x = 30 two thick, the rest 0.5.
fn shell_block_with_boss(s: &mut Session) -> FeatureId {
    let b = body(s);
    let bottom = face_at(s, DVec3::new(15.0, 5.0, 0.0));
    let boss_top = face_at(s, DVec3::new(6.5, 5.0, 14.0));
    let end = face_at(s, DVec3::new(30.0, 5.0, 5.0));
    s.click_empty();
    assert!(s.run("shell"));
    s.set_field("f_shell_inside", FieldValue::Length(0.5));
    s.click_sub(b, SubRef::Face(bottom), false);
    s.click_sub(b, SubRef::Face(boss_top), false);
    s.set_field(
        "f_shell_others",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.set_field("f_shell_other_thickness", FieldValue::Length(2.0));
    s.click_sub(b, SubRef::Face(end), false);
    s.ok();
    assert_eq!(s.error, None, "the shell was refused");
    last(s)
}

/// Delete keeps a shell that also names faces of a feature that stays, as
/// it keeps an edge fillet: the boss's face leaves the shell, the rest of
/// the shell stays; one undo step brings both back.
#[test]
fn delete_keeps_a_shell_that_also_holds_a_face_of_another_feature() {
    let (mut s, block, boss) = block_with_boss();
    let shell = shell_block_with_boss(&mut s);
    let both = volume(&s);
    s.click_empty();
    s.click(boss, false);
    assert!(s.run("delete"));
    assert_eq!(rows(&s, "f_delete_kept"), ["Kept: Shell.1"]);
    s.ok();
    assert!(s.cx.doc.feature(boss).is_none());
    let FeatureKind::Shell(sh) = &s.cx.doc.feature(shell).unwrap().kind else {
        panic!("not a shell")
    };
    assert_eq!(sh.removed.len(), 1, "the boss's top is gone");
    assert!(sh.removed.iter().all(|f| f.feature == block));
    assert_eq!(sh.others.len(), 1);
    // 30 x 10 x 10 open at the bottom; the cavity x 0.5..28, y 0.5..9.5,
    // z 0..9.5.
    assert!(close(volume(&s), 3000.0 - 27.5 * 9.0 * 9.5, 1e-9));
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(boss).is_some());
    assert!(close(volume(&s), both, 1e-12));
}

/// The current solid of the body, shell included, is mirrored; a shell as an
/// object is in `session_pattern_copies_tests.rs`.
#[test]
fn a_mirror_of_the_current_solid_takes_the_shell_along() {
    let (mut s, _, _) = block_with_boss();
    shell_block_with_boss(&mut s);
    let shelled = volume(&s);
    s.click_empty();
    assert!(s.run("part_mirror"));
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), 2.0 * shelled, 1e-9));
}

// ---- Object rules -------------------------------------------------------------

/// The value of the open dialog's row `key`.
fn row_value(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

/// A Mirror started with nothing selected keeps its object box empty and
/// mirrors the current solid, the whole body (not the boss, the body's last
/// solid feature).
#[test]
fn a_mirror_with_nothing_selected_mirrors_the_whole_body() {
    let (mut s, _, _) = block_with_boss();
    let whole = volume(&s);
    s.click_empty();
    assert!(s.run("part_mirror"));
    assert_eq!(
        row_value(&s, "f_mirror_objects"),
        FieldValue::Slot {
            filled: None,
            active: false
        }
    );
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), 2.0 * whole, 1e-9), "{}", volume(&s));
}

/// A list of objects cannot start with a dress-up; the feature alone is still
/// copied.
#[test]
fn a_list_of_objects_cannot_start_with_a_dress_up() {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    sketch(&mut s, xy, |p| {
        rect(p, DVec3::new(-15.0, 0.0, 0.0), DVec3::new(15.0, 10.0, 0.0))
    });
    extrude(&mut s, "pad", &[("f_length", FieldValue::Length(10.0))]);
    let e = edge_along_y(&s, 15.0, 10.0);
    let fillet = fillet_edges(&mut s, &[e], 2.0);
    let top = offset_plane(&mut s, xy, 10.0);
    sketch(&mut s, top, |p| {
        rect(p, DVec3::new(5.0, 2.0, 10.0), DVec3::new(8.0, 8.0, 10.0))
    });
    let boss = extrude(&mut s, "pad", &[("f_length", FieldValue::Length(4.0))]);
    let yz = id_of(&s, "yz plane");
    // The boss picked first: the list is still in tree order, fillet first.
    s.click_empty();
    s.click(boss, false);
    s.click(fillet, true);
    assert!(s.run("part_mirror"));
    s.click(yz, false);
    let note = s.field_text("f_pattern_state");
    assert!(note.contains("cannot begin with a dress-up"), "{note}");
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    s.cancel();
    // The boss alone is mirrored onto the block.
    let before = volume(&s);
    s.click_empty();
    s.click(boss, false);
    assert!(s.run("part_mirror"));
    s.click(yz, false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), before + 72.0, 1e-9), "{}", volume(&s));
}
