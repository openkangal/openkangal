// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parameters of a Rib or Slot (docs/design/features.md §8), a tube or bar
//! among them (docs/design/tubes.md).

use super::{d, FieldDesc, Slot};
use crate::doc::{BarSection, PathCorner, Rib};
use crate::params::ParamKind::{Angle, Integer, Length, Real};

pub(super) fn rows(x: &mut Rib, slot: bool) -> Vec<(FieldDesc, Slot<'_>)> {
    let key = |rib, own| if slot { own } else { rib };
    let mut rows: Vec<(FieldDesc, &mut f64)> = Vec::new();
    let more = &mut x.more;
    if more.section.is_none() {
        let first = key("f_rib_thickness1", "f_slot_thickness1");
        let second = key("f_rib_thickness2", "f_slot_thickness2");
        rows.push((d("Thickness1", Length, first), &mut x.thickness1));
        rows.push((d("Thickness2", Length, second), &mut x.thickness2));
    }
    let twist = key("f_rib_twist", "f_slot_twist");
    rows.push((d("Twist", Angle, twist), &mut x.twist));
    let has_section = more.section.is_some();
    match &mut more.section {
        Some(BarSection::Round { outer, inner }) => {
            rows.push((d("OuterDiameter", Length, "f_tube_outer"), outer));
            rows.push((d("InnerDiameter", Length, "f_tube_inner"), inner));
        }
        Some(BarSection::Rectangle {
            width,
            height,
            wall,
            radius,
        }) => {
            rows.push((d("Width", Length, "f_tube_width"), width));
            rows.push((d("Height", Length, "f_tube_height"), height));
            rows.push((d("Wall", Length, "f_tube_wall"), wall));
            rows.push((d("CornerRadius", Length, "f_tube_radius"), radius));
        }
        Some(BarSection::Stock { .. }) | None => {}
    }
    let mut cuts = None;
    match &mut more.corner {
        Some(PathCorner::Round { radius }) => {
            rows.push((d("BendRadius", Length, "f_sweep_radius"), radius));
        }
        Some(PathCorner::Segments {
            radius,
            cuts: count,
        }) => {
            rows.push((d("BendRadius", Length, "f_sweep_radius"), radius));
            cuts = Some(count);
        }
        Some(PathCorner::Mitre) | None => {}
    }
    if let Some(share) = &mut more.end_size {
        rows.push((d("EndSize", Real, "f_sweep_end_size"), share));
    }
    if let Some(turn) = &mut more.turn {
        rows.push((d("StartAngle", Angle, "f_tube_turn"), turn));
    }
    let [start, end] = &mut more.longer;
    if has_section || *start != 0.0 || *end != 0.0 {
        rows.push((d("LongerAtStart", Length, "f_tube_longer1"), start));
        rows.push((d("LongerAtEnd", Length, "f_tube_longer2"), end));
    }
    let mut rows: Vec<_> = rows.into_iter().map(|(d, v)| (d, Slot::Real(v))).collect();
    if let Some(cuts) = cuts {
        rows.push((d("Cuts", Integer, "f_sweep_cuts"), Slot::Count(cuts)));
    }
    rows
}
