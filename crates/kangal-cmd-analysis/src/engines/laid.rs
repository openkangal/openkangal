// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies whose material has axes of its own (docs/design/directions.md, "Axes
//! of a body"): the axes as the engines take them, the conductivity along them
//! and how far the stress is from the strengths along them.

use super::by_place::in_words;
use crate::analysis::{Grain, GrainFrom};
use crate::material::Material;
use glam::DVec3;
use kangal_analysis::heat::{Conductivity, HeatMaterial};
use kangal_analysis::{AnalysisError, Axes, MaterialAxes};
use kangal_laws::WoodStrength;
use kangal_matdata::{Family, Property, StrengthAlongAt};

/// `grain` as the engines take it; none: the axes of the document.
pub(super) fn axes_of(grain: Option<Grain>) -> Result<MaterialAxes, AnalysisError> {
    let Some(own) = grain else {
        return Ok(MaterialAxes::default());
    };
    let base = match own.from {
        GrainFrom::Part => Axes::Part,
        GrainFrom::System(axes) => Axes::Turned(axes.map(DVec3::from)),
        GrainFrom::Round { through, along } => Axes::Around {
            point: through.into(),
            direction: along.into(),
        },
    };
    MaterialAxes::new(base, usize::from(own.first), own.angle)
}

/// `m` with its conductivity along the axes of `grain`.
pub(super) fn conducting(
    mut m: HeatMaterial,
    grain: Option<Grain>,
) -> Result<HeatMaterial, AnalysisError> {
    let Conductivity::Along { values, .. } = &m.conductivity else {
        return Ok(m);
    };
    let own = axes_of(grain)?;
    let values = values.clone();
    m.conductivity = match own.base() {
        Axes::Around { point, direction } => Conductivity::Round {
            point: point.into(),
            direction: direction.into(),
            turn: own.turn().map(Into::into),
            values,
        },
        _ => Conductivity::Along {
            axes: own.at(DVec3::ZERO).map(Into::into),
            values,
        },
    };
    Ok(m)
}

/// How many times larger each stress of `stress` could be before one of its
/// parts along the axes of `m` reaches the strength for it (the criterion of the
/// largest stress), and for wood before several of them together break it, at the places `nodes` of `kelvin`. `None` when a strength
/// is not given for a part of the stress that is more than a hundredth of the
/// largest.
pub(super) fn least_along(
    m: &Material,
    axes: &MaterialAxes,
    nodes: &[DVec3],
    kelvin: &[f64],
    stress: &[[f64; 6]],
) -> Result<Option<Vec<f64>>, AnalysisError> {
    let data = m.full_data();
    if !data.has(Property::StrengthByDirection) || stress.len() < nodes.len() {
        return Ok(None);
    }
    let stress = &stress[..nodes.len()];
    let most = stress
        .iter()
        .flatten()
        .fold(0.0, |m: f64, s| m.max(s.abs()));
    let wood = data.family == Family::Wood;
    let mut out = Vec::with_capacity(nodes.len());
    let mut last: Option<(f64, StrengthAlongAt)> = None;
    for ((p, kelvin), s) in nodes.iter().zip(kelvin).zip(stress) {
        let own = match last.filter(|l| l.0 == *kelvin) {
            Some(known) => known.1,
            None => (data.strength_along_at(*kelvin)).map_err(|e| in_words(&m.name, *kelvin, e))?,
        };
        last = Some((*kelvin, own));
        let s = along(s, axes.at(*p));
        let limits = wood.then(|| of_wood(&own)).flatten();
        match reserve(&own, s, 0.01 * most) {
            Some(r) => out.push(limits.map_or(r, |w| r.min(w.reserve(&s)))),
            None => return Ok(None),
        }
    }
    Ok(Some(out))
}

/// The strengths of a wood, x along its grain, when they are given; across it the
/// weaker of its two directions counts, and the shear there only when it is known. Wood breaks where several stresses
/// meet before one of them alone reaches its strength.
fn of_wood(own: &StrengthAlongAt) -> Option<WoodStrength> {
    let least = |a: Option<f64>, b: Option<f64>| Some(a?.min(b?));
    let [pull, push, shear] = [own.pull, own.push, own.shear];
    Some(WoodStrength {
        along: [pull[0]?, push[0]?],
        across: [least(pull[1], pull[2])?, least(push[1], push[2])?],
        shear: [
            least(shear[1], shear[2])?,
            shear[0].unwrap_or(f64::INFINITY),
        ],
    })
}

/// The stress `s`, `xx yy zz yz xz xy`, along `axes` in the same order.
fn along(s: &[f64; 6], axes: [DVec3; 3]) -> [f64; 6] {
    let [xx, yy, zz, yz, xz, xy] = *s;
    let on = |a: DVec3| {
        DVec3::new(
            xx * a.x + xy * a.y + xz * a.z,
            xy * a.x + yy * a.y + yz * a.z,
            xz * a.x + yz * a.y + zz * a.z,
        )
    };
    let [a, b, c] = axes;
    [
        a.dot(on(a)),
        b.dot(on(b)),
        c.dot(on(c)),
        b.dot(on(c)),
        a.dot(on(c)),
        a.dot(on(b)),
    ]
}

/// Infinite without stress; `None`: a strength is not known for more than
/// `tiny`.
fn reserve(own: &StrengthAlongAt, s: [f64; 6], tiny: f64) -> Option<f64> {
    let mut least = f64::INFINITY;
    for i in 0..3 {
        let across = if s[i] >= 0.0 {
            own.pull[i]
        } else {
            own.push[i]
        };
        for (strength, stress) in [(across, s[i]), (own.shear[i], s[i + 3])] {
            match strength {
                Some(own) if stress != 0.0 => least = least.min(own / stress.abs()),
                None if stress.abs() > tiny => return None,
                _ => {}
            }
        }
    }
    Some(least)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wood() -> StrengthAlongAt {
        StrengthAlongAt {
            pull: [Some(100.0), Some(4.0), Some(4.0)],
            push: [Some(50.0), Some(8.0), Some(8.0)],
            shear: [Some(3.0), Some(10.0), Some(10.0)],
        }
    }

    /// Pulled at an angle t to its grain by s it is stressed s cos², s sin² and
    /// s sin cos along its axes (R. M. Jones, Mechanics of Composite
    /// Materials, chapter 2).
    #[test]
    fn a_pull_at_an_angle_breaks_by_its_worst_part() {
        for degrees in [0.0f64, 10.0, 30.0, 60.0, 90.0] {
            let grain = Grain {
                angle: degrees,
                ..Grain::default()
            };
            let axes = axes_of(Some(grain)).unwrap();
            let s = along(&[2.0, 0.0, 0.0, 0.0, 0.0, 0.0], axes.at(DVec3::ZERO));
            let (sin, cos) = degrees.to_radians().sin_cos();
            let want = [
                100.0 / (cos * cos),
                4.0 / (sin * sin),
                10.0 / (sin * cos).abs(),
            ];
            let want = want.into_iter().fold(f64::INFINITY, f64::min) / 2.0;
            let r = reserve(&wood(), s, 0.0).unwrap();
            assert!((r / want - 1.0).abs() < 1e-9, "{degrees}: {r} for {want}");
        }
    }

    #[test]
    fn wood_needs_all_of_its_strengths_for_its_limits() {
        let own = of_wood(&wood()).unwrap();
        assert_eq!((own.across, own.shear), ([4.0, 8.0], [10.0, 3.0]));
        let mut gap = wood();
        gap.push[2] = None;
        assert!(of_wood(&gap).is_none());
    }

    #[test]
    fn a_push_takes_the_strength_of_a_push_and_a_gap_is_no_strength() {
        let s = [-10.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert_eq!(reserve(&wood(), s, 0.0), Some(5.0));
        assert_eq!(reserve(&wood(), [0.0; 6], 0.0), Some(f64::INFINITY));
        let mut gap = wood();
        gap.push[0] = None;
        assert_eq!(reserve(&gap, s, 0.1), None);
        assert_eq!(reserve(&gap, s, 10.0), Some(f64::INFINITY));
    }
}
