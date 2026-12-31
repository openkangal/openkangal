// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creep Life study (docs/design/creep-life.md): how long a hot part lasts
//! under stresses of another case, over a course of loads and temperatures.
//! What it asks for and gives is `kangal_model::analysis::CREEP_LIFE`.

pub(super) mod laws;
mod outcome;
mod over_time;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Settings, CONSTANT, SOLUTION};
use crate::engines::fatigue::{failed, part_of, pieces, stresses, Piece};
use crate::engines::{fatigue_words, Fed, Job, Outcome};
use crate::progress;
use kangal_analysis::fatigue::creep::{Course, Interaction, LarsonMiller, RuptureStress, Used};
use kangal_analysis::fatigue::{compute as cycles_of, FatigueCase, FatigueError, Loading, Measure};
use kangal_analysis::fatigue::{StrainLife, Strength, StressLife};
use kangal_analysis::AnalysisError;
use kangal_matdata::Material as Data;
use laws::Laws;
use outcome::{Found, Node, Whole, Worst};
use over_time::OverTime;

const GONE: AnalysisError = AnalysisError::BadInput("the stresses of the other case");

/// The settings with the names the engine works with.
struct Asked {
    settings: Settings,
    /// So many runs.
    wanted: f64,
    /// The creep strain it may reach; 0: not asked for.
    strain: f64,
    together: Interaction,
}

impl Asked {
    fn of(settings: Settings) -> Asked {
        let corner = |fatigue, creep| Interaction::Corner { fatigue, creep };
        let (cycles, creep) = (settings.get("corner_cycles"), settings.get("corner_creep"));
        Asked {
            wanted: settings.get("wanted"),
            strain: settings.get("strain") / 100.0,
            together: match settings.chosen("together") {
                "corner_030" => corner(0.3, 0.3),
                "corner_010" => corner(0.1, 0.1),
                // Above the line of the sum there is no corner.
                "own" if cycles + creep < 1.0 => corner(cycles, creep),
                _ => Interaction::Sum,
            },
            settings,
        }
    }

    fn counts_cycles(&self) -> bool {
        self.settings.chosen("cycles") != "none"
    }

    /// What `data` stands of cycles at `kelvin`; `None`: they are not counted.
    fn strength(&self, data: &Data, kelvin: f64) -> Result<Option<Strength>, FatigueError> {
        Ok(match self.settings.chosen("cycles") {
            "stress" => Some(Strength::Stress(StressLife::of(data, kelvin)?)),
            "strain" => Some(Strength::Strain(StrainLife::of(data, kelvin)?)),
            _ => None,
        })
    }
}

/// The damage of the cycles of all wanted runs at each node of a body, and
/// what is to know about it. The strength is that at `hottest`.
fn cycles(
    asked: &Asked,
    course: &Course,
    data: &Data,
    hottest: f64,
) -> Result<(Vec<f64>, Vec<String>), FatigueError> {
    let none = || (vec![0.0; course.nodes()], Vec::new());
    let Some(strength) = asked.strength(data, hottest)? else {
        return Ok(none());
    };
    let mut steps: Vec<Vec<f64>> = Vec::new();
    let within = course.moments.iter().filter(|m| m.hours <= course.hours);
    let moments = within.map(|m| m.factors.clone());
    let rest = (asked.settings.is_on("stops")).then(|| vec![0.0; course.fields.len()]);
    for step in moments.chain(rest) {
        if steps.last() != Some(&step) {
            steps.push(step);
        }
    }
    if steps.len() < 2 {
        return Ok(none());
    }
    let case = FatigueCase {
        // The states of one case follow each other: its directions stay.
        measure: Measure::SignedVonMises,
        constant: course.constant,
        wanted: asked.wanted,
        ..FatigueCase::combined(course.fields.clone(), Loading::Combined(steps), strength)
    };
    let r = cycles_of(&case, &mut |_| !progress::cancelled())?;
    let mean = fatigue_words::mean_stress(&case.strength, case.measure);
    let notes = r.notes.iter().map(fatigue_words::said);
    Ok((r.damage, std::iter::once(mean).chain(notes).collect()))
}

/// Computes one body and adds its nodes to `whole`.
fn body(
    asked: &Asked,
    over_time: &OverTime,
    constant: Option<&[[f64; 6]]>,
    piece: &Piece,
    whole: &mut Whole,
) -> Result<(), AnalysisError> {
    let refused = |e| failed(&piece.name, e);
    let data = piece.material.full_data();
    let (fields, warmth) = over_time.of_body(&piece.nodes)?;
    let hot = over_time.range(&warmth);
    let laws = match asked.strain > 0.0 {
        true => Laws::of(&data, hot),
        false => Laws::default(),
    };
    let rupture = LarsonMiller::of(&data).map_err(refused)?;
    let origin = rupture.origin.clone();
    let course = Course {
        fields,
        constant: constant.map(|c| part_of(c, &piece.nodes)).transpose()?,
        moments: over_time.moments.clone(),
        warmth,
        hours: over_time.hours,
        rupture: rupture.lowered(asked.settings.get("errors")),
        rupture_stress: RuptureStress(asked.settings.get("principal")),
        creep: laws.laws,
    };
    let runs = course.run(&mut |_| !progress::cancelled());
    let runs = runs.map_err(refused)?;
    let (cycles, notes) = cycles(asked, &course, &data, hot[1]).map_err(refused)?;
    whole.say(&piece.name, notes);
    whole.say(&piece.name, laws.notes);
    whole.lacks_rate |= asked.strain > 0.0 && course.creep.is_none();
    whole.sources.insert(origin.source);
    let node = |(one, cycles): (&Used, &f64)| {
        let creep = one.damage * asked.wanted;
        Node {
            creep,
            cycles: *cycles,
            used: asked.together.used(*cycles, creep),
            strain: course.strain(*one, asked.wanted),
            outside: one.outside,
        }
    };
    let nodes: Vec<Node> = runs.iter().zip(&cycles).map(node).collect();
    let most = |of: fn(&Node) -> f64| {
        let all = nodes.iter().enumerate();
        all.max_by(|a, b| of(a.1).total_cmp(&of(b.1)))
            .map_or(0, |(i, _)| i)
    };
    let (weak, long) = (most(|n| n.used), most(|n| n.strain));
    let own = Worst {
        name: piece.name.clone(),
        node: piece.nodes.start + weak,
        of: nodes[weak],
        most_strain: nodes[long].strain,
        runs_to_strain: match asked.strain > 0.0 && course.creep.is_some() {
            true => course.runs_to(runs[long], asked.strain),
            false => f64::INFINITY,
        },
        reserve: course.reserve(weak, |damage| {
            asked
                .together
                .used(nodes[weak].cycles, damage * asked.wanted)
        }),
        pieces: course.pieces(weak),
    };
    whole.worst.push(own);
    whole.nodes.extend(nodes);
    over_time.largest(&course, whole);
    Ok(())
}

fn compute(job: &Job) -> Outcome {
    let form = job.study.kind.form().ok_or(GONE)?;
    let asked = Asked::of(form.settings);
    let fed: &Fed = (job.fed.iter().find(|f| f.input.what == SOLUTION)).ok_or(GONE)?;
    let constant = stresses(job, CONSTANT, fed)?;
    let over_time = OverTime::of(job, fed, &asked.settings)?;
    let mut whole = Whole::default();
    for piece in &pieces(job, fed)? {
        body(&asked, &over_time, constant, piece, &mut whole)?;
    }
    Found {
        job,
        fed,
        asked: &asked,
        over_time: &over_time,
        whole,
    }
    .computed()
}
