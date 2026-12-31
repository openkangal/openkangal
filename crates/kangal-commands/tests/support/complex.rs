// SPDX-License-Identifier: AGPL-3.0-or-later
//! Realistic parts, built with the vocabulary of `parts.rs` through the
//! session's public event path. Shared by `kangal-core/tests/complex_parts.rs` and
//! the picture tests of `kangal-app`.
//!
//! Each builder returns the ids the tests need and documents the part's
//! hand-computed volume (`*_volume`).
#![allow(dead_code)]

use super::parts::*;
use kangal_core::command::FieldValue;
use kangal_core::doc::FeatureId;
use kangal_core::session::Session;
use kangal_core::sketch::Ref;
use std::f64::consts::PI;

// ---- 1. L-bracket ----------------------------------------------------------------

/// The L-bracket: an L profile on the xy plane (legs 80 x 8 along x and
/// 8 x 60 along y), padded 40 along z; two counterbored holes through the
/// horizontal leg positioned by dimensions in their positioning sketches; a
/// slot through the vertical leg; a triangular rib on the z = 0 face sketched
/// on projected edges; the inner corner filleted; two outer edges chamfered.
pub struct Bracket {
    pub l_sketch: FeatureId,
    pub pad: FeatureId,
    pub holes: [FeatureId; 2],
    pub slot: FeatureId,
    pub rib: FeatureId,
    pub fillet: Option<FeatureId>,
    pub chamfer: Option<FeatureId>,
    /// Failures met while building (fillet / chamfer refusals).
    pub refusals: Vec<String>,
}

pub const BRACKET_L: f64 = (80.0 * 8.0 + 8.0 * 52.0) * 40.0;
/// One counterbored hole: wall d 8 over 5 mm, head d 14, 3 deep.
pub const BRACKET_HOLE: f64 = PI * (16.0 * 5.0 + 49.0 * 3.0);
/// The slot: two half circles r 4 and a 16 x 8 rectangle, 8 deep.
pub const BRACKET_SLOT: f64 = (PI * 16.0 + 16.0 * 8.0) * 8.0;
/// The rib: a right triangle with 32 mm legs, 6 thick.
pub const BRACKET_RIB: f64 = 32.0 * 32.0 / 2.0 * 6.0;
/// The concave fillet r 5 along the 34 mm of inner corner above the rib.
pub fn bracket_fillet() -> f64 {
    34.0 * 25.0 * (1.0 - PI / 4.0)
}
/// Two 2 x 2 chamfers along 40 mm.
pub const BRACKET_CHAMFERS: f64 = 2.0 * (2.0 * 2.0 / 2.0) * 40.0;

pub fn bracket_volume() -> f64 {
    BRACKET_L - 2.0 * BRACKET_HOLE - BRACKET_SLOT + BRACKET_RIB + bracket_fillet()
        - BRACKET_CHAMFERS
}

/// The L profile padded: the first step of the bracket.
pub fn bracket_base(s: &mut Session) -> (FeatureId, FeatureId) {
    let sk = sketch_on(s, "xy plane");
    polygon(
        s,
        &[
            v2(0.0, 0.0),
            v2(80.0, 0.0),
            v2(80.0, 8.0),
            v2(8.0, 8.0),
            v2(8.0, 60.0),
            v2(0.0, 60.0),
        ],
    );
    exit(s);
    let pad = pad(s, sk, 40.0);
    (sk, pad)
}

/// A counterbored hole through the horizontal leg, clicked near (x, 8, z)
/// and then placed exactly by two dimensions in its positioning sketch:
/// `from_end` from the end edge x = 80 and `from_side` from the edge z = 0.
pub fn bracket_hole(s: &mut Session, from_end: f64, from_side: f64) -> FeatureId {
    let rough = v3(80.0 - from_end - 1.3, 8.0, from_side + 0.7);
    s.click_empty();
    run(s, "hole");
    click_face(s, rough, false);
    choose(s, "f_hole_type", HOLE_COUNTERBORED);
    choose(s, "f_hole_extension", "lt_up_to_last");
    length(s, "f_hole_diameter", 8.0);
    length(s, "f_hole_head_diameter", 14.0);
    length(s, "f_hole_head_depth", 3.0);
    // Positioning Sketch from the open dialog: dimension the point, Finish
    // Sketch brings the dialog back, OK.
    s.press("f_hole_sketch");
    assert!(s.cx.active_sketch.is_some(), "the positioning sketch opens");
    assert_eq!(s.parked_id(), Some("hole"));
    let hole = last(s);
    let p = *elements(s).first().expect("the hole's point");
    let edges = project_edges(s, &[v3(80.0, 8.0, 20.0), v3(40.0, 8.0, 0.0)]);
    assert_eq!(edges.len(), 2, "two projected edges");
    dimension(s, 0, Ref::start(p), Ref::curve(edges[0]), from_end);
    dimension(s, 0, Ref::start(p), Ref::curve(edges[1]), from_side);
    exit(s);
    assert_eq!(s.active_id(), Some("hole"), "the Hole dialog is back");
    ok(s, "hole");
    hole
}

pub fn bracket(s: &mut Session) -> Bracket {
    let (l_sketch, pad) = bracket_base(s);
    let holes = [bracket_hole(s, 50.0, 20.0), bracket_hole(s, 20.0, 20.0)];

    // The slot through the vertical leg, drawn on its outer face x = 0.
    sketch_on_face(s, v3(0.0, 30.0, 20.0));
    let (a, b) = (at(s, v3(0.0, 35.0, 12.0)), at(s, v3(0.0, 35.0, 28.0)));
    elongated_hole(s, a, b, 4.0);
    let sk = exit(s);
    let slot = pocket_through(s, sk);

    // The rib on the face z = 0, on the projected inner edges.
    sketch_on_face(s, v3(4.0, 30.0, 0.0));
    let projected = project_edges(s, &[v3(40.0, 8.0, 0.0), v3(8.0, 40.0, 0.0)]);
    for e in &projected {
        to_construction(s, *e);
    }
    let corner = at(s, v3(8.0, 8.0, 0.0));
    let along_x = at(s, v3(40.0, 8.0, 0.0));
    let along_y = at(s, v3(8.0, 40.0, 0.0));
    polygon(s, &[corner, along_x, along_y]);
    let sk = exit(s);
    start_on(s, "pad", sk);
    length(s, "f_length", 6.0);
    // The face's normal points out of the material (-z): reverse into it.
    flag(s, "f_reversed", true);
    ok(s, "rib pad");
    let rib = last(s);

    let mut refusals = Vec::new();
    let fillet = match fillet(s, &[v3(8.0, 8.0, 20.0)], 5.0) {
        Ok(f) => Some(f),
        Err(e) => {
            refusals.push(format!("fillet: {e}"));
            None
        }
    };
    let chamfer = match chamfer(s, &[v3(80.0, 8.0, 20.0), v3(0.0, 60.0, 20.0)], 2.0) {
        Ok(f) => Some(f),
        Err(e) => {
            refusals.push(format!("chamfer: {e}"));
            None
        }
    };
    s.click_empty();
    Bracket {
        l_sketch,
        pad,
        holes,
        slot,
        rib,
        fillet,
        chamfer,
        refusals,
    }
}

/// Sets a value row and checks it took.
pub fn set(s: &mut Session, key: &str, value: FieldValue) {
    s.set_field(key, value);
    assert_eq!(s.error, None, "{key} refused");
}

// ---- 2. Flange -------------------------------------------------------------------

/// The flange: a Shaft about the model y axis of a stepped profile (bore
/// r 10; disk r 60, y 0..12; hub r 25, y 12..40), one hole d 9 through the
/// disk at r 45 patterned six times about the hub, a seal groove 3 deep and
/// 4 wide in the hub (y 25..29), a fillet r 3 at the step, a chamfer 1 on
/// the bore's upper edge.
pub struct Flange {
    pub profile: FeatureId,
    pub shaft: FeatureId,
    pub hole: FeatureId,
    pub pattern: FeatureId,
    pub groove: FeatureId,
    pub fillet: Option<FeatureId>,
    pub chamfer: Option<FeatureId>,
    pub refusals: Vec<String>,
}

pub const FLANGE_SHAFT: f64 = PI * ((3600.0 - 100.0) * 12.0 + (625.0 - 100.0) * 28.0);
pub const FLANGE_HOLE: f64 = PI * 4.5 * 4.5 * 12.0;
pub const FLANGE_GROOVE: f64 = PI * (625.0 - 484.0) * 4.0;

/// A concave fillet of radius `r` along a circle of radius `rc` (the
/// corner), whose spandrel lies outward (+1) or inward (-1).
pub fn ring_fillet(r: f64, rc: f64, outward: f64) -> f64 {
    let area = r * r * (1.0 - PI / 4.0);
    let offset = r * (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI);
    2.0 * PI * (rc + outward * offset) * area
}

/// A 45-degree chamfer of leg `c` along a circle of radius `rc` cutting
/// outward (+1, a bore) or inward (-1, a shaft end).
pub fn ring_chamfer(c: f64, rc: f64, outward: f64) -> f64 {
    2.0 * PI * (rc + outward * c / 3.0) * (c * c / 2.0)
}

pub fn flange_volume() -> f64 {
    FLANGE_SHAFT - 6.0 * FLANGE_HOLE - FLANGE_GROOVE + ring_fillet(3.0, 25.0, 1.0)
        - ring_chamfer(1.0, 10.0, 1.0)
}

/// A point on the circle of radius r at height y about the model y axis.
pub fn on_ring(r: f64, y: f64, degrees: f64) -> kangal_core::DVec3 {
    let a = degrees.to_radians();
    v3(r * a.cos(), y, r * a.sin())
}

pub fn flange_body(s: &mut Session) -> (FeatureId, FeatureId) {
    let sk = sketch_on(s, "xy plane");
    polygon(
        s,
        &[
            v2(10.0, 0.0),
            v2(60.0, 0.0),
            v2(60.0, 12.0),
            v2(25.0, 12.0),
            v2(25.0, 40.0),
            v2(10.0, 40.0),
        ],
    );
    axis(s, v2(0.0, -10.0), v2(0.0, 50.0));
    exit(s);
    let shaft = shaft(s, sk);
    (sk, shaft)
}

pub fn flange(s: &mut Session) -> Flange {
    let (profile, shaft) = flange_body(s);
    let hole = hole(s, v3(45.0, 12.0, 0.0), |s| {
        choose(s, "f_hole_extension", "lt_up_to_last");
        length(s, "f_hole_diameter", 9.0);
    });
    // Six around the hub (its cylindrical face gives the axis).
    s.click_empty();
    s.click(hole, false);
    run(s, "circ_pattern");
    choose(s, "f_cp_mode", "cp_mode_complete_crown");
    integer(s, "f_cp_instances", 6);
    activate_box(s, "f_cp_axis");
    click_face(s, on_ring(25.0, 30.0, 60.0), false);
    ok(s, "circular pattern");
    let pattern = last(s);

    let sk = sketch_on(s, "xy plane");
    rectangle(s, v2(22.0, 25.0), v2(27.0, 29.0));
    axis(s, v2(0.0, -10.0), v2(0.0, 50.0));
    exit(s);
    let groove = groove(s, sk);

    let mut refusals = Vec::new();
    let fillet = fillet(s, &[on_ring(25.0, 12.0, 100.0)], 3.0)
        .map_err(|e| refusals.push(format!("fillet: {e}")))
        .ok();
    let chamfer = chamfer(s, &[on_ring(10.0, 40.0, 100.0)], 1.0)
        .map_err(|e| refusals.push(format!("chamfer: {e}")))
        .ok();
    s.click_empty();
    Flange {
        profile,
        shaft,
        hole,
        pattern,
        groove,
        fillet,
        chamfer,
        refusals,
    }
}

// ---- 4. Housing ------------------------------------------------------------------

/// The housing: a 100 x 60 x 40 box hollowed from the top (walls 4, floor
/// 6), a boss r 5 (z 6..36) at (10, 10) patterned 2 x 2 (80 x 40), a blind
/// hole d 3 x 12 in the first boss copied to the others by a User Pattern,
/// the four outer vertical edges filleted r 5, a window 40 x 15 through the
/// front wall (Up to next), and a lid (plate 100 x 60 x 4 with a lip
/// 91 x 51 x 3) as a second body, added to PartBody by a boolean.
pub struct Housing {
    pub pad: FeatureId,
    pub pocket: FeatureId,
    pub boss: FeatureId,
    pub boss_pattern: FeatureId,
    pub hole: FeatureId,
    pub hole_pattern: FeatureId,
    pub fillet: Option<FeatureId>,
    pub window: FeatureId,
    pub lid_body: FeatureId,
    pub boolean: Option<FeatureId>,
    pub refusals: Vec<String>,
}

pub const HOUSING_BOX: f64 = 100.0 * 60.0 * 40.0;
pub const HOUSING_CAVITY: f64 = 92.0 * 52.0 * 34.0;
pub const HOUSING_BOSS: f64 = PI * 25.0 * 30.0;
pub const HOUSING_HOLE: f64 = PI * 2.25 * 12.0;
pub const HOUSING_WINDOW: f64 = 40.0 * 15.0 * 4.0;
pub const HOUSING_LID: f64 = 100.0 * 60.0 * 4.0 + 91.0 * 51.0 * 3.0;
pub fn housing_fillets() -> f64 {
    4.0 * 25.0 * (1.0 - PI / 4.0) * 40.0
}

/// The housing without its lid.
pub fn housing_volume() -> f64 {
    HOUSING_BOX - HOUSING_CAVITY + 4.0 * HOUSING_BOSS
        - 4.0 * HOUSING_HOLE
        - housing_fillets()
        - HOUSING_WINDOW
}

/// A Boolean (`command`: boolean_add, boolean_remove, boolean_intersect,
/// boolean_assemble) of `operated` into the In Work body (or PartBody).
pub fn boolean(s: &mut Session, command: &str, operated: FeatureId) -> Result<FeatureId, String> {
    s.click_empty();
    run(s, command);
    s.click(operated, false);
    let n = note(s, "f_bool_state");
    match try_ok(s) {
        Ok(()) => Ok(last(s)),
        Err(e) => {
            s.cancel();
            Err(format!("{e}; note {n:?}"))
        }
    }
}

/// The open box with bosses, holes, fillets and window: PartBody only.
pub fn housing_shell(s: &mut Session) -> Housing {
    let sk = sketch_on(s, "xy plane");
    rectangle(s, v2(0.0, 0.0), v2(100.0, 60.0));
    exit(s);
    let pad = pad(s, sk, 40.0);

    sketch_on_face(s, v3(50.0, 30.0, 40.0));
    let (a, b) = (at(s, v3(4.0, 4.0, 40.0)), at(s, v3(96.0, 56.0, 40.0)));
    rectangle(s, a, b);
    let sk = exit(s);
    let pocket = pocket(s, sk, 34.0);

    sketch_on_face(s, v3(50.0, 30.0, 6.0));
    let c = at(s, v3(10.0, 10.0, 6.0));
    circle(s, c, 5.0);
    let sk = exit(s);
    start_on(s, "pad", sk);
    length(s, "f_length", 30.0);
    ok(s, "boss");
    let boss = last(s);

    s.click_empty();
    s.click(boss, false);
    run(s, "rect_pattern");
    activate_box(s, "f_pat_reference1");
    click_named(s, "yz plane");
    integer(s, "f_pat_instances1", 2);
    length(s, "f_pat_spacing1", 80.0);
    integer(s, "f_pat_instances2", 2);
    length(s, "f_pat_spacing2", 40.0);
    activate_box(s, "f_pat_reference2");
    click_named(s, "zx plane");
    ok(s, "boss pattern");
    let boss_pattern = last(s);

    let hole = hole(s, v3(10.0, 10.0, 36.0), |s| {
        length(s, "f_hole_diameter", 3.0);
        length(s, "f_hole_depth", 12.0);
    });
    // The positions of the other three holes: points of a sketch.
    let positions = sketch_on(s, "xy plane");
    for p in [v2(90.0, 10.0), v2(10.0, 50.0), v2(90.0, 50.0)] {
        point(s, p);
    }
    exit(s);
    s.click_empty();
    s.click(hole, false);
    run(s, "user_pattern");
    activate_box(s, "f_up_positions");
    s.click(positions, false);
    ok(s, "user pattern");
    let hole_pattern = last(s);

    let mut refusals = Vec::new();
    let fillet = fillet(
        s,
        &[
            v3(0.0, 0.0, 20.0),
            v3(100.0, 0.0, 20.0),
            v3(100.0, 60.0, 20.0),
            v3(0.0, 60.0, 20.0),
        ],
        5.0,
    )
    .map_err(|e| refusals.push(format!("fillet: {e}")))
    .ok();

    sketch_on_face(s, v3(50.0, 0.0, 35.0));
    let (a, b) = (at(s, v3(30.0, 0.0, 15.0)), at(s, v3(70.0, 0.0, 30.0)));
    rectangle(s, a, b);
    let sk = exit(s);
    start_on(s, "pocket", sk);
    choose(s, "f_type", "lt_up_to_next");
    ok(s, "window");
    let window = last(s);
    s.click_empty();
    Housing {
        pad,
        pocket,
        boss,
        boss_pattern,
        hole,
        hole_pattern,
        fillet,
        window,
        lid_body: pad,
        boolean: None,
        refusals,
    }
}

/// The lid in a new body: a plate on the rim and a lip into the opening.
pub fn housing_lid(s: &mut Session) -> FeatureId {
    s.click_empty();
    run(s, "insert_body");
    let body = last(s);
    let sk = sketch_on_face(s, v3(2.0, 30.0, 40.0));
    let (a, b) = (at(s, v3(0.0, 0.0, 40.0)), at(s, v3(100.0, 60.0, 40.0)));
    rectangle(s, a, b);
    exit(s);
    pad(s, sk, 4.0);
    // The lip: on the plate's underside over the opening, 3 down.
    let sk = sketch_on_face(s, v3(50.0, 30.0, 40.0));
    let (a, b) = (at(s, v3(4.5, 4.5, 40.0)), at(s, v3(95.5, 55.5, 40.0)));
    rectangle(s, a, b);
    exit(s);
    pad(s, sk, 3.0);
    body
}

pub fn housing(s: &mut Session) -> Housing {
    let mut h = housing_shell(s);
    h.lid_body = housing_lid(s);
    let part_body = id(s, "PartBody");
    in_work_body(s, part_body);
    h.boolean = boolean(s, "boolean_add", h.lid_body)
        .map_err(|e| h.refusals.push(format!("add: {e}")))
        .ok();
    s.click_empty();
    h
}

/// Define In Work Object on a body.
pub fn in_work_body(s: &mut Session, body: FeatureId) {
    s.click_empty();
    s.click(body, false);
    run(s, "define_in_work_object");
}

// ---- 6. Parametric plate ---------------------------------------------------------

/// The parameters of the plate.
#[derive(Clone, Copy, Debug)]
pub struct PlateParams {
    pub w: f64,
    pub h: f64,
    pub t: f64,
    pub d: f64,
    pub n: f64,
    pub m: f64,
}

pub const PLATE: PlateParams = PlateParams {
    w: 120.0,
    h: 80.0,
    t: 10.0,
    d: 8.0,
    n: 4.0,
    m: 10.0,
};

/// W x H x T plate, a round pocket r H/4 at the centre T/2 deep, holes d D
/// through in two rows of N from (M, M), spaced (W - 2M)/(N - 1) and H - 2M.
pub fn plate_volume(p: PlateParams) -> f64 {
    let r = p.h / 4.0;
    p.w * p.h * p.t - PI * r * r * p.t / 2.0 - 2.0 * p.n * PI * (p.d / 2.0).powi(2) * p.t
}

pub struct Plate {
    pub sketch: FeatureId,
    pub pad: FeatureId,
    pub pocket: FeatureId,
    pub hole: FeatureId,
    pub pattern: FeatureId,
}

/// The line of the active sketch from `a` to `b` (either way).
pub fn line_between(
    s: &Session,
    a: kangal_core::DVec2,
    b: kangal_core::DVec2,
) -> kangal_core::sketch::ElementId {
    use kangal_core::sketch::SketchEntity;
    let sk = s.cx.active_sketch.expect("in a sketch");
    s.cx.doc
        .sketch(sk)
        .unwrap()
        .elements
        .iter()
        .find(|e| match e.curve {
            SketchEntity::Line { a: p, b: q } => {
                (p.distance(a) < 1e-6 && q.distance(b) < 1e-6)
                    || (p.distance(b) < 1e-6 && q.distance(a) < 1e-6)
            }
            _ => false,
        })
        .unwrap_or_else(|| panic!("no line {a} - {b}"))
        .id
}

/// The radius dimension of the circle `e` in the active sketch.
pub fn radius_of(
    s: &Session,
    e: kangal_core::sketch::ElementId,
) -> Option<kangal_core::sketch::ConstraintId> {
    use kangal_core::sketch::{ConstraintKind, Ref};
    let sk = s.cx.active_sketch.expect("in a sketch");
    s.cx.doc
        .sketch(sk)
        .unwrap()
        .constraints
        .iter()
        .find(
            |c| matches!(c.kind, ConstraintKind::Radius { circle, .. } if circle == Ref::curve(e)),
        )
        .map(|c| c.id)
}

/// Drives the dimension `c` of the active sketch with `formula`.
pub fn drive_dimension(s: &mut Session, c: kangal_core::sketch::ConstraintId, formula: &str) {
    s.edit_constraint(c);
    s.set_field_formula("f_value", formula)
        .unwrap_or_else(|e| panic!("formula {formula}: {e:?}"));
    ok(s, "dimension formula");
}

pub fn formula_row(s: &mut Session, key: &str, formula: &str) {
    s.set_field_formula(key, formula)
        .unwrap_or_else(|e| panic!("{key} = {formula}: {e:?}"));
}

pub fn plate(s: &mut Session) -> Plate {
    use kangal_core::params::ParamKind;
    let p = PLATE;
    for (name, kind, value) in [
        ("W", ParamKind::Length, "120"),
        ("H", ParamKind::Length, "80"),
        ("T", ParamKind::Length, "10"),
        ("D", ParamKind::Length, "8"),
        ("N", ParamKind::Integer, "4"),
        ("M", ParamKind::Length, "10"),
    ] {
        s.add_parameter(kind, Some(name), Some(value))
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }
    let sketch = sketch_on(s, "xy plane");
    rectangle(s, v2(0.0, 0.0), v2(p.w, p.h));
    let bottom = line_between(s, v2(0.0, 0.0), v2(p.w, 0.0));
    let left = line_between(s, v2(0.0, 0.0), v2(0.0, p.h));
    let c = length_dimension(s, bottom, p.w);
    drive_dimension(s, c, "W");
    let c = length_dimension(s, left, p.h);
    drive_dimension(s, c, "H");
    exit(s);
    start_on(s, "pad", sketch);
    formula_row(s, "f_length", "T");
    ok(s, "plate pad");
    let pad = last(s);

    sketch_on_face(s, v3(5.0, 5.0, p.t));
    let centre = at(s, v3(p.w / 2.0, p.h / 2.0, p.t));
    // A typed radius leaves its own radius dimension: drive that one (a
    // second radius dimension would conflict, see `plate_with_two_radius_
    // dimensions_reports_the_conflict`).
    let circle = circle(s, centre, p.h / 4.0);
    let c = radius_of(s, circle).expect("the typed radius is dimensioned");
    drive_dimension(s, c, "H / 4");
    // The centre from the plate's corner, by two projected edges.
    let edges = project_edges(s, &[v3(50.0, 0.0, p.t), v3(0.0, 50.0, p.t)]);
    let c = dimension(
        s,
        0,
        kangal_core::sketch::Ref::center(circle),
        kangal_core::sketch::Ref::curve(edges[0]),
        p.h / 2.0,
    );
    drive_dimension(s, c, "H / 2");
    let c = dimension(
        s,
        0,
        kangal_core::sketch::Ref::center(circle),
        kangal_core::sketch::Ref::curve(edges[1]),
        p.w / 2.0,
    );
    drive_dimension(s, c, "W / 2");
    let sk = exit(s);
    start_on(s, "pocket", sk);
    formula_row(s, "f_length", "T / 2");
    ok(s, "plate pocket");
    let pocket = last(s);

    s.click_empty();
    run(s, "hole");
    click_face(s, v3(p.m, p.m, p.t), false);
    choose(s, "f_hole_extension", "lt_up_to_last");
    formula_row(s, "f_hole_diameter", "D");
    ok(s, "plate hole");
    let hole = last(s);

    s.click_empty();
    s.click(hole, false);
    run(s, "rect_pattern");
    activate_box(s, "f_pat_reference1");
    click_named(s, "yz plane");
    formula_row(s, "f_pat_instances1", "N");
    formula_row(s, "f_pat_spacing1", "(W - 2 * M) / (N - 1)");
    integer(s, "f_pat_instances2", 2);
    formula_row(s, "f_pat_spacing2", "H - 2 * M");
    activate_box(s, "f_pat_reference2");
    click_named(s, "zx plane");
    ok(s, "plate pattern");
    let pattern = last(s);
    s.click_empty();
    Plate {
        sketch,
        pad,
        pocket,
        hole,
        pattern,
    }
}

// ---- 3. Stepped shaft ------------------------------------------------------------

/// The stepped shaft about the model x axis: r 10 (x 0..30), r 15
/// (x 30..80), r 12 (x 80..120); circlip grooves 1.5 wide, 0.8 deep at
/// x 20 and x 100; a keyway (slot 30 x 8, centres x 44..66) 4 deep from the
/// plane z = 15 (a reference Plane offset from xy); a cross hole d 6 along y
/// at x 55 (a pocket of a circle on the zx plane, mirrored extent); 1 mm
/// chamfers at both ends.
pub struct SteppedShaft {
    pub profile: FeatureId,
    pub shaft: FeatureId,
    pub grooves: [FeatureId; 2],
    pub key_plane: FeatureId,
    pub keyway: FeatureId,
    pub cross: FeatureId,
    pub chamfer: Option<FeatureId>,
    pub refusals: Vec<String>,
}

pub const SHAFT_BODY: f64 = PI * (100.0 * 30.0 + 225.0 * 50.0 + 144.0 * 40.0);
pub const SHAFT_CLIPS: f64 = PI * ((100.0 - 9.2 * 9.2) + (144.0 - 11.2 * 11.2)) * 1.5;

/// Simpson's rule on [a, b] with n (even) intervals.
pub fn simpson(f: impl Fn(f64) -> f64, a: f64, b: f64, n: usize) -> f64 {
    let h = (b - a) / n as f64;
    let mut s = f(a) + f(b);
    for i in 1..n {
        let w = if i % 2 == 1 { 4.0 } else { 2.0 };
        s += w * f(a + h * i as f64);
    }
    s * h / 3.0
}

/// The keyway: the slot (a 22 x 8 rectangle and a disk r 4) times the depth
/// of the cylinder r 15 above z = 11.
pub fn shaft_keyway() -> f64 {
    keyway_between(11.0, 15.0)
}

/// The material of the cylinder r 15 inside the slot between z = lo and
/// z = hi (a pocket from a plane at hi, hi - lo deep).
pub fn keyway_between(lo: f64, hi: f64) -> f64 {
    let depth = |y: f64| ((225.0 - y * y).sqrt().min(hi) - lo).max(0.0);
    let rect = 22.0 * simpson(depth, -4.0, 4.0, 4000);
    let disk = simpson(
        |y| 2.0 * (16.0 - y * y).max(0.0).sqrt() * depth(y),
        -4.0,
        4.0,
        4000,
    );
    rect + disk
}

/// The cross hole: a disk r 3 (in x, z) times the chord 2 sqrt(225 - z^2).
pub fn shaft_cross_hole() -> f64 {
    simpson(
        |z| 2.0 * (9.0 - z * z).max(0.0).sqrt() * 2.0 * (225.0 - z * z).sqrt(),
        -3.0,
        3.0,
        4000,
    )
}

pub fn shaft_volume() -> f64 {
    SHAFT_BODY
        - SHAFT_CLIPS
        - shaft_keyway()
        - shaft_cross_hole()
        - ring_chamfer(1.0, 10.0, -1.0)
        - ring_chamfer(1.0, 12.0, -1.0)
}

/// A point on the circle of radius r at x about the model x axis.
pub fn on_x_ring(x: f64, r: f64, degrees: f64) -> kangal_core::DVec3 {
    let a = degrees.to_radians();
    v3(x, r * a.cos(), r * a.sin())
}

/// A reference Plane offset from the plane feature `from` by `offset`.
pub fn offset_plane(s: &mut Session, from: &str, offset: f64) -> FeatureId {
    s.click_empty();
    run(s, "ref_plane");
    choose(s, "f_pl_type", "pl_type_offset");
    click_named(s, from);
    length(s, "f_pl_offset", offset);
    ok(s, "offset plane");
    last(s)
}

pub fn stepped_shaft(s: &mut Session) -> SteppedShaft {
    let profile = sketch_on(s, "xy plane");
    polygon(
        s,
        &[
            v2(0.0, 0.0),
            v2(0.0, 10.0),
            v2(30.0, 10.0),
            v2(30.0, 15.0),
            v2(80.0, 15.0),
            v2(80.0, 12.0),
            v2(120.0, 12.0),
            v2(120.0, 0.0),
        ],
    );
    axis(s, v2(-10.0, 0.0), v2(130.0, 0.0));
    exit(s);
    let shaft = shaft(s, profile);

    let mut grooves = Vec::new();
    for (x, r) in [(20.0, 10.0), (100.0, 12.0)] {
        let sk = sketch_on(s, "xy plane");
        rectangle(s, v2(x, r - 0.8), v2(x + 1.5, r + 1.0));
        axis(s, v2(-10.0, 0.0), v2(130.0, 0.0));
        exit(s);
        grooves.push(groove(s, sk));
    }

    let key_plane = offset_plane(s, "xy plane", 15.0);
    s.click_empty();
    run(s, "sketch");
    s.click(key_plane, false);
    assert!(s.cx.active_sketch.is_some(), "the plane is a support");
    let (a, b) = (at(s, v3(44.0, 0.0, 15.0)), at(s, v3(66.0, 0.0, 15.0)));
    elongated_hole(s, a, b, 4.0);
    let sk = exit(s);
    let keyway = pocket(s, sk, 4.0);

    let sk = sketch_on(s, "zx plane");
    let c = at(s, v3(55.0, 0.0, 0.0));
    circle(s, c, 3.0);
    exit(s);
    start_on(s, "pocket", sk);
    flag(s, "f_mirrored", true);
    length(s, "f_length", 20.0);
    ok(s, "cross hole");
    let cross = last(s);

    let mut refusals = Vec::new();
    let chamfer = chamfer(
        s,
        &[on_x_ring(0.0, 10.0, 100.0), on_x_ring(120.0, 12.0, 100.0)],
        1.0,
    )
    .map_err(|e| refusals.push(format!("chamfer: {e}")))
    .ok();
    s.click_empty();
    SteppedShaft {
        profile,
        shaft,
        grooves: [grooves[0], grooves[1]],
        key_plane,
        keyway,
        cross,
        chamfer,
        refusals,
    }
}

// ---- 5. Multi-body boolean piece -------------------------------------------------

pub const MB_BLOCK: f64 = 60.0 * 40.0 * 30.0;
pub const MB_CYLINDER: f64 = PI * 64.0 * 50.0;
/// The bicone: frustums r 0-10 (5 high), 10-12 (10), 12-10 (10), 10-0 (5).
pub const MB_BICONE: f64 = PI * (500.0 / 3.0 + 2.0 * 10.0 * 364.0 / 3.0 + 500.0 / 3.0);

/// A reference point by coordinates.
pub fn ref_point(s: &mut Session, p: kangal_core::DVec3) -> FeatureId {
    s.click_empty();
    run(s, "ref_point");
    choose(s, "f_pt_type", "pt_type_coordinates");
    length(s, "f_pt_x", p.x);
    length(s, "f_pt_y", p.y);
    length(s, "f_pt_z", p.z);
    ok(s, "point");
    last(s)
}

/// A reference line through the point feature `point` along the normal of
/// the plane feature `along` (Point-Direction), from -half to +half.
pub fn ref_line_along(s: &mut Session, point: FeatureId, along: &str, half: f64) -> FeatureId {
    s.click_empty();
    run(s, "ref_line");
    choose(s, "f_ln_type", "ln_type_point_direction");
    activate_box(s, "f_ln_point");
    s.click(point, false);
    activate_box(s, "f_ln_direction");
    click_named(s, along);
    length(s, "f_ln_start", -half);
    length(s, "f_ln_end", half);
    ok(s, "line");
    last(s)
}

/// PartBody: the block 60 x 40 x 30.
pub fn mb_block(s: &mut Session) -> FeatureId {
    let sk = sketch_on(s, "xy plane");
    rectangle(s, v2(0.0, 0.0), v2(60.0, 40.0));
    exit(s);
    pad(s, sk, 30.0)
}

/// Body.2: a cylinder r 8 along z (z -10..40) at (30, 20), turned 30
/// degrees about a reference line along y through (30, 20, 15).
pub fn mb_cylinder(s: &mut Session) -> FeatureId {
    s.click_empty();
    run(s, "insert_body");
    let body = last(s);
    let sk = sketch_on(s, "xy plane");
    circle(s, v2(30.0, 20.0), 8.0);
    exit(s);
    start_on(s, "pad", sk);
    length(s, "f_length", 40.0);
    length(s, "f_length2", 10.0);
    ok(s, "cylinder");
    let p = ref_point(s, v3(30.0, 20.0, 15.0));
    let axis = ref_line_along(s, p, "zx plane", 30.0);
    s.click_empty();
    run(s, "part_rotation");
    activate_box(s, "f_rot_axis");
    s.click(axis, false);
    angle(s, "f_rot_angle", 30.0);
    ok(s, "rotation");
    body
}

/// Body.3: a bicone revolved about a vertical sketch axis at x = 60 in the
/// plane y = 20 (a reference plane offset from zx), its equator r 12 at
/// z = 30, so it overlaps the block's side x = 60.
pub fn mb_bicone(s: &mut Session) -> FeatureId {
    s.click_empty();
    run(s, "insert_body");
    let body = last(s);
    let plane = offset_plane(s, "zx plane", 20.0);
    s.click_empty();
    run(s, "sketch");
    s.click(plane, false);
    assert!(s.cx.active_sketch.is_some());
    let pts: Vec<_> = [
        (60.0, 15.0),
        (70.0, 20.0),
        (72.0, 30.0),
        (70.0, 40.0),
        (60.0, 45.0),
    ]
    .iter()
    .map(|&(x, z)| at(s, v3(x, 20.0, z)))
    .collect();
    polygon(s, &pts);
    let (a, b) = (at(s, v3(60.0, 20.0, 5.0)), at(s, v3(60.0, 20.0, 55.0)));
    axis(s, a, b);
    let sk = exit(s);
    shaft(s, sk);
    body
}

pub struct MultiBody {
    pub block: FeatureId,
    pub cylinder: FeatureId,
    pub bicone: FeatureId,
    pub remove: Result<FeatureId, String>,
    pub add: Result<FeatureId, String>,
}

/// The three bodies, the cylinder removed from the block and the bicone
/// added to it.
pub fn multi_body(s: &mut Session) -> MultiBody {
    let block = mb_block(s);
    let cylinder = mb_cylinder(s);
    let bicone = mb_bicone(s);
    let part = id(s, "PartBody");
    in_work_body(s, part);
    let remove = boolean(s, "boolean_remove", cylinder);
    let add = boolean(s, "boolean_add", bicone);
    s.click_empty();
    MultiBody {
        block,
        cylinder,
        bicone,
        remove,
        add,
    }
}

/// Translation by coordinates of the In Work body.
pub fn translate(s: &mut Session, d: kangal_core::DVec3) -> Result<FeatureId, String> {
    s.click_empty();
    run(s, "part_translation");
    choose(s, "f_tr_mode", "tr_mode_coordinates");
    length(s, "f_tr_x", d.x);
    length(s, "f_tr_y", d.y);
    length(s, "f_tr_z", d.z);
    match try_ok(s) {
        Ok(()) => Ok(last(s)),
        Err(e) => {
            s.cancel();
            Err(e)
        }
    }
}

// ---- 7. Reference-driven part ----------------------------------------------------

pub struct RefPart {
    pub set: FeatureId,
    pub top_plane: FeatureId,
    pub tilted: FeatureId,
    pub upper: FeatureId,
    pub mid: FeatureId,
    pub system: FeatureId,
    pub block: FeatureId,
    pub raise: FeatureId,
    pub slab_body: FeatureId,
    pub remove: Result<FeatureId, String>,
    pub bore: FeatureId,
}

/// 80 x 60 x 70 less a slab x 35..45 and a bore r 5 at (20, 30).
pub const REF_VOLUME: f64 = 80.0 * 60.0 * 70.0 - 10.0 * 60.0 * 70.0 - PI * 25.0 * 70.0;

/// A reference plane of `ty` whose boxes take the features `refs` in order.
pub fn ref_plane(
    s: &mut Session,
    ty: &str,
    refs: &[(&str, FeatureId)],
    setup: impl FnOnce(&mut Session),
) -> FeatureId {
    s.click_empty();
    run(s, "ref_plane");
    choose(s, "f_pl_type", ty);
    for (key, f) in refs {
        activate_box(s, key);
        s.click(*f, false);
    }
    setup(s);
    ok(s, ty);
    last(s)
}

/// The geometrical set: points, a line, planes of five types and an axis
/// system; then PartBody: a block padded up to the three-point plane, raised
/// to the parallel plane by a pad Up to next from a sketch of projected
/// edges, a slab body from intersected edges removed, and a bore pocketed
/// Up to last from the axis system's xy plane.
pub fn reference_part(s: &mut Session) -> RefPart {
    use kangal_core::reference::{FramePart, FrameRef};
    s.click_empty();
    run(s, "insert_geometrical_set");
    s.ok();
    let set = last(s);
    let p1 = ref_point(s, v3(0.0, 0.0, 50.0));
    let p2 = ref_point(s, v3(80.0, 0.0, 50.0));
    let p3 = ref_point(s, v3(0.0, 60.0, 50.0));
    let p4 = ref_point(s, v3(20.0, 30.0, 70.0));
    let p5 = ref_point(s, v3(0.0, 0.0, 70.0));
    let top_plane = ref_plane(
        s,
        "pl_type_three_points",
        &[
            ("f_pl_point1", p1),
            ("f_pl_point2", p2),
            ("f_pl_point3", p3),
        ],
        |_| {},
    );
    s.click_empty();
    run(s, "ref_line");
    choose(s, "f_ln_type", "ln_type_point_point");
    activate_box(s, "f_ln_first");
    s.click(p1, false);
    activate_box(s, "f_ln_second");
    s.click(p2, false);
    ok(s, "line");
    let edge_line = last(s);
    let xy = id(s, "xy plane");
    let tilted = ref_plane(
        s,
        "pl_type_angle",
        &[("f_pl_axis", edge_line), ("f_pl_reference", xy)],
        |s| angle(s, "f_pl_angle", 30.0),
    );
    let upper = ref_plane(
        s,
        "pl_type_parallel_point",
        &[("f_pl_reference", xy), ("f_pl_point", p5)],
        |_| {},
    );
    let yz = id(s, "yz plane");
    let mid = ref_plane(s, "pl_type_offset", &[("f_pl_reference", yz)], |s| {
        length(s, "f_pl_offset", 40.0)
    });
    s.click_empty();
    run(s, "axis_system");
    activate_box(s, "f_as_origin");
    s.click(p4, false);
    ok(s, "axis system");
    let system = last(s);

    let part = id(s, "PartBody");
    in_work_body(s, part);
    let sk = sketch_on(s, "xy plane");
    rectangle(s, v2(0.0, 0.0), v2(80.0, 60.0));
    exit(s);
    start_on(s, "pad", sk);
    choose(s, "f_type", "lt_up_to_plane");
    activate_box(s, "f_limit");
    s.click(top_plane, false);
    ok(s, "pad up to plane");
    let block = last(s);

    // The block's top edges projected onto the plane z = 70; padded back
    // down Up to next (the block's top).
    s.click_empty();
    run(s, "sketch");
    s.click(upper, false);
    assert!(s.cx.active_sketch.is_some());
    project_edges(
        s,
        &[
            v3(40.0, 0.0, 50.0),
            v3(80.0, 30.0, 50.0),
            v3(40.0, 60.0, 50.0),
            v3(0.0, 30.0, 50.0),
        ],
    );
    let sk = exit(s);
    start_on(s, "pad", sk);
    choose(s, "f_type", "lt_up_to_next");
    flag(s, "f_reversed", true);
    ok(s, "pad up to next");
    let raise = last(s);

    // A slab body on the plane x = 40 from the section of the part.
    s.click_empty();
    run(s, "insert_body");
    let slab_body = last(s);
    s.click_empty();
    run(s, "sketch");
    s.click(mid, false);
    assert!(s.cx.active_sketch.is_some());
    let before = elements(s).len();
    run(s, "intersect_3d");
    // The front and back faces may be two faces each (block and raise).
    let mut faces = Vec::new();
    for p in [
        v3(20.0, 0.0, 25.0),
        v3(20.0, 0.0, 60.0),
        v3(20.0, 60.0, 25.0),
        v3(20.0, 60.0, 60.0),
        v3(20.0, 30.0, 0.0),
        v3(20.0, 30.0, 70.0),
    ] {
        let f = face_at(s, p);
        if !faces.contains(&f) {
            faces.push(f);
        }
    }
    for (b, f) in faces {
        s.click_sub(b, f, true);
    }
    ok(s, "intersect 3d");
    assert!(elements(s).len() - before >= 4, "the section lines");
    let sk = exit(s);
    start_on(s, "pad", sk);
    flag(s, "f_mirrored", true);
    length(s, "f_length", 5.0);
    ok(s, "slab");
    in_work_body(s, part);
    let remove = boolean(s, "boolean_remove", slab_body);

    // The bore from the axis system's xy plane, through all.
    s.click_empty();
    run(s, "sketch");
    s.click_frame(FrameRef::of(system, FramePart::Xy), false);
    assert!(
        s.cx.active_sketch.is_some(),
        "an axis system plane is a support"
    );
    circle(s, v2(0.0, 0.0), 5.0);
    let sk = exit(s);
    let bore = pocket_through(s, sk);
    s.click_empty();
    RefPart {
        set,
        top_plane,
        tilted,
        upper,
        mid,
        system,
        block,
        raise,
        slab_body,
        remove,
        bore,
    }
}

/// A point on the circle of radius r about the vertical (y) axis through c.
pub fn on_ring_at(c: kangal_core::DVec3, r: f64, degrees: f64) -> kangal_core::DVec3 {
    let a = degrees.to_radians();
    c + v3(r * a.cos(), 0.0, r * a.sin())
}

// ---- An unsolved sketch on the plate -----------------------------------------

/// The plate's pocket sketch made ready to conflict: a point on its circle, 22
/// from the plate's projected bottom edge. Nothing repeats another constraint
/// (a second radius dimension would, and a repeated dimension fails at
/// once), so the sketch updates while the circle reaches 22 from the edge:
/// with H = 80 its centre is 40 up and its radius 20. H = 100 (centre 50 up,
/// radius H / 4 = 25) puts the point out of reach: the typed radius follows
/// its formula and the sketch cannot be solved. Returns the sketch, the
/// circle, the typed (formula-driven) radius, the point and its distance from
/// the edge (`second`).
pub struct PlateConflict {
    pub sketch: FeatureId,
    pub circle: kangal_core::sketch::ElementId,
    pub typed: kangal_core::sketch::ConstraintId,
    pub point: kangal_core::sketch::ElementId,
    pub second: kangal_core::sketch::ConstraintId,
}

/// The distance of the conflict's point from the bottom edge while the
/// sketch solves, and one that no circle of the plate reaches.
pub const CONFLICT_DISTANCE: f64 = 22.0;
pub const CONFLICT_OUT_OF_REACH: f64 = 15.0;

/// The name the tree, MCP and update errors give the constraint `c` of
/// `sketch` (`Radius.5`).
pub fn constraint_name(
    s: &Session,
    sketch: FeatureId,
    c: kangal_core::sketch::ConstraintId,
) -> String {
    // The part-wide number, as the tree and the messages name it.
    s.cx.doc
        .sketch(sketch)
        .unwrap()
        .constraint(c)
        .unwrap()
        .name()
}

pub fn plate_second_radius(s: &mut Session, p: &Plate) -> PlateConflict {
    use kangal_core::sketch::SketchEntity;
    let sketch =
        s.cx.doc
            .feature(p.pocket)
            .unwrap()
            .kind
            .profile_sketch()
            .unwrap();
    s.click_empty();
    s.activate(sketch);
    let sk = s.cx.doc.sketch(sketch).unwrap();
    let (circle, centre, radius) = sk
        .elements
        .iter()
        .find_map(|e| match e.curve {
            SketchEntity::Circle { center, radius } => Some((e.id, center, radius)),
            _ => None,
        })
        .expect("the pocket's circle");
    // The plate's bottom edge, projected (both ends on y = 0 of the part).
    let bottom = at(s, v3(0.0, 0.0, PLATE.t)).y;
    let edge = sk
        .elements
        .iter()
        .find(|e| match e.curve {
            SketchEntity::Line { a, b } => {
                (a.y - bottom).abs() < 1e-6 && (b.y - bottom).abs() < 1e-6
            }
            _ => false,
        })
        .expect("the projected bottom edge")
        .id;
    let typed = radius_of(s, circle).expect("the typed radius");
    // The point on the circle 60 degrees below the right (22.7 from the
    // edge, set to 22: a small move along the circle).
    let (point, second) = point_on_circle_from(
        s,
        circle,
        centre + radius * v2(0.5, -(3.0f64.sqrt()) / 2.0),
        edge,
        CONFLICT_DISTANCE,
    );
    exit(s);
    s.click_empty();
    PlateConflict {
        sketch,
        circle,
        typed,
        point,
        second,
    }
}

/// A point of the active sketch at `at` on its circle `circle` (the
/// contact the point tool's snap gives, or Contact Constraint), and its
/// distance `value` from the line `edge` (the Constraint tool). Returns the
/// point and the distance.
pub fn point_on_circle_from(
    s: &mut Session,
    circle: kangal_core::sketch::ElementId,
    at: kangal_core::DVec2,
    edge: kangal_core::sketch::ElementId,
    value: f64,
) -> (
    kangal_core::sketch::ElementId,
    kangal_core::sketch::ConstraintId,
) {
    let sketch = s.cx.active_sketch.expect("in a sketch");
    let ids = |s: &Session| -> Vec<kangal_core::sketch::ConstraintId> {
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .iter()
            .map(|c| c.id)
            .collect()
    };
    let point = point(s, at);
    let on_circle = |s: &Session| {
        s.cx.doc
            .sketch(sketch)
            .unwrap()
            .constraints
            .iter()
            .any(|c| {
                let refs = c.kind.refs();
                refs.iter().any(|r| r.element() == Some(point))
                    && refs.iter().any(|r| r.element() == Some(circle))
            })
    };
    if !on_circle(s) {
        s.click_empty();
        run(s, "contact");
        s.click_element(point, false);
        s.click_element(circle, false);
        s.click_empty();
    }
    assert!(on_circle(s), "the point is on the circle");
    let before = ids(s);
    run(s, "constraint");
    s.click_element(point, false);
    s.click_element(edge, false);
    if s.active_id().is_some() {
        s.point(at + v2(5.0, 5.0), 0.0);
    }
    let added: Vec<_> = ids(s).into_iter().filter(|c| !before.contains(c)).collect();
    assert_eq!(added.len(), 1, "one distance from the edge");
    set_dimension(s, added[0], value);
    (point, added[0])
}

/// The radius of the circle `e` of `sketch` as its geometry stands.
pub fn circle_radius(s: &Session, sketch: FeatureId, e: kangal_core::sketch::ElementId) -> f64 {
    match s.cx.doc.sketch(sketch).unwrap().element(e).unwrap().curve {
        kangal_core::sketch::SketchEntity::Circle { radius, .. } => radius,
        _ => panic!("not a circle"),
    }
}

/// The volume of the plate as its pad leaves it: the update stopped at the
/// pocket's sketch, so neither the pocket nor the holes after it are made.
pub fn plate_pad_only(p: PlateParams) -> f64 {
    p.w * p.h * p.t
}
