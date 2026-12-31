// SPDX-License-Identifier: AGPL-3.0-or-later
//! The boxes of the shape tools: which each has, what they take and which may
//! stay empty.

use super::{pattern, Want};
use crate::doc::FeatureKind;
use crate::shaping::DeformKind;

/// A box: its row, what it takes, whether it may stay empty.
pub(super) struct Slot {
    pub(super) key: &'static str,
    pub(super) want: Want,
    pub(super) optional: bool,
}

pub(super) const fn slot(key: &'static str, want: Want, optional: bool) -> Slot {
    Slot {
        key,
        want,
        optional,
    }
}

const NETWORK: &[Slot] = &[
    slot("f_network_first", Want::Curve, false),
    slot("f_network_second", Want::Curve, false),
    slot("f_network_supports", Want::Support, true),
];
const CORNER: &[Slot] = &[
    slot("f_corner_first", Want::Curve, false),
    slot("f_corner_second", Want::Curve, true),
    slot("f_corner_support", Want::Support, true),
    slot("f_corner_seen", Want::Direction, true),
];
const DEFORM: &[Slot] = &[
    slot("f_deform_element", Want::Element, false),
    slot("f_deform_axis", Want::Line, true),
];
const DEFORM_DIRECTED: &[Slot] = &[
    slot("f_deform_element", Want::Element, false),
    slot("f_deform_axis", Want::Line, true),
    slot("f_deform_direction", Want::Direction, true),
];
const DEFORM_PULL: &[Slot] = &[
    slot("f_deform_element", Want::Element, false),
    slot("f_deform_center", Want::Point, false),
    slot("f_deform_direction", Want::Direction, true),
];
const DEFORM_FLOW: &[Slot] = &[
    slot("f_deform_element", Want::Element, false),
    slot("f_deform_onto", Want::Curve, false),
    slot("f_deform_base", Want::Curve, true),
    slot("f_deform_axis", Want::Line, true),
    slot("f_deform_direction", Want::Direction, true),
];
const DEFORM_FLOW_SURFACE: &[Slot] = &[
    slot("f_deform_element", Want::Element, false),
    slot("f_deform_onto_face", Want::Face, false),
    slot("f_deform_base_face", Want::Face, true),
    slot("f_deform_direction", Want::Direction, true),
];
const DEFORM_CAGE: &[Slot] = &[
    slot("f_deform_element", Want::Element, false),
    slot("f_deform_held", Want::Curve, true),
    slot("f_deform_cage_frame", Want::Support, true),
];
const DEFORM_RAISE: &[Slot] = &[
    slot("f_deform_element", Want::Element, false),
    slot("f_deform_outline", Want::Curve, false),
];
const DEFORM_BULGE: &[Slot] = &[
    slot("f_deform_element", Want::Element, false),
    slot("f_deform_direction", Want::Direction, true),
];
const DEFORM_CARRY: &[Slot] = &[
    slot("f_deform_element", Want::Element, false),
    slot("f_deform_from", Want::Curve, false),
    slot("f_deform_to", Want::Curve, false),
];
const DEFORM_CURE: &[Slot] = &[
    slot("f_deform_element", Want::Element, false),
    slot("f_deform_held_face", Want::Face, true),
];
const DEFORM_SIZE: &[Slot] = &[
    slot("f_deform_element", Want::Element, false),
    slot("f_deform_center", Want::Point, true),
];
const NEAR: &[Slot] = &[
    slot("f_near_element", Want::Element, false),
    slot("f_near_place", Want::Place, false),
];
const UNTRIM: &[Slot] = &[slot("f_untrim_element", Want::Face, false)];

/// The boxes of a tool, or of a kind of it.
pub(super) fn of(data: &FeatureKind) -> &'static [Slot] {
    match data {
        FeatureKind::Network(_) => NETWORK,
        FeatureKind::Corner(_) => CORNER,
        FeatureKind::Deform(x) if x.kind == DeformKind::Pull => DEFORM_PULL,
        FeatureKind::Deform(x) if x.kind == DeformKind::Flow => DEFORM_FLOW,
        FeatureKind::Deform(x) if x.kind == DeformKind::Size => DEFORM_SIZE,
        FeatureKind::Deform(x) if x.kind == DeformKind::Cage => DEFORM_CAGE,
        FeatureKind::Deform(x) if x.kind == DeformKind::Bulge => DEFORM_BULGE,
        FeatureKind::Deform(x) if x.kind == DeformKind::Raise => DEFORM_RAISE,
        FeatureKind::Deform(x) if x.kind == DeformKind::Carry => DEFORM_CARRY,
        FeatureKind::Deform(x) if x.kind == DeformKind::Cure => DEFORM_CURE,
        FeatureKind::Deform(x) if x.kind == DeformKind::FlowSurface => DEFORM_FLOW_SURFACE,
        FeatureKind::Deform(x) if x.kind.directed() => DEFORM_DIRECTED,
        FeatureKind::Deform(_) => DEFORM,
        FeatureKind::Near(_) => NEAR,
        FeatureKind::SurfacePattern(x) => pattern::slots(x),
        _ => UNTRIM,
    }
}
