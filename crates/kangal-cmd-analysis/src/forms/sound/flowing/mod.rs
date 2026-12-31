// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow Noise study (docs/design/flow-noise.md): the published estimates of
//! `kangal_sound::flowing` as numbers, tables and a chart. No flow is computed.

mod window;

pub(in crate::forms) use window::WINDOW;

use super::asked;
use crate::analysis::{FormCell, FormValues, Line, Settings, Values, Weight, FLOW_NOISE};
use crate::analysis_fields::Fields;
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use kangal_analysis::sound::sound_error;
use kangal_analysis::Watch;
use kangal_sound::flowing::{Fan, FanKind, Heard, Jet, Noise, Pipe, OCTAVES};
use kangal_sound::levels::a_weighting;
use kangal_sound::SoundError;

struct FlowNoiseEngine;

/// mm in m.
const METRE: f64 = 1e-3;
/// Of the air around, K.
const ROOM: f64 = 293.15;

/// The noise the settings describe, and where it is heard.
pub(super) fn noise_of(s: &Settings) -> Result<(Noise, Heard), SoundError> {
    let outside = || Heard::Outside {
        distance: METRE * s.get("distance"),
        half: s.is_on("floor"),
    };
    match s.chosen("source") {
        "fan" => {
            let kind = match s.chosen("fan") {
                "backward" => FanKind::Backward,
                "forward" => FanKind::Forward,
                "radial" => FanKind::Radial,
                "vane_axial" => FanKind::VaneAxial,
                "tube_axial" => FanKind::TubeAxial,
                _ => FanKind::Propeller,
            };
            let fan = Fan {
                kind,
                flow: s.get("flow"),
                pressure: s.get("rise"),
                diameter: METRE * s.get("fan_diameter"),
                hub: s.get("hub"),
                blades: s.count("blades") as u32,
                speed: s.get("speed") / 60.0,
                efficiency: 0.01 * s.get("efficiency"),
                both_ends: s.is_on("both_ends"),
            };
            Ok((fan.noise()?, outside()))
        }
        "jet" => {
            let jet = Jet {
                diameter: METRE * s.get("jet_diameter"),
                velocity: METRE * s.get("jet_velocity"),
                temperature: s.get("jet_temperature"),
                around: ROOM,
            };
            Ok((jet.noise()?, outside()))
        }
        _ => {
            let section = METRE * METRE * s.get("section");
            let velocity = METRE * s.get("pipe_velocity");
            let pipe = Pipe { section, velocity };
            Ok((pipe.noise()?, Heard::InPipe { section }))
        }
    }
}

/// A row for each of `all`, frequency and level of the power.
fn rows(all: &[(f64, f64)], less: f64) -> Vec<Vec<FormCell>> {
    let row = |(f, power): &(f64, f64)| {
        let level = power + less;
        let cells = [*f, *power, level, level + a_weighting(*f)];
        cells.map(FormCell::from).to_vec()
    };
    all.iter().map(row).collect()
}

fn values(s: &Settings, noise: &Noise, heard: Heard) -> FormValues {
    let less = heard.less();
    let bands: Vec<(f64, f64)> = OCTAVES.into_iter().zip(noise.bands).collect();
    let line = |all: &[(f64, f64)]| all.iter().map(|(f, l)| [*f, l + less]).collect();
    let mut lines: Vec<Line> = vec![("bands an octave wide".to_owned(), line(&bands))];
    let mut out = FormValues::of(&FLOW_NOISE)
        .number("power_level", noise.level())
        .number("power_level_a", noise.level_a())
        .number("level", noise.level() + less)
        .number("level_a", noise.level_a() + less)
        .number("uncertainty", noise.uncertainty)
        .table("bands", rows(&bands, less));
    if !noise.tones.is_empty() {
        out = out.table("tones", rows(&noise.tones, less));
        lines.push(("tones".to_owned(), line(&noise.tones)));
    }
    let near = format!("within about {:.0} dB up or down", noise.uncertainty);
    let text = match s.chosen("source") {
        "fan" => format!(
            "An estimate from the kind, the flow and the pressure of the fan, {near} for a fan \
             with an even inflow. Obstacles before the blades make its tones much louder."
        ),
        "jet" => format!(
            "An estimate by the law of the eighth power of the speed, {near}, for a jet without \
             swirl from a smooth nozzle, as a mean over all directions: it is loudest near its \
             own direction."
        ),
        _ => format!(
            "An estimate for a straight pipe with smooth walls, {near}. Bends, branches and \
             valves are louder; they are not in it."
        ),
    };
    out = out.chart("bands", lines).say(Weight::Note, text);
    for doubt in &noise.doubts {
        out = out.say(Weight::Warning, format!("Outside its range: {doubt}."));
    }
    out
}

impl OnBodies for FlowNoiseEngine {
    fn stages(&self, _study: &crate::analysis::Study) -> usize {
        1
    }

    fn compute(&self, job: &Job, _bodies: &[BodyOf], _watch: &mut Watch) -> Outcome {
        let s = asked(job.study, &FLOW_NOISE)?;
        let (noise, heard) = noise_of(&s).map_err(sound_error)?;
        Ok(Computed {
            values: Values::Form(values(&s, &noise, heard)),
            fields: Fields::default(),
            elements: 0,
            meshes: Vec::new(),
            parts: Parts::default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn every_source_gives_what_its_form_names() {
        let usual = Filled::usual(&FLOW_NOISE);
        for source in 0..3 {
            let s = usual.with("source", f64::from(source)).unwrap().settings;
            let (noise, heard) = noise_of(&s).unwrap();
            let v = values(&s, &noise, heard);
            assert!(v.fits(&FLOW_NOISE), "{v:?}");
            assert_eq!(v.said.len(), 1, "a usual source is in its range: {v:?}");
            assert_eq!(v.tables.contains_key("tones"), source == 0);
        }
    }
}
