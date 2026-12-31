// SPDX-License-Identifier: AGPL-3.0-or-later
//! The studies of electromagnetic waves in the window (docs/design/waves.md):
//! what the document says as a case of `kangal_analysis::waves`, and its result
//! back. What they ask for and give is in `kangal-model/src/analysis/forms/waves/`.

mod antenna;
mod body;
mod cables;
mod cables_words;
mod conductors;
mod faces;
mod icons;
mod nearby;
mod on_body;
mod outcome;
mod pattern;
mod ports;
mod pulse;
mod resonator;
mod words;

pub(super) use antenna::WINDOW as ANTENNA;
pub(super) use body::WINDOW as BODY;
pub(super) use cables_words::WINDOW as CABLES;
pub(super) use conductors::WINDOW as CONDUCTORS;
pub(super) use nearby::TEXT as NEARBY;
pub(super) use on_body::WINDOW as ON_BODY;
pub(super) use pattern::WINDOW as PATTERN;
pub(super) use ports::WINDOW as PORTS;
pub(super) use pulse::WINDOW as PULSE;
pub(super) use resonator::WINDOW as RESONATOR;
pub(super) use words::TEXT;

use super::room::{meshes, on_bodies};
use crate::analysis::{
    Load as Kept, Settings, StudyForm, WAVE_GAP, WAVE_MATERIAL, WAVE_PORT, WAVE_WALL,
};
use crate::engines::{BodyOf, Job};
use kangal_analysis::waves::{
    Conducts, Fill, Medium, Metal, PortKind, PortsAsked, Roughness, Seen, WallKind, WaveBody,
    WaveCase, WavePort, WaveWall,
};
use kangal_analysis::{AnalysisError, MeshSpec};
use kangal_matdata::{Material as Data, Property, PropertyError};
use kangal_waves::wave_number;
use std::collections::BTreeMap;

/// Hz in a GHz.
const GIGA: f64 = 1e9;
/// ohm mm in an ohm mm²/m.
const PER_METRE: f64 = 1e-3;
/// kg/mm³ in a kg/m³.
const PER_CUBIC: f64 = 1e-9;

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/waves/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/waves/mod.rs",
    "crates/kangal-analysis/src/waves/mod.rs",
    "crates/kangal-waves/src/lib.rs",
    "crates/kangal-volmesh/src/space/mod.rs",
];

/// The settings of the study, one of kind `form`.
fn asked(job: &Job, form: &StudyForm) -> Result<Settings, AnalysisError> {
    let own = job.study.kind.form().filter(|f| f.of.id == form.id);
    let own = own.ok_or(AnalysisError::BadInput("the settings of the waves"))?;
    Ok(own.settings)
}

/// A value of a material: `None` when nobody gave it; one that is not known
/// at this temperature is told.
fn given(
    name: &str,
    data: &Data,
    property: Property,
    value: Result<f64, PropertyError>,
) -> Result<Option<f64>, AnalysisError> {
    match (data.has(property), value) {
        (false, _) => Ok(None),
        (true, Ok(v)) => Ok(Some(v)),
        (true, Err(e)) => Err(AnalysisError::Condition(format!("{name}: {e}"))),
    }
}

/// What to know of a metal that does not say how it answers a magnetic field.
fn without_permeability(name: &str, data: &Data) -> Option<String> {
    (!data.has(Property::Permeability)).then(|| {
        format!(
            "{name} has no permeability: it is taken as 1. Iron and steel have a far larger one, \
             which raises their losses and inductance: type it in the material"
        )
    })
}

/// What a body is for a wave, by its material at `kelvin`, and what is taken
/// for granted of it.
fn fill(name: &str, data: &Data, kelvin: f64) -> Result<(Fill, Option<String>), AnalysisError> {
    let of = |p, v| given(name, data, p, v);
    let resistivity = of(Property::Resistivity, data.resistivity_at(kelvin))?;
    let permeability = of(Property::Permeability, data.permeability_at(kelvin))?.unwrap_or(1.0);
    if data.conducts_at(kelvin) {
        return Ok(match resistivity {
            Some(resistivity) => {
                let note = without_permeability(name, data);
                let metal = Metal::Lossy {
                    of: Conducts {
                        resistivity,
                        permeability,
                    },
                    roughness: Roughness::Times(1.0),
                    coat: None,
                };
                (Fill::Metal(metal), note)
            }
            None => {
                let note = format!("{name} has no resistivity: it is taken as a perfect metal");
                (Fill::Metal(Metal::Perfect), Some(note))
            }
        });
    }
    let permittivity = data
        .permittivity_at(kelvin)
        .map_err(|e| AnalysisError::Condition(format!("{name}: {e}")))?;
    let lost = of(Property::LossTangent, data.loss_tangent_at(kelvin))?;
    let note = (lost.is_none() && permittivity > 1.01)
        .then(|| format!("{name} has no loss tangent: it is taken to lose nothing"));
    let medium = Medium {
        permeability,
        resistivity,
        ..Medium::insulator(permittivity, lost.unwrap_or(0.0))
    };
    Ok((Fill::Wave(medium), note))
}

/// What a load makes of its faces as a port; `None` for one of another kind.
fn port(load: &Kept) -> Option<PortKind> {
    let Kept::Form(f) = load else { return None };
    let s = &f.settings;
    match f.of.id {
        id if id == WAVE_PORT.id => Some(PortKind::Guide {
            modes: s.count("modes"),
            refer: (s.chosen("refer") == "given").then(|| s.get("resistance")),
        }),
        id if id == WAVE_GAP.id => Some(PortKind::Gap {
            resistance: s.get("resistance"),
        }),
        _ => None,
    }
}

/// What is around the bodies, and the frequencies they are looked at.
struct Around {
    permittivity: f64,
    /// The resistivity of the metal around everything, ohm mm²/m; 0: perfect.
    outside: f64,
    /// Hz.
    range: [f64; 2],
}

impl Around {
    fn of_ports(s: &Settings, outside: f64, asked: &PortsAsked) -> Around {
        Around {
            permittivity: s.get("permittivity"),
            outside,
            range: [asked.from.min(asked.shown), asked.to.max(asked.shown)],
        }
    }
}

/// From this loss tangent on, and over a wider range than this, values that
/// stay the same cannot be true: the permittivity of what loses falls.
const LOSES: f64 = 0.002;
const WIDE: f64 = 2.0;

/// Says so when the values of `medium` cannot be the same over all of
/// `range`.
fn too_wide(name: &str, medium: &Medium, range: [f64; 2]) -> Option<String> {
    let loses = medium.loss_tangent > LOSES && medium.spread.is_none();
    (loses && range[1] > WIDE * range[0]).then(|| {
        format!(
            "{name} has the same permittivity and loss tangent over the whole range of \
             frequencies, which no material has: a Wave Material lets them follow it"
        )
    })
}

/// The case the document describes, and what it takes for granted.
fn case<'a>(
    job: &Job,
    bodies: &'a [BodyOf],
    around: &Around,
) -> Result<(WaveCase<'a>, Vec<String>), AnalysisError> {
    let kelvin = job.kelvin();
    let mut notes = Vec::new();
    let mut made = |(b, mesh): (&'a BodyOf, MeshSpec)| {
        let none = || AnalysisError::Condition(format!("{} has no material", b.name));
        let material = b.material.as_ref().ok_or_else(none)?;
        let (fill, note) = fill(b.name, &material.full_data(), kelvin)?;
        notes.extend(note);
        Ok(WaveBody {
            name: b.name.to_owned(),
            solid: &b.solid.solid,
            mesh,
            fill,
            density: material.usable_density().map(|d| PER_CUBIC * d),
        })
    };
    let all = bodies.iter().zip(meshes(job, bodies));
    let own = all
        .map(&mut made)
        .collect::<Result<Vec<_>, AnalysisError>>()?;
    let mut out = WaveCase {
        bodies: own,
        around: Medium::insulator(around.permittivity, 0.0),
        outside: match around.outside > 0.0 {
            true => Metal::smooth(PER_METRE * around.outside),
            false => Metal::Perfect,
        },
        walls: Vec::new(),
        ports: Vec::new(),
        second_order: job.parabolic(),
    };
    for l in &job.study.loads {
        let on = || on_bodies(job, bodies, &job.a.with_groups(&l.supports, &l.groups));
        if let Some(kind) = port(&l.what) {
            out.ports.push(WavePort {
                name: l.name.clone(),
                on: on(),
                kind,
            });
        }
        match &l.what {
            Kept::Form(f) if f.of.id == WAVE_WALL.id => {
                let (kind, apart) = faces::wall(&f.settings)?;
                if let WallKind::Sheet(sheet) = kind {
                    if !sheet.is_thin(wave_number(around.range[1])) {
                        notes.push(format!(
                            "{} is about as thick as the skin of its metal or thicker: what it \
                             takes in is right, what gets through it is not. Draw it as a body, or \
                             take a metal that loses power",
                            l.name
                        ));
                    }
                }
                out.walls.push(WaveWall {
                    on: on(),
                    kind,
                    apart,
                });
            }
            Kept::Form(f) if f.of.id == WAVE_MATERIAL.id => {
                let mut said: Vec<usize> = on().iter().map(|f| f.body).collect();
                said.sort_unstable();
                said.dedup();
                for i in said {
                    let body = &mut out.bodies[i];
                    let Fill::Wave(own) = body.fill else {
                        return Err(AnalysisError::Condition(format!(
                            "{} is on {}, which is metal: no wave gets into it",
                            l.name, body.name
                        )));
                    };
                    let highest = around.range[1];
                    let new = faces::material(&body.name, &f.settings, own, kelvin, highest)?;
                    body.fill = Fill::Wave(new);
                }
            }
            _ => {}
        }
    }
    for b in &out.bodies {
        if let Fill::Wave(medium) = &b.fill {
            notes.extend(too_wide(&b.name, medium, around.range));
        }
    }
    Ok((out, notes))
}

/// How each port is driven when all are at once. A port that says so while the
/// study drives them one after the other is refused: it would have no effect.
fn together(s: &Settings, loads: &[(&str, &Kept)]) -> Result<Vec<[f64; 2]>, AnalysisError> {
    let own = loads.iter().filter_map(|(name, load)| match load {
        Kept::Form(f) if port(load).is_some() => {
            Some((name, [f.settings.get("share"), f.settings.get("ahead")]))
        }
        _ => None,
    });
    let own: Vec<_> = own.collect();
    if s.chosen("driven") == "together" {
        return Ok(own.into_iter().map(|(_, drive)| drive).collect());
    }
    match own.iter().find(|(_, drive)| *drive != [1.0, 0.0]) {
        Some((name, _)) => Err(AnalysisError::Condition(format!(
            "{name} has a part of the power or a phase, but the study drives its ports one after \
             the other: drive them together, or set these back to 1 and 0"
        ))),
        None => Ok(Vec::new()),
    }
}

/// From where the ports are seen and which are pairs.
fn seen(loads: &[(&str, &Kept)]) -> Result<Seen, AnalysisError> {
    let mut out = Seen::default();
    let mut pairs: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let ports = loads.iter().filter(|(_, l)| port(l).is_some());
    for (i, (_, load)) in ports.enumerate() {
        let Kept::Form(f) = load else { continue };
        let is_guide = f.of.id == WAVE_PORT.id;
        out.moved.push(if is_guide {
            f.settings.get("moved")
        } else {
            0.0
        });
        let number = f.settings.count("pair");
        if number > 0 {
            pairs.entry(number).or_default().push(i);
        }
    }
    for (number, own) in pairs {
        let Ok(two) = <[usize; 2]>::try_from(own.as_slice()) else {
            return Err(AnalysisError::Condition(format!(
                "pair {number} has {} ports: a pair is two of them",
                own.len()
            )));
        };
        out.pairs.push(two);
    }
    Ok(out)
}

fn ports_asked(job: &Job, s: &Settings) -> Result<PortsAsked, AnalysisError> {
    let loads = job.study.loads.iter().map(|l| (l.name.as_str(), &l.what));
    let loads: Vec<_> = loads.collect();
    Ok(PortsAsked {
        together: together(s, &loads)?,
        seen: seen(&loads)?,
        ..range_asked(s)?
    })
}

fn range_asked(s: &Settings) -> Result<PortsAsked, AnalysisError> {
    let [from, to, shown] = ["from", "to", "shown"].map(|id| GIGA * s.get(id));
    if to < from {
        let why = "the highest frequency is below the lowest";
        return Err(AnalysisError::Condition(why.into()));
    }
    Ok(PortsAsked {
        from,
        to,
        points: s.count("points"),
        accuracy: s.get("accuracy"),
        shown,
        power: s.get("power"),
        phase: s.get("phase"),
        together: Vec::new(),
        seen: Seen::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, WAVE_PORTS};
    use kangal_matdata::ROOM_TEMPERATURE;

    fn of(name: &str) -> (Fill, Option<String>) {
        let data = kangal_matdata::builtin::find(name).unwrap();
        fill(name, &data, ROOM_TEMPERATURE).unwrap()
    }

    #[test]
    fn materials_become_metals_and_fillings() {
        let (copper, note) = of("Copper Cu-ETP");
        assert!(matches!(copper, Fill::Metal(Metal::Lossy { .. })) && note.is_none());
        let (ptfe, note) = of("PTFE");
        let Fill::Wave(m) = ptfe else {
            panic!("an insulator");
        };
        assert_eq!((m.permittivity, m.loss_tangent), (2.05, 2.8e-4));
        assert!(note.is_none());
        // What is not known is said; of air it is nothing.
        assert!(of("PA6").1.unwrap().contains("loss tangent"));
        assert_eq!(of("Air").1, None);
    }

    #[test]
    fn loads_reach_the_engine_in_its_units() {
        let gap = Filled::usual(&WAVE_GAP).with("resistance", 75.0).unwrap();
        let wanted = PortKind::Gap { resistance: 75.0 };
        assert_eq!(port(&Kept::Form(gap)), Some(wanted));
        let guide = Filled::usual(&WAVE_PORT);
        let own = PortKind::Guide {
            modes: 1,
            refer: None,
        };
        assert_eq!(port(&Kept::Form(guide)), Some(own));
        let to_50 = guide.with("refer", 1.0).unwrap();
        assert!(matches!(
            port(&Kept::Form(to_50)),
            Some(PortKind::Guide { refer: Some(r), .. }) if r == 50.0
        ));
        assert_eq!(port(&Kept::Pressure(1.0)), None);
    }

    #[test]
    fn pairs_are_two_ports_with_one_number() {
        let of = |pair: f64, moved: f64| {
            let own = Filled::usual(&WAVE_PORT).with("pair", pair).unwrap();
            Kept::Form(own.with("moved", moved).unwrap())
        };
        let all = [of(2.0, 0.0), of(0.0, 3.0), of(2.0, 0.0)];
        let loads: Vec<(&str, &Kept)> = all.iter().map(|l| ("P", l)).collect();
        let found = seen(&loads).unwrap();
        assert_eq!(found.moved, [0.0, 3.0, 0.0]);
        assert_eq!(found.pairs, [[0, 2]]);
        assert!(seen(&loads[..2]).is_err());
    }

    #[test]
    fn values_that_cannot_hold_everywhere_are_told() {
        let board = Medium::insulator(4.3, 0.02);
        assert!(too_wide("Board", &board, [1e9, 1e10]).is_some());
        assert!(too_wide("Board", &board, [1e9, 1.5e9]).is_none());
        assert!(too_wide("Air", &Medium::EMPTY, [1e9, 1e10]).is_none());
    }

    #[test]
    fn a_range_turned_round_is_told() {
        let usual = Filled::usual(&WAVE_PORTS);
        assert_eq!(range_asked(&usual.settings).unwrap().shown, 2e9);
        let turned = usual.with("to", 0.5).unwrap();
        assert!(range_asked(&turned.settings).is_err());
    }

    #[test]
    fn ports_are_driven_as_they_say_or_not_at_all() {
        let alone = Filled::usual(&WAVE_PORTS);
        let both = alone.with("driven", 1.0).unwrap();
        let plain = Kept::Form(Filled::usual(&WAVE_GAP));
        let late = Filled::usual(&WAVE_GAP).with("ahead", -1.5).unwrap();
        let late = Kept::Form(late.with("share", 0.5).unwrap());
        let loads = [("A", &plain), ("B", &late)];
        let driven = together(&both.settings, &loads).unwrap();
        assert_eq!(driven, [[1.0, 0.0], [0.5, -1.5]]);
        assert!(together(&alone.settings, &loads).is_err());
        assert!(together(&alone.settings, &loads[..1]).unwrap().is_empty());
    }
}
