// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the bodies of a blow yield and break by their materials, and what the
//! result has to say of it (docs/design/impact-cases.md, "Yielding and breaking").

use super::{Moving, KILO};
use crate::analysis::Blow;
use crate::engines::behaviour::{at_speed, behaviour};
use crate::engines::breaking::breaking;
use crate::material::Material;
use kangal_analysis::structure::impact::{Ending, Failure, ImpactResult};
use kangal_analysis::structure::nonlinear::Behaviour;
use kangal_matdata::LawKind;
use std::borrow::Cow;

/// What may help a run whose numbers broke down.
const HELPS: &str = "The part may be too thin or too soft for this blow: make it thicker, take a \
                     stronger material, or give the plastic strain at which it breaks, so that \
                     what is crushed is taken out. Smaller elements help where they are coarse \
                     against the thickness";

/// What a body of one material does in a blow.
struct Answer<'a> {
    material: &'a str,
    /// It breaks at this plastic strain.
    breaks_at: Option<f64>,
    /// That is a value of the material, not the one typed for all.
    is_own: bool,
    yields: bool,
    /// It carries more when it is strained fast.
    faster: bool,
    /// Its curve says nothing beyond this plastic strain.
    curve_end: Option<f64>,
    /// Its law says itself when it breaks, or a pull tears it.
    lets_go: bool,
}

/// The answers of all bodies, in their order.
pub(super) struct Answers<'a>(Vec<Answer<'a>>);

/// The bodies at rest with their answers, and what is to be said before.
pub(super) fn answers<'a>(
    blow: &Blow,
    materials: &'a [Cow<Material>],
    kelvin: f64,
) -> (Vec<Moving>, Answers<'a>, Vec<String>) {
    let (mut moving, mut all, mut notes) = (Vec::new(), Vec::new(), Vec::new());
    for m in materials {
        let (behaviour, note) = behaviour(m, [blow.yields, true], kelvin);
        let (behaviour, speed) = at_speed(m, behaviour, kelvin);
        let own = m.full_data().breaking_strain_at(kelvin).ok();
        // What foam gathers is no strain that a metal breaks at.
        let law = m.full_data().special_law.as_ref().map(|l| l.law);
        let crushes = law.is_some_and(|l| l.crushes());
        let typed = (blow.breaks_at > 0.0 && !crushes).then_some(blow.breaks_at);
        let (yields, faster, curve_end) = match &behaviour {
            Behaviour::Plastic(curve) => (true, curve.faster.is_some(), curve.last_strain()),
            // A law of its own flows in its own way.
            Behaviour::Own(own) => {
                let by_speed = law == Some(LawKind::HeatedMetal);
                (true, by_speed || own.about().needs_time, None)
            }
            _ => (false, false, None),
        };
        // How it breaks by the state of stress says more than one strain.
        let (behaviour, ends) = breaking(m, behaviour, kelvin, false);
        let by_law = match &behaviour {
            Behaviour::Own(law) => law.about().lets_go.is_some(),
            _ => false,
        };
        let above = |v: f64| (v > 0.0 && !crushes).then_some(v);
        let pull = above(blow.breaks_pull);
        let answer = Answer {
            material: &m.name,
            breaks_at: own.or(typed).filter(|_| !by_law),
            is_own: own.is_some(),
            yields,
            faster,
            curve_end,
            lets_go: by_law || pull.is_some(),
        };
        let never = answer.breaks_at.filter(|_| !yields).map(|_| {
            format!(
                "{} does not yield here, so it never reaches the strain it breaks at: whether it \
                 breaks is not told",
                m.name
            )
        });
        // Two bodies of one material say it once.
        for said in note.into_iter().chain(speed).chain(ends).chain(never) {
            if !notes.contains(&said) {
                notes.push(said);
            }
        }
        moving.push(Moving {
            behaviour,
            failure: Failure {
                plastic_strain: answer.breaks_at,
                pull,
                step: (blow.breaks_step > 0.0).then_some(blow.breaks_step),
            },
            ..Moving::default()
        });
        all.push(answer);
    }
    let answers = Answers(all);
    notes.extend(answers.one_for_all(blow.breaks_at));
    (moving, answers, notes)
}

/// `names`, each once, with commas.
fn listed<'a>(names: impl Iterator<Item = &'a str>) -> (usize, String) {
    let mut out: Vec<&str> = Vec::new();
    for name in names {
        if !out.contains(&name) {
            out.push(name);
        }
    }
    (out.len(), out.join(", "))
}

impl Answers<'_> {
    /// Can something break?
    pub(super) fn break_anywhere(&self) -> bool {
        (self.0.iter()).any(|a| a.lets_go || (a.yields && a.breaks_at.is_some()))
    }

    /// One typed strain for several materials.
    fn one_for_all(&self, typed: f64) -> Option<String> {
        let by_it = |a: &&Answer| a.yields && a.breaks_at.is_some() && !a.is_own;
        let (count, names) = listed(self.0.iter().filter(by_it).map(|a| a.material));
        (count > 1).then(|| {
            format!(
                "{names} all break at the one strain typed, {:.1} %: what is tougher than that \
                 breaks too soon here, what is more brittle too late. Give each material its \
                 breaking strain",
                100.0 * typed
            )
        })
    }

    /// What is off in what came out, and which way.
    pub(super) fn remarks(&self, r: &ImpactResult) -> Vec<String> {
        let mut out = Vec::new();
        let flowed = |b: usize| (r.history.last()).is_some_and(|h| h.plastic[b] > 0.0);
        let slow = (self.0.iter().enumerate()).filter(|(b, a)| !a.faster && flowed(*b));
        let (count, names) = listed(slow.map(|(_, a)| a.material));
        if count > 0 {
            out.push(format!(
                "The yield stress of {names} does not rise with the speed of strain here. \
                 Materials that are strained fast carry more, so the lasting strain is rather too \
                 large and the force too low; many plastics also break at a smaller strain then. \
                 Strength at speed in the material (Plasticity and rubber) counts it"
            ));
        }
        for (a, range) in self.0.iter().zip(&r.bodies) {
            let Some((end, breaks)) = a.curve_end.zip(a.breaks_at) else {
                continue;
            };
            let strain = |s: &kangal_analysis::structure::impact::ImpactStep| {
                let own = s.plastic_strain.get(range.nodes.clone());
                own.into_iter()
                    .flatten()
                    .copied()
                    .fold(0.0, kangal_field::larger)
            };
            let most = r.steps.iter().map(strain).fold(0.0, kangal_field::larger);
            let broke = r.history.last().is_some_and(|h| h.broken > 0.0);
            if breaks <= end || !(most > end || broke) {
                continue;
            }
            let said = format!(
                "The stress-strain curve of {} ends at a plastic strain of {:.1} %. From there to \
                 the {:.1} % at which it breaks its last stress was held: it really carries more, \
                 so the force and the energy it takes are rather too low",
                a.material,
                100.0 * end,
                100.0 * breaks
            );
            if !out.contains(&said) {
                out.push(said);
            }
        }
        out
    }

    /// Why the run ended early, when it did.
    pub(super) fn ended(&self, r: &ImpactResult) -> Option<String> {
        match &r.ending {
            Ending::Complete | Ending::Left | Ending::Stopped => None,
            Ending::Crushed(p) => Some(format!(
                "This run is not usable, and nothing is judged by it: at {:.3} ms an element at \
                 ({:.1}, {:.1}, {:.1}) was pressed to nothing. {HELPS}",
                KILO * r.history.last().map_or(0.0, |h| h.time),
                p.at[0],
                p.at[1],
                p.at[2]
            )),
            Ending::Unstable => Some(format!(
                "This run is not usable, and nothing is judged by it: its motion grew without \
                 bound. {HELPS}"
            )),
            Ending::NoAnswer { at, fault } => Some(format!(
                "It ends at {:.3} ms, at ({:.1}, {:.1}, {:.1}): {fault}",
                r.steps.last().map_or(0.0, |s| KILO * s.time),
                at.at[0],
                at.at[1],
                at.at[2]
            )),
            Ending::BeyondCurve { at, last } => {
                let name = self.0.get(at.body).map_or("the material", |a| a.material);
                let time = r.steps.last().map_or(0.0, |s| KILO * s.time);
                Some(format!(
                    "It ends at {time:.3} ms: at ({:.1}, {:.1}, {:.1}) the plastic strain passed \
                     {:.1} %, where the stress-strain curve of {name} ends, and nothing is known \
                     of what follows. Give the curve further points, let its last stress hold \
                     beyond the end, or give the strain at which it breaks",
                    at.at[0],
                    at.at[1],
                    at.at[2],
                    100.0 * last
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::builtin;

    const ROOM: f64 = 293.15;

    fn named(name: &str) -> Material {
        builtin(name).expect("built in")
    }

    #[test]
    fn a_material_breaks_at_its_own_strain_before_the_typed_one() {
        let tough = named("Steel S355");
        let mut brittle = named("Steel S235");
        let mut data = brittle.full_data();
        let slot = kangal_matdata::Slot::BreakingStrain;
        let value = kangal_matdata::Value::constant(8.0, slot.usual_unit());
        data.set_slot(slot, Some(value)).unwrap();
        brittle.data = Some(Box::new(data));
        let both = [Cow::Borrowed(&tough), Cow::Borrowed(&brittle)];
        let of = |breaks_at| {
            let blow = Blow {
                breaks_at,
                ..Blow::USUAL
            };
            let (moving, answers, notes) = answers(&blow, &both, ROOM);
            let strains: Vec<_> = moving.iter().map(|m| m.failure.plastic_strain).collect();
            (strains, answers.break_anywhere(), notes)
        };
        assert_eq!(of(0.0), (vec![None, Some(0.08)], true, Vec::new()));
        // Only one of them goes by the typed one.
        assert_eq!(of(0.3).0, [Some(0.3), Some(0.08)]);
        assert!(of(0.3).2.is_empty());
    }

    #[test]
    fn one_strain_for_two_materials_is_said() {
        let both = [named("Steel S355"), named("Steel S235")];
        let both = both.each_ref().map(Cow::Borrowed);
        let blow = |breaks_at, yields| Blow {
            breaks_at,
            yields,
            ..Blow::USUAL
        };
        let (_, _, notes) = answers(&blow(0.2, true), &both, ROOM);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("S355") && notes[0].contains("S235"));
        let alike = [both[0].clone(), both[0].clone()];
        assert!(answers(&blow(0.2, true), &alike, ROOM).2.is_empty());
        // What cannot yield cannot break.
        let (_, stiff, notes) = answers(&blow(0.2, false), &alike, ROOM);
        assert!(!stiff.break_anywhere() && notes.len() == 1, "{notes:?}");
    }
}
