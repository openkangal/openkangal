// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a body answers to strain by its material
//! (docs/design/nonlinear-case.md): elastic, yielding or rubber.

use super::special;
use crate::material::Material;
use kangal_analysis::structure::nonlinear::{
    Behaviour, Beyond, Cords, Creep, Faster, Hardening, Relaxation, Rubber, Softening,
};
use kangal_matdata::curve::AfterEnd;
use kangal_matdata::{FastFlowAt, LawKind, Property};

/// J/(mol K).
const GAS: f64 = 8.314_462_618;

const SECONDS_PER_HOUR: f64 = 3600.0;

/// `own`, the answer of a body of `m`, with creep or relaxation at `kelvin`,
/// and what is to be said of it.
pub(super) fn creeping(m: &Material, own: Behaviour, kelvin: f64) -> (Behaviour, Option<String>) {
    let name = &m.name;
    let data = m.full_data();
    let relaxes = data.has(Property::Relaxation);
    if relaxes && matches!(own, Behaviour::Elastic | Behaviour::Rubber { .. }) {
        return match data.relaxation_at(kelvin) {
            Ok(series) => {
                let branch = |b: &[f64; 2]| [b[0], b[1] / SECONDS_PER_HOUR];
                let relaxation = Relaxation {
                    branches: series.branches.iter().map(branch).collect(),
                };
                let own = Behaviour::Relaxing {
                    at_once: Box::new(own),
                    relaxation,
                };
                (own, None)
            }
            Err(why) => (own, Some(format!("{name} does not relax here: {why}"))),
        };
    }
    let hardening = match own {
        Behaviour::Elastic => None,
        // The engine takes creep with a yield surface that grows, not moves.
        Behaviour::Plastic(curve) => Some(curve.moving(0.0)),
        other => return (other, None),
    };
    match data.creep_rate_at(kelvin) {
        Ok(rate) => {
            let creep = Creep {
                log_factor: rate.log_factor - rate.activation / (GAS * kelvin),
                stress_exponent: rate.stress_exponent,
                time_exponent: rate.time_exponent,
            };
            (Behaviour::Creeping { creep, hardening }, None)
        }
        Err(why) => {
            let own = hardening.map_or(Behaviour::Elastic, Behaviour::Plastic);
            (own, Some(format!("{name} does not creep here: {why}")))
        }
    }
}

/// `own` with the strength that rises with the speed of strain, where the
/// material has it, and what is to be said of it.
pub(super) fn at_speed(m: &Material, own: Behaviour, kelvin: f64) -> (Behaviour, Option<String>) {
    let data = m.full_data();
    let Behaviour::Plastic(curve) = own else {
        return (own, None);
    };
    if !data.has(Property::FastFlow) {
        return (Behaviour::Plastic(curve), None);
    }
    match data.fast_flow_at(kelvin) {
        Ok(law) => {
            let law = match law {
                FastFlowAt::Power {
                    reference,
                    exponent,
                } => Faster::Power {
                    reference,
                    exponent,
                },
                FastFlowAt::Log { factor, from } => Faster::Log {
                    factor,
                    reference: from,
                },
            };
            (Behaviour::Plastic(curve.with_speed(Some(law))), None)
        }
        Err(why) => {
            let said = format!("{} does not carry more at speed here: {why}", m.name);
            (Behaviour::Plastic(curve), Some(said))
        }
    }
}

/// How a body of material `m` answers, and what is to be said of it: does
/// metal yield, and may it move far?
pub(crate) fn behaviour(
    m: &Material,
    [yields, large]: [bool; 2],
    kelvin: f64,
) -> (Behaviour, Option<String>) {
    let data = m.full_data();
    let name = &m.name;
    // Glass only breaks: `brittle.rs` judges it.
    if let Some(own) = (data.special_law.as_ref()).filter(|l| l.law != LawKind::Glass) {
        if own.law.yields() && !yields {
            let why = format!(
                "{name} is taken as elastic: its special law counts where the metal may yield"
            );
            return (Behaviour::Elastic, Some(why));
        }
        return match special::law(m, kelvin) {
            Ok((law, said)) => (Behaviour::Own(law), said),
            Err(why) => {
                let said = format!("{name} does not follow its special law here: {why}");
                (Behaviour::Elastic, Some(said))
            }
        };
    }
    if data.has(Property::Rubber) {
        let rubber = data.rubber_at(kelvin).ok().filter(|_| large);
        return match rubber.and_then(|r| r.bulk.map(|bulk| (r, bulk))) {
            Some((r, bulk)) => {
                let cords = r.cords.map(|c| Cords {
                    stiffness: c.stiffness,
                    growth: c.growth,
                    along: c.along,
                });
                let energy = Rubber {
                    c10: r.c10,
                    c01: r.c01,
                    c20: r.c20,
                    c30: r.c30,
                    ogden: r.ogden,
                    softens: r.softens.map(|[ratio, energy, share]| Softening {
                        ratio,
                        energy,
                        share,
                    }),
                    cords: cords.into_iter().collect(),
                };
                (Behaviour::Rubber { energy, bulk }, None)
            }
            None => {
                let why = format!(
                    "{name} is taken as elastic: rubber needs large displacements and its bulk \
                     modulus"
                );
                (Behaviour::Elastic, Some(why))
            }
        };
    }
    if !yields {
        return (Behaviour::Elastic, None);
    }
    if let Ok(curve) = data.hardening_at(kelvin) {
        let beyond = match curve.after_end {
            AfterEnd::Refuse => Beyond::Refuse,
            AfterEnd::Hold => Beyond::Hold,
        };
        let moving = data.kinematic_share_at(kelvin).unwrap_or(0.0);
        let own = Hardening::table(curve.points, beyond).moving(moving);
        return (Behaviour::Plastic(own), None);
    }
    if m.yield_strength > 0.0 {
        let why = format!(
            "{name} has no stress-strain curve: it yields at its yield strength and never \
             carries more"
        );
        return (
            Behaviour::Plastic(Hardening::ideal(m.yield_strength)),
            Some(why),
        );
    }
    let why = format!(
        "{name} has neither a stress-strain curve nor a yield strength: it is taken as elastic"
    );
    (Behaviour::Elastic, Some(why))
}
