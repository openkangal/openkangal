// SPDX-License-Identifier: AGPL-3.0-or-later
//! The special law of a material as the law its body follows
//! (docs/design/special-laws.md): the numbers of `kangal-matdata` for the laws
//! of `kangal-laws`.

use crate::material::Material;
use kangal_analysis::structure::nonlinear::point::{OwnLaw, PointLaw, Turned};
use kangal_laws::{
    Alloy, ByDirection, CastIron, ConcreteStrength, Cracking, CurvesApart, Drifting, Flow, Foam,
    FoamAllRound, Friction, Heated, Holes, Middle, Moduli, Seal, Solder, Staged, ThirdStage,
};
use kangal_matdata::{LawKind, SpecialLawAt, TemperatureUnit};

/// What the law of `m` is made of.
struct Making<'a> {
    m: &'a Material,
    data: kangal_matdata::Material,
    kelvin: f64,
    law: SpecialLawAt,
}

/// The law of `m` at `kelvin` and what is to be said of it, or why there is
/// none.
pub(super) fn law(m: &Material, kelvin: f64) -> Result<(OwnLaw, Option<String>), String> {
    let data = m.full_data();
    let law = data.special_law_at(kelvin).map_err(|e| e.to_string())?;
    let making = Making {
        m,
        data,
        kelvin,
        law,
    };
    let own = making.made()?;
    Ok((own, making.said()))
}

impl Making<'_> {
    fn made(&self) -> Result<OwnLaw, String> {
        Ok(match self.law.law {
            LawKind::DriftingYield => OwnLaw::new(self.drifting()?),
            LawKind::YieldByDirection => self.turned(self.by_direction()?),
            LawKind::CreepInStages => OwnLaw::new(self.creep()?),
            LawKind::FlowBySpeed => OwnLaw::new(self.solder()?),
            LawKind::ReturningAlloy => OwnLaw::new(self.alloy()?),
            LawKind::SealSheet => self.turned(self.seal()),
            LawKind::CrushingFoam => OwnLaw::new(self.foam()?),
            LawKind::FoamAllRound => OwnLaw::new(FoamAllRound {
                young: self.young()?,
                filled: self.law.number("filled"),
                shape: self.law.all(["shape0", "shape1", "shape2"]),
                mean: self.law.all(["mean0", "mean1", "mean2"]),
            }),
            LawKind::CurvesByDirection => self.turned(self.apart()),
            LawKind::Ground => OwnLaw::new(self.ground()?),
            LawKind::Concrete => OwnLaw::new(self.concrete()?),
            LawKind::CastIron => OwnLaw::new(CastIron {
                moduli: self.moduli()?,
                pulled: Flow::Points(self.curve("pulled")),
                pressed: Flow::Points(self.curve("pressed")),
            }),
            // It is elastic until it breaks: `brittle.rs` tells its chance.
            LawKind::Glass => return Err("glass breaks without yielding".to_owned()),
            LawKind::HeatedMetal => OwnLaw::new(self.heated()?),
            LawKind::GrowingHoles => OwnLaw::new(Holes {
                moduli: self.moduli()?,
                flow: self.flow()?,
                surface: self.law.all(["q1", "q2", "q3"]),
                starts: self.law.number("starts"),
                born: self.law.all(["born", "born_at", "born_spread"]),
                joins: self.law.number("joins"),
                tears: self.law.number("tears"),
            }),
            // Not laws: `breaking.rs` puts them around one.
            LawKind::BreaksByPoints | LawKind::BreaksByFormula | LawKind::BreaksByPlane => {
                return Err("it says how a metal breaks, not how it yields".to_owned())
            }
        })
    }

    /// What a person has to know of the law.
    fn said(&self) -> Option<String> {
        let name = &self.m.name;
        match self.law.law {
            LawKind::CrushingFoam if self.law.curve("crush").is_none() => Some(format!(
                "The pressure at which {name} crushes is estimated from its density, for light \
                 foams only: a measured curve is better"
            )),
            LawKind::Ground => Some(format!(
                "{name} never yields under pressure from all sides alone: how soft clay settles \
                 is not told"
            )),
            _ => None,
        }
    }

    fn curve(&self, key: &str) -> Vec<[f64; 2]> {
        self.law.curve(key).map(<[_]>::to_vec).unwrap_or_default()
    }

    fn young(&self) -> Result<f64, String> {
        let own = self.data.isotropic_at(self.kelvin);
        own.map(|e| e.0).map_err(|e| e.to_string())
    }

    fn moduli(&self) -> Result<Moduli, String> {
        let (young, poisson) = (self.data.isotropic_at(self.kelvin)).map_err(|e| e.to_string())?;
        Ok(Moduli::new(young, poisson))
    }

    /// `law` in the axes of its material, when those are turned.
    fn turned(&self, law: impl PointLaw + 'static) -> OwnLaw {
        let turns = self.law.all(["turn_z", "turn_y", "turn_x"]);
        let law = OwnLaw::new(law);
        match turns.iter().all(|t| *t == 0.0) {
            true => law,
            false => OwnLaw::new(Turned::new(law, axes(turns.map(f64::to_radians)))),
        }
    }

    /// The yield stress over the plastic strain, of the curve of the material
    /// or of its yield strength.
    fn flow(&self) -> Result<Flow, String> {
        match self.data.hardening_at(self.kelvin) {
            Ok(curve) => Ok(Flow::Points(curve.points)),
            Err(_) if self.m.yield_strength > 0.0 => {
                Ok(Flow::Points(vec![[0.0, self.m.yield_strength]]))
            }
            Err(why) => Err(why.to_string()),
        }
    }

    fn drifting(&self) -> Result<Drifting, String> {
        let [first, gain, speed] = self.law.all(["first", "gain", "speed"]);
        let part = |[stiffness, forgets]: [f64; 2]| Middle { stiffness, forgets };
        Ok(Drifting {
            moduli: self.moduli()?,
            flow: Flow::Levelling { first, gain, speed },
            middles: [
                part(self.law.all(["stiffness1", "forgets1"])),
                part(self.law.all(["stiffness2", "forgets2"])),
                part(self.law.all(["stiffness3", "forgets3"])),
            ],
            longest: Drifting::LONGEST,
        })
    }

    fn by_direction(&self) -> Result<ByDirection, String> {
        let narrows = self.law.all(["narrows_x", "narrows_45", "narrows_y"]);
        let ratios = match narrows.iter().all(|r| *r > 0.0) {
            true => ByDirection::ratios_of_sheet(narrows),
            false => self.law.all([
                "ratio_x", "ratio_y", "ratio_z", "ratio_yz", "ratio_xz", "ratio_xy",
            ]),
        };
        Ok(ByDirection {
            moduli: self.moduli()?,
            flow: self.flow()?,
            ratios,
        })
    }

    fn heated(&self) -> Result<Heated, String> {
        let ends = self.law.all(["room", "melts"]);
        let [room, melts] = ends.map(|c| TemperatureUnit::Celsius.to_kelvin(c));
        let holds = self.data.volumetric_heat_capacity_at(self.kelvin);
        Ok(Heated {
            moduli: self.moduli()?,
            first: self.law.number("first"),
            gain: self.law.number("gain"),
            exponent: self.law.number("exponent"),
            by_speed: self.law.number("by_speed"),
            speed: self.law.number("speed"),
            softens: self.law.number("softens"),
            room,
            melts,
            starts: self.kelvin,
            share: self.law.number("share"),
            holds: holds.map_err(|e| e.to_string())?,
        })
    }

    fn creep(&self) -> Result<Staged, String> {
        let [life, exponent] = self.law.all(["life", "life_exponent"]);
        let from = TemperatureUnit::Celsius.to_kelvin(self.law.number("celsius"));
        // Given in kJ/mol.
        let activation = 1e3 * self.law.number("activation");
        Ok(Staged {
            moduli: self.moduli()?,
            reference: self.law.number("reference"),
            first: self.law.all(["first", "first_exponent"]),
            settles: self.law.all(["settles", "settles_exponent"]),
            even: self.law.all(["even", "even_exponent"]),
            third: (life > 0.0).then_some(ThirdStage { life, exponent }),
            speed: Staged::speed_at(activation, from, self.kelvin),
            uneven: Staged::UNEVEN,
        })
    }

    fn solder(&self) -> Result<Solder, String> {
        let [factor, energy] = self.law.all(["factor", "energy"]);
        Ok(Solder {
            moduli: self.moduli()?,
            fluidity: Solder::fluidity(factor, energy, self.kelvin),
            multiplier: self.law.number("multiplier"),
            sensitivity: self.law.number("sensitivity"),
            ends_at: self.law.number("ends_at"),
            end_exponent: self.law.number("end_exponent"),
            hardening: self.law.number("hardening"),
            hardening_exponent: self.law.number("hardening_exponent"),
            starts_at: self.law.number("starts_at"),
            longest: Solder::LONGEST,
        })
    }

    fn alloy(&self) -> Result<Alloy, String> {
        let [largest, by_kelvin] = self.law.all(["largest", "by_kelvin"]);
        let changes = ["second_begins", "second_ends", "first_begins", "first_ends"];
        let changes = (self.law.all(changes)).map(|c| TemperatureUnit::Celsius.to_kelvin(c));
        Ok(Alloy::at(
            self.moduli()?,
            largest,
            by_kelvin,
            changes,
            self.kelvin,
        ))
    }

    fn foam(&self) -> Result<Foam, String> {
        let crush = match self.law.curve("crush") {
            Some(points) => points.to_vec(),
            None => self.estimated()?,
        };
        let first = crush.first().map_or(0.0, |p| p[1]);
        let pull = self.law.number("pull");
        Ok(Foam {
            young: self.young()?,
            crush,
            pull: if pull > 0.0 { pull } else { 0.5 * first },
            returns: self.law.number("returns"),
            faster: self.curve("faster"),
        })
    }

    /// The curve of a foam by its density and its solid.
    fn estimated(&self) -> Result<Vec<[f64; 2]>, String> {
        let filled = self.law.number("filled");
        if !(filled > 0.0 && filled < 0.3) {
            return Err(
                "it has no curve of a pressed block, and without one its filled share has to be \
                 given, below 0.3"
                    .to_owned(),
            );
        }
        let solid = (self.law).all(["solid_yields", "solid_young", "solid_bends"]);
        let pressure = match solid {
            [yields, 0.0, 0.0] if yields > 0.0 => Foam::of_yielding(yields, filled),
            [0.0, young, 0.0] if young > 0.0 => Foam::of_bending(young, filled),
            [0.0, 0.0, bends] if bends > 0.0 => Foam::of_breaking(bends, filled),
            _ => {
                return Err(
                    "exactly one value of its solid has to be given: its yield stress, \
                            its stiffness or its bending strength"
                        .to_owned(),
                )
            }
        };
        Ok(vec![[0.0, pressure], [Foam::full_at(filled), pressure]])
    }

    fn apart(&self) -> CurvesApart {
        let [young, poisson] = self.law.all(["solid_young", "solid_poisson"]);
        let pushed = ["push_x", "push_y", "push_z"].map(|k| self.curve(k));
        let pulls = ["pull_x", "pull_y", "pull_z"];
        let pulled = std::array::from_fn(|k| match self.law.curve(pulls[k]) {
            Some(own) => own.to_vec(),
            None => pushed[k].clone(),
        });
        CurvesApart {
            stiffness: self.law.all([
                "stiff_x", "stiff_y", "stiff_z", "stiff_yz", "stiff_xz", "stiff_xy",
            ]),
            pushed,
            pulled,
            sheared: ["shear_yz", "shear_xz", "shear_xy"].map(|k| self.curve(k)),
            full_at: self.law.number("full_at"),
            solid: Moduli::new(young, poisson),
            solid_yields: self.law.number("solid_yields"),
        }
    }

    fn ground(&self) -> Result<Friction, String> {
        let angles = self.law.all(["friction", "opening"]);
        let [cohesion, edge] = self.law.all(["cohesion", "edge"]);
        let [hardens, pull] = self.law.all(["hardens", "pull"]);
        if angles.iter().any(|a| *a >= 90.0) || edge > 1.0 {
            return Err("its angles lie below 90\u{b0}, and which strength between 0 and 1".into());
        }
        let own = Friction::of_angles(self.moduli()?, angles.map(f64::to_radians), cohesion, edge);
        Ok(Friction {
            hardens,
            pull: if pull > 0.0 { pull } else { own.pull },
            ..own
        })
    }

    fn concrete(&self) -> Result<Cracking, String> {
        let [pull, energy, push] = self.law.all(["pull", "energy", "push"]);
        let moduli = self.moduli()?;
        let pressed = match strength(&self.law) {
            Some(own) if own.is_usable() => {
                let sin = self.law.number("opening").to_radians().sin();
                let opens = 6.0 * sin / (3.0 - sin);
                Some(Friction::of_strengths(moduli, push, own.both, opens))
            }
            Some(_) => {
                return Err(
                    "it has to bear more pressed than pulled, and more pressed two ways \
                            than one"
                        .to_owned(),
                )
            }
            None => None,
        };
        Ok(Cracking {
            moduli,
            pull,
            energy,
            pressed,
        })
    }

    fn seal(&self) -> Seal {
        let curve = |key: &str| self.law.curve(key).map(<[_]>::to_vec);
        let mut back: Vec<Vec<[f64; 2]>> = (["back1", "back2", "back3"].iter())
            .filter_map(|k| curve(k))
            .collect();
        let end = |b: &Vec<[f64; 2]>| b.last().map_or(0.0, |p| p[0]);
        back.sort_by(|a, b| end(a).total_cmp(&end(b)));
        Seal {
            up: curve("up").unwrap_or_default(),
            back,
            shear: self.law.number("shear"),
        }
    }
}

/// The strengths of concrete; `None`: its strength pressed is not given.
pub(crate) fn strength(law: &SpecialLawAt) -> Option<ConcreteStrength> {
    let [push, pull, both] = law.all(["push", "pull", "both"]);
    (push > 0.0).then(|| ConcreteStrength {
        push,
        pull,
        both: match both > 0.0 {
            true => both,
            false => ConcreteStrength::BOTH * push,
        },
    })
}

/// The axes of a material turned about z, then about its new y, then about its
/// new x, by these angles in radians; each axis as seen from the part.
fn axes([z, y, x]: [f64; 3]) -> [[f64; 3]; 3] {
    let ((sz, cz), (sy, cy), (sx, cx)) = (z.sin_cos(), y.sin_cos(), x.sin_cos());
    [
        [cz * cy, sz * cy, -sy],
        [cz * sy * sx - sz * cx, sz * sy * sx + cz * cx, cy * sx],
        [cz * sy * cx + sz * sx, sz * sy * cx - cz * sx, cy * cx],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::builtin;
    use kangal_matdata::{LawNumber, SpecialLaw};
    use std::collections::BTreeMap;

    const ROOM: f64 = 293.15;

    fn with(kind: LawKind, numbers: &[(&str, f64)]) -> Material {
        let mut m = builtin("Steel S355").expect("built in");
        let mut data = m.full_data();
        let numbers = numbers
            .iter()
            .map(|(k, v)| (k.to_string(), LawNumber::One(*v)));
        data.special_law = Some(SpecialLaw {
            numbers: numbers.collect::<BTreeMap<_, _>>(),
            ..SpecialLaw::new(kind)
        });
        m.data = Some(Box::new(data));
        m
    }

    #[test]
    fn axes_turn_one_after_the_other() {
        let quarter = std::f64::consts::FRAC_PI_2;
        let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-12);
        let [x, y, z] = axes([quarter, 0.0, 0.0]);
        assert!(near(x, [0.0, 1.0, 0.0]) && near(y, [-1.0, 0.0, 0.0]) && near(z, [0.0, 0.0, 1.0]));
        // About the new x, which is y of the part.
        let [x, y, z] = axes([quarter, 0.0, quarter]);
        assert!(near(x, [0.0, 1.0, 0.0]) && near(y, [0.0, 0.0, 1.0]) && near(z, [1.0, 0.0, 0.0]));
    }

    /// Every law is made from its numbers, and nothing it names is unknown.
    #[test]
    fn every_kind_is_made_from_its_numbers() {
        for kind in LawKind::ALL.into_iter().filter(|k| *k != LawKind::Glass) {
            let typed: Vec<(&str, f64)> = kind
                .numbers()
                .iter()
                .filter(|n| n.usual.is_none())
                .map(|n| (n.key, 1.0))
                .collect();
            let mut m = with(kind, &typed);
            let mut data = m.full_data();
            if let Some(law) = &mut data.special_law {
                for c in kind.curves() {
                    let first = if kind == LawKind::SealSheet { 0.0 } else { 1.0 };
                    let points = vec![[0.0, first], [0.2, 5.0]];
                    law.curves.insert(c.key.to_owned(), points);
                }
            }
            m.data = Some(Box::new(data));
            let own = law(&m, ROOM);
            assert!(own.is_ok(), "{kind:?}: {own:?}");
            // A number that is missing is named.
            if let Some(first) = kind.numbers().iter().find(|n| n.usual.is_none()) {
                let why = law(&with(kind, &[]), ROOM).expect_err("nothing given");
                assert!(why.contains(first.label), "{why}");
            }
        }
    }
}
