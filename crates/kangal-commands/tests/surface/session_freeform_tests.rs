// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Freeform Shape core (docs/design/freeform-core.md §5) driven through the
//! session like a user: sections become a multi-sections surface, Rebuild makes
//! it a light net, Control Points pushes a bell bump, a side band is matched to
//! it at G2 and checked; a section edit flows through every feature, a count
//! change makes the edits stale; undo, redo, save and reopen. Also: the empty
//! dialogs, the refusal of a trimmed target, Match Curve and trimmed targets
//! and projected ends.

use crate::command::{FieldValue, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::SubRef;
use crate::session::Session;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::BodyKind;
use kangal_kernel::bspline::BsplineSurface;
use kangal_kernel::surface::Surface;

fn last(s: &Session) -> FeatureId {
    match s.cx.selection.as_slice() {
        [SelItem::Feature(id)] => *id,
        other => panic!("expected one selected feature, got {other:?}"),
    }
}

/// A reference point by coordinates.
fn point_at(s: &mut Session, p: DVec3) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(s);
    s.click_empty();
    id
}

/// OK, accepted; the new feature.
fn ok(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None, "OK accepted");
    assert!(s.active_id().is_none(), "the dialog closed");
    let id = last(s);
    s.click_empty();
    id
}

/// The spline through `points`, and its points.
fn spline(s: &mut Session, points: &[DVec3]) -> (FeatureId, Vec<FeatureId>) {
    let ids: Vec<FeatureId> = points.iter().map(|&p| point_at(s, p)).collect();
    assert!(s.run("gsd_spline"));
    for &id in &ids {
        s.click(id, false);
    }
    (ok(s), ids)
}

/// A section along x at `y`, its four heights `z`.
fn section(s: &mut Session, y: f64, z: [f64; 4]) -> (FeatureId, Vec<FeatureId>) {
    let pts: Vec<DVec3> = (0..4)
        .map(|k| DVec3::new(10.0 * k as f64, y, z[k]))
        .collect();
    spline(s, &pts)
}

fn multi_sections(s: &mut Session, sections: &[FeatureId]) -> FeatureId {
    assert!(s.run("gsd_multi_sections"));
    for &c in sections {
        s.click(c, false);
    }
    ok(s)
}

fn int(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 0,
        max: 0,
    }
}

fn choice(selected: usize) -> FieldValue {
    FieldValue::Choice {
        options: &[],
        selected,
    }
}

/// Rebuild of `element` to `n` x `m` points, degree 3.
fn rebuild(s: &mut Session, element: FeatureId, n: i64, m: i64) -> FeatureId {
    assert!(s.run("ff_rebuild"));
    s.click(element, false);
    s.set_field("f_ff_count_u", int(n));
    s.set_field("f_ff_count_v", int(m));
    s.set_field("f_ff_degree_u", int(3));
    s.set_field("f_ff_degree_v", int(3));
    ok(s)
}

/// The one B-spline surface of `feature`'s sheet.
fn surface(s: &Session, feature: FeatureId) -> BsplineSurface {
    assert_eq!(s.cx.build.failure(feature).map(|f| f.key), None);
    one_face(s, feature)
}

/// The same of a feature that may have a note.
fn one_face(s: &Session, feature: FeatureId) -> BsplineSurface {
    let shape = s.cx.build.shape(feature).expect("a result");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Sheet));
    assert_eq!(shape.solid.faces.len(), 1);
    match &shape.solid.faces[0].surface {
        Surface::Bspline(b) => (**b).clone(),
        other => panic!("a B-spline face, got {other:?}"),
    }
}

/// Measure Item on the 6 x 5 sheet of degree 3 and on its one face.
fn reads_what_it_is_made_of(s: &mut Session, sheet: FeatureId) {
    let number = |s: &Session, key: &str| {
        let rows = s.dialog().expect("the dialog");
        let row = rows.iter().find(|f| f.key == key);
        match row.unwrap_or_else(|| panic!("no {key}")).value {
            FieldValue::Reading { value, .. } => value,
            FieldValue::Info(text) => f64::from(u8::from(text == "yes")),
            other => panic!("{key}: {other:?}"),
        }
    };
    s.click_empty();
    assert!(s.run("measure_item"));
    s.click(sheet, false);
    assert_eq!(number(s, "f_m_faces"), 1.0);
    assert_eq!(number(s, "f_m_points_all"), 30.0);
    s.click_sub(sheet, SubRef::Face(0), false);
    for (key, value) in [
        ("f_m_degree_u", 3.0),
        ("f_m_degree_v", 3.0),
        ("f_m_points_u", 6.0),
        ("f_m_points_v", 5.0),
        ("f_m_spans_u", 3.0),
        ("f_m_spans_v", 2.0),
        ("f_m_weights", 0.0),
        ("f_m_closed_u", 0.0),
        ("f_m_trimmed", 0.0),
    ] {
        assert_eq!(number(s, key), value, "{key}");
    }
    s.cancel();
}

/// The edge of `feature`'s result whose middle lies nearest the plane
/// `y`.
fn edge_at_y(s: &Session, feature: FeatureId, y: f64) -> SubRef {
    let solid = &s.cx.build.shape(feature).expect("a result").solid;
    let (k, _) = solid
        .edges
        .iter()
        .enumerate()
        .map(|(k, e)| (k, (e.eval(0.5 * (e.t0 + e.t1)).y - y).abs()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("edges");
    SubRef::Edge(k)
}

/// The largest distance between two surfaces on a grid of their domains.
fn spread(a: &BsplineSurface, b: &BsplineSurface) -> f64 {
    let (da, db) = (a.domain(), b.domain());
    let mut most = 0.0f64;
    for i in 0..=8 {
        for j in 0..=8 {
            let at = |d: [[f64; 2]; 2]| {
                [
                    d[0][0] + (d[0][1] - d[0][0]) * i as f64 / 8.0,
                    d[1][0] + (d[1][1] - d[1][0]) * j as f64 / 8.0,
                ]
            };
            let [u, v] = at(da);
            let [p, q] = at(db);
            most = most.max(a.eval(DVec2::new(u, v)).distance(b.eval(DVec2::new(p, q))));
        }
    }
    most
}

/// The part's features.
struct Trial {
    s: Session,
    /// The first point of the middle section's second point (edited).
    edited: FeatureId,
    top: FeatureId,
    rebuilt: FeatureId,
    bumped: FeatureId,
    band: FeatureId,
    matched: FeatureId,
}

/// The part of freeform.md §5 up to the match: three sections, a multi-sections
/// top, Rebuild 6 x 5 degree 3, a bell bump in normal mode, a side band from
/// the top's last section, rebuilt, matched to the bumped top at G2.
fn trial_part() -> Trial {
    let mut s = Session::new();
    let (a, a_pts) = section(&mut s, 0.0, [0.0, 2.0, 1.0, 0.0]);
    let (b, _) = section(&mut s, 15.0, [3.0, 5.0, 4.0, 3.0]);
    let (c, _) = section(&mut s, 30.0, [1.0, 3.0, 2.0, 1.0]);
    let top = multi_sections(&mut s, &[a, b, c]);
    let rebuilt = rebuild(&mut s, top, 6, 5);
    let net = surface(&s, rebuilt);
    assert_eq!(net.count(), [6, 5]);
    assert_eq!(net.degree(), [3, 3]);
    reads_what_it_is_made_of(&mut s, rebuilt);
    let deviation = s.cx.build.reading(rebuilt).and_then(|r| r.deviation);
    assert!(
        deviation.is_some_and(|d| d < 0.5),
        "the deviation is read: {deviation:?}"
    );

    // Control Points: the dialog draws the net; a click on the middle pole
    // picks it; a bell of reach 2 (the next ring moves half, the ring
    // after it stays) raises it 3 mm along the normal.
    assert!(s.run("ff_control_points"));
    s.click(rebuilt, false);
    let overlay = s.active_command().expect("the dialog").overlay();
    assert_eq!(overlay.handles.len(), 30, "the 6 x 5 poles are handles");
    assert!(!overlay.lines.is_empty(), "the mesh lines are drawn");
    // A click beside a pole lands on the element: it stays in its box.
    s.click(rebuilt, false);
    let overlay = s.active_command().expect("the dialog").overlay();
    assert_eq!(overlay.handles.len(), 30, "the net is still there");
    s.click_handle(2 * 5 + 2);
    s.set_field("f_ff_cp_law", choice(4));
    s.set_field("f_ff_cp_radius", int(2));
    s.set_field("f_ff_cp_distance", FieldValue::Length(3.0));
    assert!(s.preview.is_some(), "the bump is previewed");
    let bumped = ok(&mut s);
    let bump = surface(&s, bumped);
    let height = spread(&net, &bump);
    assert!(
        height > 0.5 && height < 3.0,
        "a bump below the pole's move: {height}"
    );
    match &s.cx.doc.feature(bumped).unwrap().kind {
        FeatureKind::ControlPoints(x) => {
            assert_eq!(x.net, [6, 5]);
            assert_eq!(x.edits.len(), 1);
            assert_eq!(x.edits[0].index, [2, 2]);
        }
        other => panic!("{other:?}"),
    }

    // The side band from the top's last section down to a lower one,
    // rebuilt to carry enough rows for G2.
    let (d, _) = section(&mut s, 45.0, [-4.0, -2.0, -3.0, -4.0]);
    let side = multi_sections(&mut s, &[c, d]);
    let band = rebuild(&mut s, side, 6, 5);

    // Match Surface: the band's edge on the top's, G2 (the default).
    assert!(s.run("ff_match_surface"));
    let e = edge_at_y(&s, band, 30.0);
    s.click_sub(band, e, false);
    let t = edge_at_y(&s, bumped, 30.0);
    s.click_sub(bumped, t, false);
    s.set_field("f_ff_order", choice(2));
    let matched = ok(&mut s);
    surface(&s, matched);
    let reading = s.cx.build.reading(matched).expect("a reading").clone();
    assert_eq!(
        reading.within(),
        Some(true),
        "G2 within the connect checker: {reading:?}"
    );
    Trial {
        s,
        edited: a_pts[1],
        top,
        rebuilt,
        bumped,
        band,
        matched,
    }
}

#[test]
fn freeform_core_trial_rebuilds_bumps_and_matches() {
    let Trial {
        mut s,
        edited,
        top,
        rebuilt,
        bumped,
        band,
        matched,
    } = trial_part();
    let before = surface(&s, bumped);
    let matched_before = surface(&s, matched);

    // A section dimension changes: the top, its rebuild, the bump and the
    // match all follow; the edit is applied again and the match re-runs.
    s.activate(edited);
    s.set_field("f_pt_z", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    for f in [top, rebuilt, bumped, band, matched] {
        assert_eq!(s.cx.build.failure(f).map(|x| x.key), None, "{f:?}");
    }
    let after = surface(&s, bumped);
    assert!(
        spread(&before, &after) > 0.1,
        "the bump follows the section"
    );
    assert!(
        spread(&matched_before, &surface(&s, matched)) > 1e-6,
        "the match re-ran on the changed target"
    );
    assert_eq!(
        s.cx.build.reading(matched).and_then(|r| r.within()),
        Some(true)
    );

    // Rebuild's counts change: the edits no longer fit, Control Points
    // goes stale with a warning and passes its input through.
    s.activate(rebuilt);
    assert_eq!(s.active_id(), Some("ff_rebuild"), "the dialog redefines");
    s.set_field("f_ff_count_u", int(7));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    assert_eq!(s.cx.build.error(bumped), Some("warn_ff_cp_stale"));
    // Stale is a warning, not a failure: the tree draws it yellow, the window
    // does not open for it, and when opened it lists the row as a warning.
    assert!(s.tree_failure(bumped).is_none(), "not red");
    assert!(s.tree_warning(bumped).is_some(), "yellow");
    assert!(s.failed_features().is_empty());
    assert_eq!(s.warned_features(), vec![bumped]);
    assert!(s.update_diagnosis().is_none(), "a warning opens no window");
    assert!(s.run("update_diagnosis"));
    let rows = s.diagnosis_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].feature, bumped);
    assert!(rows[0].warning);
    s.diagnosis_close();
    let stale = s.cx.build.shape(bumped).expect("the result is kept");
    assert_eq!(stale.solid.faces.len(), 1);
    assert!(spread(&surface_of(&s, rebuilt), &surface_of(&s, bumped)) < 1e-9);
    assert!(
        s.cx.build.reading(matched).is_some(),
        "the match still runs"
    );

    // Undo and redo the count change.
    assert!(s.run("undo"));
    assert_eq!(s.cx.build.error(bumped), None);
    assert!(s.run("redo"));
    assert_eq!(s.cx.build.error(bumped), Some("warn_ff_cp_stale"));
    assert!(s.run("undo"));

    // Save and reopen.
    let text = s.cx.doc.to_json_at(Some("2026-12-12T21:00:00Z"));
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.doc.state, s.cx.doc.state);
    assert_eq!(t.cx.build.error(bumped), None);
    assert!(spread(&surface(&t, bumped), &surface(&s, bumped)) < 1e-9);
    assert_eq!(
        t.cx.build.reading(matched).and_then(|r| r.within()),
        Some(true)
    );
}

/// The face of `feature` without the no-failure check (a stale result).
fn surface_of(s: &Session, feature: FeatureId) -> BsplineSurface {
    match &s.cx.build.shape(feature).expect("a result").solid.faces[0].surface {
        Surface::Bspline(b) => (**b).clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_dialogs_open_empty_and_wait() {
    let mut s = Session::new();
    for id in [
        "ff_rebuild",
        "ff_control_points",
        "ff_match_curve",
        "ff_match_surface",
    ] {
        assert!(s.run(id));
        let fields = s.dialog().expect("the dialog");
        assert!(
            fields.iter().any(|f| matches!(
                f.value,
                FieldValue::Slot {
                    filled: None,
                    active: true
                }
            )),
            "{id}: an empty box waits"
        );
        assert!(s.preview.is_none());
        s.ok();
        assert!(s.active_id().is_some(), "{id}: OK waits for the inputs");
        assert_eq!(s.error, Some("err_ff_missing"));
        s.cancel();
        assert!(s.cx.doc.state.features.iter().all(|f| !matches!(
            f.kind,
            FeatureKind::Rebuild(_)
                | FeatureKind::ControlPoints(_)
                | FeatureKind::MatchCurve(_)
                | FeatureKind::MatchSurface(_)
        )));
    }
}

/// The ends of the edge of `feature`'s one face lying on `y`, by x.
fn edge_ends_at_y(s: &Session, feature: FeatureId, y: f64) -> [DVec3; 2] {
    let SubRef::Edge(k) = edge_at_y(s, feature, y) else {
        unreachable!()
    };
    let e = &s.cx.build.shape(feature).expect("a result").solid.edges[k];
    let (a, b) = (e.eval(e.t0), e.eval(e.t1));
    if a.x <= b.x {
        [a, b]
    } else {
        [b, a]
    }
}

/// A target face trimmed elsewhere (a split surface) is met along the picked
/// edge's own stretch; the surface to change must still be whole (its edge
/// picked on the split is refused with the hint), and Control Points still
/// refuses the trimmed face.
#[test]
fn a_trimmed_target_is_met_along_its_edge() {
    let mut s = Session::new();
    let (a, _) = section(&mut s, 0.0, [0.0, 2.0, 1.0, 0.0]);
    let (b, _) = section(&mut s, 30.0, [1.0, 3.0, 2.0, 1.0]);
    let top = multi_sections(&mut s, &[a, b]);
    let net = rebuild(&mut s, top, 5, 4);
    // A wall across the surface at x = 15 cuts it.
    let (lo, _) = spline(
        &mut s,
        &[DVec3::new(15.0, -5.0, -20.0), DVec3::new(15.0, 35.0, -20.0)],
    );
    let (hi, _) = spline(
        &mut s,
        &[DVec3::new(15.0, -5.0, 20.0), DVec3::new(15.0, 35.0, 20.0)],
    );
    let wall = multi_sections(&mut s, &[lo, hi]);
    assert!(s.run("gsd_split"));
    s.click(net, false);
    s.click(wall, false);
    let split = ok(&mut s);
    assert!(s.cx.build.shape(split).is_some(), "the split is made");
    let (c, _) = section(&mut s, 45.0, [-3.0, -1.0, -2.0, -3.0]);
    let side = multi_sections(&mut s, &[b, c]);
    let band = rebuild(&mut s, side, 5, 4);

    // Match Surface onto the split's edge at y = 30: the band's whole
    // edge meets that half edge, at G2 within the connect checker.
    assert!(s.run("ff_match_surface"));
    let e = edge_at_y(&s, band, 30.0);
    s.click_sub(band, e, false);
    let t = edge_at_y(&s, split, 30.0);
    s.click_sub(split, t, false);
    let matched = ok(&mut s);
    surface(&s, matched);
    let reading = s.cx.build.reading(matched).expect("a reading");
    assert_eq!(reading.within(), Some(true), "{reading:?}");
    let target = edge_ends_at_y(&s, split, 30.0);
    let got = edge_ends_at_y(&s, matched, 30.0);
    for k in 0..2 {
        assert!(
            got[k].distance(target[k]) < 1e-6,
            "the edge ends on the split's edge: {got:?} {target:?}"
        );
    }
    assert!(target[1].x - target[0].x < 16.0, "a half edge: {target:?}");

    // The surface to change on the split: the part inside its outline is
    // refitted and matched.
    assert!(s.run("ff_match_surface"));
    let e = edge_at_y(&s, split, 30.0);
    s.click_sub(split, e, false);
    let t = edge_at_y(&s, band, 30.0);
    s.click_sub(band, t, false);
    let part = ok(&mut s);
    // It is made, and says how near the used part was followed.
    let note = s.cx.build.failure(part).map(|f| f.key);
    assert_eq!(note, Some("warn_ff_match_part"));
    one_face(&s, part);

    // Control Points on the trimmed face: refused, rebuild first.
    assert!(s.run("ff_control_points"));
    s.click(split, false);
    s.set_field("f_ff_cp_distance", FieldValue::Length(1.0));
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    assert_eq!(s.error, Some("err_ff_trimmed"));
    s.cancel();
}

/// Project ends: a narrower side band (x from 6 to 24) matched to the top's
/// whole edge (x from 0 to 30). Without the option its edge is stretched to the
/// target's ends; with it, its corners are projected onto the target and only
/// that stretch is met. Undo, save and reopen keep the option.
#[test]
fn match_surface_projects_its_ends_onto_a_longer_target() {
    let mut s = Session::new();
    let (a, _) = section(&mut s, 0.0, [0.0, 2.0, 1.0, 0.0]);
    let (b, _) = section(&mut s, 30.0, [1.0, 3.0, 2.0, 1.0]);
    let top = multi_sections(&mut s, &[a, b]);
    let net = rebuild(&mut s, top, 5, 4);
    let narrow = |s: &mut Session, y: f64, dz: f64| {
        let pts: Vec<DVec3> = [6.0, 12.0, 18.0, 24.0]
            .iter()
            .map(|&x| DVec3::new(x, y, 2.0 + dz))
            .collect();
        spline(s, &pts).0
    };
    let near = narrow(&mut s, 31.0, 0.5);
    let far = narrow(&mut s, 45.0, -4.0);
    let side = multi_sections(&mut s, &[near, far]);
    let band = rebuild(&mut s, side, 5, 4);

    let target = edge_ends_at_y(&s, net, 30.0);
    for project in [false, true] {
        assert!(s.run("ff_match_surface"));
        let e = edge_at_y(&s, band, 31.0);
        s.click_sub(band, e, false);
        let t = edge_at_y(&s, net, 30.0);
        s.click_sub(net, t, false);
        assert!(s
            .dialog()
            .expect("the dialog")
            .iter()
            .any(|f| f.key == "f_ff_project_ends" && f.value == FieldValue::Bool(false)));
        s.set_field("f_ff_project_ends", FieldValue::Bool(project));
        let matched = ok(&mut s);
        let reading = s.cx.build.reading(matched).expect("a reading");
        assert_eq!(reading.within(), Some(true), "{project}: {reading:?}");
        let got = edge_ends_at_y(&s, matched, 30.0);
        if project {
            assert!(
                (got[0].x - 6.0).abs() < 0.5 && (got[1].x - 24.0).abs() < 0.5,
                "the corners projected: {got:?}"
            );
        } else {
            for k in 0..2 {
                assert!(got[k].distance(target[k]) < 1e-6, "{got:?} {target:?}");
            }
        }
        match &s.cx.doc.feature(matched).unwrap().kind {
            FeatureKind::MatchSurface(x) => assert_eq!(x.project_ends, project),
            other => panic!("{other:?}"),
        }
    }
    let text = s.cx.doc.to_json_at(Some("2026-12-17T12:00:00Z"));
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.doc.state, s.cx.doc.state);
    assert!(t.cx.build.errors.is_empty(), "{:?}", t.cx.build.errors);
    assert!(s.run("undo"));
    assert!(
        !s.cx.doc.state.features.iter().any(|f| matches!(
            &f.kind,
            FeatureKind::MatchSurface(x) if x.project_ends
        )),
        "undo takes the projected match away"
    );
}

/// The sample opens with its projected match built.
#[test]
fn the_sample_keeps_its_projected_match() {
    let text = include_str!("../../../kangal-core/tests/samples/projected_match.kpart");
    let mut s = Session::new();
    assert!(s.opened(text, None));
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let projected: Vec<FeatureId> =
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| matches!(&f.kind, FeatureKind::MatchSurface(x) if x.project_ends))
            .map(|f| f.id)
            .collect();
    assert_eq!(projected.len(), 1);
    surface(&s, projected[0]);
}

#[test]
fn match_curve_meets_its_target_at_g2() {
    let mut s = Session::new();
    let (a, _) = spline(
        &mut s,
        &[
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(10.0, 4.0, 0.0),
            DVec3::new(20.0, 3.0, 0.0),
            DVec3::new(30.0, 0.0, 0.0),
        ],
    );
    let (b, _) = spline(
        &mut s,
        &[
            DVec3::new(31.0, 1.0, 0.5),
            DVec3::new(40.0, -3.0, 1.0),
            DVec3::new(50.0, -2.0, 2.0),
            DVec3::new(60.0, 0.0, 2.0),
        ],
    );
    assert!(s.run("ff_rebuild"));
    s.click(a, false);
    s.set_field("f_ff_count_u", int(8));
    let a = ok(&mut s);
    assert!(s.run("ff_match_curve"));
    s.click(a, false);
    s.click(b, false);
    let m = ok(&mut s);
    let r = s.cx.build.reading(m).expect("a reading").clone();
    assert_eq!(r.within(), Some(true), "{r:?}");
    let shape = s.cx.build.shape(m).expect("a curve");
    assert_eq!(shape.solid.kind(), Some(BodyKind::Wire));
    // Redefined at G0: still met.
    s.activate(m);
    s.set_field("f_ff_order", choice(0));
    s.ok();
    assert_eq!(s.error, None);
    let r = s.cx.build.reading(m).expect("a reading");
    assert!(r.continuity.is_some_and(|c| c.gap.value < 1e-3));
}

/// A sketch on the xy plane holding `curves`, extruded 20 mm up: a sheet.
fn extruded(s: &mut Session, curves: &[crate::sketch::SketchEntity]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    s.click_empty();
    s.click(sketch, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(20.0));
    ok(s)
}

/// The edge of `feature`'s result whose middle lies nearest the height
/// `z`.
fn edge_at_z(s: &Session, feature: FeatureId, z: f64) -> SubRef {
    let solid = &s.cx.build.shape(feature).expect("a result").solid;
    let (k, _) = solid
        .edges
        .iter()
        .enumerate()
        .map(|(k, e)| (k, (e.eval(0.5 * (e.t0 + e.t1)).z - z).abs()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .expect("edges");
    SubRef::Edge(k)
}

/// Rebuild and Control Points take an extruded spline surface and an extruded
/// arc (a cylinder), not only B-spline faces.
#[test]
fn rebuild_takes_extruded_and_cylindrical_surfaces() {
    use crate::sketch::SketchEntity;
    let mut s = Session::new();
    let wave = extruded(
        &mut s,
        &[SketchEntity::Spline {
            points: vec![
                DVec2::new(0.0, 0.0),
                DVec2::new(10.0, 4.0),
                DVec2::new(20.0, -2.0),
                DVec2::new(30.0, 3.0),
            ],
            closed: false,
            start_tangent: None,
            end_tangent: None,
            shape: Default::default(),
        }],
    );
    let face = &s.cx.build.shape(wave).unwrap().solid.faces[0];
    assert!(
        !matches!(face.surface, Surface::Bspline(_)),
        "the extrusion is no B-spline face: {:?}",
        face.surface
    );
    let net = rebuild(&mut s, wave, 8, 4);
    assert_eq!(surface(&s, net).count(), [8, 4]);
    let deviation = s.cx.build.reading(net).and_then(|r| r.deviation);
    assert!(deviation.is_some_and(|d| d < 1.0), "{deviation:?}");

    let arc = extruded(
        &mut s,
        &[SketchEntity::Arc {
            center: DVec2::ZERO,
            start: DVec2::new(10.0, 0.0),
            end: DVec2::new(0.0, 10.0),
        }],
    );
    assert!(matches!(
        s.cx.build.shape(arc).unwrap().solid.faces[0].surface,
        Surface::Cylinder(_)
    ));
    let round = rebuild(&mut s, arc, 6, 4);
    let b = surface(&s, round);
    // On the cylinder: every point of the rebuilt net's surface is 10 from
    // the axis, within the fit.
    let [[u0, u1], [v0, v1]] = b.domain();
    for i in 0..=4 {
        for j in 0..=4 {
            let p = b.eval(DVec2::new(
                u0 + (u1 - u0) * i as f64 / 4.0,
                v0 + (v1 - v0) * j as f64 / 4.0,
            ));
            assert!((p.truncate().length() - 10.0).abs() < 0.1, "{p}");
        }
    }

    // Control Points on the extrusion directly: no rebuild first.
    assert!(s.run("ff_control_points"));
    s.click(wave, false);
    assert_eq!(s.field_text("f_ff_state"), "", "taken");
    let handles = s
        .active_command()
        .expect("the dialog")
        .overlay()
        .handles
        .len();
    assert!(handles >= 8, "the net is drawn: {handles}");
    s.click_handle(1);
    s.set_field("f_ff_cp_distance", FieldValue::Length(2.0));
    let bumped = ok(&mut s);
    assert_eq!(s.cx.build.failure(bumped).map(|f| f.key), None);
}

/// Match Surface takes a cylinder's edge as its target without a rebuild first
/// (its rational form is fitted).
#[test]
fn match_surface_meets_a_cylinder_edge() {
    use crate::sketch::SketchEntity;
    let mut s = Session::new();
    let arc = extruded(
        &mut s,
        &[SketchEntity::Arc {
            center: DVec2::ZERO,
            start: DVec2::new(10.0, 0.0),
            end: DVec2::new(0.0, 10.0),
        }],
    );
    // A band standing on the cylinder's top edge, a little off it.
    let ring = |z: f64, r: f64| -> Vec<DVec3> {
        (0..4)
            .map(|k| {
                let a = std::f64::consts::FRAC_PI_2 * k as f64 / 3.0;
                DVec3::new(r * a.cos(), r * a.sin(), z)
            })
            .collect()
    };
    let (lo, _) = spline(&mut s, &ring(20.5, 10.3));
    let (hi, _) = spline(&mut s, &ring(30.0, 11.0));
    let side = multi_sections(&mut s, &[lo, hi]);
    let band = rebuild(&mut s, side, 6, 5);
    assert!(s.run("ff_match_surface"));
    let e = edge_at_z(&s, band, 20.5);
    s.click_sub(band, e, false);
    let t = edge_at_z(&s, arc, 20.0);
    s.click_sub(arc, t, false);
    s.set_field("f_ff_order", choice(1));
    assert_ne!(s.error, Some("err_ff_rational"));
    assert_ne!(s.error, Some("err_ff_not_iso"));
    let matched = ok(&mut s);
    surface(&s, matched);
    let r = s.cx.build.reading(matched).expect("a reading");
    assert!(
        r.continuity.is_some_and(|c| c.gap.value < 1e-3),
        "met: {r:?}"
    );
}

/// A pick a box cannot take is refused in words in the dialog.
#[test]
fn a_refused_pick_says_why() {
    let mut s = Session::new();
    let (a, _) = section(&mut s, 0.0, [0.0, 2.0, 1.0, 0.0]);
    let (b, _) = section(&mut s, 30.0, [1.0, 3.0, 2.0, 1.0]);
    let top = multi_sections(&mut s, &[a, b]);
    assert!(s.run("ff_match_curve"));
    s.click(top, false);
    let note = s.field_text("f_ff_state");
    assert!(note.contains("Select a curve"), "{note:?}");
    let empty = s.dialog().expect("the dialog").iter().any(|f| {
        matches!(
            f.value,
            FieldValue::Slot {
                filled: None,
                active: true
            }
        )
    });
    assert!(empty, "the box stays empty");
    // A good pick clears the note.
    s.click(a, false);
    assert_eq!(s.field_text("f_ff_state"), "");
    s.cancel();
}

/// Control Points keys its edits to the element in its box: another element
/// drops the edits past its net; a stale edit past a row labels no pole of the
/// next row.
#[test]
fn control_points_follow_a_swapped_input_and_label_only_real_poles() {
    let mut s = Session::new();
    let (a, _) = section(&mut s, 0.0, [0.0, 2.0, 1.0, 0.0]);
    let (b, _) = section(&mut s, 15.0, [3.0, 5.0, 4.0, 3.0]);
    let (c, _) = section(&mut s, 30.0, [1.0, 3.0, 2.0, 1.0]);
    let top = multi_sections(&mut s, &[a, b, c]);
    let big = rebuild(&mut s, top, 6, 5);
    let small = rebuild(&mut s, top, 4, 4);

    // An edit at the last pole of the 6 x 5 net, then the box swapped to
    // the 4 x 4 net: the edit is past it and goes.
    assert!(s.run("ff_control_points"));
    s.click(big, false);
    s.click_handle(5 * 5 + 4);
    s.set_field("f_ff_cp_distance", FieldValue::Length(1.0));
    s.set_field(
        "f_ff_element",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(small, false);
    let overlay = s.active_command().expect("the dialog").overlay();
    assert_eq!(overlay.handles.len(), 16);
    assert!(overlay.labels.is_empty(), "{:?}", overlay.labels);
    s.click_handle(4 + 1);
    s.set_field("f_ff_cp_distance", FieldValue::Length(1.0));
    let moved = ok(&mut s);
    assert_eq!(s.cx.build.error(moved), None, "not stale");
    match &s.cx.doc.feature(moved).unwrap().kind {
        FeatureKind::ControlPoints(x) => {
            assert_eq!(x.net, [4, 4]);
            assert_eq!(x.edits.len(), 1);
            assert_eq!(x.edits[0].index, [1, 1]);
        }
        other => panic!("{other:?}"),
    }

    // A pole at the end of a row of the 6 x 5 net, then the net made
    // 6 x 4: the stale edit (index 4 in a row of 4) labels nothing.
    assert!(s.run("ff_control_points"));
    s.click(big, false);
    s.click_handle(2 * 5 + 4);
    s.set_field("f_ff_cp_distance", FieldValue::Length(1.0));
    let edge = ok(&mut s);
    s.activate(big);
    s.set_field("f_ff_count_v", int(4));
    s.ok();
    s.click_empty();
    assert_eq!(s.cx.build.error(edge), Some("warn_ff_cp_stale"));
    s.activate(edge);
    let overlay = s.active_command().expect("the dialog").overlay();
    assert_eq!(overlay.handles.len(), 24);
    assert!(overlay.labels.is_empty(), "{:?}", overlay.labels);
    s.cancel();
}

/// The part opens as it was saved, its surfaces built.
#[test]
fn a_saved_part_keeps_its_freeform_features() {
    let t = trial_part();
    let mut s = Session::new();
    assert!(s.opened(&t.s.document_text(), None));
    assert_eq!(s.cx.doc.state, t.s.cx.doc.state);
    for f in [t.rebuilt, t.bumped, t.band, t.matched] {
        surface(&s, f);
    }
    assert_eq!(
        s.cx.build.reading(t.matched).and_then(|r| r.within()),
        Some(true)
    );
}

/// A control point dragged in the view moves by the drag. On the mouse top, the
/// palm pole dragged twice (one edit: the same point, Plane mode, the drags
/// added up), then another pole dragged (a second edit); the poles move by
/// exactly the drags with reach 1; the journal replays the drags; a drag before
/// an element is picked is not taken.
#[test]
fn control_points_dragged_in_the_view_move_by_the_drag() {
    let mut s = Session::new();
    let (a, _) = section(&mut s, 0.0, [0.0, 2.0, 1.0, 0.0]);
    let (b, _) = section(&mut s, 15.0, [3.0, 5.0, 4.0, 3.0]);
    let (c, _) = section(&mut s, 30.0, [1.0, 3.0, 2.0, 1.0]);
    let top = multi_sections(&mut s, &[a, b, c]);
    let rebuilt = rebuild(&mut s, top, 6, 5);
    let net = surface(&s, rebuilt);
    assert!(s.run("ff_control_points"));
    assert!(!s.drags_handles(), "no net yet: nothing to drag");
    s.drag_handle(0, DVec3::Z);
    assert!(s.active_command().is_some());
    s.click(rebuilt, false);
    assert!(s.drags_handles());
    let palm = 2 * 5 + 2;
    s.drag_handle(palm, DVec3::new(0.0, 0.0, 2.0));
    s.drag_handle(palm, DVec3::new(1.0, 0.0, 0.5));
    assert!(s.preview.is_some(), "the drag is previewed");
    let side = 4 * 5 + 1;
    s.drag_handle(side, DVec3::new(0.0, -1.5, 0.0));
    // A drag far out of the net is not taken.
    s.drag_handle(999, DVec3::X);
    let moved = ok(&mut s);
    match &s.cx.doc.feature(moved).unwrap().kind {
        FeatureKind::ControlPoints(x) => {
            assert_eq!(x.edits.len(), 2, "{:?}", x.edits);
            assert_eq!(x.edits[0].index, [2, 2]);
            assert_eq!(x.edits[0].mode, crate::freeform::CpMode::Plane);
            assert_eq!(x.edits[0].vector, [1.0, 0.0, 2.5]);
            assert_eq!(x.edits[1].index, [4, 1]);
            assert_eq!(x.edits[1].vector, [0.0, -1.5, 0.0]);
        }
        other => panic!("{other:?}"),
    }
    let after = surface(&s, moved);
    let (p0, p1) = (net.points(), after.points());
    let near = |a: DVec3, b: DVec3| (a - b).length() < 1e-9;
    assert!(near(p1[palm], p0[palm] + DVec3::new(1.0, 0.0, 2.5)));
    assert!(near(p1[side], p0[side] + DVec3::new(0.0, -1.5, 0.0)));
    let others = (0..30).filter(|k| *k != palm && *k != side);
    for k in others {
        assert!(near(p1[k], p0[k]), "pole {k} stays");
    }
    // Replayed from the journal, the drags give the same net.
    // Through text, as a saved journal is read back.
    let journal = crate::journal::Journal::parse(&s.journal().text()).expect("a journal");
    let mut again = Session::new();
    let result = again.replay(&journal);
    assert!(result.failure.is_none(), "{:?}", result.failure);
    let replayed = again
        .cx
        .doc
        .state
        .features
        .iter()
        .find(|f| matches!(f.kind, FeatureKind::ControlPoints(_)))
        .map(|f| f.id)
        .expect("Control Points replayed");
    assert_eq!(surface(&again, replayed).points(), after.points());
}
