// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cooling Item and Part by Resistances (docs/design/cooling-items.md): what
//! the document says goes into `kangal-cooling`, what comes out acts on the
//! faces as a film, and the state found is held against what the item can do.

use super::boiling_walls::warmest_at;
use super::heat_loads::{refused, Acting, Site, MILLI, PER_AREA};
use super::Job;
use crate::analysis::{Filled, Item, Load, LoadForm, Settings, COOLING_ITEM, PART_BY_RESISTANCES};
use crate::analysis_sensors::ZERO_CELSIUS;
use kangal_analysis::heat::{
    air_above_sea, Coefficient, Curve, FaceAction, HeatCondition, HeatStructure,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::thin::mixed::area_of;
use kangal_analysis::{AnalysisError, Meshed};
use kangal_cooling::{Air, Fan, Fins, Foot, Link, Part, Peltier};
use std::ops::Range;

/// The air curves of fans are measured in, kg/m³.
const MEASURED_IN: f64 = 1.2;
/// mm to m.
const M: f64 = 1e-3;
/// How far over the air a foot in still air is followed, K, in so many steps.
const RISES: [f64; 2] = [0.5, 500.0];
const STEPS: usize = 60;
/// A foot this much larger than the faces is worth a word.
const LARGER: f64 = 1.25;

/// One of them on its faces.
pub(super) struct Placed {
    name: String,
    /// Its numbers among the conditions of the structure.
    pub conditions: Range<usize>,
    faces: Vec<BodyFace>,
    what: What,
}

enum What {
    /// A film that stays, against the air or what stands for it.
    Sink(Link),
    /// In still air the film follows the temperature, W/(m²·K); `area`, m².
    Still { film: Curve, area: f64, around: f64 },
    Pipe {
        link: Link,
        /// W.
        most: f64,
    },
    Cooler {
        module: Peltier,
        amps: f64,
        most_amps: f64,
        beyond: f64,
        around: f64,
        link: Link,
    },
    Part {
        part: Part,
        /// K.
        limit: Option<f64>,
    },
}

/// Puts `l` on `structure`; false when it is another load.
pub(super) fn act(
    job: &Job,
    site: &Site,
    l: &Item<Load>,
    faces: &[BodyFace],
    structure: &mut HeatStructure,
    out: &mut Acting,
) -> Result<bool, AnalysisError> {
    let Load::Form(form) = l.what else {
        return Ok(false);
    };
    let is_item = form.of.id == COOLING_ITEM.id;
    if !is_item && form.of.id != PART_BY_RESISTANCES.id {
        return Ok(false);
    }
    if faces.is_empty() {
        return refused(&l.name, "it stands on faces and has none");
    }
    let area = area(site, faces)? * M * M;
    let over_time = job.study.kind.about().over_time;
    let what = match is_item {
        true => item(l, &form, area, &mut out.notes)?,
        false => component(&l.name, &form.settings)?,
    };
    if over_time {
        out.notes.extend(untold(&l.name, &what));
    }
    let film = |link: &Link| FaceAction::Convection {
        film: Coefficient::OverTime((PER_AREA * link.conducts / area).into()),
        around: link.around.into(),
    };
    let actions = match &what {
        What::Sink(link) | What::Pipe { link, .. } | What::Cooler { link, .. } => vec![film(link)],
        What::Still { film, around, .. } => match film.scaled(PER_AREA) {
            Some(curve) => vec![FaceAction::Convection {
                film: Coefficient::OverTemperature(curve),
                around: (*around).into(),
            }],
            None => return refused(&l.name, "its film cannot be used"),
        },
        What::Part { part, .. } => match part.link() {
            // What the air takes, and what a face as cold as the air would
            // get: so its heat stands among the heats of the study.
            Some(link) => {
                let down = link.conducts * (link.around - part.around);
                let air = Link {
                    around: part.around,
                    ..link
                };
                vec![film(&air), FaceAction::Flow((MILLI * down).into())]
            }
            None => vec![FaceAction::Flow((MILLI * part.power).into())],
        },
    };
    out.items.push(Placed {
        name: l.name.clone(),
        conditions: structure.conditions.len()..structure.conditions.len() + actions.len(),
        faces: faces.to_vec(),
        what,
    });
    for action in actions {
        out.conditions.push(l.id);
        structure.conditions.push(HeatCondition {
            name: l.name.clone(),
            faces: faces.to_vec(),
            action,
        });
    }
    Ok(true)
}

/// mm².
fn area(site: &Site, faces: &[BodyFace]) -> Result<f64, AnalysisError> {
    let mut out = 0.0;
    for (body, meshed) in site.meshed.iter().enumerate() {
        let own = faces.iter().filter(|f| f.body == body);
        let own: Vec<usize> = own.map(|f| f.face).collect();
        if !own.is_empty() {
            out += area_of(meshed, &own)?;
        }
    }
    Ok(out)
}

/// A number the data sheet has to give.
fn known(name: &str, s: &Settings, id: &str, what: &str) -> Result<f64, AnalysisError> {
    match s.get(id) {
        v if v > 0.0 => Ok(v),
        _ => refused(
            name,
            &format!("{what} is not known yet: type it from the data sheet or a test"),
        ),
    }
}

/// What a study over time cannot hold against its state.
fn untold(name: &str, what: &What) -> Option<String> {
    Some(match what {
        What::Sink(_) => format!("{name}: it stores no heat, so it follows at once"),
        What::Still { .. } => format!(
            "{name}: it stores no heat, so it follows at once, and its film is that of a state \
             that has settled"
        ),
        What::Pipe { most, .. } => format!(
            "{name}: whether it ever carries more than the {most:.1} W it can is told by a Steady \
             Heat study only"
        ),
        What::Cooler { .. } => {
            format!("{name}: it stores no heat; its hot side is told by a Steady Heat study only")
        }
        What::Part { .. } => format!(
            "{name}: it stores no heat, so it follows at once; how warm it gets inside is told by \
             a Steady Heat study only"
        ),
    })
}

fn item(
    l: &Item<Load>,
    form: &Filled<LoadForm>,
    area: f64,
    notes: &mut Vec<String>,
) -> Result<What, AnalysisError> {
    let (name, s) = (&l.name, &form.settings);
    let around = s.get("around");
    match s.chosen("kind") {
        "blown" => {
            let fins = fins(s);
            let own = blown(l, s, &fins, around, notes)?;
            let foot = foot(name, s, Some(&fins), area, notes)?;
            Ok(What::Sink(Link::through(behind(foot, own), around)))
        }
        "still" => {
            let fins = fins(s);
            let foot = foot(name, s, Some(&fins), area, notes)?;
            let film = still(name, s, &fins, foot, area)?;
            notes.push(format!(
                "{name}: its radiation is not counted and would cool more; often a third of all"
            ));
            Ok(What::Still { film, area, around })
        }
        "pipe" => {
            let own = known(name, s, "pipe", "the resistance of the pipe")?;
            let most = known(name, s, "pipe_most", "the most heat the pipe carries")?;
            let beyond = known(name, s, "beyond", "the resistance behind the pipe")?;
            Ok(What::Pipe {
                link: Link::through(own + beyond, around),
                most,
            })
        }
        "peltier" => cooler(name, s, around),
        _ => {
            let own = known(name, s, "resistance", "its resistance")?;
            let foot = foot(name, s, None, area, notes)?;
            Ok(What::Sink(Link::through(behind(foot, own), around)))
        }
    }
}

/// `own` K/W with the foot before it.
fn behind(foot: Option<Foot>, own: f64) -> f64 {
    own + foot.map_or(0.0, |f| f.resistance(own))
}

fn fins(s: &Settings) -> Fins {
    Fins {
        count: s.get("fins"),
        height: M * s.get("height"),
        thickness: M * s.get("thickness"),
        gap: M * s.get("gap"),
        length: M * s.get("length"),
        conductivity: s.get("conducts"),
    }
}

/// The plate the heat spreads in from faces of `area` m²; none: they are as
/// large as the foot.
fn foot(
    name: &str,
    s: &Settings,
    fins: Option<&Fins>,
    area: f64,
    notes: &mut Vec<String>,
) -> Result<Option<Foot>, AnalysisError> {
    let size = fins.map(|f| f.width() * f.length);
    if !s.is_on("spreads") {
        if let Some(size) = size.filter(|size| *size > LARGER * area) {
            notes.push(format!(
                "{name}: its foot is {:.1} times as large as its faces; let the heat spread in it, \
                 or the part is told too cold",
                size / area
            ));
        }
        return Ok(None);
    }
    let foot = Foot {
        source: area,
        area: size.unwrap_or_else(|| M * s.get("wide") * M * s.get("long")),
        thickness: M * s.get("foot"),
        conductivity: match fins {
            Some(f) => f.conductivity,
            None => s.get("foot_conducts"),
        },
    };
    match foot.is_known() {
        true => Ok(Some(foot)),
        false => refused(
            name,
            "how its foot spreads the heat is known for faces from a hundredth of the foot up to \
             all of it, and its faces are smaller or larger",
        ),
    }
}

fn air(kelvin: f64, metres: f64) -> Air {
    let f = air_above_sea(kelvin, metres);
    Air {
        density: f.density,
        viscosity: f.viscosity,
        conductivity: f.conductivity,
        capacity: f.heat_capacity,
    }
}

/// K/W of fins blown by a flow or a fan.
fn blown(
    l: &Item<Load>,
    s: &Settings,
    fins: &Fins,
    around: f64,
    notes: &mut Vec<String>,
) -> Result<f64, AnalysisError> {
    let name = &l.name;
    let air = air(around, s.get("above_sea"));
    let flow = match s.chosen("blown_by") {
        "fan" => {
            let points = l.rows.iter().map(|r| [1e-3 * r[0], r[1]]).collect();
            let Some(one) = Fan::new(points) else {
                return refused(
                    name,
                    "the curve of its fan needs two rows or more whose flow rises",
                );
            };
            let fan = one
                .at_speed(0.01 * s.get("turns"), air.density / MEASURED_IN)
                .several(s.get("beside"), s.get("behind"));
            let loss = |flow: f64| match flow > 0.0 {
                true => fins.blown(flow, &air).loss,
                false => 0.0,
            };
            let Some(flow) = fan.meets(loss) else {
                return refused(
                    name,
                    "the curve of its fan ends before it meets the loss of the fins: give more of \
                     the curve, down to no pressure",
                );
            };
            if fan.rises_at(flow) {
                notes.push(format!(
                    "Warning: {name}: the fan works where its pressure rises with the flow; there \
                     the flow can jump to and fro, and no steady state is sure"
                ));
            }
            flow
        }
        _ => 1e-3 * known(name, s, "flow", "the air through the fins")?,
    };
    let own = fins.blown(flow, &air);
    if let Some(why) = own.outside() {
        return refused(name, &why);
    }
    notes.push(format!(
        "{name}: {:.3} K/W from the foot to the air, with {:.2} l/s through the fins at {:.1} m/s \
         and a loss of {:.1} Pa; it holds when no air goes past the fins",
        own.resistance,
        1e3 * flow,
        own.speed,
        own.loss
    ));
    Ok(own.resistance)
}

/// The film over the temperature of the faces, W/(m²·K), of fins in still air.
fn still(
    name: &str,
    s: &Settings,
    fins: &Fins,
    foot: Option<Foot>,
    area: f64,
) -> Result<Curve, AnalysisError> {
    let around = s.get("around");
    let ratio = (RISES[1] / RISES[0]).powf(1.0 / STEPS as f64);
    let mut points = Vec::with_capacity(STEPS + 1);
    for i in 0..=STEPS {
        let rise = RISES[0] * ratio.powi(i as i32);
        let air = air(around + 0.5 * rise, s.get("above_sea"));
        // From here on the air tumbles: the last film stays.
        let Some(own) = fins.in_still_air(around + rise, around, &air) else {
            break;
        };
        let all = behind(foot, own.resistance);
        let face = around + rise * all / own.resistance;
        points.push([face, 1.0 / (all * area)]);
    }
    match Curve::new(points) {
        Some(curve) => Ok(curve),
        None => refused(
            name,
            "its fins are too high for an even stream of still air",
        ),
    }
}

fn cooler(name: &str, s: &Settings, around: f64) -> Result<What, AnalysisError> {
    let apart = known(name, s, "apart", "its largest temperature difference")?;
    let most_amps = known(name, s, "amps", "its largest current")?;
    let volts = known(name, s, "volts", "its largest voltage")?;
    let beyond = known(
        name,
        s,
        "beyond",
        "the resistance of the sink on its hot side",
    )?;
    let Some(module) = Peltier::from_sheet(apart, most_amps, volts, s.get("hot")) else {
        return refused(name, "the values of its data sheet do not go together");
    };
    // Without current it is a poor insulator, which is a state too.
    let amps = s.get("current");
    let Some(link) = module.link(amps, beyond, around) else {
        return refused(
            name,
            "the sink on its hot side cannot give off what this current makes: it would get \
             warmer without end",
        );
    };
    Ok(What::Cooler {
        module,
        amps,
        most_amps,
        beyond,
        around,
        link,
    })
}

fn component(name: &str, s: &Settings) -> Result<What, AnalysisError> {
    let down = known(name, s, "down", "the resistance from inside to the face")?;
    let up = match s.is_on("open") {
        true => {
            let up = known(name, s, "up", "the resistance from inside to the top")?;
            Some(up + known(name, s, "beyond", "the resistance from the top to the air")?)
        }
        false => None,
    };
    Ok(What::Part {
        part: Part {
            power: s.get("power"),
            down,
            up,
            around: s.get("around"),
        },
        limit: s.is_on("limited").then(|| s.get("limit")),
    })
}

fn celsius(kelvin: f64) -> f64 {
    kelvin - ZERO_CELSIUS
}

impl Placed {
    /// What a steady state says of it: `into` W go from it into the body. An
    /// error: it cannot be in this state.
    pub fn said(
        &self,
        into: f64,
        meshed: &[&Meshed],
        temperature: &[f64],
    ) -> Result<Vec<String>, AnalysisError> {
        let (name, takes) = (&self.name, -into);
        let plain = |face: f64| {
            format!(
                "{name}: takes {takes:.2} W from its faces, which are at {:.1} \u{b0}C on the mean",
                celsius(face)
            )
        };
        Ok(match &self.what {
            What::Sink(link) => vec![plain(link.face(takes))],
            What::Still { film, area, around } => still_said(name, film, *area, *around, takes),
            What::Pipe { link, most } => {
                if takes.abs() > *most {
                    return refused(
                        name,
                        &format!(
                            "it would have to carry {:.1} W and dries out at {most:.1} W: take \
                             more or larger pipes",
                            takes.abs()
                        ),
                    );
                }
                let used = 100.0 * takes.abs() / most;
                vec![
                    plain(link.face(takes)),
                    format!("{name}: that is {used:.0} % of the most it carries"),
                ]
            }
            What::Cooler {
                module,
                amps,
                most_amps,
                beyond,
                around,
                link,
            } => {
                let cold = link.face(takes);
                let hot = module.hot_side(*amps, *beyond, *around, cold);
                let needs = module.at(*amps, cold, hot).needs;
                let [best, least] = module.best(takes, *beyond, *around, *most_amps);
                vec![
                    plain(cold),
                    format!(
                        "{name}: needs {needs:.2} W, and its hot side is at {:.1} \u{b0}C; the \
                         coldest it gets with this heat is {:.1} \u{b0}C, at {best:.2} A",
                        celsius(hot),
                        celsius(least)
                    ),
                ]
            }
            What::Part { part, limit } => {
                let face = warmest_at(&self.faces, meshed, temperature);
                let face = face.ok_or(AnalysisError::BadInput("the faces of a component"))?;
                part_said(name, part, *limit, face, into)
            }
        })
    }
}

fn still_said(name: &str, film: &Curve, area: f64, around: f64, takes: f64) -> Vec<String> {
    let mut out = vec![format!("{name}: takes {takes:.2} W from its faces")];
    if takes < 0.0 {
        out.push(format!(
            "Warning: {name}: its faces are colder than the air; its film is known for warm fins \
             only"
        ));
        return out;
    }
    let Some([_, last]) = film.range() else {
        return out;
    };
    let most = film.at(last) * (last - around) * area;
    if takes > most {
        out.push(format!(
            "Warning: {name}: it gets warmer than {:.0} \u{b0}C, where its film is not known any \
             more; the last one was used",
            celsius(last)
        ));
    }
    out
}

fn part_said(name: &str, part: &Part, limit: Option<f64>, face: f64, into: f64) -> Vec<String> {
    let inside = part.inside(face, into);
    let mut out = vec![format!(
        "{name}: {:.1} \u{b0}C inside; {into:.2} W go down into its faces and {:.2} W up. Two \
         resistances are good to 10 to 30 %",
        celsius(inside),
        part.power - into
    )];
    let Some(limit) = limit else { return out };
    let rest = limit - inside;
    out.push(match rest >= 0.0 {
        true => format!("{name}: {rest:.1} K below its limit"),
        false => format!("Warning: {name}: {:.1} K over its limit", -rest),
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const AIR: f64 = 293.15;

    fn load(form: &'static LoadForm, set: &[(&str, f64)]) -> Item<Load> {
        let usual = Filled::usual(form);
        let filled = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        Item {
            id: 1,
            name: "Item".into(),
            supports: Vec::new(),
            groups: Vec::new(),
            what: Load::Form(filled),
            over_time: Vec::new(),
            rows: Vec::new(),
            varies: None,
        }
    }

    fn made(set: &[(&str, f64)], rows: &[[f64; 2]], area: f64) -> Result<What, AnalysisError> {
        let mut l = load(&COOLING_ITEM, set);
        l.rows = rows.iter().map(|r| r.to_vec()).collect();
        let Load::Form(form) = l.what else {
            unreachable!()
        };
        item(&l, &form, area, &mut Vec::new())
    }

    fn resistance(what: &What) -> f64 {
        match what {
            What::Sink(link) => 1.0 / link.conducts,
            _ => panic!("no sink"),
        }
    }

    #[test]
    fn what_is_not_known_is_asked_for() {
        for set in [
            &[][..],
            &[("kind", 1.0)],
            &[("kind", 3.0), ("pipe", 0.5), ("beyond", 0.2)],
            &[("kind", 4.0), ("current", 3.0)],
        ] {
            let why = made(set, &[], 1e-3).err().unwrap().to_string();
            assert!(why.contains("not known yet"), "{why}");
        }
    }

    /// At half its speed a fan has a quarter of its pressure; the loss of slow
    /// air is more than a quarter, so less than half of it comes through.
    #[test]
    fn a_fan_follows_its_speed() {
        let curve = [[0.0, 40.0], [4.0, 32.0], [8.0, 20.0], [12.0, 0.0]];
        let of = |turns: f64| {
            let set = [("kind", 1.0), ("blown_by", 1.0), ("turns", turns)];
            resistance(&made(&set, &curve, 63e-3 * 80e-3).unwrap())
        };
        let (full, half) = (of(100.0), of(50.0));
        assert!((full - 0.44).abs() < 0.03, "{full}");
        assert!(half > 1.2 * full, "{half}");
    }

    /// A chip on a small part of the foot is warmer than one on all of it.
    #[test]
    fn a_small_face_costs_more() {
        let set = [
            ("resistance", 0.5),
            ("spreads", 1.0),
            ("wide", 60.0),
            ("long", 80.0),
        ];
        let whole = resistance(&made(&set, &[], 4.8e-3).unwrap());
        let even = 0.5 + 5e-3 / (200.0 * 4.8e-3);
        assert!((whole - even).abs() < 1e-9, "{whole}");
        let small = resistance(&made(&set, &[], 4.8e-4).unwrap());
        // The series for a round source on a round plate, worked out apart from the program;
        // 0.1219 K/W of it is the crowding.
        assert!((small - 0.627_143).abs() < 1e-5, "{small}");
        assert!(made(&set, &[], 1e-2).is_err());
    }

    /// The film of the faces brings the heat of the fins at each temperature.
    #[test]
    fn still_air_takes_more_from_warmer_fins() {
        let area = 63e-3 * 80e-3;
        let what = made(&[("kind", 2.0), ("gap", 8.0)], &[], area).unwrap();
        let What::Still { film, .. } = what else {
            panic!("no still air")
        };
        let heat = |rise: f64| film.at(AIR + rise) * area * rise;
        assert!(heat(40.0) > 2.2 * heat(20.0));
        assert!(heat(40.0) < 2.8 * heat(20.0));
    }

    #[test]
    fn a_component_is_held_against_its_limit() {
        let part = Part {
            power: 5.0,
            down: 8.0,
            up: None,
            around: AIR,
        };
        let said = part_said("Chip", &part, Some(373.15), 323.15, 5.0).join("; ");
        assert!(said.contains("90.0 \u{b0}C inside"), "{said}");
        assert!(said.contains("10.0 K below"), "{said}");
        let said = part_said("Chip", &part, Some(353.15), 323.15, 5.0).join("; ");
        assert!(said.contains("10.0 K over"), "{said}");
    }
}
