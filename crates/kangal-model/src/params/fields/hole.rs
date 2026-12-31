// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parameters of a Hole (docs/design/features.md §8): its sizes, and the
//! values of the options that are chosen.

use super::{d, FieldDesc, Slot};
use crate::doc::{FarHead, Hole, HoleTolerance};
use crate::params::ParamKind::{Angle, Length};

pub(super) fn rows(h: &mut Hole) -> Vec<(FieldDesc, Slot<'_>)> {
    let mut rows: Vec<(FieldDesc, &mut f64)> = vec![
        (d("Diameter", Length, "f_hole_diameter"), &mut h.diameter),
        (d("Depth", Length, "f_hole_depth"), &mut h.limit.length),
        (d("Offset", Length, "f_offset"), &mut h.limit.offset),
        (
            d("BottomAngle", Angle, "f_hole_bottom_angle"),
            &mut h.bottom_angle,
        ),
        (d("TaperAngle", Angle, "f_hole_taper"), &mut h.taper),
        (
            d("HeadDiameter", Length, "f_hole_head_diameter"),
            &mut h.head_diameter,
        ),
        (
            d("HeadDepth", Length, "f_hole_head_depth"),
            &mut h.head_depth,
        ),
        (
            d("HeadAngle", Angle, "f_hole_head_angle"),
            &mut h.head_angle,
        ),
        (
            d("Thread\\Diameter", Length, "f_thread_diameter"),
            &mut h.thread.diameter,
        ),
        (
            d("Thread\\Depth", Length, "f_thread_depth"),
            &mut h.thread.depth,
        ),
        (
            d("Thread\\Pitch", Length, "f_thread_pitch"),
            &mut h.thread.pitch,
        ),
    ];
    if let Some(end) = &mut h.end_diameter {
        rows.push((d("EndDiameter", Length, "f_hole_end_diameter"), end));
    }
    if let Some(under) = &mut h.more.under {
        rows.push((d("Under", Length, "f_hole_under"), under));
    }
    if let Some(flat) = &mut h.more.flat {
        rows.push((d("FlatDiameter", Length, "f_hole_flat"), flat));
    }
    match &mut h.more.far {
        Some(FarHead::Bore { diameter, depth }) => {
            rows.push((d("Far\\Diameter", Length, "f_hole_far_diameter"), diameter));
            rows.push((d("Far\\Depth", Length, "f_hole_far_depth"), depth));
        }
        Some(FarHead::Sink { diameter, angle }) => {
            rows.push((d("Far\\Diameter", Length, "f_hole_far_diameter"), diameter));
            rows.push((d("Far\\Angle", Angle, "f_hole_far_angle"), angle));
        }
        None => {}
    }
    if let Some(HoleTolerance::Deviations { upper, lower }) = &mut h.tolerance {
        rows.push((
            d("Tolerance\\Upper", Length, "f_hole_tolerance_upper"),
            upper,
        ));
        rows.push((
            d("Tolerance\\Lower", Length, "f_hole_tolerance_lower"),
            lower,
        ));
    }
    let real = |(desc, value)| (desc, Slot::Real(value));
    rows.into_iter().map(real).collect()
}
