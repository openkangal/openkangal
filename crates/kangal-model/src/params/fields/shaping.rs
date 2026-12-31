// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parameters of the shaping tools (docs/design/surface-options.md).

use super::ParamKind::{Angle, Integer, Length, Real};
use super::{d, FieldDesc, Slot};
use crate::doc::FeatureKind;

/// The parameters of a Corner, a Deform or a Surface Pattern; the other
/// tools of [`crate::shaping`] have none.
pub(super) fn slots(kind: &mut FeatureKind) -> Vec<(FieldDesc, Slot<'_>)> {
    let r = Slot::Real;
    let c = Slot::Count;
    match kind {
        FeatureKind::Corner(x) => vec![(d("Radius", Length, "f_corner_radius"), r(&mut x.radius))],
        FeatureKind::Deform(x) => deform(x),
        FeatureKind::SurfacePattern(x) => vec![
            (
                d("Instances", Integer, "f_srf_pattern_count"),
                c(&mut x.count),
            ),
            (
                d("Spacing", Length, "f_srf_pattern_spacing"),
                r(&mut x.spacing),
            ),
            (d("Angle", Angle, "f_srf_pattern_angle"), r(&mut x.angle)),
            (
                d("Instances2", Integer, "f_srf_pattern_count2"),
                c(&mut x.count2),
            ),
            (
                d("Spacing2", Length, "f_srf_pattern_spacing2"),
                r(&mut x.spacing2),
            ),
        ],
        _ => Vec::new(),
    }
}

/// The rows of a Deform: factors along the axes, or the values of its shape.
/// The points of a cage have rows of their own ([`cage_moves`]).
fn deform(x: &mut crate::shaping::Deform) -> Vec<(FieldDesc, Slot<'_>)> {
    use crate::shaping::DeformKind;
    let r = Slot::Real;
    match x.kind {
        DeformKind::Size => {
            let names = [
                ("FactorX", "f_deform_x"),
                ("FactorY", "f_deform_y"),
                ("FactorZ", "f_deform_z"),
            ];
            (names.into_iter().zip(&mut x.sizes))
                .map(|((name, key), v)| (d(name, Real, key), r(v)))
                .collect()
        }
        DeformKind::Cage if x.held.is_empty() => Vec::new(),
        DeformKind::Carry if !x.fades => Vec::new(),
        DeformKind::Cage | DeformKind::Carry => {
            vec![(d("Radius", Length, "f_deform_radius"), r(&mut x.radius))]
        }
        DeformKind::Bulge => vec![(
            d("Distance", Length, "f_deform_distance"),
            r(&mut x.distance),
        )],
        DeformKind::Raise => vec![
            (
                d("Distance", Length, "f_deform_distance"),
                r(&mut x.distance),
            ),
            (d("Soft", Length, "f_deform_soft"), r(&mut x.soft)),
        ],
        DeformKind::Cure => {
            let (g, s) = (&mut x.cure.growth, &mut x.cure.shrink);
            let ([g1, g3], [s1, s3]) = (g, s);
            vec![
                (d("GrowthAlong", Real, "f_cure_along"), r(g1)),
                (d("GrowthThrough", Real, "f_cure_through"), r(g3)),
                (d("Cooled", Real, "f_cure_cooled"), r(&mut x.cure.cooled)),
                (d("ShrinkAlong", Real, "f_cure_shrink_along"), r(s1)),
                (d("ShrinkThrough", Real, "f_cure_shrink_through"), r(s3)),
                (
                    d("Closes", Angle, "f_cure_measured"),
                    r(&mut x.cure.measured),
                ),
                (d("ToolGrowth", Real, "f_cure_tool"), r(&mut x.cure.tool)),
                (d("Warmed", Real, "f_cure_warmed"), r(&mut x.cure.warmed)),
            ]
        }
        _ => vec![
            (d("Angle", Angle, "f_deform_angle"), r(&mut x.angle)),
            (d("Factor", Real, "f_deform_factor"), r(&mut x.factor)),
            (
                d("Distance", Length, "f_deform_distance"),
                r(&mut x.distance),
            ),
            (d("Radius", Length, "f_deform_radius"), r(&mut x.radius)),
        ],
    }
}

/// The moved points of a cage: `Point.<n>\\X`, `\\Y`, `\\Z`, counted from 1.
pub(super) fn cage_moves(
    x: &mut crate::shaping::Deform,
) -> Vec<(String, super::ParamKind, &'static str, Slot<'_>)> {
    if x.kind != crate::shaping::DeformKind::Cage {
        return Vec::new();
    }
    let ways = [
        ("X", "f_deform_cage_x"),
        ("Y", "f_deform_cage_y"),
        ("Z", "f_deform_cage_z"),
    ];
    (x.cage.iter_mut())
        .flat_map(|c| {
            let n = c.point + 1;
            (ways.into_iter().zip(&mut c.by)).map(move |((way, key), v)| {
                let path = format!("Point.{n}\\{way}");
                (path, Length, key, Slot::Real(v))
            })
        })
        .collect()
}
