// SPDX-License-Identifier: AGPL-3.0-or-later
//! The grip sleeve of a flask: a turned sleeve with steep helical slots cut
//! into its outside. The boxes of the slots meet, the slots do not.

use super::parts::*;
use kangal_core::doc::{CircPattern, FeatureId, FeatureKind, Reference, Rib};
use kangal_core::gsd_curve::GsdHelix;
use kangal_core::reference::{FramePart, FrameRef};
use kangal_core::session::Session;

/// The axis of the sleeve.
fn z_axis() -> Reference {
    Reference::Frame(FrameRef {
        system: None,
        part: FramePart::Z,
    })
}

/// The sleeve (radii 37 and 39, z from -8 to 112) with one slot of radius
/// 1.6 along a helix of pitch 480 and height 104, as it was drawn by hand on
/// a flask. Returns the slot.
pub fn slotted_sleeve(s: &mut Session) -> FeatureId {
    sketch_on(s, "xy plane");
    circle(s, v2(0.0, 0.0), 39.0);
    circle(s, v2(0.0, 0.0), 37.0);
    let ring = exit(s);
    start_on(s, "pad", ring);
    length(s, "f_length", 112.0);
    length(s, "f_length2", 8.0);
    ok(s, "the sleeve");
    sketch_on(s, "xy plane");
    // Turned off the axes: a slot that starts on one of them is refused
    // today (err_bool_face, booleans.md §11).
    let (x, y) = (25.58294686552426, 30.48856883613532);
    circle(s, v2(x, y), 1.6);
    let profile = exit(s);
    s.click_empty();
    run(s, "ref_point");
    choose(s, "f_pt_type", "pt_type_coordinates");
    length(s, "f_pt_x", x);
    length(s, "f_pt_y", y);
    ok(s, "the start of the helix");
    let start = last(s);
    s.cx.doc.checkpoint();
    let helix = s.cx.doc.add(
        "Helix",
        FeatureKind::Helix(GsdHelix {
            start: Some(Reference::Plane(start)),
            axis: Some(z_axis()),
            pitch: 480.0,
            height: 104.0,
            ..GsdHelix::default()
        }),
    );
    let mut slot = Rib::new(profile);
    slot.center = Some(Reference::Plane(helix));
    let slot = s.cx.doc.add("Slot", FeatureKind::Slot(slot));
    s.refresh();
    assert!(errors(s).is_empty(), "{:?}", errors(s));
    slot
}

/// `n` of `slot`, evenly spaced all round.
pub fn all_round(slot: FeatureId, n: u32) -> FeatureKind {
    FeatureKind::CircPattern(CircPattern {
        instances: n,
        angle: std::f64::consts::TAU / f64::from(n),
        axis: Some(z_axis()),
        objects: vec![slot],
        ..CircPattern::new()
    })
}

/// Opens the Circular Pattern dialog on `slot` about the sleeve's axis with
/// `n` instances all round.
#[allow(dead_code)] // not every test program that shares this file uses it
pub fn pattern_dialog(s: &mut Session, slot: FeatureId, n: u32) {
    s.click_empty();
    s.click(slot, false);
    run(s, "circ_pattern");
    activate_box(s, "f_cp_axis");
    click_face(s, v3(0.0, -39.0, 10.0), false);
    integer(s, "f_cp_instances", i64::from(n));
    angle(s, "f_cp_angle", 360.0 / f64::from(n));
}
