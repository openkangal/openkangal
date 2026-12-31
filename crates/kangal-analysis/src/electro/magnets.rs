// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies as the solver takes them: iron, magnets and all others.

use super::conductors::refused;
use super::electric::electro_error;
use super::extra::stacked;
use super::magnetic::{
    FaceAxis, MagneticBody, MagneticCase, MagneticGives, MagneticLaw, Magnetized,
};
use crate::AnalysisError;
use kangal_electro::magnetic::{BhCurve, Law, MagnetCurve, MagneticMaterial, Remanence};

/// Of each region, the room first; `bodies`: those of the case, with their
/// values at some temperature.
pub(super) fn materials(
    case: &MagneticCase,
    bodies: &[MagneticBody],
) -> Result<Vec<MagneticMaterial>, AnalysisError> {
    let mut out = vec![MagneticMaterial::straight(case.around)];
    for b in bodies {
        out.push(MagneticMaterial {
            law: match &b.law {
                MagneticLaw::Straight(p) => Law::Straight(*p),
                MagneticLaw::Curve(points) => {
                    Law::Curve(BhCurve::new(points).map_err(electro_error)?)
                }
            },
            remanence: Remanence::None,
        });
    }
    for s in &case.sources {
        let MagneticGives::Magnet { way, remanence } = s.gives else {
            continue;
        };
        if s.on.is_empty() {
            return refused(&s.name, "it stands on no face");
        }
        let mut done: Vec<usize> = Vec::new();
        for on in &s.on {
            if done.contains(&on.body) {
                continue;
            }
            done.push(on.body);
            let body = &bodies[on.body];
            let own = &mut out[on.body + 1];
            if own.remanence != Remanence::None {
                return refused(&s.name, "this body is a magnet already");
            }
            if !matches!(own.law, Law::Straight(_)) {
                let why = "a magnet needs a permeability; this material has the curve of soft iron";
                return refused(&body.name, why);
            }
            // A typed one holds at the temperature of the study, and changes
            // with it as that of the material does.
            let usual = case.bodies[on.body].remanence;
            let changed = body
                .remanence
                .zip(usual)
                .map_or(1.0, |(here, usual)| here / usual);
            let Some(size) = remanence.map(|r| r * changed).or(body.remanence) else {
                let why = "its material has no remanence: type one, or choose a magnet";
                return refused(&body.name, why);
            };
            let radial = |size| match case.axis(*on) {
                Some(FaceAxis::Round { point, up }) => Ok(Remanence::Radial {
                    point: point.into(),
                    axis: up.into(),
                    size,
                }),
                _ => refused(&s.name, "this direction needs a round face"),
            };
            if let (Law::Straight(permeability), Some(coercivity)) = (&own.law, body.coercivity) {
                let bent = MagnetCurve::new(size, coercivity, *permeability, case.extra.bend);
                own.law = Law::Magnet(bent.map_err(|_| {
                    AnalysisError::Condition(format!(
                        "{}: its permeability is too high for its remanence and coercivity: a line \
                         with it would not reach the coercivity",
                        body.name
                    ))
                })?);
            }
            own.remanence = match way {
                Magnetized::Along(d) => Remanence::Along((size * d).into()),
                Magnetized::OutOfFace => match case.axis(*on) {
                    Some(FaceAxis::Flat(normal)) => Remanence::Along((size * normal).into()),
                    _ => return refused(&s.name, "this direction needs a flat face"),
                },
                Magnetized::FromAxis => radial(size)?,
                Magnetized::ToAxis => radial(-size)?,
            };
        }
    }
    stacked(case, &mut out)?;
    Ok(out)
}
