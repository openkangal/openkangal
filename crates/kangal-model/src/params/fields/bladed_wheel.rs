// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parameters of a Bladed Wheel (docs/design/bladed-wheel.md): every
//! dimension of its definition.

use super::{d, FieldDesc, Slot};
use crate::bladed_wheel::{turbo::blade::Middle, BladedWheel};
use crate::params::ParamKind::{Angle, Integer, Length, Real};

pub(super) fn rows(x: &mut BladedWheel) -> Vec<(FieldDesc, Slot<'_>)> {
    let s = &mut x.spec;
    let r = Slot::Real;
    let [front_hub, front_mean, front_tip] = &mut s.front_angles;
    let [back_hub, back_mean, back_tip] = &mut s.back_angles;
    let [chord_hub, chord_tip] = &mut s.chords;
    let [thick_hub, thick_tip] = &mut s.thickness;
    let [leading, trailing] = &mut s.edges;
    let mut rows = vec![
        (d("FrontHub", Length, "f_bw_front_hub"), r(&mut s.front_hub)),
        (d("FrontTip", Length, "f_bw_front_tip"), r(&mut s.front_tip)),
        (d("BackHub", Length, "f_bw_back_hub"), r(&mut s.back_hub)),
        (d("BackTip", Length, "f_bw_back_tip"), r(&mut s.back_tip)),
        (d("Width", Length, "f_bw_width"), r(&mut s.width)),
        (d("Length", Length, "f_bw_length"), r(&mut s.length)),
        (d("Chord\\Hub", Length, "f_bw_chord_hub"), r(chord_hub)),
        (d("Chord\\Tip", Length, "f_bw_chord_tip"), r(chord_tip)),
        (
            d("Blades", Integer, "f_bw_blades"),
            Slot::Count(&mut s.blades),
        ),
        (
            d("SplitterStart", Real, "f_bw_splitter_start"),
            r(&mut s.splitters),
        ),
        (
            d("FrontAngle\\Hub", Angle, "f_bw_front_angle_hub"),
            r(front_hub),
        ),
        (
            d("FrontAngle\\Mean", Angle, "f_bw_front_angle_mean"),
            r(front_mean),
        ),
        (
            d("FrontAngle\\Tip", Angle, "f_bw_front_angle_tip"),
            r(front_tip),
        ),
        (
            d("BackAngle\\Hub", Angle, "f_bw_back_angle_hub"),
            r(back_hub),
        ),
        (
            d("BackAngle\\Mean", Angle, "f_bw_back_angle_mean"),
            r(back_mean),
        ),
        (
            d("BackAngle\\Tip", Angle, "f_bw_back_angle_tip"),
            r(back_tip),
        ),
        (
            d("Thickness\\Hub", Length, "f_bw_thickness_hub"),
            r(thick_hub),
        ),
        (
            d("Thickness\\Tip", Length, "f_bw_thickness_tip"),
            r(thick_tip),
        ),
        (d("LeadingThickness", Real, "f_bw_leading"), r(leading)),
        (d("TrailingThickness", Real, "f_bw_trailing"), r(trailing)),
        (
            d("ThickestAt", Real, "f_bw_thickest_at"),
            r(&mut s.thickest_at),
        ),
        (d("Nose", Real, "f_bw_nose"), r(&mut s.nose)),
        (d("Stacking", Real, "f_bw_stacking"), r(&mut s.stacking)),
        (d("Lean", Angle, "f_bw_lean"), r(&mut s.lean)),
        (d("Loading", Real, "f_bw_loading"), r(&mut s.loading)),
        (d("Fillet", Length, "f_bw_fillet"), r(&mut s.fillet)),
        (
            d("Clearance", Length, "f_bw_clearance"),
            r(&mut s.clearance),
        ),
        (d("Ring", Length, "f_bw_ring"), r(&mut s.ring)),
        (d("Bore", Length, "f_bw_bore"), r(&mut s.bore)),
        (d("Disc", Length, "f_bw_disc"), r(&mut s.disc)),
        (d("Boss", Length, "f_bw_boss"), r(&mut s.boss)),
        (d("Wall", Length, "f_bw_wall"), r(&mut x.wall)),
    ];
    if let Middle::Loaded { hub, tip } = &mut s.middle {
        rows.extend([
            (
                d("FullLoadFrom\\Hub", Real, "f_bw_load_hub_from"),
                r(&mut hub.full_from),
            ),
            (
                d("FullLoadTo\\Hub", Real, "f_bw_load_hub_to"),
                r(&mut hub.full_to),
            ),
            (
                d("FullLoadFrom\\Tip", Real, "f_bw_load_tip_from"),
                r(&mut tip.full_from),
            ),
            (
                d("FullLoadTo\\Tip", Real, "f_bw_load_tip_to"),
                r(&mut tip.full_to),
            ),
        ]);
    }
    rows
}
