// SPDX-License-Identifier: AGPL-3.0-or-later
//! Classic features on Generative Texture results and keep-out zones
//! (docs/design/implicit-core.md §13), driven like a user: holes, pockets,
//! pads, a pattern and a mirror made on a TPMS fill (in the field) and on its
//! conversion (by mesh booleans), updated when the fill changes, and a fill
//! that keeps a sleeve around a bore solid.

use crate::command::FieldValue;
use crate::common::plates::{field, id_of, pad_of, v};
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::SubRef;
use crate::session::Session;
use glam::DVec3;
use kangal_implicit::{PointEval, Tape};

pub(super) fn length(s: &mut Session, key: &str, value: f64) {
    s.set_field(key, FieldValue::Length(value));
}

pub(super) fn int(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 1,
        max: 1000,
    }
}

/// Makes a pick box active, keeping what it holds (as a click on it does).
pub(super) fn activate_box(s: &mut Session, key: &str) {
    let FieldValue::Slot { filled, .. } = field(s, key) else {
        panic!("{key} is no pick box");
    };
    s.set_field(
        key,
        FieldValue::Slot {
            filled,
            active: true,
        },
    );
}

pub(super) fn made(s: &Session, id: FeatureId) -> std::sync::Arc<crate::implicit::Made> {
    crate::implicit::made_of(&s.cx.build, id).expect("a texture result")
}

fn volume(s: &Session, id: FeatureId) -> f64 {
    made(s, id).volume()
}

/// The field of a result at `p` (negative inside).
pub(super) fn value_at(s: &Session, id: FeatureId, p: DVec3) -> f64 {
    let m = made(s, id);
    let tape = Tape::new(&m.graph, m.root).unwrap();
    PointEval::new().eval(&tape, p)
}

pub(super) fn no_errors(s: &Session) {
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.errors, vec![], "{:?}", s.cx.build.details);
}

/// A 40 x 30 x 10 plate filled with a gyroid (cell 8, wall 2, skin 2,
/// preview cell 1), the fill's set in work. Returns the session and the
/// fill.
pub(super) fn filled_plate() -> (Session, FeatureId) {
    let mut s = Session::new();
    pad_of(&mut s, 40.0, 30.0, 10.0, None);
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("gt_tpms_fill"));
    s.click(body, false);
    length(&mut s, "f_gt_cell", 8.0);
    length(&mut s, "f_gt_wall", 2.0);
    length(&mut s, "f_gt_skin", 2.0);
    length(&mut s, "f_gt_preview_cell", 0.6);
    s.ok();
    no_errors(&s);
    let fill = id_of(&s, "TPMS Fill.1");
    s.click_empty();
    s.click(fill, false);
    assert!(s.run("define_in_work_object"));
    s.click_empty();
    assert!(s.cx.doc.set_is_in_work());
    (s, fill)
}

/// A plane `offset` from the xy plane (made in the set in work).
pub(super) fn plane_at(s: &mut Session, offset: f64) -> FeatureId {
    let xy = id_of(s, "xy plane");
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(xy, false);
    length(s, "f_pl_offset", offset);
    s.ok();
    no_errors(s);
    s.cx.doc.state.features.last().unwrap().id
}

/// A sketch on `plane` drawn by `draw`, closed.
fn sketch_on(s: &mut Session, plane: FeatureId, draw: impl FnOnce(&mut Session)) {
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(plane, false);
    draw(s);
    assert!(s.run("exit_sketch"));
}

fn circle(s: &mut Session, c: glam::DVec2, r: f64) {
    assert!(s.run("circle"));
    s.point(c, 0.0);
    s.point(c + v(r, 0.0), 0.0);
}

fn rectangle(s: &mut Session, a: glam::DVec2, b: glam::DVec2) {
    assert!(s.run("rectangle"));
    s.point(a, 0.0);
    s.point(b, 0.0);
}

/// A hole of diameter 6.6 at `at` on `plane`, 14 deep.
pub(super) fn hole_at(s: &mut Session, plane: FeatureId, at: DVec3) -> FeatureId {
    s.click_empty();
    assert!(s.run("hole"));
    assert_eq!(s.error, None, "Hole starts in the set holding the fill");
    s.click_at(plane, at, false);
    length(s, "f_hole_diameter", 6.6);
    length(s, "f_hole_depth", 14.0);
    s.ok();
    no_errors(s);
    s.cx.doc
        .state
        .features
        .iter()
        .rev()
        .find(|f| matches!(f.kind, FeatureKind::Hole(_)))
        .unwrap()
        .id
}

#[test]
fn holes_pockets_pads_a_pattern_and_a_mirror_act_on_a_fill_in_the_field() {
    let (mut s, fill) = filled_plate();
    let set = s.cx.doc.container_of(fill).unwrap();
    let full = volume(&s, fill);
    // The plate's top: 10 above xy.
    let top = plane_at(&mut s, 10.0);

    // A hole: in the set, after the fill, acting on it.
    let hole = hole_at(&mut s, top, DVec3::new(30.0, 15.0, 10.0));
    assert_eq!(s.cx.doc.container_of(hole), Some(set));
    assert_eq!(s.cx.doc.texture_target(hole), Some(fill));
    let m = made(&s, hole);
    assert!(m.chained && !m.mesh_only);
    assert!(m.topology.is_watertight(), "{:?}", m.topology);
    assert!(volume(&s, hole) < full);
    // In the bore: outside; the fill is shown in the hole's result only.
    assert!(value_at(&s, hole, DVec3::new(30.0, 15.0, 5.0)) > 1.0);
    assert_eq!(s.cx.build.shape(fill).map(|sh| sh.feature), Some(hole));

    // A rectangular pattern of it: the copy 20 to the left (-X).
    s.click_empty();
    assert!(s.run("rect_pattern"));
    assert_eq!(s.error, None);
    let yz = id_of(&s, "yz plane");
    activate_box(&mut s, "f_pat_reference1");
    s.click(yz, false);
    s.set_field("f_pat_instances1", int(2));
    length(&mut s, "f_pat_spacing1", 20.0);
    s.set_field("f_pat_reversed1", FieldValue::Bool(true));
    s.ok();
    no_errors(&s);
    let pattern = id_of(&s, "RectPattern.1");
    assert_eq!(s.cx.doc.texture_target(pattern), Some(hole));
    assert!(value_at(&s, pattern, DVec3::new(10.0, 15.0, 5.0)) > 1.0);
    let two_bores = volume(&s, pattern);
    assert!(two_bores < volume(&s, hole));

    // A pocket from the top: a 6 x 6 square 4 deep at (20, 5).
    sketch_on(&mut s, top, |s| rectangle(s, v(17.0, 2.0), v(23.0, 8.0)));
    assert!(s.run("pocket"));
    length(&mut s, "f_length", 4.0);
    s.ok();
    no_errors(&s);
    let pocket = id_of(&s, "Pocket.1");
    assert!(value_at(&s, pocket, DVec3::new(20.0, 5.0, 8.0)) > 0.5);
    // Below the pocket's floor the fill is as it was.
    let below = DVec3::new(20.0, 5.0, 3.0);
    assert!((value_at(&s, pocket, below) - value_at(&s, fill, below)).abs() < 1e-9);

    // A pad on the top, 3 high, and its mirror in the plate's middle plane.
    sketch_on(&mut s, top, |s| rectangle(s, v(5.0, 22.0), v(12.0, 28.0)));
    assert!(s.run("pad"));
    length(&mut s, "f_length", 3.0);
    s.ok();
    no_errors(&s);
    let pad = id_of(&s, "Pad.2");
    assert!(value_at(&s, pad, DVec3::new(8.0, 25.0, 11.5)) < -0.5);
    let yz = id_of(&s, "yz plane");
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(yz, false);
    length(&mut s, "f_pl_offset", 20.0);
    s.ok();
    let middle = s.cx.doc.state.features.last().unwrap().id;
    s.click_empty();
    s.click(pad, false);
    assert!(s.run("part_mirror"));
    s.click(middle, false);
    s.ok();
    no_errors(&s);
    let mirror = id_of(&s, "Mirror.1");
    assert!(value_at(&s, mirror, DVec3::new(32.0, 25.0, 11.5)) < -0.5);
    let m = made(&s, mirror);
    assert!(m.topology.is_watertight(), "{:?}", m.topology);
    // One result shown for the whole chain.
    let shown: Vec<FeatureId> =
        s.cx.build
            .shapes
            .iter()
            .map(|sh| sh.feature)
            .filter(|&f| s.cx.doc.is_texture(f))
            .collect();
    assert_eq!(shown, vec![mirror]);

    // The fill changes: everything after it updates.
    let before = volume(&s, mirror);
    let wall = crate::params::ParamRef::feature(fill, "Wall".to_string());
    s.set_parameter_value(&wall, 1.6).unwrap();
    no_errors(&s);
    let after = volume(&s, mirror);
    assert!(after < before, "{after} vs {before}");
    assert!(value_at(&s, mirror, DVec3::new(10.0, 15.0, 5.0)) > 1.0);
    // Undone: as it was.
    assert!(s.run("undo"));
    no_errors(&s);
    assert!((volume(&s, mirror) - before).abs() < 1e-6);

    // Converted at the end of the chain: the bores are meshed with it.
    s.click_empty();
    assert!(s.run("gt_convert_mesh"));
    s.click(mirror, false);
    length(&mut s, "f_gt_tolerance", 0.3);
    s.ok();
    assert_eq!(s.error, None);
    let conversion = id_of(&s, "Mesh Conversion.1");
    // At most a warning: the measured deviation over the tolerance where
    // the bores' rims meet the lattice (a few per cent).
    for (id, key) in &s.cx.build.errors {
        assert_eq!((*id, *key), (conversion, "warn_gt_tolerance"));
    }
    assert!(made(&s, conversion).deviation < 1.25 * 0.3);
    let c = made(&s, conversion);
    assert!(c.topology.is_manifold(), "{:?}", c.topology);
    let bore = |p: &DVec3| {
        [DVec3::new(30.0, 15.0, p.z), DVec3::new(10.0, 15.0, p.z)]
            .iter()
            .any(|a| (*p - *a).length() < 3.3 - 0.4)
    };
    assert!(!c.mesh.positions.iter().any(|p| p.z < 9.0 && bore(p)));

    // Saved and reopened as it is.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, s.cx.build.errors);
    assert!((volume(&t, id_of(&t, "Mirror.1")) - before).abs() < 1e-6);
}

#[test]
fn a_hole_and_a_pad_act_on_a_converted_fill_by_mesh_booleans() {
    let (mut s, fill) = filled_plate();
    s.click_empty();
    assert!(s.run("gt_convert_mesh"));
    s.click(fill, false);
    length(&mut s, "f_gt_tolerance", 0.25);
    s.ok();
    no_errors(&s);
    let conversion = id_of(&s, "Mesh Conversion.1");
    let top = plane_at(&mut s, 10.0);
    let hole = hole_at(&mut s, top, DVec3::new(20.0, 15.0, 10.0));
    assert_eq!(s.cx.doc.texture_target(hole), Some(conversion));
    let m = made(&s, hole);
    assert!(m.mesh_only);
    assert!(m.topology.is_watertight(), "{:?}", m.topology);
    assert!(m.topology.is_manifold(), "{:?}", m.topology);
    assert!(m.volume() < volume(&s, conversion));
    let in_bore =
        |p: &DVec3| (DVec3::new(p.x, p.y, 0.0) - DVec3::new(20.0, 15.0, 0.0)).length() < 3.3 - 0.05;
    assert!(!m.mesh.positions.iter().any(|p| p.z < 9.9 && in_bore(p)));

    // A boss on it: united.
    sketch_on(&mut s, top, |s| circle(s, v(8.0, 8.0), 3.0));
    assert!(s.run("pad"));
    length(&mut s, "f_length", 4.0);
    s.ok();
    no_errors(&s);
    let boss = id_of(&s, "Pad.2");
    let b = made(&s, boss);
    assert!(b.mesh_only && b.topology.is_manifold(), "{:?}", b.topology);
    let added = b.volume() - m.volume();
    let cylinder = std::f64::consts::PI * 9.0 * 4.0;
    assert!(added > 0.9 * cylinder, "{added} vs {cylinder}");

    // A mesh result is no field: Convert refuses it, Bake copies it.
    s.click_empty();
    assert!(s.run("gt_convert_mesh"));
    s.click(boss, false);
    s.ok();
    assert!(s.error.is_some());
    s.cancel();

    // The fill changes: the conversion and what acts on it update.
    let before = b.volume();
    let wall = crate::params::ParamRef::feature(fill, "Wall".to_string());
    s.set_parameter_value(&wall, 1.6).unwrap();
    no_errors(&s);
    assert!(volume(&s, boss) < before);
}

#[test]
fn a_classic_feature_needs_a_texture_in_the_set_in_work() {
    // An empty set in work: Pad says so and does not start.
    let mut s = Session::new();
    pad_of(&mut s, 20.0, 20.0, 5.0, None);
    s.click_empty();
    assert!(s.run("insert_geometrical_set"));
    s.ok();
    s.click_empty();
    assert!(s.run("pad"));
    assert_eq!(s.notice, Some("err_in_work_set"));
    assert_eq!(s.active_id(), None);

    // A pattern of the whole result is refused in words; an empty pick
    // box is no error.
    let (mut s, _) = filled_plate();
    let top = plane_at(&mut s, 10.0);
    hole_at(&mut s, top, DVec3::new(30.0, 15.0, 10.0));
    s.click_empty();
    assert!(s.run("rect_pattern"));
    assert_eq!(s.error, None);
    s.set_field(
        "f_pat_objects",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    let yz = id_of(&s, "yz plane");
    activate_box(&mut s, "f_pat_reference1");
    s.click(yz, false);
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    assert_eq!(s.error, Some("err_tex_pattern_whole"));
    s.cancel();
}

/// The cylindrical faces of the body's solid.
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

/// Points of the sleeve 2 mm thick around a bore of radius 5 at (15, 15)
/// through a plate 10 thick.
fn sleeve_points() -> Vec<DVec3> {
    let mut out = Vec::new();
    for k in 0..24 {
        let a = std::f64::consts::TAU * k as f64 / 24.0;
        for r in [5.2, 6.0, 6.8] {
            for z in [2.5, 5.0, 7.5] {
                out.push(DVec3::new(15.0 + r * a.cos(), 15.0 + r * a.sin(), z));
            }
        }
    }
    out
}

#[test]
fn a_fill_keeps_a_sleeve_solid_around_a_bore_and_a_kept_body() {
    let mut s = Session::new();
    pad_of(&mut s, 60.0, 30.0, 10.0, Some((v(15.0, 15.0), 5.0)));
    let body = id_of(&s, "PartBody");
    let pad = id_of(&s, "Pad.1");
    s.click_empty();
    assert!(s.run("gt_tpms_fill"));
    s.click(body, false);
    length(&mut s, "f_gt_cell", 10.0);
    length(&mut s, "f_gt_wall", 1.0);
    length(&mut s, "f_gt_skin", 0.0);
    length(&mut s, "f_gt_preview_cell", 0.5);
    // Without a zone the lattice crosses the sleeve.
    s.ok();
    no_errors(&s);
    let fill = id_of(&s, "TPMS Fill.1");
    let open = sleeve_points()
        .iter()
        .filter(|p| value_at(&s, fill, **p) > 0.0)
        .count();
    assert!(open > 10, "{open}");
    let plain = volume(&s, fill);

    // The keep-out box: empty is no zone and no error, then the bore.
    s.activate(fill);
    assert!(matches!(
        field(&s, "f_gt_keep_out"),
        FieldValue::Slot { filled: None, .. }
    ));
    assert_eq!(field(&s, "f_gt_sleeve"), FieldValue::Length(2.0));
    activate_box(&mut s, "f_gt_keep_out");
    assert_eq!(s.error, None);
    let bore = bores(&s, pad);
    assert_eq!(bore.len(), 1);
    s.click_sub(pad, SubRef::Face(bore[0]), false);
    assert!(matches!(
        field(&s, "f_gt_keep_out"),
        FieldValue::Slot {
            filled: Some(crate::command::Pick::Face(_)),
            ..
        }
    ));
    s.ok();
    no_errors(&s);
    let x = match &s.cx.doc.feature(fill).unwrap().kind {
        FeatureKind::Implicit(x) => x.clone(),
        _ => unreachable!(),
    };
    assert_eq!(x.keep_out.faces.len(), 1);
    assert_eq!(x.param("Sleeve"), Some(2.0));
    for p in sleeve_points() {
        assert!(value_at(&s, fill, p) <= 1e-9, "material missing at {p}");
    }
    // Inside the bore: still empty; the sleeve joins the rest.
    assert!(value_at(&s, fill, DVec3::new(15.0, 15.0, 5.0)) > 0.0);
    let m = made(&s, fill);
    assert!(m.topology.is_watertight(), "{:?}", m.topology);
    assert!(m.volume() > plain);

    // A second body kept: a box at the plate's far end, grown by the
    // sleeve; it follows the body when that changes.
    assert!(s.run("insert_body"));
    let boss = id_of(&s, "Body.2");
    let xy = id_of(&s, "xy plane");
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(xy, false);
    rectangle(&mut s, v(44.0, 10.0), v(52.0, 20.0));
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    length(&mut s, "f_length", 10.0);
    s.ok();
    no_errors(&s);
    s.activate(fill);
    activate_box(&mut s, "f_gt_keep_out");
    s.click(boss, false);
    assert!(matches!(
        field(&s, "f_gt_keep_out"),
        FieldValue::Slot {
            filled: Some(crate::command::Pick::Several(2)),
            ..
        }
    ));
    s.ok();
    no_errors(&s);
    for p in [
        DVec3::new(48.0, 15.0, 5.0),
        DVec3::new(43.0, 15.0, 5.0),
        DVec3::new(48.0, 21.5, 5.0),
    ] {
        assert!(value_at(&s, fill, p) <= 1e-9, "material missing at {p}");
    }
    let kind = &s.cx.doc.feature(fill).unwrap().kind;
    assert!(kind.depends_on().contains(&boss));
    assert!(kind.whole_bodies().contains(&boss));

    // Paste keeps no stale id: every reference is remapped.
    let mut kind = s.cx.doc.feature(fill).unwrap().kind.clone();
    kind.remap_ids(&mut |id| if id == boss { FeatureId(9999) } else { id });
    let FeatureKind::Implicit(y) = &kind else {
        unreachable!()
    };
    assert_eq!(y.keep_out.bodies, vec![FeatureId(9999)]);

    // Saved and reopened as it is.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(t.cx.doc.state.features, s.cx.doc.state.features);
}

/// The sample opens with its kept sleeve and its hole on
/// the fill, closed.
#[test]
fn the_sample_drills_its_kept_fill() {
    let text = include_str!("../../../kangal-core/tests/samples/drilled_fill.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    no_errors(&s);
    let hole = id_of(&s, "Hole.1");
    assert_eq!(
        s.cx.doc.texture_target(hole),
        Some(id_of(&s, "TPMS Fill.1"))
    );
    let m = made(&s, hole);
    assert!(m.chained && m.topology.is_watertight(), "{:?}", m.topology);
    assert!(value_at(&s, hole, DVec3::new(45.0, 15.0, 5.0)) > 1.0);
    assert!(value_at(&s, hole, DVec3::new(21.0, 15.0, 5.0)) <= 0.0);
}
