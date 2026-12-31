// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fatigue study (docs/design/study-kinds.md, "Fatigue"): the stresses of the
//! case that goes in and the curve of each body's material give a life at
//! every node.

use super::fatigue_loading::coming;
use super::fatigue_notch::notched;
use super::fatigue_places::judged;
use super::fatigue_rules as rules;
use super::fatigue_run::{Lives, Loaded};
use super::fatigue_words::{
    clean_said, left_out_said, mean_stress, meeting_said, peak_said, said, sooner_said,
};
use super::temperatures::chosen;
use super::{Computed, Fed, Job, Outcome, Parts};
use crate::analysis::burst::WARMTH;
use crate::analysis::{
    FatigueValues, FieldValues, StudyKind, Values, CONSTANT, LIFE_TURN, LONGEST, SAFEST, SOLUTION,
};
use crate::analysis_bodies::material_of_body;
use crate::analysis_fields::{Fields, Step};
use crate::material::Material;
use kangal_analysis::fatigue::{turning, FatigueError, Measure};
use kangal_analysis::AnalysisError;
use std::borrow::Cow;
use std::ops::Range;

/// The nodes of a body, its name and its material.
pub(crate) struct Piece<'a> {
    pub nodes: Range<usize>,
    /// The triangles of its skin.
    pub skin: Range<usize>,
    pub name: String,
    pub material: Cow<'a, Material>,
}

pub(crate) fn failed(name: &str, e: FatigueError) -> AnalysisError {
    match e {
        FatigueError::Stopped => AnalysisError::Stopped,
        // Which value of the material is missing stands in it.
        other => AnalysisError::Condition(format!("{name}: {other}")),
    }
}

/// The bodies `fed` was computed on, with the materials they have here.
pub(crate) fn pieces<'a>(job: &'a Job, fed: &Fed) -> Result<Vec<Piece<'a>>, AnalysisError> {
    if fed.solution.bodies.is_empty() {
        let material = job.material()?;
        return Ok(vec![Piece {
            nodes: 0..fed.fields.skin.nodes.len(),
            skin: 0..fed.fields.skin.triangles.len(),
            name: material.name.clone(),
            material,
        }]);
    }
    let lacks = |what: &str| AnalysisError::Condition(format!("{what} has no material"));
    let of = |b: &crate::analysis::SolvedBody| {
        let entry = (job.a.bodies.iter()).find(|e| e.id == b.body);
        let entry = entry.ok_or_else(|| lacks("a body"))?;
        let material = material_of_body(job.a, job.study, job.source, entry);
        Ok(Piece {
            nodes: b.nodes[0]..b.nodes[1],
            skin: b.skin[0]..b.skin[1],
            name: entry.name.clone(),
            material: material.ok_or_else(|| lacks(&entry.name))?,
        })
    };
    fed.solution.bodies.iter().map(of).collect()
}

/// The stresses of the case that goes in as `what`, at the places of `like`.
pub(crate) fn stresses<'a>(
    job: &'a Job,
    what: &str,
    like: &Fed,
) -> Result<Option<&'a [[f64; 6]]>, AnalysisError> {
    let Some(fed) = job.fed.iter().find(|f| f.input.what == what) else {
        return Ok(None);
    };
    if fed.fields.skin.nodes != like.fields.skin.nodes {
        let name = job.a.study(fed.input.from).map_or("", |s| s.name.as_str());
        return Err(AnalysisError::Condition(format!(
            "{name} was computed on another mesh than the first case: give both the same mesh, without refining it"
        )));
    }
    Ok((fed.fields.steps.first()).map(|step| step.stress.as_slice()))
}

/// The stresses at the nodes of one body.
pub(crate) fn part_of<'a>(
    all: &'a [[f64; 6]],
    nodes: &Range<usize>,
) -> Result<&'a [[f64; 6]], AnalysisError> {
    all.get(nodes.clone())
        .ok_or(AnalysisError::BadInput("the stresses of the other case"))
}

/// What is there all the time: the stresses of a constant case and those left
/// in the part.
fn always<'a>(
    constant: Option<&'a [[f64; 6]]>,
    residual: Option<&'a [[f64; 6]]>,
) -> Option<Cow<'a, [[f64; 6]]>> {
    match (constant, residual) {
        (Some(a), Some(b)) => {
            let sum = |(a, b): (&[f64; 6], &[f64; 6])| std::array::from_fn(|i| a[i] + b[i]);
            Some(a.iter().zip(b).map(sum).collect())
        }
        (a, b) => a.or(b).map(Cow::Borrowed),
    }
}

/// K at the nodes of `like`: those of the study whose temperatures go in,
/// else everywhere that of the analysis.
fn kelvins(job: &Job, like: &Fed) -> Result<Vec<f64>, AnalysisError> {
    let nodes = &like.fields.skin.nodes;
    let Some(fed) = job.fed.iter().find(|f| f.input.what == WARMTH) else {
        return Ok(vec![job.kelvin(); nodes.len()]);
    };
    if fed.fields.skin.nodes != *nodes {
        let name = job.a.study(fed.input.from).map_or("", |s| s.name.as_str());
        return Err(AnalysisError::Condition(format!(
            "the temperatures of {name} stand on another mesh than the stresses: give both cases the same mesh, without refining it"
        )));
    }
    chosen(fed)
}

/// The largest number of `warm`.
fn hottest(warm: &[f64]) -> f64 {
    warm.iter().copied().fold(f64::NEG_INFINITY, f64::max)
}

/// Places whose safety is up to so many times the smallest are loaded hard.
const HARD: f64 = 2.0;
/// Degrees: directions that turn more than this are no longer one direction.
const TURNS: f64 = 10.0;

/// Degrees the directions turn where the body is loaded hard, and what that
/// means for a stress of one number.
fn turning_said(turned: &[f64], lives: &Lives, measure: Measure) -> (f64, Option<String>) {
    let all = lives.safety.iter().copied().fold(f64::INFINITY, f64::min);
    let least = lives.worst.as_ref().map_or(all, |w| w.safety);
    let hard = lives.safety.iter().map(|s| *s <= HARD * least);
    let hard = turned.iter().zip(hard).filter(|p| p.1);
    let most = hard.map(|p| *p.0).fold(0.0, kangal_field::larger);
    let one_direction = matches!(measure, Measure::SignedVonMises | Measure::LargestPrincipal);
    let said = (one_direction && most > TURNS).then(|| {
        format!(
            "where it is loaded hard, the direction of the largest pull turns by up to {most:.0}\u{b0}, which the stress that is counted does not see: count it on a plane that is searched"
        )
    });
    (most, said)
}

pub(super) fn life(job: &Job) -> Outcome {
    let StudyKind::Fatigue(asked) = job.study.kind else {
        return Err(AnalysisError::BadInput("what a fatigue case is asked"));
    };
    const GONE: AnalysisError = AnalysisError::BadInput("the stresses of the other case");
    let mut all = job.fed.iter();
    let fed = all.find(|f| f.input.what == SOLUTION).ok_or(GONE)?;
    let constant = stresses(job, CONSTANT, fed)?;
    let comes = coming(job, fed, asked)?;
    let judged = judged(job, fed)?;
    let stays = job.residual_at(&fed.fields.skin.nodes)?;
    let warm = kelvins(job, fed)?;
    let by_place = job.fed.iter().any(|f| f.input.what == WARMTH);
    let error = (fed.solution.as_static()).and_then(|v| v.error);
    let cycles = asked.wanted * comes.cycles;
    let mut step = Step::default();
    let mut turned = Vec::new();
    let mut notes = comes.notes.clone();
    // The lowest safety among the places that are left out, with its life.
    let mut outside: Option<[f64; 2]> = None;
    let mut worst: Option<FatigueValues> = None;
    // The shortest life of all judged places, where it is and in which body.
    let mut soonest: Option<(f64, [f64; 3], String)> = None;
    for p in pieces(job, fed)? {
        let refused = |e| failed(&p.name, e);
        let warm = warm.get(p.nodes.clone()).ok_or(GONE)?;
        let hottest = hottest(warm);
        let data = p.material.full_data();
        let part = |s| part_of(s, &p.nodes);
        let peaks: Vec<&[[f64; 6]]> = (comes.cases.iter())
            .map(|c| part(*c))
            .collect::<Result<_, _>>()?;
        let peak_stay = always(
            constant.map(part).transpose()?,
            stays.map(part).transpose()?,
        );
        let skin = &fed.fields.skin;
        let notch = notched(asked.notch, &p, skin, &peaks, &data, hottest).map_err(refused)?;
        let counted = |field: &[[f64; 6]]| (notch.as_ref()).map(|n| n.applied(field));
        let read: Vec<Option<Vec<[f64; 6]>>> = peaks.iter().map(|c| counted(c)).collect();
        let read_stay = peak_stay.as_deref().and_then(counted);
        let several = comes.cases.len() > 1;
        let measure = rules::measure(asked, &data, peaks.len());
        let loaded = Loaded {
            scale: comes.scale,
            loading: comes.loading.clone(),
            constant: read_stay.as_deref().or(peak_stay.as_deref()),
            cases: (read.iter().zip(&peaks))
                .map(|(read, peak)| read.as_deref().unwrap_or(peak))
                .collect(),
            measure,
            overload: rules::overload(asked),
            wanted: asked.wanted,
        };
        let stands = |kelvin| rules::strength(&data, asked, measure, kelvin);
        let own_places = judged.as_ref().map(|j| &j[p.nodes.clone()]);
        let lives = loaded.lives(warm, own_places, &stands).map_err(refused)?;
        let strength = stands(hottest).map_err(refused)?;
        let mut say = |text: String| notes.push(format!("{}: {text}", p.name));
        say(rules::stress_said(asked, &data, measure));
        say(mean_stress(&strength, measure));
        rules::material_said(asked, &data, &strength, cycles, hottest)
            .into_iter()
            .for_each(&mut say);
        lives.notes.iter().map(said).for_each(&mut say);
        (notch.iter().flat_map(|n| n.notes.iter().cloned())).for_each(&mut say);
        if let Some(w) = &lives.worst {
            if notch.is_some() {
                let peak = loaded.with_stress(
                    w,
                    peaks.iter().map(|c| c[w.node]).collect(),
                    peak_stay.as_ref().map(|c| c[w.node]),
                );
                say(peak_said(loaded.support(w, &peak), loaded.life_of(&peak)));
            }
            if let Some(before) = &comes.before {
                say(clean_said(w.damage, loaded.damage_by(w, before)));
            }
            if let Some(m) = loaded.meeting(w) {
                say(meeting_said(&m, &comes.events));
            }
        }
        if let Some(found) = lives.outside {
            if outside.is_none_or(|o| found[0] < o[0]) {
                outside = Some(found);
            }
        }
        if let Some((node, life)) = lives.soonest {
            if soonest.as_ref().is_none_or(|s| life < s.0) {
                let at = fed.fields.skin.nodes[p.nodes.start + node];
                soonest = Some((life, at.into(), p.name.clone()));
            }
        }
        let mut most = None;
        if several || peak_stay.is_some() {
            let own = turning(&loaded.even(strength)).map_err(refused)?;
            let (degrees, text) = turning_said(&own, &lives, measure);
            text.into_iter().for_each(&mut say);
            most = Some(degrees.to_radians());
            turned.extend(own.iter().map(|d| d.to_radians()));
        }
        if let Some(w) = &lives.worst {
            let safety = w.safety.min(SAFEST);
            if worst.as_ref().is_none_or(|old| safety < old.safety) {
                let at = fed.fields.skin.nodes[p.nodes.start + w.node];
                let told = loaded.told(w, at.into(), error, by_place);
                worst = Some(FatigueValues {
                    turns: most,
                    ..told
                });
            }
        }
        step.life.extend(lives.life.iter().map(|l| l.min(LONGEST)));
        step.damage.extend(&lives.damage);
        (step.fatigue_safety).extend(lives.safety.iter().map(|s| s.min(SAFEST)));
    }
    if judged.is_some() {
        notes.push(left_out_said(outside));
    }
    if let (Some((life, at, name)), Some(w)) = (&soonest, &worst) {
        notes.extend(sooner_said(name, *at, *life, w.life));
    }
    if !turned.is_empty() {
        step.forms.push(FieldValues::plain(&LIFE_TURN, turned));
    }
    Ok(Computed {
        values: Values::Fatigue(worst.ok_or(GONE)?),
        elements: fed.solution.elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: fed.solution.bodies.clone(),
            joints: Vec::new(),
            notes,
        },
        fields: Fields {
            skin: fed.fields.skin.clone(),
            steps: vec![step],
        },
    })
}
