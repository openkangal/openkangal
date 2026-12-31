// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parameters of sheet metal walls and hems.

use super::{d, FieldDesc, Slot};
use crate::doc::{SmClose, SmFromSolid, SmMark, SmRolled, SmStamp, SmTransition, SmWall};
use crate::params::ParamKind::{Angle, Length, Real};
use crate::sheet_metal::{SmEnds, SmLimitWay, SmLimits, SmUpTo};
use crate::workshop::StampForm;

type Rows<'a> = Vec<(FieldDesc, Slot<'a>)>;

pub(super) fn wall_rows(x: &mut SmWall) -> Rows<'_> {
    let mut rows = Vec::new();
    if let Some(line) = &mut x.line {
        rows.push((
            d("Length", Length, "f_sm_wall_length"),
            Slot::Real(&mut line.length),
        ));
        rows.push((
            d("SecondLength", Length, "f_sm_wall_back"),
            Slot::Real(&mut line.back),
        ));
    }
    if let Some(radius) = &mut x.radius {
        rows.push((
            d("BendRadius", Length, "f_sm_wall_radius"),
            Slot::Real(radius),
        ));
    }
    rows
}

/// The part of an edge, the ends of the wall and the face it goes up to.
pub(super) fn edge_rows<'a>(
    limits: &'a mut Option<SmLimits>,
    ends: &'a mut Option<SmEnds>,
    up_to: &'a mut Option<SmUpTo>,
) -> Rows<'a> {
    let mut rows = Vec::new();
    if let Some(l) = limits {
        let start = d("StartOffset", Length, "f_sm_limit_start");
        rows.push((start, Slot::Real(&mut l.start)));
        let end = d("EndOffset", Length, "f_sm_limit_end");
        rows.push((end, Slot::Real(&mut l.end)));
        if l.way != SmLimitWay::Distances {
            let width = d("Width", Length, "f_sm_limit_width");
            rows.push((width, Slot::Real(&mut l.width)));
        }
        if l.way == SmLimitWay::Centred {
            let centre = d("Centre", Real, "f_sm_limit_centre");
            rows.push((centre, Slot::Real(&mut l.centre)));
        }
        if let Some(depth) = &mut l.relief_depth {
            let key = d("ReliefDepth", Length, "f_sm_limit_relief_depth");
            rows.push((key, Slot::Real(depth)));
        }
        if let Some(width) = &mut l.relief_width {
            let key = d("ReliefWidth", Length, "f_sm_limit_relief_width");
            rows.push((key, Slot::Real(width)));
        }
    }
    if let Some(ends) = ends {
        let start = d("StartLean", Angle, "f_sm_end_start");
        rows.push((start, Slot::Real(&mut ends.start)));
        let end = d("EndLean", Angle, "f_sm_end_end");
        rows.push((end, Slot::Real(&mut ends.end)));
    }
    if let Some(up_to) = up_to {
        let offset = d("UpToOffset", Length, "f_sm_up_to_offset");
        rows.push((offset, Slot::Real(&mut up_to.offset)));
    }
    rows
}

pub(super) fn hem_rows<'a>(
    gap: &'a mut Option<f64>,
    roll: &'a mut Option<f64>,
    flat: &'a mut Option<f64>,
) -> Rows<'a> {
    let mut rows = Vec::new();
    if let Some(gap) = gap {
        rows.push((d("Gap", Length, "f_sm_hem_gap"), Slot::Real(gap)));
    }
    if let Some(roll) = roll {
        rows.push((d("Roll", Angle, "f_sm_hem_roll"), Slot::Real(roll)));
    }
    if let Some(flat) = flat {
        rows.push((d("FlatLength", Length, "f_sm_hem_flat"), Slot::Real(flat)));
    }
    rows
}

pub(super) fn close_rows(x: &mut SmClose) -> Rows<'_> {
    vec![
        (d("Gap", Length, "f_sm_close_gap"), Slot::Real(&mut x.gap)),
        (
            d("Cover", Real, "f_sm_close_cover"),
            Slot::Real(&mut x.cover),
        ),
    ]
}

/// The sizes that the form of the stamp has.
pub(super) fn stamp_rows(x: &mut SmStamp) -> Rows<'_> {
    let form = x.form;
    let across = match form.is_round() {
        true => "f_sm_stamp_diameter",
        false => "f_sm_stamp_width",
    };
    let mut rows = vec![(d("Width", Length, across), Slot::Real(&mut x.width))];
    if form.is_long() {
        let key = d("Length", Length, "f_sm_stamp_length");
        rows.push((key, Slot::Real(&mut x.length)));
    }
    if form != StampForm::Tab {
        let key = d("Depth", Length, "f_sm_stamp_depth");
        rows.push((key, Slot::Real(&mut x.depth)));
    }
    if form.has_angle() {
        let key = d("Angle", Angle, "f_sm_stamp_angle");
        rows.push((key, Slot::Real(&mut x.angle)));
    }
    if let Some(foot) = x.foot.as_mut().filter(|_| form.has_foot()) {
        rows.push((d("FootRadius", Length, "f_sm_stamp_foot"), Slot::Real(foot)));
    }
    if let Some(top) = x.top.as_mut().filter(|_| form.is_raised()) {
        rows.push((d("TopRadius", Length, "f_sm_stamp_top"), Slot::Real(top)));
    }
    let corners = matches!(form, StampForm::Field | StampForm::Louvre);
    if let Some(corner) = x.corner.as_mut().filter(|_| corners) {
        let key = d("CornerRadius", Length, "f_sm_stamp_corner");
        rows.push((key, Slot::Real(corner)));
    }
    if let Some(gap) = x.gap.as_mut().filter(|_| form.is_cut()) {
        rows.push((d("Gap", Length, "f_sm_stamp_gap"), Slot::Real(gap)));
    }
    if !form.is_round() {
        let key = d("Turn", Angle, "f_sm_stamp_turn");
        rows.push((key, Slot::Real(&mut x.turn)));
    }
    rows
}

pub(super) fn mark_rows(x: &mut SmMark) -> Rows<'_> {
    let mut rows = vec![
        (
            d("Depth", Length, "f_sm_mark_depth"),
            Slot::Real(&mut x.depth),
        ),
        (
            d("Width", Length, "f_sm_mark_width"),
            Slot::Real(&mut x.width),
        ),
    ];
    if let Some(text) = &mut x.text {
        let height = d("Height", Length, "f_sm_mark_height");
        rows.push((height, Slot::Real(&mut text.height)));
        let turn = d("Turn", Angle, "f_sm_mark_turn");
        rows.push((turn, Slot::Real(&mut text.turn)));
    }
    rows
}

pub(super) fn rolled_rows(x: &mut SmRolled) -> Rows<'_> {
    let mut rows = vec![(
        d("Length", Length, "f_sm_rolled_length"),
        Slot::Real(&mut x.length),
    )];
    let seam = d("Seam", Angle, "f_sm_rolled_seam");
    rows.push((seam, Slot::Real(&mut x.seam)));
    rows.push((
        d("Slit", Length, "f_sm_rolled_slit"),
        Slot::Real(&mut x.slit),
    ));
    if let Some(other) = &mut x.other {
        let key = d("OtherDiameter", Length, "f_sm_rolled_other");
        rows.push((key, Slot::Real(other)));
    }
    let back = d("SecondLength", Length, "f_sm_rolled_back");
    rows.push((back, Slot::Real(&mut x.back)));
    let [start, end] = &mut x.straight;
    let key = d("StartStraight", Length, "f_sm_rolled_start");
    rows.push((key, Slot::Real(start)));
    let key = d("EndStraight", Length, "f_sm_rolled_end");
    rows.push((key, Slot::Real(end)));
    rows
}

pub(super) fn transition_rows(x: &mut SmTransition) -> Rows<'_> {
    let seam = d("Seam", Angle, "f_sm_transition_seam");
    let mut rows = vec![(seam, Slot::Real(&mut x.seam))];
    if let Some(radius) = &mut x.radius {
        let key = d("BendRadius", Length, "f_sm_transition_radius");
        rows.push((key, Slot::Real(radius)));
    }
    rows
}

pub(super) fn from_solid_rows(x: &mut SmFromSolid) -> Rows<'_> {
    let mut rows = Vec::new();
    if let Some(radius) = &mut x.radius {
        let key = d("BendRadius", Length, "f_sm_solid_radius");
        rows.push((key, Slot::Real(radius)));
    }
    if let Some(gap) = &mut x.gap {
        rows.push((d("Gap", Length, "f_sm_solid_gap"), Slot::Real(gap)));
    }
    rows
}
