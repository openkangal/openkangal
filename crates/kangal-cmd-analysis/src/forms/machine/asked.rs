// SPDX-License-Identifier: AGPL-3.0-or-later
//! From the materials, the loads and the settings to the machine.

use super::super::magnetic::TESLA;
use super::super::room::on_bodies;
use crate::analysis::{Load, Settings, MACHINE};
use crate::engines::{BodyOf, Job};
use glam::DVec3;
use kangal_analysis::machine::{
    iron_of, Asked as Drawn, CopperOf, CutEdges, MachineBody, MachineCase, Magnetised, Range,
    Sheets, Slant, Stuff, Supply, Switches, WayOfMagnet, MU_0, PHASES,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::AnalysisError;
use kangal_kernel::surface::Surface;
use kangal_matdata::{Family, Material as Data, Property, PropertyError};
use std::f64::consts::SQRT_2;

/// Of a magnet that does not say it, over that of empty space.
const RECOIL: f64 = 1.05;
/// More than this is iron without a curve.
const SOFT: f64 = 5.0;
/// Rotor angles for each current of the whole range.
const RANGE_STEPS: usize = 18;

pub(super) struct Asked<'a> {
    pub case: MachineCase<'a>,
    pub is_delta: bool,
    /// The part of the stack that is iron.
    pub stacked: f64,
    /// The steel whose name gave the losses.
    pub by_name: Option<String>,
    /// The losses of the iron are wanted, but nothing says how large they are.
    pub is_without_loss: bool,
}

/// `M270-35A`: 2.70 W/kg at 1.5 T and 50 Hz, sheets of 0.35 mm (EN 10106). Other letters are
/// other kinds of sheet: the loss of S, P and N is one along the grain at 1.7 T, that of D and K
/// one that comes only when the sheets have been annealed.
fn by_grade(name: &str) -> Option<[f64; 2]> {
    name.split(|c: char| c.is_whitespace()).find_map(|word| {
        let (loss, sheet) = word.strip_prefix('M')?.split_once('-')?;
        let digits = sheet.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let kind = &sheet[digits.len()..];
        if !(kind.is_empty() || kind.starts_with('A')) {
            return None;
        }
        let number = |s: &str| -> Option<f64> {
            let digits = (2..=4).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| s.parse().ok()).flatten()
        };
        let (loss, sheet) = (number(loss)? / 100.0, number(digits)? / 100.0);
        ((0.5..=20.0).contains(&loss) && (0.05..=2.0).contains(&sheet)).then_some([loss, sheet])
    })
}

/// A value that is there; one that is not there at this temperature is told.
fn at(
    name: &str,
    data: &Data,
    of: Property,
    value: Result<f64, PropertyError>,
) -> Result<Option<f64>, AnalysisError> {
    match (data.has(of), value) {
        (false, _) => Ok(None),
        (true, Ok(v)) => Ok(Some(v)),
        (true, Err(e)) => Err(AnalysisError::Condition(format!("{name}: {e}"))),
    }
}

/// What a body is in a machine.
fn stuff(name: &str, data: &Data, kelvin: f64, stacked: f64) -> Result<Stuff, AnalysisError> {
    let refuse = |why: String| AnalysisError::Condition(format!("{name}: {why}"));
    let mu = at(
        name,
        data,
        Property::Permeability,
        data.permeability_at(kelvin),
    )?;
    let remanence = at(name, data, Property::Remanence, data.remanence_at(kelvin))?;
    if let Some(remanence) = remanence {
        return Ok(Stuff::Magnet {
            permeability: mu.unwrap_or(RECOIL),
            remanence,
        });
    }
    if data.has(Property::Magnetization) {
        let points = data
            .magnetization_at(kelvin)
            .map_err(|e| refuse(e.to_string()))?;
        return iron_of(&points, stacked);
    }
    match (data.family, mu) {
        (_, Some(mu)) if mu > SOFT => {
            // Straight up to 1.8 T, then full.
            let end = 1.8 * TESLA;
            iron_of(&[[end / (mu * MU_0), end]], stacked)
        }
        (Family::Metal, Some(permeability)) => Ok(Stuff::Conductor { permeability }),
        (Family::Metal, None) => Err(refuse(
            "its material has neither a B-H curve nor a relative permeability".into(),
        )),
        (_, mu) => Ok(Stuff::Other {
            permeability: mu.unwrap_or(1.0),
        }),
    }
}

/// The way of a magnet whose face `on` was picked.
fn way(name: &str, s: &Settings, b: &BodyOf, on: usize) -> Result<WayOfMagnet, AnalysisError> {
    let face = &b.solid.solid.faces[on];
    let refuse = |why: &str| Err(AnalysisError::Condition(format!("{name}: {why}")));
    let is_round = matches!(face.surface, Surface::Cylinder(_) | Surface::Cone(_));
    Ok(WayOfMagnet::Along(match s.chosen("way") {
        "x" => DVec3::X,
        "y" => DVec3::Y,
        "z" => DVec3::Z,
        "minus_x" => DVec3::NEG_X,
        "minus_y" => DVec3::NEG_Y,
        "minus_z" => DVec3::NEG_Z,
        chosen @ ("from_axis" | "to_axis") => {
            if !is_round {
                return refuse("this direction needs a round face");
            }
            return Ok(WayOfMagnet::Round {
                outwards: chosen == "from_axis",
            });
        }
        _ => match face.plane() {
            Some(p) => p.x.cross(p.y),
            None => return refuse("this direction needs a flat face"),
        },
    }))
}

/// What the materials say.
pub(in crate::forms) struct Read<'a> {
    pub bodies: Vec<MachineBody<'a>>,
    /// The steel whose name has the losses, with them.
    pub by_name: Option<(String, [f64; 2])>,
    /// Of the sheets: ohm mm and kg/m³.
    pub iron: Option<[f64; 2]>,
}

impl<'a> Read<'a> {
    pub fn of(all: &'a [BodyOf<'a>], kelvin: f64, stacked: f64) -> Result<Read<'a>, AnalysisError> {
        let mut bodies = Vec::new();
        let mut by_name = None;
        let mut iron: Option<[f64; 2]> = None;
        for b in all {
            let none = || AnalysisError::Condition(format!("{} has no material", b.name));
            let data = b.material.as_ref().ok_or_else(none)?.full_data();
            let stuff = stuff(b.name, &data, kelvin, stacked)?;
            let resistivity = at(
                b.name,
                &data,
                Property::Resistivity,
                data.resistivity_at(kelvin),
            )?;
            if matches!(stuff, Stuff::Iron(_)) {
                let density = b.material.as_ref().map_or(0.0, |m| m.density);
                let graded = by_grade(&data.name);
                // The first with a named loss speaks for the stack.
                if iron.is_none() || graded.is_some() && by_name.is_none() {
                    iron = resistivity.map(|r| [r, density]).or(iron);
                    if let Some(own) = graded {
                        by_name = Some((data.name.clone(), own));
                    }
                }
            }
            bodies.push(MachineBody {
                name: b.name.to_owned(),
                solid: &b.solid.solid,
                stuff,
                turns: None,
                magnet: None,
                resistivity,
                coercivity: at(
                    b.name,
                    &data,
                    Property::Coercivity,
                    data.coercivity_at(kelvin),
                )?,
            });
        }
        Ok(Read {
            bodies,
            by_name,
            iron,
        })
    }

    /// The sheets as the settings or the name of the steel have them; `None`:
    /// not wanted, or not known.
    pub fn sheets(&self, s: &Settings) -> Result<Option<Sheets>, AnalysisError> {
        let some = |id: &str| Some(s.get(id)).filter(|v| *v > 0.0);
        let graded = self.by_name.as_ref().map(|(_, g)| *g);
        let loss = some("loss").or(graded.map(|g| g[0]));
        let sheet = some("sheet").or(graded.map(|g| g[1]));
        let cut = some("cut_loss");
        let sheets = match (s.is_on("iron_heat"), loss, sheet, self.iron) {
            (true, Some(at_50_hz), Some(thickness), Some([resistivity, density])) => Some(Sheets {
                at_50_hz,
                thickness,
                resistivity,
                density,
                filled: s.get("stacked"),
                cut: cut.map(|more| CutEdges {
                    more,
                    depth: s.get("cut_depth"),
                }),
            }),
            _ => None,
        };
        if let Some(own) = sheets.filter(|s| !s.fits()) {
            return Err(AnalysisError::Condition(format!(
                "sheets of {} mm lose more than {} W/kg at 1.5 T and 50 Hz by their currents \
                 alone: check the loss and the thickness",
                own.thickness, own.at_50_hz
            )));
        }
        Ok(sheets)
    }
}

/// The turns of the load Phase through each picked body.
pub(in crate::forms) fn turns_of(s: &Settings) -> [f64; PHASES] {
    let sign = if s.chosen("way") == "down" { -1.0 } else { 1.0 };
    let phase = match s.chosen("phase") {
        "b" => 1,
        "c" => 2,
        _ => 0,
    };
    let mut turns = [0.0; PHASES];
    turns[phase] = sign * s.get("turns");
    turns
}

/// The axis that was chosen; `None`: it is found.
pub(in crate::forms) fn axis_of(s: &Settings) -> Option<(DVec3, DVec3)> {
    match s.chosen("axis") {
        "x" => Some((DVec3::ZERO, DVec3::X)),
        "y" => Some((DVec3::ZERO, DVec3::Y)),
        "z" => Some((DVec3::ZERO, DVec3::Z)),
        _ => None,
    }
}

impl<'a> Asked<'a> {
    pub(super) fn of(
        job: &Job,
        all: &'a [BodyOf<'a>],
        s: &Settings,
    ) -> Result<Asked<'a>, AnalysisError> {
        let kelvin = job.kelvin();
        let some = |id: &str| Some(s.get(id)).filter(|v| *v > 0.0);
        let stacked = s.get("stacked");
        let Read {
            mut bodies,
            by_name,
            iron,
        } = Read::of(all, kelvin, stacked)?;
        for l in &job.study.loads {
            let Load::Form(f) = &l.what else { continue };
            let on = on_bodies(job, all, &job.a.with_groups(&l.supports, &l.groups));
            for BodyFace { body, face } in on {
                let own = &mut bodies[body];
                let two = |what: &str| {
                    AnalysisError::Condition(format!("{}: {} has {what} already", l.name, own.name))
                };
                if f.of.id == MACHINE.loads[0].id {
                    let turns = turns_of(&f.settings);
                    if own.turns.is_some_and(|t| t != turns) {
                        return Err(two("a phase"));
                    }
                    own.turns = Some(turns);
                } else if f.of.id == MACHINE.loads[1].id {
                    let given = way(&l.name, &f.settings, &all[body], face)?;
                    if own.magnet.is_some_and(|m| m != given) {
                        return Err(two("a direction"));
                    }
                    own.magnet = Some(given);
                    let typed = f.settings.get("remanence");
                    if typed > 0.0 {
                        let permeability = match own.stuff {
                            Stuff::Magnet { permeability, .. } => permeability,
                            _ => RECOIL,
                        };
                        own.stuff = Stuff::Magnet {
                            permeability,
                            remanence: TESLA * typed,
                        };
                    } else if !matches!(own.stuff, Stuff::Magnet { .. }) {
                        return Err(AnalysisError::Condition(format!(
                            "{}: the material of {} has no remanence: type one, or choose a magnet",
                            l.name, own.name
                        )));
                    }
                }
            }
        }
        let is_delta = s.chosen("joined") == "delta";
        let current = SQRT_2 * s.get("current");
        let wanted = s.is_on("iron_heat");
        let read = Read {
            bodies,
            by_name,
            iron,
        };
        let sheets = read.sheets(s)?;
        let Read {
            bodies, by_name, ..
        } = read;
        let axis = axis_of(s);
        let range = s.is_on("range").then(|| {
            let most = some("most_current").map_or(current, |i| SQRT_2 * i);
            Range {
                supply: Supply::of_steady(s.get("supply"), most, is_delta),
                fastest: some("fastest").unwrap_or(3.0 * s.get("speed")),
                steps: RANGE_STEPS,
            }
        });
        if let Some(r) = &range {
            if !(r.supply.current > 0.0 && r.fastest > 0.0) {
                return Err(AnalysisError::Condition(
                    "the whole range needs a largest current and a highest speed above 0".into(),
                ));
            }
        }
        let by_name = by_name.map(|n| n.0);
        Ok(Asked {
            is_without_loss: wanted && sheets.is_none(),
            by_name: by_name.filter(|_| some("loss").is_none() && sheets.is_some()),
            is_delta,
            stacked,
            case: MachineCase {
                bodies,
                axis,
                off_middle: s.get("off"),
                asked: Drawn {
                    pairs: s.count("pairs") as usize,
                    drawn: s.count("drawn") as usize,
                    magnetised: match s.chosen("magnets") {
                        "round" => Magnetised::Round,
                        "across" => Magnetised::Across,
                        "along" => Magnetised::Along,
                        _ => Magnetised::Parallel,
                    },
                    span: Some(s.count("span") as usize).filter(|n| *n > 0),
                    two_layers: s.chosen("layers") != "one",
                    in_slot: s.get("in_slot"),
                    size: some("size"),
                    off: 0.0,
                    whole: false,
                },
                long: some("long"),
                copper: CopperOf {
                    filled: s.get("filled"),
                    around_end: some("end"),
                    paths: s.count("paths") as usize,
                },
                sheets,
                current,
                advance: s.get("advance"),
                speed: s.get("speed"),
                steps: s.count("steps") as usize,
                pictures: 12,
                range,
                slant: match s.get("slant") {
                    angle if angle == 0.0 => Slant::NONE,
                    angle => Slant {
                        angle,
                        slices: s.count("slices") as usize,
                    },
                },
                aside: s.get("aside"),
                switches: s.is_on("switched").then(|| Switches {
                    supply: s.get("supply"),
                    hertz: s.get("switching"),
                    is_delta,
                }),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_matdata::ROOM_TEMPERATURE;

    #[test]
    fn a_grade_names_its_loss_and_its_sheet() {
        assert_eq!(by_grade("Electrical steel M270-35A"), Some([2.7, 0.35]));
        assert_eq!(by_grade("M1000-100A"), Some([10.0, 1.0]));
        assert_eq!(by_grade("M1000-100D"), None);
        assert_eq!(by_grade("M140-30S"), None);
        assert_eq!(by_grade("M530-50A"), Some([5.3, 0.5]));
        for other in ["Steel S235", "Magnet NdFeB N42", "M8-8.8", "M-A"] {
            assert_eq!(by_grade(other), None, "{other}");
        }
    }

    #[test]
    fn materials_say_what_a_body_is() {
        let of = |name: &str| {
            let data = kangal_matdata::builtin::find(name).unwrap();
            stuff(name, &data, ROOM_TEMPERATURE, 0.97)
        };
        assert!(matches!(
            of("Electrical steel M270-35A"),
            Ok(Stuff::Iron(_))
        ));
        assert!(matches!(of("Copper Cu-ETP"), Ok(Stuff::Conductor { .. })));
        assert!(matches!(of("PTFE"), Ok(Stuff::Other { .. })));
        let Ok(Stuff::Magnet { remanence, .. }) = of("Magnet NdFeB N42") else {
            panic!("no magnet");
        };
        assert!(remanence > 1.2e-6 && remanence < 1.4e-6);
        assert!(of("Steel C45").is_err());
    }
}
