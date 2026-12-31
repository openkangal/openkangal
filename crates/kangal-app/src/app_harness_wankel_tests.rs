// SPDX-License-Identifier: AGPL-3.0-or-later
//! A single-rotor rotary engine modelled in the window the way a person models
//! it, keeping the real kinematic relations. Each part is its own test (ribbon
//! buttons, tree rows, typed values, clicks in the 3D view); the product test
//! puts the saved parts together, turns the rotor from 0 to 30 degrees (the
//! shaft three times as far), checks clashes, sections and explodes them; the
//! last test draws the rotor housing.
//!
//! The tests are slow and write files, so they are ignored and need the
//! `trials` feature (they render). Run them in order:
//!
//! ```text
//! KANGAL_TRIAL_OUT=<folder> cargo test -p kangal-app --features trials \
//!     wankel_ -- --ignored --test-threads 1
//! ```
//!
//! The engine frame: the eccentric shaft on the z axis, the rotor housing
//! from z = 0 to z = 70 (the rotor width), the front side housing below it
//! (z = -25 to 0), the rear one above (z = 70 to 95). The bore is the
//! epitrochoid x = e cos 3t + R cos t, y = e sin 3t + R sin t with the
//! generating radius R = 105 and the eccentricity e = 15: major axis on
//! x (radius R + e = 120), minor axis on y (R - e = 90). The rotor turns at
//! a third of the shaft's speed; at shaft angle 3t its centre is at
//! e (cos 3t, sin 3t) and it is turned by t. The rotor and its apex seals
//! are modelled in the rotor's frame (its centre at the origin, an apex on
//! +x); the stationary gear (24 teeth, pitch radius 2e) and the rotor's
//! ring gear (36 teeth, pitch radius 3e) at module 2.5 give the 2:3 ratio.

use super::harness_bicycle_tests::{
    body_volume, deselect, finish_sketch, hide_references, line_through, offset_plane, pick_row,
    polygon, sketch_on, solids, tool,
};
use super::harness_gearbox_tests::{
    attempt, axis, chamfer, circle, constrain, field_nth, fillet, gear_harness, hole, issue, line,
    newest_of, ok_or_log, out_location, pad, paint, param, pocket, rectangle, revolve, save_part,
    shot, slot, thread, timed, tooth_gap, type_into_nth, view_shot, HoleSpec,
};
use super::harness_parts_tests::{
    choose, click3d, key, key_mod, pause, type_into, type_keys, type_point, H,
};
use super::harness_vice_product_tests::scrolled_to_row;
use super::tests::{click_at, menu, press};
use crate::files::MemoryFiles;
use eframe::egui::{self, Key};
use egui_kittest::kittest::Queryable as _;
use kangal_core::DVec3;
use std::f64::consts::PI;

// ---------------------------------------------------------------- design

/// Generating radius, eccentricity and rotor width.
const R: f64 = 105.0;
const E: f64 = 15.0;
const WIDTH: f64 = 70.0;
/// Gear module, teeth of the stationary gear and of the rotor's ring gear.
const MODULE: f64 = 2.5;
const Z_FIXED: u32 = 24;
const Z_RING: u32 = 36;
/// Rotor: the apexes at this radius (1 under R, the apex seals bridge the
/// rest), the middle of each flank at this distance from the centre (the
/// housing's minor radius R - e = 90 less the stroke e, less 1).
const APEX: f64 = 104.0;
const FLANK_MID: f64 = 74.0;
/// The rotor bearing bore (the eccentric lobe's radius) and the main
/// journal's radius.
const LOBE_R: f64 = 37.0;
const JOURNAL_R: f64 = 20.0;
/// Outline of the housings: x and y half widths.
const HX: f64 = 170.0;
const HY: f64 = 150.0;
/// Tie bolts: x of the three columns (spacing), y of the two rows.
const BOLT_DX: f64 = 140.0;
const BOLT_Y: f64 = 132.0;
/// Side housings' thickness.
const PLATE: f64 = 25.0;

/// The epitrochoid at the parameter `t` (rotor angle, radians).
fn trochoid(t: f64) -> (f64, f64) {
    (
        E * (3.0 * t).cos() + R * t.cos(),
        E * (3.0 * t).sin() + R * t.sin(),
    )
}

/// The epitrochoid moved out along its normal by `d`.
fn trochoid_offset(t: f64, d: f64) -> (f64, f64) {
    let (x, y) = trochoid(t);
    let dx = -R * t.sin() - 3.0 * E * (3.0 * t).sin();
    let dy = R * t.cos() + 3.0 * E * (3.0 * t).cos();
    let n = (dx * dx + dy * dy).sqrt();
    (x + d * dy / n, y - d * dx / n)
}

fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Points of a closed curve every `step` degrees, rounded to 0.001.
fn every(step: u32, f: impl Fn(f64) -> (f64, f64)) -> Vec<(f64, f64)> {
    (0..360 / step)
        .map(|k| {
            let (x, y) = f((k * step) as f64 * PI / 180.0);
            (r3(x), r3(y))
        })
        .collect()
}

fn polar(r: f64, deg: f64) -> (f64, f64) {
    let a = deg.to_radians();
    (r3(r * a.cos()), r3(r * a.sin()))
}

/// The circle through three points: centre and radius.
fn circumcircle(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> ((f64, f64), f64) {
    let d = 2.0 * (a.0 * (b.1 - c.1) + b.0 * (c.1 - a.1) + c.0 * (a.1 - b.1));
    let sa = a.0 * a.0 + a.1 * a.1;
    let sb = b.0 * b.0 + b.1 * b.1;
    let sc = c.0 * c.0 + c.1 * c.1;
    let ux = (sa * (b.1 - c.1) + sb * (c.1 - a.1) + sc * (a.1 - b.1)) / d;
    let uy = (sa * (c.0 - b.0) + sb * (a.0 - c.0) + sc * (b.0 - a.0)) / d;
    ((ux, uy), ((a.0 - ux).powi(2) + (a.1 - uy).powi(2)).sqrt())
}

/// The first flank's circle (from the apex on +x to the one at 120 deg):
/// its centre, radius and the direction of its middle from the centre.
fn flank() -> ((f64, f64), f64, f64) {
    let a = polar(APEX, 0.0);
    let m = polar(FLANK_MID, 60.0);
    let b = polar(APEX, 120.0);
    let (c, r) = circumcircle(a, m, b);
    (c, r, (m.1 - c.1).atan2(m.0 - c.0))
}

fn on_flank(c: (f64, f64), r: f64, a: f64) -> (f64, f64) {
    (r3(c.0 + r * a.cos()), r3(c.1 + r * a.sin()))
}

fn inv(a: f64) -> f64 {
    a.tan() - a
}

/// A tooth space of an internal gear (module `m`, `z` teeth, 20 deg) as a
/// polygon centred on the direction `at`: the space is shaped like the
/// tooth of an external gear, wide at the tips (inner circle) and narrow
/// at the root; it starts inside the tip circle so the Pocket cuts clean.
fn internal_gap(m: f64, z: u32, at: f64) -> Vec<(f64, f64)> {
    let zf = z as f64;
    let rp = m * zf / 2.0;
    let alpha = 20f64.to_radians();
    let rb = rp * alpha.cos();
    let ri = rp - m;
    let rf = rp + 1.25 * m;
    let half = |rr: f64| {
        let rr = rr.max(rb);
        PI / (2.0 * zf) + inv(alpha) - inv((rb / rr).acos())
    };
    let mut side: Vec<(f64, f64)> = vec![(ri - 1.0, half(ri))];
    for k in 0..=5 {
        let rr = ri + (rf - ri) * k as f64 / 5.0;
        side.push((rr, half(rr)));
    }
    let pol = |rr: f64, a: f64| (r3(rr * a.cos()), r3(rr * a.sin()));
    let mut pts: Vec<(f64, f64)> = side.iter().map(|&(rr, g)| pol(rr, at - g)).collect();
    pts.extend(side.iter().rev().map(|&(rr, g)| pol(rr, at + g)));
    pts
}

// ---------------------------------------------------------------- actions

/// A closed spline through `pts`, typed point by point, closed on the
/// first point again.
fn spline(h: &mut H, pts: &[(f64, f64)]) {
    super::spline_tests::start_spline(h);
    for &(x, y) in pts.iter().chain(pts.first()) {
        type_point(h, x, y);
    }
    key(h, Key::Escape);
}

/// A Three Point Arc through `a`, `m` and `b`, typed.
fn arc3(h: &mut H, a: (f64, f64), m: (f64, f64), b: (f64, f64)) {
    press(h, "Three Point Arc");
    type_point(h, a.0, a.1);
    type_point(h, m.0, m.1);
    type_point(h, b.0, b.1);
    key(h, Key::Escape);
}

/// Tools > Formula: user parameters of type `kind` with a value or (when
/// the value starts with `=`) a formula.
fn parameters(h: &mut H, rows: &[(&str, &str, &str)]) {
    attempt(h, "Formula: user parameters", |h| {
        deselect(h);
        menu(h, "Tools", "Formula...");
        h.run_steps(3);
        for &(kind, name, value) in rows {
            choose(h, "New parameter of type", kind);
            press(h, "New Parameter");
            h.run_steps(3);
            type_into(h, "Name", name);
            if let Some(f) = value.strip_prefix('=') {
                type_into(h, "Formula", f);
            } else {
                type_into(h, "Value", value);
            }
        }
        press(h, "OK");
        h.run_steps(3);
    });
    eprintln!(
        "parameters {:?}",
        rows.iter()
            .map(|r| (r.1, param(h, r.1)))
            .collect::<Vec<_>>()
    );
}

/// Pad of the sketch just finished, its length typed as text (a formula
/// such as `=width`).
fn pad_typed(h: &mut H, length: &str, reverse: bool, what: &str) -> bool {
    press(h, "Pad");
    type_into(h, "Length", length);
    if reverse {
        press(h, "Reverse direction");
    }
    press(h, "OK");
    h.run_steps(5);
    ok_or_log(h, &format!("Pad {length} ({what})"), "blocks", "none yet")
}

/// A circular pattern, a complete crown of `count` about the line row
/// `axis_row`. The object box starts with the last solid feature; the
/// features in `more` are added to it.
fn crown(h: &mut H, more: &[&str], count: u32, axis_row: &str, what: &str) -> bool {
    let ok = timed(&format!("Circular Pattern {what}"), || {
        attempt(h, &format!("Circular Pattern {count} ({what})"), |h| {
            deselect(h);
            press(h, "Circular Pattern");
            h.run_steps(3);
            choose(h, "Parameters", "Complete crown");
            type_into(h, "Instance(s)", &format!("{count}"));
            slot(h, "Reference element");
            pick_row(h, axis_row);
            if !more.is_empty() {
                slot(h, "Object to pattern");
                for o in more {
                    pick_row(h, o);
                }
            }
            press(h, "OK");
            h.run_steps(10);
        })
    });
    ok && ok_or_log(
        h,
        &format!("Circular Pattern {count} ({what})"),
        "blocks",
        "one instance",
    )
}

/// Rectangular pattern of the last feature: `n1` along x spaced `d1`, `n2`
/// along y spaced `d2`.
fn grid(h: &mut H, n1: u32, d1: f64, n2: u32, d2: f64, what: &str) -> bool {
    attempt(
        h,
        &format!("Rectangular Pattern {n1} x {n2} ({what})"),
        |h| {
            deselect(h);
            press(h, "Rectangular Pattern");
            h.run_steps(3);
            type_into_nth(h, "Instance(s)", 0, &format!("{n1}"));
            type_into_nth(h, "Spacing", 0, &format!("{d1}"));
            let r = field_nth(h, "Reference element", 0, true);
            pause(h);
            click_at(h, r);
            pick_row(h, "yz plane");
            type_into_nth(h, "Instance(s)", 1, &format!("{n2}"));
            type_into_nth(h, "Spacing", 1, &format!("{d2}"));
            let r = field_nth(h, "Reference element", 1, true);
            pause(h);
            click_at(h, r);
            pick_row(h, "zx plane");
            press(h, "OK");
            h.run_steps(10);
        },
    ) && ok_or_log(
        h,
        &format!("Rectangular Pattern {n1} x {n2} ({what})"),
        "blocks",
        "one instance",
    )
}

/// The tie bolt holes: one Hole 10.5 through the plate or housing at the
/// corner (-140, -132) on the face at height `z`, and a 3 x 2 pattern.
fn tie_bolt_holes(h: &mut H, z: f64, depth: f64, what: &str) {
    if hole(
        h,
        DVec3::new(-BOLT_DX, -BOLT_Y, z),
        None,
        HoleSpec {
            kind: "Simple",
            diameter: 10.5,
            depth,
            head: None,
            thread: None,
        },
        &format!("{what} tie bolt hole"),
    ) {
        grid(
            h,
            3,
            BOLT_DX,
            2,
            2.0 * BOLT_Y,
            &format!("{what} tie bolt holes"),
        );
    }
}

/// R20 on the four corner edges of a housing outline, at height `z`.
fn corner_rounds(h: &mut H, z: f64, what: &str) {
    let corners: Vec<DVec3> = [(-HX, -HY), (HX, -HY), (HX, HY), (-HX, HY)]
        .iter()
        .map(|&(x, y)| DVec3::new(x, y, z))
        .collect();
    fillet(h, 20.0, &corners, &format!("{what} corners"));
}

/// The engine axis (z) as a reference line.
fn z_axis(h: &mut H) -> String {
    line_through(h, (0.0, 0.0, -40.0), (0.0, 0.0, 110.0))
}

/// Pictures of a finished part: isometric and from the front of the
/// engine (looking along z, the Top View).
fn part_pictures(h: &mut H, n: &str, name: &str, colour: &str) {
    paint(h, "PartBody", colour);
    hide_references(h);
    view_shot(h, "Isometric View", &format!("{n}_{name}_iso"));
    view_shot(h, "Top View", &format!("{n}_{name}_front"));
}

// ---------------------------------------------------------------- housing

/// The rotor housing: the block padded to the parameter width, the
/// trochoid bore (a closed spline through typed points every 10 deg), the
/// water jacket from offsets of the bore's edge, two spark plug holes
/// M14x1.25 near the minor axis, the peripheral exhaust port, the tie bolt
/// holes and the rounds.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn wankel_01_rotor_housing() {
    let files = MemoryFiles::default();
    let mut h = gear_harness(&files);
    let h = &mut h;
    parameters(
        h,
        &[
            ("Length", "R", "105"),
            ("Length", "e", "15"),
            ("Length", "width", "70"),
            ("Length", "Rmax", "=R+e"),
            ("Length", "Rmin", "=R-e"),
        ],
    );
    match (param(h, "Rmax"), param(h, "Rmin")) {
        (Some(a), Some(b)) if (a - (R + E)).abs() < 1e-9 && (b - (R - E)).abs() < 1e-9 => {}
        other => issue(&format!(
            "Formula Rmax = R+e, Rmin = R-e | got {other:?} | workaround | values typed"
        )),
    }
    issue(
        "Law / equation curve | OpenKangal has no parametric (law) curve x(t), y(t) and no Knowledge-driven point list; a trochoid is usually built from a Law or from points with formulas | workaround | closed sketch Spline through 36 typed points every 10 deg (the parameters R, e only drive the pad length and the check values)",
    );

    // The block, its length the parameter width.
    sketch_on(h, "xy plane");
    rectangle(h, (-HX, -HY), (HX, HY));
    finish_sketch(h);
    if !pad_typed(h, "=width", false, "housing block =width") {
        pad(h, WIDTH, false, false, "housing block");
    }

    // The trochoid: a closed spline through 36 typed points.
    sketch_on(h, "xy plane");
    let pts = every(10, trochoid);
    timed("trochoid spline, 36 typed points", || spline(h, &pts));
    press(h, "Fit All In");
    pause(h);
    shot(h, "01_trochoid_sketch");
    finish_sketch(h);
    let bore = timed("Pocket of the trochoid bore", || {
        pocket(h, 80.0, false, true, "trochoid bore")
    });
    eprintln!("bore {bore}");
    shot(h, "01_rotor_housing_a_bore");

    // The water jacket: offsets 12 and 28 of the bore's edge on the rear
    // face, pocketed 50 deep from it.
    let rear = offset_plane(h, "xy plane", WIDTH);
    sketch_on(h, &rear);
    let edge = DVec3::new(R + E, 0.0, WIDTH);
    let offsets = attempt(h, "Sketch Offset of the trochoid edge 12 and 28", |h| {
        for d in [12.0, 28.0] {
            press(h, "Offset");
            h.run_steps(3);
            choose(h, "Propagation", "Point propagation");
            click3d(h, edge);
            h.run_steps(3);
            type_into(h, "Distance", &format!("{d}"));
            click3d(h, DVec3::new(R + E + d, 0.0, WIDTH));
            h.run_steps(3);
            if h.state().session.active_id().is_some() {
                press(h, "OK");
            }
            h.run_steps(5);
        }
    });
    let sketched = {
        let s = &h.state().session;
        s.cx.active_sketch
            .and_then(|id| s.cx.doc.sketch(id))
            .map(|sk| sk.elements.len())
            .unwrap_or(0)
    };
    eprintln!("jacket sketch elements {sketched} (offsets {offsets})");
    if !offsets || sketched < 2 {
        issue(&format!(
            "Sketch Offset of the bore's edge (Point propagation) | {sketched} elements made | workaround | the offset curves typed as splines"
        ));
        key(h, Key::Escape);
        // Undo what the attempt left and type the offsets.
        for _ in 0..sketched {
            key_mod(h, egui::Modifiers::COMMAND, Key::Z);
            h.run_steps(2);
        }
        for d in [12.0, 28.0] {
            let pts = every(10, |t| trochoid_offset(t, d));
            spline(h, &pts);
        }
    }
    shot(h, "01_rotor_housing_b_jacket_sketch");
    finish_sketch(h);
    pocket(h, 50.0, false, false, "water jacket");

    // Spark plugs, leading and trailing, on the minor axis side (-y):
    // M14x1.25 tapped holes from the outer face to the bore.
    for (x, which) in [(-14.0, "trailing"), (16.0, "leading")] {
        hole(
            h,
            DVec3::new(x, -HY, WIDTH / 2.0),
            None,
            HoleSpec {
                kind: "Simple",
                diameter: 12.0,
                depth: 66.0,
                head: None,
                thread: Some(("M14", 20.0)),
            },
            &format!("{which} spark plug hole"),
        );
    }

    // The peripheral exhaust port on +y (after expansion, before the
    // minor axis): a rectangle on a plane at y = 150, pocketed into the
    // bore.
    let side = offset_plane(h, "zx plane", HY);
    sketch_on(h, &side);
    // H is z, V is x on a plane parallel to zx.
    rectangle(h, (WIDTH / 2.0 - 13.0, 20.0), (WIDTH / 2.0 + 13.0, 55.0));
    finish_sketch(h);
    pocket(h, 75.0, false, false, "peripheral exhaust port");
    shot(h, "01_rotor_housing_c_ports");

    tie_bolt_holes(h, WIDTH, WIDTH, "rotor housing");
    corner_rounds(h, WIDTH / 2.0, "rotor housing");
    chamfer(
        h,
        1.0,
        &[DVec3::new(R + E, 0.0, WIDTH)],
        "bore edge (spline)",
    );
    eprintln!("rotor housing solids {:?}", solids(h));
    eprintln!("volume {}", body_volume(h));
    part_pictures(h, "01", "rotor_housing", "#B4B4B4");
    view_shot(h, "Front View", "01_rotor_housing_side");
    save_part(h, &files, "RotorHousing");
}

// ----------------------------------------------------------- side plates

/// A side housing: the plate, the tie bolt holes, the eccentric shaft's
/// bore with its bearing seat (counterbored from the outer face), rounds.
/// `z0` is its inner face, `s` the side it lies on (-1 front, +1 rear).
fn side_plate(h: &mut H, z0: f64, s: f64, gear: bool) {
    let outer = z0 + s * PLATE;
    if s < 0.0 {
        sketch_on(h, "xy plane");
    } else {
        let p = offset_plane(h, "xy plane", z0);
        sketch_on(h, &p);
    }
    rectangle(h, (-HX, -HY), (HX, HY));
    finish_sketch(h);
    pad(h, PLATE, s < 0.0, false, "side housing plate");

    if gear {
        stationary_gear(h);
    }

    // The shaft bore 44 with the main bearing seat 54 x 12 from outside.
    hole(
        h,
        DVec3::new(0.0, 0.0, outer),
        None,
        HoleSpec {
            kind: "Counterbored",
            diameter: 2.0 * (JOURNAL_R + 2.0),
            depth: PLATE + if gear { 20.0 } else { 0.0 },
            head: Some((54.0, 12.0)),
            thread: None,
        },
        "eccentric shaft bore and main bearing seat",
    );
    tie_bolt_holes(h, outer, PLATE, "side housing");
    corner_rounds(h, z0 + s * PLATE / 2.0, "side housing");
}

/// The stationary gear on the front housing's inner face: a disc padded
/// 18 into the rotor, one tooth space pocketed and patterned 24 times about
/// the shaft axis; pitch radius 2e = 30, so the rotor's 36-tooth ring
/// (pitch radius 3e) rolls on it at 2:3.
fn stationary_gear(h: &mut H) {
    let rp = MODULE * Z_FIXED as f64 / 2.0;
    if (rp - 2.0 * E).abs() > 1e-9 {
        issue("stationary gear | pitch radius is not 2e | blocks | -");
    }
    sketch_on(h, "xy plane");
    circle(h, 0.0, 0.0, rp + MODULE);
    finish_sketch(h);
    pad(h, 18.0, false, false, "stationary gear blank");
    let top = offset_plane(h, "xy plane", 18.0);
    sketch_on(h, &top);
    // Spaces centred half a pitch off +x, so a tooth points at -x, where
    // it meshes with the ring at shaft angle 0.
    polygon(h, &tooth_gap(MODULE, Z_FIXED, PI / Z_FIXED as f64));
    finish_sketch(h);
    if pocket(h, 18.0, false, false, "stationary gear tooth space") {
        shot(h, "02_front_housing_a_one_space");
        let axis = z_axis(h);
        crown(h, &[], Z_FIXED, &axis, "24 spaces of the stationary gear");
    }
    shot(h, "02_front_housing_b_gear");
}

#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn wankel_02_front_housing() {
    let files = MemoryFiles::default();
    let mut h = gear_harness(&files);
    let h = &mut h;
    timed("front housing", || side_plate(h, 0.0, -1.0, true));
    eprintln!("front housing solids {:?}", solids(h));
    part_pictures(h, "02", "front_housing", "#8C8C8C");
    view_shot(h, "Bottom View", "02_front_housing_outside");
    save_part(h, &files, "FrontHousing");
}

#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn wankel_03_rear_housing() {
    let files = MemoryFiles::default();
    let mut h = gear_harness(&files);
    let h = &mut h;
    timed("rear housing", || side_plate(h, WIDTH, 1.0, false));
    // The intake side port (+y, before the minor axis in the turn): an
    // elongated hole through the plate, sketched on its outer face.
    let outer = newest_plane_or(h, WIDTH + PLATE);
    sketch_on(h, &outer);
    press(h, "Elongated Hole");
    type_point(h, -62.0, 52.0);
    type_point(h, -30.0, 64.0);
    key(h, Key::Tab);
    key(h, Key::Tab);
    type_keys(h, "11");
    key(h, Key::Enter);
    key(h, Key::Escape);
    finish_sketch(h);
    pocket(h, PLATE + 5.0, false, false, "intake side port");
    eprintln!("rear housing solids {:?}", solids(h));
    part_pictures(h, "03", "rear_housing", "#8C8C8C");
    save_part(h, &files, "RearHousing");
}

/// A plane at height `z` from the xy plane.
fn newest_plane_or(h: &mut H, z: f64) -> String {
    offset_plane(h, "xy plane", z)
}

// ------------------------------------------------------------------ rotor

/// The rotor in its own frame: three flank arcs through the apexes, the
/// bearing bore, the ring gear (36 tooth spaces), the combustion recesses,
/// the apex seal slots, the side seal grooves and the lightening holes.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn wankel_04_rotor() {
    let files = MemoryFiles::default();
    let mut h = gear_harness(&files);
    let h = &mut h;
    parameters(h, &[("Length", "e", "15"), ("Length", "width", "70")]);

    // The flanks: three arcs through the apexes and the flank middles.
    sketch_on(h, "xy plane");
    for k in 0..3 {
        let a = 120.0 * k as f64;
        arc3(
            h,
            polar(APEX, a),
            polar(FLANK_MID, a + 60.0),
            polar(APEX, a + 120.0),
        );
    }
    finish_sketch(h);
    if !pad_typed(h, "=width", false, "rotor =width") {
        pad(h, WIDTH, false, false, "rotor");
    }
    shot(h, "04_rotor_a_flanks");

    // The bearing bore, through.
    sketch_on(h, "xy plane");
    circle(h, 0.0, 0.0, LOBE_R);
    finish_sketch(h);
    pocket(h, 100.0, false, true, "rotor bearing bore");

    // The ring gear: a recess to the tip circle 20 deep from the front
    // face, one tooth space and a pattern of 36.
    let ri = MODULE * Z_RING as f64 / 2.0 - MODULE;
    sketch_on(h, "xy plane");
    circle(h, 0.0, 0.0, ri);
    finish_sketch(h);
    pocket(h, 20.0, true, false, "ring gear recess");
    // The axis first: the last feature made is the profile a Pocket takes.
    let axis = z_axis(h);
    sketch_on(h, "xy plane");
    polygon(h, &internal_gap(MODULE, Z_RING, 0.0));
    finish_sketch(h);
    if pocket(h, 20.0, true, false, "ring gear tooth space") {
        crown(h, &[], Z_RING, &axis, "36 spaces of the ring gear");
    }
    deselect(h);
    press(h, "Bottom View");
    pause(h);
    press(h, "Fit All In");
    pause(h);
    shot(h, "04_rotor_b_ring_gear");

    // Combustion recesses: 3 deep, 60 long in the middle of each flank,
    // 46 wide; sketched on a plane 12 above the front face.
    let ((cx, cy), rf, am) = flank();
    eprintln!("flank circle centre ({cx:.3}, {cy:.3}) radius {rf:.3}");
    let d = 30.0 / rf;
    let p12 = offset_plane(h, "xy plane", 12.0);
    sketch_on(h, &p12);
    let c = (cx, cy);
    let (i0, im, i1) = (
        on_flank(c, rf - 3.0, am - d),
        on_flank(c, rf - 3.0, am),
        on_flank(c, rf - 3.0, am + d),
    );
    let (o0, om, o1) = (
        on_flank(c, rf + 6.0, am - d),
        on_flank(c, rf + 6.0, am),
        on_flank(c, rf + 6.0, am + d),
    );
    arc3(h, i0, im, i1);
    line(h, i1, o1);
    arc3(h, o1, om, o0);
    line(h, o0, i0);
    finish_sketch(h);
    if pocket(h, 46.0, true, false, "combustion recess") {
        crown(h, &[], 3, &axis, "3 combustion recesses");
    }

    // Apex seal slots: 3 wide, 8 deep, through the width.
    sketch_on(h, "xy plane");
    rectangle(h, (APEX - 8.0, -1.5), (APEX + 4.0, 1.5));
    finish_sketch(h);
    if pocket(h, 100.0, false, true, "apex seal slot") {
        crown(h, &[], 3, &axis, "3 apex seal slots");
    }

    // Side seal grooves on the front face: 1.2 wide, 1.5 deep, 4 inside
    // the flank, stopping 10 short of the apexes.
    let a0 = {
        let (ax, ay) = polar(APEX, 0.0);
        (ay - cy).atan2(ax - cx)
    };
    let span = (a0 - am).abs() - 10.0 / rf;
    sketch_on(h, "xy plane");
    let (g0, gm, g1) = (
        on_flank(c, rf - 4.0, am - span),
        on_flank(c, rf - 4.0, am),
        on_flank(c, rf - 4.0, am + span),
    );
    let (k0, km, k1) = (
        on_flank(c, rf - 5.2, am - span),
        on_flank(c, rf - 5.2, am),
        on_flank(c, rf - 5.2, am + span),
    );
    arc3(h, g0, gm, g1);
    line(h, g1, k1);
    arc3(h, k1, km, k0);
    line(h, k0, g0);
    finish_sketch(h);
    if pocket(h, 1.5, true, false, "side seal groove") {
        let groove = newest_of(h, "Pocket.");
        if crown(h, &[], 3, &axis, "3 side seal grooves") {
            // The rear face's grooves: the groove and its pattern mirrored
            // in the rotor's middle plane.
            let mid = offset_plane(h, "xy plane", WIDTH / 2.0);
            let pattern = newest_of(h, "CircPattern.");
            attempt(h, "Mirror of the side seal grooves", |h| {
                tool(h, "Mirror");
                pick_row(h, &mid);
                slot(h, "Object to mirror");
                pick_row(h, &groove);
                pick_row(h, &pattern);
                press(h, "OK");
                h.run_steps(10);
            });
            ok_or_log(
                h,
                "Mirror of the side seal grooves",
                "workaround",
                "front only",
            );
        }
    }

    // Lightening holes behind each apex, through.
    sketch_on(h, "xy plane");
    circle(h, 66.0, 0.0, 10.0);
    finish_sketch(h);
    if pocket(h, 100.0, false, true, "lightening hole") {
        crown(h, &[], 3, &axis, "3 lightening holes");
    }
    eprintln!("rotor solids {:?}", solids(h));
    eprintln!("volume {}", body_volume(h));
    part_pictures(h, "04", "rotor", "#C8A050");
    view_shot(h, "Bottom View", "04_rotor_gear_side");
    save_part(h, &files, "Rotor");
}

// ------------------------------------------------------------------ shaft

/// The eccentric shaft along z: the main journals by Shaft of a stepped
/// half profile on the zx plane (H is z, V is x), the eccentric lobe by a
/// second Shaft about an axis e off the first, a keyway at the front end
/// and a thread at the rear end.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn wankel_05_eccentric_shaft() {
    let files = MemoryFiles::default();
    let mut h = gear_harness(&files);
    let h = &mut h;
    parameters(h, &[("Length", "e", "15")]);
    sketch_on(h, "zx plane");
    polygon(
        h,
        &[
            (-100.0, 0.0),
            (-100.0, 15.0),
            (-60.0, 15.0),
            (-60.0, JOURNAL_R),
            (130.0, JOURNAL_R),
            (130.0, 15.0),
            (160.0, 15.0),
            (160.0, 0.0),
        ],
    );
    axis(h, (-110.0, 0.0), (170.0, 0.0));
    finish_sketch(h);
    revolve(h, "Shaft", "main journals");
    shot(h, "05_shaft_a_journals");

    // The lobe: radius 37 about the line x = e.
    sketch_on(h, "zx plane");
    rectangle(h, (20.0, E), (69.5, E + LOBE_R));
    axis(h, (0.0, E), (90.0, E));
    finish_sketch(h);
    revolve(h, "Shaft", "eccentric lobe");
    shot(h, "05_shaft_b_lobe");

    // Keyway 6 wide, 3.5 deep on the front end (r 15): a plane tangent to
    // it at x = 15 (H is y, V is z on a plane parallel to yz).
    let p = offset_plane(h, "yz plane", 15.0);
    sketch_on(h, &p);
    rectangle(h, (-3.0, -95.0), (3.0, -65.0));
    finish_sketch(h);
    pocket(h, 3.5, false, false, "front end keyway");

    chamfer(
        h,
        1.0,
        &[DVec3::new(0.0, 15.0, -100.0), DVec3::new(0.0, 15.0, 160.0)],
        "shaft ends",
    );
    thread(
        h,
        DVec3::new(-15.0 * 0.707, -15.0 * 0.707, 150.0),
        DVec3::new(0.0, 7.0, 160.0),
        19.0,
        "rear end thread M30",
    );
    eprintln!("shaft solids {:?}", solids(h));
    eprintln!("volume {}", body_volume(h));
    part_pictures(h, "05", "eccentric_shaft", "#DCDCDC");
    view_shot(h, "Front View", "05_eccentric_shaft_side");
    save_part(h, &files, "EccentricShaft");
}

// ------------------------------------------------------------ small parts

#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn wankel_06_small_parts() {
    // Apex seal, in the rotor's frame: 3 x 9 x 70 in the slot of the apex
    // on +x, its tip on R.
    {
        let files = MemoryFiles::default();
        let mut h = gear_harness(&files);
        let h = &mut h;
        sketch_on(h, "xy plane");
        rectangle(h, (APEX - 8.0, -1.5), (R, 1.5));
        finish_sketch(h);
        pad(h, WIDTH, false, false, "apex seal");
        chamfer(h, 0.5, &[DVec3::new(R, 1.5, WIDTH / 2.0)], "apex seal tip");
        part_pictures(h, "06", "apex_seal", "#3C3C3C");
        save_part(h, &files, "ApexSeal");
    }
    // Spark plug, its axis on z, the tip at the origin: thread M14 x 19,
    // seat, hex body, insulator, terminal.
    {
        let files = MemoryFiles::default();
        let mut h = gear_harness(&files);
        let h = &mut h;
        sketch_on(h, "zx plane");
        polygon(
            h,
            &[
                (0.0, 0.0),
                (0.0, 7.0),
                (19.0, 7.0),
                (19.0, 9.5),
                (22.0, 9.5),
                (22.0, 8.0),
                (34.0, 8.0),
                (34.0, 5.0),
                (60.0, 5.0),
                (60.0, 3.0),
                (68.0, 3.0),
                (68.0, 0.0),
            ],
        );
        axis(h, (-5.0, 0.0), (75.0, 0.0));
        finish_sketch(h);
        revolve(h, "Shaft", "spark plug body");
        // The hex 16 across flats round the body.
        let p = offset_plane(h, "xy plane", 22.0);
        sketch_on(h, &p);
        press(h, "Polygon");
        type_point(h, 0.0, 0.0);
        type_point(h, 9.24, 0.0);
        key(h, Key::Escape);
        finish_sketch(h);
        pad(h, 12.0, false, false, "spark plug hex");
        thread(
            h,
            DVec3::new(7.0 * 0.707, 7.0 * 0.707, 10.0),
            DVec3::new(0.0, 3.0, 0.0),
            18.0,
            "spark plug thread M14",
        );
        part_pictures(h, "06", "spark_plug", "#E6E6E6");
        save_part(h, &files, "SparkPlug");
    }
    // Tie bolt M10 x 125, the head below the origin, the shank up z.
    {
        let files = MemoryFiles::default();
        let mut h = gear_harness(&files);
        let h = &mut h;
        sketch_on(h, "xy plane");
        press(h, "Polygon");
        type_point(h, 0.0, 0.0);
        type_point(h, 9.24, 0.0);
        key(h, Key::Escape);
        finish_sketch(h);
        pad(h, 7.0, true, false, "tie bolt head");
        sketch_on(h, "xy plane");
        circle(h, 0.0, 0.0, 5.0);
        finish_sketch(h);
        pad(h, 128.0, false, false, "tie bolt shank");
        chamfer(
            h,
            1.0,
            &[DVec3::new(5.0 * 0.707, 5.0 * 0.707, 128.0)],
            "bolt end",
        );
        thread(
            h,
            DVec3::new(5.0 * 0.707, -5.0 * 0.707, 120.0),
            DVec3::new(1.0, 1.0, 128.0),
            20.0,
            "tie bolt thread M10",
        );
        part_pictures(h, "06", "tie_bolt", "#141414");
        save_part(h, &files, "TieBolt");
    }
}

// ---------------------------------------------------------------- product

const PARTS: &[&str] = &[
    "RotorHousing",
    "FrontHousing",
    "RearHousing",
    "Rotor",
    "EccentricShaft",
    "ApexSeal",
    "ApexSeal",
    "ApexSeal",
    "SparkPlug",
    "SparkPlug",
    "TieBolt",
];

/// Edit Compass on the instance row `row`: turns about the compass axis
/// `about` ("U", "V" or "W") by `turn` degrees when not zero, then moves
/// it to `at`.
fn compass(h: &mut H, row: &str, about: &str, turn: f64, at: (f64, f64, f64)) {
    attempt(h, &format!("Edit Compass on {row}"), |h| {
        deselect(h);
        press(h, "Edit Compass");
        h.run_steps(3);
        let r = scrolled_to_row(h, row);
        pause(h);
        click_at(h, r);
        h.run_steps(3);
        if turn != 0.0 {
            choose(h, "Along / about", &format!("{about} (compass)"));
            type_into(h, "Rotation increment", &format!("{}", turn.abs()));
            press(h, if turn > 0.0 { "Rotate +" } else { "Rotate -" });
            h.run_steps(3);
        }
        type_into(h, "Position X", &format!("{}", at.0));
        type_into(h, "Position Y", &format!("{}", at.1));
        type_into(h, "Position Z", &format!("{}", at.2));
        press(h, "Move to position");
        h.run_steps(3);
        press(h, "OK");
        h.run_steps(3);
        menu(h, "View", "Reset Compass");
        h.run_steps(3);
    });
    let lang = kangal_core::i18n::Lang::En;
    if let Some(e) = h.state().session.error {
        issue(&format!(
            "Edit Compass on {row} | {} | workaround | -",
            kangal_core::i18n::tr(lang, e)
        ));
    }
}

/// The placement of `instance`: its rotation matrix (columns) and
/// translation.
fn placement(h: &H, instance: &str) -> ([[f64; 3]; 3], [f64; 3]) {
    super::harness_bicycle_tests::placement(h, instance)
}

/// The turn of `instance` about z, degrees.
fn turn_z(h: &H, instance: &str) -> f64 {
    let (m, _) = placement(h, instance);
    m[1][0].atan2(m[0][0]).to_degrees()
}

fn hide_row(h: &mut H, row: &str) {
    attempt(h, &format!("Hide/Show {row}"), |h| {
        deselect(h);
        let at = scrolled_to_row(h, row);
        pause(h);
        click_at(h, at);
        press(h, "Hide/Show");
        h.run_steps(5);
    });
}

/// The rotor, its seals and the shaft at rotor angle `deg` (the shaft at
/// 3 deg): the rotor's centre on e (cos 3t, sin 3t). Each is turned from
/// where it is by the difference.
fn set_angle(h: &mut H, from: f64, to: f64) {
    let t = to.to_radians();
    let c = (r3(E * (3.0 * t).cos()), r3(E * (3.0 * t).sin()), 0.0);
    compass(
        h,
        "EccentricShaft (EccentricShaft.1)",
        "W",
        3.0 * (to - from),
        (0.0, 0.0, 0.0),
    );
    compass(h, "Rotor (Rotor.1)", "W", to - from, c);
    for k in 1..=3 {
        let row = format!("ApexSeal (ApexSeal.{k})");
        compass(h, &row, "W", to - from, c);
    }
}

fn picture_positions(h: &mut H, tag: &str) {
    hide_references(h);
    view_shot(h, "Isometric View", &format!("07_engine_{tag}_iso"));
    hide_row(h, "RearHousing (RearHousing.1)");
    view_shot(h, "Top View", &format!("07_engine_{tag}_open_front"));
    view_shot(h, "Isometric View", &format!("07_engine_{tag}_open_iso"));
    hide_row(h, "RearHousing (RearHousing.1)");
}

/// The product: the saved parts put in with Existing Component, the rotor
/// housing fixed, the side housings brought home by Contact constraints,
/// the rotor and its seals placed on the lobe; pictures at rotor angle 0
/// and 30 (shaft 90); clash, section and explode.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn wankel_07_product() {
    use super::harness_vice_product_tests::{existing, instances, translation, update_all};
    let files = MemoryFiles::default();
    let mut unique: Vec<&str> = PARTS.to_vec();
    unique.dedup();
    for name in &unique {
        let location = out_location(&format!("{name}.kpart"));
        match std::fs::read_to_string(&location) {
            Ok(text) => {
                files.files.borrow_mut().insert(location, text);
            }
            Err(e) => panic!("{location}: run the part trials first ({e})"),
        }
    }
    let mut h = gear_harness(&files);
    let h = &mut h;
    menu(h, "File", "New Product");
    h.run_steps(5);
    let chosen: Vec<String> = PARTS
        .iter()
        .map(|p| out_location(&format!("{p}.kpart")))
        .collect();
    let chosen: Vec<&str> = chosen.iter().map(|s| s.as_str()).collect();
    timed("Existing Component of eleven parts", || {
        existing(h, &files, "Product1", &chosen)
    });
    eprintln!("instances {:?}", instances(h));
    shot(h, "07_product_a_inserted");

    attempt(h, "Fix Component on the rotor housing", |h| {
        let at = scrolled_to_row(h, "RotorHousing (RotorHousing.1)");
        pause(h);
        click_at(h, at);
        press(h, "Fix Component");
        h.run_steps(5);
    });

    // The side housings pulled off (400 along x, 150 along z), brought
    // back by a Contact of their inner faces with the rotor housing's faces
    // and an Offset 0 between their +x side faces.
    for (row, inst, z_in, s) in [
        ("FrontHousing (FrontHousing.1)", "FrontHousing.1", 0.0, -1.0),
        ("RearHousing (RearHousing.1)", "RearHousing.1", WIDTH, 1.0),
    ] {
        compass(h, row, "W", 0.0, (400.0, 0.0, s * 150.0));
        view_shot(
            h,
            "Isometric View",
            &format!("07_product_b_{inst}_pulled_off"),
        );
        let plate = DVec3::new(400.0 + 160.0, 0.0, z_in + s * 150.0);
        let house = DVec3::new(160.0, 0.0, z_in);
        constrain(h, "Contact Constraint", plate, house, None);
        let t = translation(h, inst);
        eprintln!("{inst} after Contact {t}");
        if t.z.abs() > 0.01 {
            issue(&format!(
                "Contact Constraint {inst} inner face / rotor housing face | {inst} at {t}, z = 0 expected | workaround | Edit Compass"
            ));
            compass(h, row, "W", 0.0, (400.0, 0.0, 0.0));
        }
        let side = DVec3::new(400.0 + HX, 0.0, z_in + s * PLATE / 2.0);
        let house_side = DVec3::new(HX, 0.0, WIDTH / 2.0);
        constrain(h, "Offset Constraint", side, house_side, Some("0"));
        let t = translation(h, inst);
        eprintln!("{inst} after Offset {t}");
        if t.length() > 0.01 {
            issue(&format!(
                "Offset Constraint 0, {inst} +x side face / rotor housing +x side face | {inst} at {t}, (0, 0, 0) expected | workaround | Edit Compass"
            ));
            compass(h, row, "W", 0.0, (0.0, 0.0, 0.0));
        }
    }

    // The shaft's rear end coaxial with the rear housing's bearing seat.
    let journal = DVec3::new(0.0, -15.0, 150.0);
    let seat = DVec3::new(-27.0 * 0.707, -27.0 * 0.707, WIDTH + PLATE - 6.0);
    if !constrain(h, "Coincidence Constraint", journal, seat, None) {
        issue("Coincidence Constraint shaft rear end / rear bearing seat | not made | workaround | the shaft stays where it was modelled (engine frame)");
    }
    eprintln!("shaft at {}", translation(h, "EccentricShaft.1"));
    issue("Product | the rotor's bore and the lobe, the seals and their slots are inside the housings: no standard view shows their faces, so they are placed by Edit Compass (wanted: pick in the tree's part or hide the housings first) | workaround | Edit Compass with the kinematic positions");

    // Rotor and seals on the lobe at rotor angle 0: centre (e, 0, 0);
    // the seals turned to their apexes.
    compass(h, "Rotor (Rotor.1)", "W", 0.0, (E, 0.0, 0.0));
    for k in 1..=3 {
        compass(
            h,
            &format!("ApexSeal (ApexSeal.{k})"),
            "W",
            120.0 * (k - 1) as f64,
            (E, 0.0, 0.0),
        );
    }
    // Spark plugs into their holes: the plug axis (z) turned to -y.
    for (k, x) in [(1, -14.0), (2, 16.0)] {
        compass(
            h,
            &format!("SparkPlug (SparkPlug.{k})"),
            "U",
            90.0,
            (x, -HY + 19.0, WIDTH / 2.0),
        );
    }
    compass(
        h,
        "TieBolt (TieBolt.1)",
        "W",
        0.0,
        (-BOLT_DX, -BOLT_Y, -PLATE),
    );
    update_all(h);
    for i in [
        "Rotor.1",
        "ApexSeal.1",
        "ApexSeal.2",
        "ApexSeal.3",
        "EccentricShaft.1",
    ] {
        eprintln!("{i}: turn {:.3} at {}", turn_z(h, i), translation(h, i));
    }
    picture_positions(h, "0deg");

    // Rotor angle 30: the shaft at 90, the lobe on +y.
    set_angle(h, 0.0, 30.0);
    update_all(h);
    for i in ["Rotor.1", "ApexSeal.1", "EccentricShaft.1"] {
        eprintln!(
            "{i} at 30: turn {:.3} at {}",
            turn_z(h, i),
            translation(h, i)
        );
    }
    let tr = turn_z(h, "Rotor.1");
    let ts = turn_z(h, "EccentricShaft.1");
    if (tr - 30.0).abs() > 0.01 || (ts - 90.0).abs() > 0.01 {
        issue(&format!(
            "Edit Compass rotate about W | rotor at {tr:.3} deg, shaft at {ts:.3}; 30 and 90 expected | workaround | -"
        ));
    }
    picture_positions(h, "30deg");
    // Sectioning through the middle of the rotor.
    attempt(h, "Sectioning XY at z = 35", |h| {
        deselect(h);
        press_in(h, "SPACE ANALYSIS", "Sectioning");
        h.run_steps(3);
        choose(h, "Plane", "XY (normal Z)");
        type_into(h, "Position", "35");
        h.run_steps(10);
        press(h, "Top View");
        pause(h);
        press(h, "Fit All In");
        pause(h);
        shot(h, "07_engine_section_rotor");
        press(h, "Isometric View");
        pause(h);
        shot(h, "07_engine_section_rotor_iso");
        let s = &h.state().session;
        let rows: Vec<String> = s
            .list_rows("f_sec_results")
            .iter()
            .map(|r| s.list_row_text(r))
            .collect();
        eprintln!("section rows {rows:?}");
        press(h, "OK");
        h.run_steps(3);
    });

    // Explode.
    attempt(h, "Explode", |h| {
        deselect(h);
        press(h, "Explode");
        h.run_steps(10);
        type_into(h, "Spread", "1.5");
        h.run_steps(10);
        press(h, "Isometric View");
        pause(h);
        press(h, "Fit All In");
        pause(h);
        shot(h, "07_engine_exploded");
        press(h, "Cancel");
        h.run_steps(10);
    });

    let location = out_location("Wankel.kproduct");
    *files.save_as.borrow_mut() = Some(location.clone());
    menu(h, "File", "Save As...");
    h.run_steps(10);
    let saved = files.files.borrow().get(&location).cloned();
    if let Some(text) = saved {
        std::fs::write(&location, text).expect("the product is written");
    } else {
        issue("Save As of the product | not saved | blocks | -");
    }

    // Clash last: it is the slowest step, and the pictures and the saved
    // product do not depend on it. The rotor must clear the bore; the
    // seals touch it.
    clash(h, "07_clash_30deg");
    set_angle(h, 30.0, 0.0);
    update_all(h);
    clash(h, "07_clash_0deg");
}

/// Presses `label`, through its group's menu when the ribbon does not
/// show it.
fn press_in(h: &mut H, group: &str, label: &str) {
    if h.query_all_by_label(label).next().is_none() {
        press(h, group);
    }
    press(h, label);
}

/// Clash of all components, Contact + Clash; the rows printed, the rotor's
/// pairs logged, a picture.
fn clash(h: &mut H, pic: &str) {
    attempt(h, "Clash", |h| {
        deselect(h);
        press(h, "Clash");
        h.run_steps(3);
        let rows = timed("Clash, all components", || {
            press(h, "Apply");
            h.run_steps(30);
            let s = &h.state().session;
            s.list_rows("f_clash_results")
                .iter()
                .map(|r| s.list_row_text(r))
                .collect::<Vec<String>>()
        });
        for r in &rows {
            eprintln!("clash row: {r}");
        }
        let rotor: Vec<&String> = rows
            .iter()
            .filter(|r| r.contains("Rotor.1") && r.contains("RotorHousing"))
            .collect();
        issue(&format!(
            "Clash ({pic}) | {} rows; rotor / rotor housing: {:?}; clashes: {:?} | not a bug | -",
            rows.len(),
            rotor,
            rows.iter()
                .filter(|r| r.contains("Clash"))
                .collect::<Vec<_>>()
        ));
        shot(h, pic);
        press(h, "OK");
        h.run_steps(3);
    });
}

// ---------------------------------------------------------------- drawing

/// The rotor housing's drawing: the front view on the XY plane (the
/// trochoid seen true), a section through the spark plugs and the exhaust
/// port, the left view, dimensions, the title block.
#[test]
#[ignore = "slow, renders, writes files (KANGAL_TRIAL_OUT)"]
fn wankel_08_housing_drawing() {
    use super::harness_drawings_tests::{
        click_sheet, click_view, longest_line, on_view, ribbon, view, view_names,
    };
    let files = MemoryFiles::default();
    let location = out_location("RotorHousing.kpart");
    let text = std::fs::read_to_string(&location).expect("run wankel_01 first");
    *files.stored.borrow_mut() = Some(text);
    *files.open_location.borrow_mut() = Some(location);
    let mut h = gear_harness(&files);
    let h = &mut h;
    menu(h, "File", "Open...");
    h.run_steps(30);
    attempt(h, "New Drawing A2", |h| {
        menu(h, "File", "New Drawing");
        h.run_steps(5);
        choose(h, "Format", "A2 ISO");
        choose(h, "Orientation", "Landscape");
        press(h, "OK");
        h.run_steps(10);
    });
    let mut steps: Vec<(&str, Box<dyn FnOnce(&mut H)>)> = Vec::new();
    steps.push((
        "Front View on the XY plane (the trochoid)",
        Box::new(|h: &mut H| {
            ribbon(h, "Front View");
            choose(h, "Plane of the document", "XY plane");
            type_into(h, "Scale", "1:2");
            press(h, "OK");
            h.run_steps(5);
        }),
    ));
    steps.push((
        "Projection View, left",
        Box::new(|h: &mut H| {
            ribbon(h, "Projection View");
            click_view(h, "Front view");
            press(h, "OK");
            h.run_steps(5);
        }),
    ));
    steps.push((
        "Section View A-A along the minor axis (spark plugs, exhaust port)",
        Box::new(|h: &mut H| {
            ribbon(h, "Section View");
            click_view(h, "Front view");
            let a = on_view(h, "Front view", DVec3::new(-14.0, -HY - 20.0, WIDTH / 2.0));
            let b = on_view(h, "Front view", DVec3::new(-14.0, HY + 20.0, WIDTH / 2.0));
            click_sheet(h, a);
            click_sheet(h, b);
            h.run_steps(5);
        }),
    ));
    steps.push((
        "Isometric View",
        Box::new(|h: &mut H| {
            ribbon(h, "Isometric View");
            click_view(h, "Front view");
            press(h, "OK");
            h.run_steps(5);
        }),
    ));
    steps.push((
        "Dimension on the longest line of the front view",
        Box::new(|h: &mut H| {
            let (a, b) = longest_line(h, "Front view").expect("a line");
            ribbon(h, "Dimensions");
            let mid = view(h, "Front view").to_sheet((a + b) / 2.0);
            click_sheet(h, mid);
            press(h, "OK");
            h.run_steps(5);
        }),
    ));
    steps.push((
        "Hole Table of the front view",
        Box::new(|h: &mut H| {
            ribbon(h, "Hole Table");
            click_view(h, "Front view");
            press(h, "OK");
            h.run_steps(5);
        }),
    ));
    for (what, step) in steps {
        attempt(h, what, step);
        if super::harness_gearbox_tests::trouble(h).is_some() {
            ok_or_log(h, what, "workaround", "left out");
        }
    }
    eprintln!("views {:?}", view_names(h));
    press(h, "Fit All In");
    pause(h);
    shot(h, "08_rotor_housing_drawing");
    let location = out_location("RotorHousing.kdraw");
    *files.save_as.borrow_mut() = Some(location.clone());
    key_mod(h, egui::Modifiers::COMMAND, Key::S);
    h.run_steps(10);
    let saved = files.files.borrow().get(&location).cloned();
    if let Some(text) = saved {
        std::fs::write(&location, text).expect("the drawing is written");
    }
}

#[test]
fn wankel_geometry_is_consistent() {
    // Major and minor radii of the bore.
    let (x0, y0) = trochoid(0.0);
    assert!((x0 - (R + E)).abs() < 1e-9 && y0.abs() < 1e-9);
    let (x1, y1) = trochoid(PI / 2.0);
    assert!(x1.abs() < 1e-9 && (y1 - (R - E)).abs() < 1e-9);
    // Gears: pitch radii 2e and 3e, their difference e.
    let r1 = MODULE * Z_FIXED as f64 / 2.0;
    let r2 = MODULE * Z_RING as f64 / 2.0;
    assert!((r1 - 2.0 * E).abs() < 1e-9 && (r2 - 3.0 * E).abs() < 1e-9);
    // The flank's middle clears the minor axis by at least 1 when the rotor
    // faces it (rotor centre at e on the axis).
    assert!(R - E - (FLANK_MID + E) >= 1.0);
}
