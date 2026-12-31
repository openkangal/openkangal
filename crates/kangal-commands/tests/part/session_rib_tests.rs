// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rib (docs/design/rib_slot.md), driven through the session like a user:
//! the dialog and its boxes, a bent pipe along a line-arc-line sketch, a
//! thick profile, the profile controls, Move profile to path and Merge
//! ends, the refusals in words, undo / redo, save / open, redefine and a
//! pattern of a rib.

use crate::command::{FieldValue, Pick, SelFilter};
use crate::doc::{FeatureId, FeatureKind, ProfileControl, Rib};
use crate::naming::{FaceName, Role};
use crate::params::ParamRef;
use crate::reference::{FramePart, FrameRef};
use crate::session::Session;
use crate::sketch::{ElementId, SketchEntity};
use glam::DVec2;
use std::f64::consts::PI;

pub(crate) fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

pub(crate) fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

pub(crate) fn line(a: DVec2, b: DVec2) -> SketchEntity {
    SketchEntity::Line { a, b }
}

pub(crate) fn circle(x: f64, y: f64, radius: f64) -> SketchEntity {
    SketchEntity::Circle {
        center: v(x, y),
        radius,
    }
}

pub(crate) fn rect(a: DVec2, b: DVec2) -> Vec<SketchEntity> {
    let p = [a, v(b.x, a.y), b, v(a.x, b.y)];
    (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect()
}

/// The xy plane (sketch u = x, v = y).
pub(crate) const XY: usize = 0;
/// The yz plane (sketch u = y, v = z).
pub(crate) const YZ: usize = 1;
/// The zx plane (sketch u = z, v = x).
pub(crate) const ZX: usize = 2;

/// A sketch on origin plane `plane` (XY, YZ or ZX) with `curves`
/// (element ids 1, 2, ...), left at once: it stays selected.
pub(crate) fn sketch(s: &mut Session, plane: usize, curves: &[SketchEntity]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let p = s.cx.doc.state.features[plane].id;
    s.click(p, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add(c.clone());
    }
    assert!(s.run("exit_sketch"));
    id
}

/// The line-arc-line center curve of the bent pipe in the xy plane: 20
/// along x, a quarter turn of radius 10, 20 along y.
pub(crate) fn bend() -> Vec<SketchEntity> {
    vec![
        line(v(0.0, 0.0), v(20.0, 0.0)),
        SketchEntity::Arc {
            center: v(20.0, 10.0),
            start: v(20.0, 0.0),
            end: v(30.0, 10.0),
        },
        line(v(30.0, 10.0), v(30.0, 30.0)),
    ]
}

/// The length of [`bend`].
pub(crate) const BEND: f64 = 40.0 + 5.0 * PI;

/// Runs `command` with the profile sketch just made selected, picks the
/// center curve `center`, sets `fields`, then OK.
pub(crate) fn sweep(
    s: &mut Session,
    command: &str,
    center: FeatureId,
    fields: &[(&str, FieldValue)],
) -> FeatureId {
    assert!(s.run(command));
    s.click(center, false);
    for (key, value) in fields {
        s.set_field(key, *value);
    }
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    last(s)
}

pub(crate) fn volume(s: &Session) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_eq!(s.cx.build.shapes.len(), 1);
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    crate::measure::solid_properties(solid)
        .expect("measurable")
        .volume
}

pub(crate) fn close(got: f64, expected: f64) {
    assert!(
        (got - expected).abs() <= 1e-5 * expected.abs().max(1.0),
        "{got} vs {expected}"
    );
}

pub(crate) fn row(s: &Session, key: &str) -> Option<FieldValue> {
    s.dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .map(|f| f.value)
}

fn data(s: &Session, id: FeatureId) -> Rib {
    match &s.cx.doc.feature(id).unwrap().kind {
        FeatureKind::Rib(x) => x.clone(),
        k => panic!("not a rib: {k:?}"),
    }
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

pub(crate) fn control(i: usize) -> FieldValue {
    FieldValue::Choice {
        options: crate::commands::RIB_CONTROLS,
        selected: i,
    }
}

/// Sets the open Rib or Slot dialog (`command`) to Pulling direction along
/// origin axis `axis`: Move profile to path acts only there and under Reference
/// surface.
pub(crate) fn pull(s: &mut Session, command: &str, axis: FramePart) {
    s.set_field(&format!("f_{command}_control"), control(1));
    s.click_frame(FrameRef::origin(axis), false);
}

/// Runs `command` like [`sweep`], set to Pulling direction along `axis`
/// before `fields`.
pub(crate) fn sweep_pulled(
    s: &mut Session,
    command: &str,
    center: FeatureId,
    axis: FramePart,
    fields: &[(&str, FieldValue)],
) -> FeatureId {
    assert!(s.run(command));
    s.click(center, false);
    pull(s, command, axis);
    for (key, value) in fields {
        s.set_field(key, *value);
    }
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    last(s)
}

/// The bent pipe: a circle of radius 2 on the yz plane swept along
/// [`bend`]. Returns the session, the rib and its two sketches.
fn bent_pipe() -> (Session, FeatureId, FeatureId, FeatureId) {
    let mut s = Session::new();
    let center = sketch(&mut s, XY, &bend());
    let profile = sketch(&mut s, YZ, &[circle(0.0, 0.0, 2.0)]);
    let id = sweep(&mut s, "rib", center, &[]);
    (s, id, profile, center)
}

#[test]
fn the_dialog_opens_empty_and_fills_the_next_empty_box() {
    let mut s = Session::new();
    let center = sketch(&mut s, XY, &bend());
    let profile = sketch(&mut s, YZ, &[circle(0.0, 0.0, 2.0)]);
    s.click_empty();
    assert!(s.run("rib"));
    // The dialog opens at once with its boxes empty: not an error.
    assert_eq!(s.active_id(), Some("rib"));
    assert_eq!(s.error, None);
    assert_eq!(s.request().pick, Some(SelFilter::Profile));
    assert_eq!(
        s.prompt(),
        "Select the rib's profile: a sketch, a planar face or a planar curve"
    );
    let empty = |active| {
        Some(FieldValue::Slot {
            filled: None,
            active,
        })
    };
    assert_eq!(row(&s, "f_rib_profile"), empty(true));
    assert_eq!(row(&s, "f_rib_center"), empty(false));
    assert_eq!(row(&s, "f_rib_thick"), Some(FieldValue::Bool(false)));
    assert_eq!(row(&s, "f_rib_thickness1"), None);
    assert_eq!(row(&s, "f_rib_merge_ends"), Some(FieldValue::Bool(false)));
    assert_eq!(row(&s, "f_rib_control"), Some(control(0)));
    assert_eq!(row(&s, "f_rib_reference"), None);
    assert_eq!(row(&s, "f_rib_move_profile"), Some(FieldValue::Bool(false)));
    assert!(s.preview.is_none());
    // OK says what is missing and keeps the dialog.
    s.ok();
    assert_eq!(s.error, Some("err_rib_no_profile"));
    assert_eq!(s.active_id(), Some("rib"));
    // The first pick fills the profile; the center box is next.
    s.click(profile, false);
    assert_eq!(
        row(&s, "f_rib_profile"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Feature(profile)),
            active: false
        })
    );
    assert_eq!(row(&s, "f_rib_center"), empty(true));
    assert_eq!(s.request().pick, Some(SelFilter::CenterCurve));
    s.ok();
    assert_eq!(s.error, Some("err_rib_no_center"));
    s.click(center, false);
    assert!(matches!(
        row(&s, "f_rib_center"),
        Some(FieldValue::Slot {
            filled: Some(_),
            ..
        })
    ));
    assert!(s.preview.is_some());
    // Thick Profile shows the thickness rows (Neutral Fiber off).
    s.set_field("f_rib_thick", FieldValue::Bool(true));
    assert_eq!(row(&s, "f_rib_thickness1"), Some(FieldValue::Length(1.0)));
    assert_eq!(row(&s, "f_rib_thickness2"), Some(FieldValue::Length(0.0)));
    s.set_field("f_rib_neutral", FieldValue::Bool(true));
    assert_eq!(row(&s, "f_rib_thickness2"), None);
    // Pulling direction asks for its direction in the box it shows.
    s.set_field("f_rib_control", control(1));
    assert_eq!(row(&s, "f_rib_reference"), empty(true));
    assert_eq!(s.request().pick, Some(SelFilter::Direction));
    s.ok();
    assert_eq!(s.error, Some("err_rib_no_reference"));
    s.set_field("f_rib_control", control(2));
    assert_eq!(s.request().pick, Some(SelFilter::RefSurface));
    let features = s.cx.doc.state.features.len();
    s.cancel();
    assert_eq!(s.cx.doc.state.features.len(), features);
}

#[test]
fn a_bent_pipe_rib_along_a_line_arc_line_sketch() {
    let (s, id, profile, _) = bent_pipe();
    assert_eq!(s.cx.doc.feature(id).unwrap().name, "Rib.1");
    assert_eq!(s.cx.build.error(id), None);
    // Pappus: the disc times the length of the center curve.
    close(volume(&s), PI * 4.0 * BEND);
    // The consumed profile sketch is hidden.
    assert!(s.cx.doc.feature(profile).unwrap().hidden);
    // The side of the circle and the two caps have stable names.
    let faces = &s.cx.build.shapes[0].faces;
    assert!(faces.contains(&face(id, Role::Side, 1)), "{faces:?}");
    assert!(faces.contains(&face(id, Role::StartCap, 1)), "{faces:?}");
    assert!(faces.contains(&face(id, Role::EndCap, 1)), "{faces:?}");
    let rows = s.cx.doc.tree();
    assert!(rows.iter().any(|r| r.0 == id));
}

#[test]
fn a_thick_profile_makes_a_tube_and_a_flat_bar() {
    // A circle thickened 1 about itself: a tube from radius 2.5 to 3.5.
    let mut s = Session::new();
    let center = sketch(&mut s, XY, &bend());
    sketch(&mut s, YZ, &[circle(0.0, 0.0, 3.0)]);
    sweep(
        &mut s,
        "rib",
        center,
        &[
            ("f_rib_thick", FieldValue::Bool(true)),
            ("f_rib_neutral", FieldValue::Bool(true)),
        ],
    );
    close(volume(&s), PI * (3.5 * 3.5 - 2.5 * 2.5) * BEND);

    // An open line, 6 long, thickened to one side 1 and the other 0.5,
    // along a straight center curve 30 long.
    let mut s = Session::new();
    let center = sketch(&mut s, XY, &[line(v(0.0, 0.0), v(30.0, 0.0))]);
    sketch(&mut s, YZ, &[line(v(-3.0, 0.0), v(3.0, 0.0))]);
    let id = sweep(
        &mut s,
        "rib",
        center,
        &[
            ("f_rib_thick", FieldValue::Bool(true)),
            ("f_rib_thickness1", FieldValue::Length(1.0)),
            ("f_rib_thickness2", FieldValue::Length(0.5)),
        ],
    );
    close(volume(&s), 6.0 * 1.5 * 30.0);
    // Without Thick Profile the open line is refused in words.
    s.activate(id);
    s.set_field("f_rib_thick", FieldValue::Bool(false));
    assert!(s.preview.is_none());
    s.ok();
    assert_eq!(s.error, Some("err_rib_open_profile"));
    s.cancel();
    assert!(data(&s, id).thick);
}

#[test]
fn pulling_direction_and_reference_surface_in_a_plane_match_keep_angle() {
    let (mut s, id, _, _) = bent_pipe();
    let pipe = PI * 4.0 * BEND;
    // The bend lies in the xy plane: pulling along z keeps the same frames.
    s.activate(id);
    s.set_field("f_rib_control", control(1));
    s.click_frame(FrameRef::origin(FramePart::Z), false);
    assert!(matches!(
        row(&s, "f_rib_reference"),
        Some(FieldValue::Slot {
            filled: Some(_),
            ..
        })
    ));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(data(&s, id).control, ProfileControl::PullingDirection);
    close(volume(&s), pipe);
    // The xy plane as the reference surface: the same again.
    s.activate(id);
    s.set_field("f_rib_control", control(2));
    s.click_frame(FrameRef::origin(FramePart::Xy), false);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(data(&s, id).control, ProfileControl::ReferenceSurface);
    close(volume(&s), pipe);
    // Pulling along x runs along the first line of the bend: refused.
    s.activate(id);
    s.set_field("f_rib_control", control(1));
    s.click_frame(FrameRef::origin(FramePart::X), false);
    s.ok();
    assert_eq!(s.error, Some("err_rib_parallel"));
    s.cancel();
}

/// A U bracket 20 deep (y from -10 to 10): a base 60 long and 5 thick
/// (z from 0 to 5) and two walls 5 thick up to z = 30. Volume 11000.
fn u_bracket() -> Session {
    let mut s = Session::new();
    // In the zx plane: u is z, v is x.
    let p = [
        v(0.0, 0.0),
        v(0.0, 60.0),
        v(30.0, 60.0),
        v(30.0, 55.0),
        v(5.0, 55.0),
        v(5.0, 5.0),
        v(30.0, 5.0),
        v(30.0, 0.0),
    ];
    let curves: Vec<SketchEntity> = (0..p.len())
        .map(|i| line(p[i], p[(i + 1) % p.len()]))
        .collect();
    sketch(&mut s, ZX, &curves);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.set_field("f_mirrored", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    close(volume(&s), 11000.0);
    s
}

#[test]
fn move_profile_to_path_and_merge_ends_reach_the_walls() {
    let mut s = u_bracket();
    // A center line between the walls at z = 20, x from 20 to 40.
    let center = sketch(&mut s, ZX, &[line(v(20.0, 20.0), v(20.0, 40.0))]);
    // The profile at the origin, away from the center curve.
    sketch(&mut s, YZ, &[circle(0.0, 0.0, 3.0)]);
    assert!(s.run("rib"));
    s.click(center, false);
    s.ok();
    assert_eq!(s.error, Some("err_rib_off_path"));
    let note = s.field_text("f_rib_state");
    assert!(note.contains("does not reach"), "{note}");
    // Under Keep angle Move profile to path is greyed.
    assert!(!s.field_enabled("f_rib_move_profile"));
    // Moved to the start of the center curve it sweeps, pulled along z (the
    // same frames on this straight path); with Merge ends both ends run on
    // to the walls (x = 5 and x = 55).
    pull(&mut s, "rib", FramePart::Z);
    assert!(s.field_enabled("f_rib_move_profile"));
    s.set_field("f_rib_move_profile", FieldValue::Bool(true));
    s.set_field("f_rib_merge_ends", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let id = last(&s);
    close(volume(&s), 11000.0 + PI * 9.0 * 50.0);
    assert!(data(&s, id).merge_ends && data(&s, id).move_profile);
    let faces = &s.cx.build.shapes[0].faces;
    assert!(
        faces
            .iter()
            .any(|f| f.feature == id && f.role == Role::Side),
        "{faces:?}"
    );
}

/// A profile drawn where the center curve starts (the faucet spout) is not
/// carried away by Move profile to path: the rib is the one made without it.
#[test]
fn move_profile_to_path_keeps_a_profile_already_at_the_start() {
    let mut s = u_bracket();
    // From inside the wall at x = 0 along x at z = 20.
    let center = sketch(&mut s, ZX, &[line(v(20.0, 0.0), v(20.0, 40.0))]);
    sketch(&mut s, YZ, &[circle(0.0, 20.0, 3.0)]);
    let id = sweep(&mut s, "rib", center, &[]);
    let expected = 11000.0 + PI * 9.0 * 35.0;
    close(volume(&s), expected);
    s.activate(id);
    pull(&mut s, "rib", FramePart::Z);
    s.set_field("f_rib_move_profile", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    assert!(data(&s, id).move_profile);
    // Back to Keep angle, the move is off (it is greyed there).
    s.activate(id);
    s.set_field("f_rib_control", control(0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(!data(&s, id).move_profile);
    close(volume(&s), expected);
}

/// Merge ends carries an end on where there is material ahead and leaves a free
/// end as it is; it no longer refuses the rib.
#[test]
fn merge_ends_leaves_a_free_end_as_it_is() {
    let mut s = u_bracket();
    // Up from z = 10 to z = 20 between the walls: the start looks down at
    // the base (z = 5), the end up into the air.
    let center = sketch(&mut s, ZX, &[line(v(10.0, 30.0), v(20.0, 30.0))]);
    sketch(&mut s, XY, &[circle(0.0, 0.0, 3.0)]);
    // Pulled along x, square to the vertical path.
    let id = sweep_pulled(
        &mut s,
        "rib",
        center,
        FramePart::X,
        &[
            ("f_rib_move_profile", FieldValue::Bool(true)),
            ("f_rib_merge_ends", FieldValue::Bool(true)),
        ],
    );
    assert!(data(&s, id).merge_ends);
    // 10 swept, 5 run on down to the base, nothing added upwards.
    close(volume(&s), 11000.0 + PI * 9.0 * 15.0);
}

#[test]
fn a_rib_that_cannot_be_made_is_refused_in_words() {
    // A center curve with a corner, when corners are not allowed.
    let mut s = Session::new();
    let corner = sketch(
        &mut s,
        XY,
        &[
            line(v(0.0, 0.0), v(20.0, 0.0)),
            line(v(20.0, 0.0), v(20.0, 20.0)),
        ],
    );
    sketch(&mut s, YZ, &[circle(0.0, 0.0, 2.0)]);
    assert!(s.run("rib"));
    s.click(corner, false);
    // Cut on the mitre by itself.
    assert!(s.preview.is_some());
    let refused = FieldValue::Choice {
        options: &[],
        selected: 0,
    };
    s.set_field("f_sweep_corner", refused);
    assert!(s.preview.is_none());
    s.ok();
    assert_eq!(s.error, Some("err_rib_center_tangent"));
    assert_eq!(s.active_id(), Some("rib"));
    s.cancel();

    // A bend tighter than the profile: the sweep crosses itself.
    let tight = sketch(
        &mut s,
        XY,
        &[
            line(v(0.0, 0.0), v(20.0, 0.0)),
            SketchEntity::Arc {
                center: v(20.0, 2.0),
                start: v(20.0, 0.0),
                end: v(22.0, 2.0),
            },
            line(v(22.0, 2.0), v(22.0, 20.0)),
        ],
    );
    sketch(&mut s, YZ, &[circle(0.0, 0.0, 5.0)]);
    assert!(s.run("rib"));
    s.click(tight, false);
    s.ok();
    assert_eq!(s.error, Some("err_rib_self"));
    s.cancel();

    // Two loose pieces in the center sketch are no single curve.
    let broken = sketch(
        &mut s,
        XY,
        &[
            line(v(0.0, 0.0), v(20.0, 0.0)),
            line(v(30.0, 0.0), v(40.0, 0.0)),
        ],
    );
    sketch(&mut s, YZ, &[circle(0.0, 0.0, 2.0)]);
    assert!(s.run("rib"));
    s.click(broken, false);
    s.ok();
    assert!(
        matches!(
            s.error,
            Some("err_rib_center_chain" | "err_rib_center_broken")
        ),
        "{:?}",
        s.error
    );
    s.cancel();

    // A thick profile thicker than its circle crosses itself.
    let straight = sketch(&mut s, XY, &[line(v(0.0, 0.0), v(20.0, 0.0))]);
    sketch(&mut s, YZ, &[circle(0.0, 0.0, 1.0)]);
    assert!(s.run("rib"));
    s.click(straight, false);
    s.set_field("f_rib_thick", FieldValue::Bool(true));
    s.set_field("f_rib_neutral", FieldValue::Bool(true));
    s.set_field("f_rib_thickness1", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, Some("err_rib_thick_self"));
    s.set_field("f_rib_thickness1", FieldValue::Length(0.0));
    s.ok();
    assert_eq!(s.error, Some("err_rib_thickness"));
    s.cancel();

    // Nothing was added.
    assert!(s
        .cx
        .doc
        .state
        .features
        .iter()
        .all(|f| !matches!(f.kind, FeatureKind::Rib(_))));
}

#[test]
fn undo_redo_save_open_redefine_and_delete() {
    let (mut s, id, profile, _) = bent_pipe();
    let pipe = PI * 4.0 * BEND;
    close(volume(&s), pipe);
    // One undo step, the hidden sketch with it.
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(id).is_none());
    assert!(!s.cx.doc.feature(profile).unwrap().hidden);
    assert!(s.run("redo"));
    close(volume(&s), pipe);

    // Save and open: the same rib, the same face names.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_eq!(data(&t, id), data(&s, id));
    close(volume(&t), pipe);
    assert_eq!(t.cx.build.shapes[0].faces, s.cx.build.shapes[0].faces);

    // Redefinition: the dialog holds the values and the boxes.
    let features = s.cx.doc.state.features.len();
    s.activate(id);
    assert_eq!(s.active_id(), Some("rib"));
    assert_eq!(
        row(&s, "f_rib_profile"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Feature(profile)),
            active: false
        })
    );
    s.set_field("f_rib_thick", FieldValue::Bool(true));
    s.set_field("f_rib_neutral", FieldValue::Bool(true));
    s.set_field("f_rib_thickness1", FieldValue::Length(1.0));
    s.ok();
    assert_eq!(s.error, None);
    close(volume(&s), PI * (2.5 * 2.5 - 1.5 * 1.5) * BEND);
    assert_eq!(
        s.cx.doc.state.features.len(),
        features,
        "redefined, not added"
    );
    // The thickness follows a parameter edit.
    let p = ParamRef::feature(id, "Thickness1".to_owned());
    s.set_parameter(&p, "2").unwrap();
    close(volume(&s), PI * (3.0 * 3.0 - 1.0) * BEND);
    // Cancel leaves it as it was.
    s.activate(id);
    s.set_field("f_rib_thick", FieldValue::Bool(false));
    s.cancel();
    assert!(data(&s, id).thick);
    // Delete takes it away; undo brings it back.
    s.click(id, false);
    assert!(s.run("delete"));
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!(s.cx.doc.feature(id).is_none());
    assert!(s.run("undo"));
    close(volume(&s), PI * 8.0 * BEND);
}

#[test]
fn a_rectangular_pattern_copies_a_rib() {
    // A 60 x 40 x 10 plate below the xy plane (y from -5 to 35).
    let mut s = Session::new();
    sketch(&mut s, XY, &rect(v(0.0, -5.0), v(60.0, 35.0)));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    close(volume(&s), 24000.0);
    // A half-round rib on the top face along x from 10 to 50 (y = 0).
    let center = sketch(&mut s, ZX, &[line(v(0.0, 10.0), v(0.0, 50.0))]);
    sketch(&mut s, YZ, &[circle(0.0, 0.0, 2.0)]);
    let rib = sweep_pulled(
        &mut s,
        "rib",
        center,
        FramePart::Z,
        &[("f_rib_move_profile", FieldValue::Bool(true))],
    );
    let half = PI * 2.0 * 40.0;
    close(volume(&s), 24000.0 + half);
    s.click(rib, false);
    assert!(s.run("rect_pattern"));
    s.click_frame(FrameRef::origin(FramePart::Y), false);
    assert!(matches!(
        row(&s, "f_pat_objects"),
        Some(FieldValue::Slot { filled: Some(Pick::Feature(m)), .. }) if m == rib
    ));
    s.set_field(
        "f_pat_instances1",
        FieldValue::Integer {
            value: 3,
            min: 1,
            max: 1000,
        },
    );
    s.set_field("f_pat_spacing1", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None, "the pattern of the rib was refused");
    // Three ribs at y = 0, 10 and 20.
    close(volume(&s), 24000.0 + 3.0 * half);
}

/// A square bar twisted a quarter turn, and its angle changed by the
/// parameter.
#[test]
fn a_twisted_bar_follows_its_parameter() {
    let mut s = Session::new();
    let center = sketch(&mut s, ZX, &[line(v(0.0, 0.0), v(60.0, 0.0))]);
    sketch(&mut s, XY, &rect(v(-10.0, -4.0), v(10.0, 4.0)));
    assert!(s.run("rib"));
    s.click(center, false);
    s.set_field("f_rib_twist", FieldValue::Angle(PI / 2.0));
    s.ok();
    assert_eq!(s.error, None);
    let rib = last(&s);
    close(volume(&s), 20.0 * 8.0 * 60.0);
    // The end stands across the profile.
    let top = |s: &Session| {
        let solid = &s.cx.build.shapes[0].solid;
        let ends = solid.vertices.iter().filter(|p| p.z > 59.0);
        ends.map(|p| p.x.abs()).fold(0.0, f64::max)
    };
    assert!((top(&s) - 4.0).abs() < 1e-6, "{}", top(&s));
    let twist = ParamRef::feature(rib, "Twist");
    s.set_parameter_value(&twist, 0.0).unwrap();
    assert!((top(&s) - 10.0).abs() < 1e-9);
    close(volume(&s), 20.0 * 8.0 * 60.0);
}

/// The top face of a post as the profile, and one of two circles.
#[test]
fn a_face_and_an_outline_are_profiles_of_a_rib() {
    let mut s = Session::new();
    sketch(&mut s, XY, &rect(v(-5.0, -5.0), v(5.0, 5.0)));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(20.0));
    s.ok();
    let post = last(&s);
    let center = sketch(&mut s, ZX, &[line(v(20.0, 0.0), v(50.0, 0.0))]);
    s.click_empty();
    assert!(s.run("rib"));
    let top = crate::naming::SubName::Face(face(post, Role::EndCap, 1));
    let sub = s.cx.build.shape(post).unwrap().resolve(&top).unwrap();
    s.click_sub(post, sub, false);
    s.click(center, false);
    s.ok();
    assert_eq!(s.error, None);
    close(volume(&s), 100.0 * 50.0);

    let mut s = Session::new();
    let center = sketch(&mut s, ZX, &[line(v(0.0, 0.0), v(30.0, 0.0))]);
    let two = sketch(&mut s, XY, &[circle(0.0, 0.0, 3.0), circle(20.0, 0.0, 5.0)]);
    assert!(s.run("rib"));
    s.click(center, false);
    s.set_field(
        "f_profile_outlines",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click_sketch_element(two, ElementId(1), false);
    s.ok();
    assert_eq!(s.error, None);
    close(volume(&s), PI * 9.0 * 30.0);
}
