// SPDX-License-Identifier: AGPL-3.0-or-later
//! Regulated Heat, Wall Layers, Film by Temperature, Channel Stream and
//! Rubbing Faces (docs/design/heat.md): what the document says of them as parts
//! of the structure that is computed.

use super::heat_loads::{refused, Acting, Site, MILLI, PER_AREA};
use super::heat_walls::{fluid, known_water, toward, PIECES};
use super::Job;
use crate::analysis::{
    Filled, Item, Load, LoadForm, Settings, CHANNEL_STREAM, FILM_BY_TEMPERATURE, REGULATED_HEAT,
    RUBBING_FACES, WALL_LAYERS,
};
use glam::DVec3;
use kangal_analysis::course::sampled;
use kangal_analysis::heat::{
    pipe_film, reach_along, Amount, Coefficient, Curve, FaceAction, Friction, HeatCoat,
    HeatCondition, HeatSensor, HeatSource, HeatStructure, HeatSwitch, Layer, OnOff, Rubbing, Rule,
    Stream, Strength,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::AnalysisError;

/// Into so many pieces the way of a stream is cut.
const ALONG: usize = 50;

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
    let s = &form.settings;
    let mut on = |action| {
        out.conditions.push(l.id);
        structure.conditions.push(HeatCondition {
            name: l.name.clone(),
            faces: faces.to_vec(),
            action,
        });
    };
    match form.of.id {
        id if id == FILM_BY_TEMPERATURE.id => on(FaceAction::Convection {
            film: Coefficient::OverTemperature(table(l, PER_AREA)?),
            around: s.get("around").into(),
        }),
        id if id == CHANNEL_STREAM.id => {
            let (stream, note) = stream(site, l, s, faces)?;
            on(FaceAction::Stream(stream));
            out.notes.extend(note);
        }
        id if id == WALL_LAYERS.id => structure.coats.push(HeatCoat {
            name: l.name.clone(),
            faces: faces.to_vec(),
            layers: layers(l, s)?,
            conditions: Vec::new(),
        }),
        id if id == RUBBING_FACES.id => {
            let contact = out.rubs(structure, l, faces)?;
            structure.frictions.push(Friction {
                name: l.name.clone(),
                contact,
                heat: Rubbing::PerArea(rubbing(job, l, s)?),
            });
        }
        id if id == REGULATED_HEAT.id => regulated(l, &form, faces, structure, out)?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// The table of `l` over temperature, its values times `factor`.
fn table(l: &Item<Load>, factor: f64) -> Result<Curve, AnalysisError> {
    let points = l.rows.iter().map(|r| [r[0], factor * r[1]]);
    match Curve::new(points.collect()) {
        Some(curve) => Ok(curve),
        None => refused(&l.name, "its table needs rows whose temperatures rise"),
    }
}

fn layers(l: &Item<Load>, s: &Settings) -> Result<Vec<Layer>, AnalysisError> {
    if l.rows.is_empty() {
        return refused(&l.name, "its table of layers is empty");
    }
    let of = |r: &Vec<f64>| Layer {
        thickness: r[0],
        through: r[1],
        along: if s.is_on("along") { r[1] } else { 0.0 },
        // kg/m³ and J/(kg·K) to mJ/(mm³·K).
        capacity: 1e-6 * r[2] * r[3],
    };
    Ok(l.rows.iter().map(of).collect())
}

/// Friction times pressing times speed, mW/mm²: MPa and mm/s.
fn rubbing(job: &Job, l: &Item<Load>, s: &Settings) -> Result<Amount, AnalysisError> {
    let friction = s.get("friction");
    let heat = |pressing: f64, speed: f64| friction * pressing * 1e3 * speed;
    if !s.is_on("over_time") {
        return Ok(heat(s.get("pressing"), s.get("speed")).into());
    }
    let Some(last) = l.rows.last() else {
        return refused(&l.name, "its table over time is empty");
    };
    if !job.study.kind.about().over_time {
        return Ok(heat(last[1], last[2]).into());
    }
    // The product of two straight lines bends.
    let points = sampled(&l.rows, PIECES).into_iter();
    Ok(Amount::Table(
        points.map(|r| [r[0], heat(r[1], r[2])]).collect(),
    ))
}

fn stream(
    site: &Site,
    l: &Item<Load>,
    s: &Settings,
    faces: &[BodyFace],
) -> Result<(Stream, Option<String>), AnalysisError> {
    let (flow, enters) = (s.get("flow"), s.get("enters"));
    let along = toward(s);
    let mut reach = [f64::MAX, f64::MIN];
    for (body, meshed) in site.meshed.iter().enumerate() {
        let own: Vec<BodyFace> = faces.iter().filter(|f| f.body == body).copied().collect();
        if own.is_empty() {
            continue;
        }
        let Some([low, high]) = reach_along(meshed, &own, along) else {
            return refused(&l.name, "one of its faces is not on the mesh");
        };
        reach = [reach[0].min(low), reach[1].max(high)];
    }
    let long = reach[1] - reach[0];
    if long <= 1e-6 {
        return refused(
            &l.name,
            "its faces have no length along the way it flows; choose another direction",
        );
    }
    let fluid = match s.chosen("fluid") {
        "water" => known_water(&l.name, enters)?,
        _ => fluid(s, enters, s.get("pressure")),
    };
    let (film, note) = match s.chosen("film_from") {
        "given" => (s.get("film"), None),
        _ => {
            let (film, known) = pipe_film(&fluid, flow, s.get("bore"), long);
            if !known {
                return refused(
                    &l.name,
                    "the formula of its film was measured for other speeds or fluids; type the film",
                );
            }
            let note = format!(
                "{}: a film of {film:.0} W/(m\u{b2}\u{b7}K) for the fluid as it enters; such \
                 formulas are good to some 20 %",
                l.name
            );
            (film, Some(note))
        }
    };
    let stream = Stream {
        path: vec![(reach[0] * along).into(), (reach[1] * along).into()],
        carries: (MILLI * flow * fluid.heat_capacity).into(),
        film: (PER_AREA * film).into(),
        enters: enters.into(),
        pieces: ALONG,
    };
    Ok((stream, note))
}

/// The part that acts over the temperature: none at the goal, all of it a band
/// below, or for what cools above.
fn band(s: &Settings) -> Option<Curve> {
    let (goal, width) = (s.get("goal"), s.get("width"));
    Curve::new(match s.is_on("cools") {
        true => vec![[goal, 0.0], [goal + width, 1.0]],
        false => vec![[goal - width, 1.0], [goal, 0.0]],
    })
}

fn regulated(
    l: &Item<Load>,
    form: &Filled<LoadForm>,
    faces: &[BodyFace],
    structure: &mut HeatStructure,
    out: &mut Acting,
) -> Result<(), AnalysisError> {
    let s = &form.settings;
    let (name, acts, way) = (&l.name, s.chosen("acts"), s.chosen("way"));
    let in_bodies = acts == "bodies";
    if !in_bodies && faces.is_empty() {
        return refused(name, "it acts through faces and has none");
    }
    let rule = match way {
        "switch" => {
            let [low, high] = [s.get("low"), s.get("high")];
            if high <= low {
                return refused(
                    name,
                    "it has to switch off above the temperature it switches on at, or it switches \
                     without end",
                );
            }
            Rule::OnOff(OnOff {
                low,
                high,
                cools: s.is_on("cools"),
                lag: s.get("lag"),
                wait: s.get("wait"),
            })
        }
        "band" => match band(s) {
            Some(curve) => Rule::By(curve),
            None => return refused(name, "its band cannot be used"),
        },
        _ => Rule::By(table(l, 1.0)?),
    };
    let power = MILLI * s.get("power");
    let by_itself = s.chosen("feels") == "itself";
    let mut strength = Strength::Total(power.into());
    if by_itself {
        // Each place by its own temperature: no part for the whole.
        match &rule {
            Rule::By(curve) if in_bodies => {
                strength = Strength::ByTemperature(match curve.scaled(power) {
                    Some(curve) => curve,
                    None => return refused(name, "its power cannot be used"),
                });
            }
            _ => {
                return refused(
                    name,
                    "only heat made inside bodies, by a band or a table, can follow the \
                     temperature of each place; let it feel a place, or use Film by Temperature",
                )
            }
        }
    }
    let mut switch = HeatSwitch {
        name: name.clone(),
        feels: match s.chosen("feels") {
            "faces" if faces.is_empty() => {
                return refused(name, "it feels the mean of its faces and has none")
            }
            "faces" => HeatSensor::Mean(faces.to_vec()),
            "point" => HeatSensor::Point(DVec3::new(s.get("at_x"), s.get("at_y"), s.get("at_z"))),
            _ => HeatSensor::Highest(Vec::new()),
        },
        rule,
        conditions: Vec::new(),
        sources: Vec::new(),
    };
    if in_bodies {
        let mut bodies: Vec<usize> = faces.iter().map(|f| f.body).collect();
        bodies.sort_unstable();
        bodies.dedup();
        switch.sources.push(structure.sources.len());
        out.sources.push(l.id);
        structure.sources.push(HeatSource {
            name: name.clone(),
            bodies,
            strength,
        });
    } else {
        switch.conditions.push(structure.conditions.len());
        out.conditions.push(l.id);
        structure.conditions.push(HeatCondition {
            name: name.clone(),
            faces: faces.to_vec(),
            action: match acts {
                "film" => FaceAction::Convection {
                    film: (PER_AREA * s.get("film")).into(),
                    around: s.get("around").into(),
                },
                _ => FaceAction::Flow(power.into()),
            },
        });
    }
    if !by_itself {
        structure.switches.push(switch);
    }
    Ok(())
}

/// Lets the loads on faces with layers act on the outside of these.
pub(super) fn lay(structure: &mut HeatStructure) -> Result<(), AnalysisError> {
    let mut taken: Vec<BodyFace> = Vec::new();
    for coat in &mut structure.coats {
        let covered = |f: &BodyFace| coat.faces.contains(f);
        if taken.iter().any(covered) {
            return refused(
                &coat.name,
                "one of its faces has layers already; put them into one table",
            );
        }
        let contacts = structure.contacts.iter();
        let mut joined = contacts.flat_map(|c| c.first.iter().chain(&c.second));
        if joined.any(covered) {
            return refused(
                &coat.name,
                "a connection passes heat through one of its faces; say there what lies between \
                 them",
            );
        }
        let spaces = structure.enclosures.iter().flat_map(|e| &e.faces);
        if spaces.flat_map(|f| &f.0).any(covered) {
            return refused(
                &coat.name,
                "faces that radiate to each other cannot have layers yet; let them see their \
                 surroundings, or draw the layers",
            );
        }
        for (i, c) in structure.conditions.iter().enumerate() {
            let on = c.faces.iter().filter(|f| covered(f)).count();
            if on == 0 {
                continue;
            }
            if on < c.faces.len() {
                return refused(
                    &c.name,
                    &format!(
                        "some of its faces have {} and some have not: split it in two",
                        coat.name
                    ),
                );
            }
            coat.conditions.push(i);
        }
        taken.extend(coat.faces.iter().copied());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn condition(name: &str, faces: &[usize]) -> HeatCondition {
        HeatCondition {
            name: name.into(),
            faces: (faces.iter())
                .map(|face| BodyFace {
                    body: 0,
                    face: *face,
                })
                .collect(),
            action: FaceAction::Flux(1.0.into()),
        }
    }

    fn coat(faces: &[usize]) -> HeatCoat {
        HeatCoat {
            name: "Paint".into(),
            faces: condition("", faces).faces,
            layers: Vec::new(),
            conditions: Vec::new(),
        }
    }

    #[test]
    fn loads_go_to_the_outside_of_their_layers() {
        let mut s = HeatStructure {
            conditions: vec![condition("A", &[1]), condition("B", &[2, 3])],
            coats: vec![coat(&[2, 3, 4])],
            ..HeatStructure::default()
        };
        lay(&mut s).unwrap();
        assert_eq!(s.coats[0].conditions, [1]);
        // Half on the layers and half beside them.
        s.coats = vec![coat(&[3])];
        assert!(lay(&mut s).is_err());
        s.coats = vec![coat(&[2, 3]), coat(&[3])];
        assert!(lay(&mut s).is_err());
    }

    #[test]
    fn a_band_ends_at_its_goal() {
        let usual = Filled::usual(&REGULATED_HEAT);
        let of = |cools: f64| {
            let set = [
                ("way", 1.0),
                ("goal", 350.0),
                ("width", 10.0),
                ("cools", cools),
            ];
            let form = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
            band(&form.settings).unwrap()
        };
        assert_eq!(
            [330.0, 345.0, 360.0].map(|t| of(0.0).at(t)),
            [1.0, 0.5, 0.0]
        );
        assert_eq!(
            [340.0, 355.0, 370.0].map(|t| of(1.0).at(t)),
            [0.0, 0.5, 1.0]
        );
    }
}
