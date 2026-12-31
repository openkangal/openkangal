// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a metal breaks by the state of stress, put around the law its body
//! follows (docs/design/special-laws.md, "Breaking by the state of stress").

use crate::material::Material;
use kangal_analysis::structure::nonlinear::point::OwnLaw;
use kangal_analysis::structure::nonlinear::{own_law, Behaviour, Beyond, Hardening};
use kangal_laws::{BreakRule, Breaking};
use kangal_matdata::{LawKind, SpecialLawAt, TemperatureUnit};

/// `own`, the answer of a body of `m`, with an end where the material says how
/// it breaks; and what is to be said of it. `in_steps`: the study balances
/// steps of its load and cannot take elements out.
pub(crate) fn breaking(
    m: &Material,
    own: Behaviour,
    kelvin: f64,
    in_steps: bool,
) -> (Behaviour, Option<String>) {
    let data = m.full_data();
    if data.breaking_by_state.is_none() {
        return (own, None);
    }
    let crushes = data.special_law.as_ref().is_some_and(|l| l.law.crushes());
    let made = data
        .breaking_by_state_at(kelvin)
        .map_err(|e| e.to_string())
        .and_then(|rule| match &own {
            _ if crushes => Err("what crushes has an end of its own".to_owned()),
            Behaviour::Plastic(_) | Behaviour::Creeping { .. } | Behaviour::Own(_) => {
                around(m, &own, &rule, kelvin, in_steps)
            }
            _ => Err("it does not yield here".to_owned()),
        });
    match made {
        // Its last stress holds in a blow until the point lets go.
        Ok(broken) => {
            let ends = match &own {
                Behaviour::Plastic(curve) if !in_steps => curve.last_strain(),
                _ => None,
            };
            let said = ends.map(|end| {
                format!(
                    "The stress-strain curve of {} ends at a plastic strain of {:.1} %. From \
                     there to where it breaks its last stress is held: it really carries more",
                    m.name,
                    100.0 * end
                )
            });
            (broken, said)
        }
        Err(why) => {
            let said = format!(
                "{} does not break by the state of stress here: {why}",
                m.name
            );
            (own, Some(said))
        }
    }
}

fn around(
    m: &Material,
    own: &Behaviour,
    rule: &SpecialLawAt,
    kelvin: f64,
    in_steps: bool,
) -> Result<Behaviour, String> {
    let energy = rule.number("energy");
    if in_steps && energy == 0.0 {
        return Err(
            "a study in steps can let it go only little by little; give the energy of a crack"
                .to_owned(),
        );
    }
    let (young, poisson) = (m.full_data().isotropic_at(kelvin)).map_err(|e| e.to_string())?;
    let elastic = kangal_analysis::Material { young, poisson };
    let held = match own {
        Behaviour::Plastic(curve) if !in_steps => Behaviour::Plastic(Hardening {
            beyond: Beyond::Hold,
            ..curve.clone()
        }),
        _ => own.clone(),
    };
    let law = own_law(elastic, &held).ok_or("its law has no end of this kind")?;
    let mut made = Breaking::new(law, rule_of(rule, kelvin)?)
        .ok_or("its law lets go in a way of its own already")?;
    let [fitted, neck, none_below] = rule.all(["fitted", "neck", "none_below"]);
    (made.energy, made.none_below) = (energy, none_below);
    made.fitted = (fitted > 0.0).then_some([fitted, neck]);
    Ok(Behaviour::Own(OwnLaw::new(made)))
}

fn rule_of(rule: &SpecialLawAt, kelvin: f64) -> Result<BreakRule, String> {
    let points = |key: &str| rule.curve(key).map(<[_]>::to_vec);
    Ok(match rule.law {
        LawKind::BreaksByPoints => {
            let pulled = points("pulled").unwrap_or_default();
            BreakRule::Points {
                sheared: points("sheared").unwrap_or_else(|| pulled.clone()),
                pressed: points("pressed").unwrap_or_else(|| pulled.clone()),
                pulled,
            }
        }
        LawKind::BreaksByFormula => {
            let ends = rule.all(["room", "melts"]);
            let [room, melts] = ends.map(|c| TemperatureUnit::Celsius.to_kelvin(c));
            let d = rule.all(["d1", "d2", "d3", "d4", "d5"]);
            if d[4] != 0.0 && (melts <= room || kelvin >= melts) {
                return Err("it is hotter than it melts at".to_owned());
            }
            let hot = if d[4] == 0.0 {
                0.0
            } else {
                ((kelvin - room) / (melts - room)).max(0.0)
            };
            let speed = rule.number("speed");
            BreakRule::Formula { d, speed, hot }
        }
        LawKind::BreaksByPlane => {
            let [friction, strength, flows, exponent] =
                rule.all(["friction", "strength", "flows", "exponent"]);
            BreakRule::Plane {
                friction,
                strength,
                flows,
                exponent,
            }
        }
        other => return Err(format!("{} does not say how it breaks", other.label())),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::builtin;
    use kangal_matdata::{LawNumber, SpecialLaw};

    const ROOM: f64 = 293.15;

    fn steel(kind: LawKind, energy: f64) -> Material {
        let mut m = builtin("Steel S355").expect("built in");
        let mut data = m.full_data();
        let mut rule = SpecialLaw::new(kind);
        for n in kind.numbers().iter().filter(|n| n.usual.is_none()) {
            rule.numbers.insert(n.key.to_owned(), LawNumber::One(0.5));
        }
        rule.numbers
            .insert("energy".to_owned(), LawNumber::One(energy));
        if kind == LawKind::BreaksByPoints {
            rule.curves
                .insert("pulled".to_owned(), vec![[0.0, 0.5], [1.0, 0.1]]);
        }
        data.breaking_by_state = Some(rule);
        m.data = Some(Box::new(data));
        m
    }

    #[test]
    fn every_rule_goes_around_a_metal() {
        let metal = || Behaviour::Plastic(Hardening::ideal(355.0));
        for kind in LawKind::BREAKING {
            let (own, said) = breaking(&steel(kind, 0.0), metal(), ROOM, false);
            assert_eq!(said, None, "{kind:?}");
            let Behaviour::Own(law) = own else {
                panic!("{kind:?}")
            };
            assert!(law.about().lets_go.is_some() && law.unusable().is_none());
        }
        // In steps only with an energy, and never when it does not yield.
        let of = |energy, own| breaking(&steel(LawKind::BreaksByPoints, energy), own, ROOM, true);
        assert!(of(0.0, metal()).1.is_some_and(|s| s.contains("energy")));
        assert!(matches!(of(30.0, metal()), (Behaviour::Own(_), None)));
        assert!(of(30.0, Behaviour::Elastic).1.is_some());
    }
}
