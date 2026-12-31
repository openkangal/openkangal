// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars bent far, and ropes among them (docs/design/frame-case.md, "Bent far" and
//! "Ropes").

use super::build::{build, Built};
use super::pipes::{bends, on_skin, refuse_far};
use super::solve::{bar, ranges, refuse_curves, remarks};
use super::{Asked, BarPart, BarResult, BarsResult};
use crate::compute::start;
use crate::thin::answers::{reactions, Held};
use crate::thin::far::{checked, said};
use crate::thin::on_beams::at_rest;
use crate::thin::several::Weld;
use crate::thin::{in_words, FarKept, FarWay};
use crate::{AnalysisError, Stage, StaticResult, Watch};
use kangal_shell::far::{Far, FarState, Rope};
use kangal_shell::pipe::PipeWall;
use kangal_shell::{Model, Remark};

/// Stretches a beam is drawn with, and one that a rope hangs over.
const DRAWN: usize = 2;
const DRAWN_ROPE: usize = 24;

/// What a rope does in the last state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RopeResult {
    /// Which of the bars it is.
    pub bar: usize,
    /// Without a pull, mm.
    pub length: f64,
    /// At both ends, N.
    pub pulls: [f64; 2],
    /// Off the straight line between two joints, mm.
    pub sag: f64,
}

#[derive(Clone, Debug)]
pub struct BarsFar {
    /// The last state that was reached.
    pub last: BarsResult,
    pub ropes: Vec<RopeResult>,
    /// Those kept on the way, the last one with them; not the start.
    pub kept: Vec<FarKept>,
    pub way: FarWay,
}

/// Bends bars under their loads, step by step. `ropes`: for each bar how much
/// longer it is than drawn, as a part of its length, when it only pulls.
pub fn compute_bars_far(
    parts: &[BarPart],
    welds: &[Weld],
    how: impl Into<Asked>,
    ropes: &[Option<f64>],
    largest: f64,
    watch: &mut Watch,
) -> Result<BarsFar, AnalysisError> {
    let usable = |longer: &f64| *longer > -0.5 && longer.is_finite();
    if ropes.len() != parts.len()
        || !ropes.iter().flatten().all(usable)
        || !(largest > 0.0 && largest <= 1.0)
    {
        return Err(AnalysisError::BadInput("how the bars bend"));
    }
    if parts.iter().any(|p| !p.hinges.is_empty()) {
        return Err(AnalysisError::Condition(
            "ends that are let go are not followed far: take the End Hinges out, or switch Bends \
             Far off"
                .into(),
        ));
    }
    let pulls_only: Vec<bool> = ropes.iter().map(Option::is_some).collect();
    refuse_far(parts)?;
    let built = build(parts, welds, &how.into(), &pulls_only)?;
    refuse_curves(&built)?;
    let Built {
        model,
        loads,
        held,
        beams,
        walls,
        bends: bent_pipes,
        stiff,
        mut notes,
        ..
    } = built;
    if !bent_pipes.is_empty() {
        notes.push(
            "bends of pipes keep the softness of small loads: under large ones that close them \
             they are up to a quarter softer still"
                .into(),
        );
    }
    let mut far = Far {
        ropes: vec![None; model.beams.len()],
        largest,
        first: largest.min(Far::default().first),
        ..Far::default()
    };
    for (own, longer) in beams.iter().zip(ropes) {
        let Some(longer) = longer else { continue };
        for n in own.clone() {
            let [a, b] = model.beams[n].ends.map(|p| model.points[p as usize]);
            let bar = &model.bars[model.beams[n].bar];
            far.ropes[n] = Some(Rope {
                length: a.distance(b) * (1.0 + longer),
                stiffness: bar.young * bar.section.area,
            });
        }
    }
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let bent = model
        .bend_far(&loads, &far, &mut |_| !stopped(), &stopped)
        .map_err(in_words)?;
    checked(&bent)?;
    start(watch, Stage::Stress)?;
    let verdict = model.judge(&bent.last().rest).map_err(in_words)?;
    let own: Vec<Remark> = said(&verdict.remarks).cloned().collect();
    notes.extend(remarks(parts, &beams, &own)?);
    let drawn = match pulls_only.contains(&true) {
        true => DRAWN_ROPE,
        false => DRAWN,
    };
    let mut kept = Vec::with_capacity(bent.states.len());
    for state in bent.states.iter().skip(1) {
        kept.push(FarKept {
            part: state.part,
            field: field(&model, state, &held, &walls, drawn)?,
            plastic_strain: Vec::new(),
        });
    }
    let last = kept
        .last()
        .ok_or(AnalysisError::BadInput("the states kept"))?;
    let bars: Vec<BarResult> = (parts.iter().zip(&beams))
        .map(|(p, own)| bar(p, &model, &bent.last().rest.beams, &walls, own.clone()))
        .collect();
    let of_ropes = (0..parts.len()).filter(|n| pulls_only[*n]).map(|bar| {
        let mut out = RopeResult {
            bar,
            length: 0.0,
            pulls: [0.0; 2],
            sag: 0.0,
        };
        for (k, n) in beams[bar].clone().enumerate() {
            out.length += far.ropes[n].map_or(0.0, |r| r.length);
            if let Some((pulls, sag)) = bent.last().rope(n) {
                if k == 0 {
                    out.pulls[0] = pulls[0];
                }
                out.pulls[1] = pulls[1];
                out.sag = out.sag.max(sag);
            }
        }
        out
    });
    Ok(BarsFar {
        ropes: of_ropes.collect(),
        last: BarsResult {
            field: last.field.clone(),
            bodies: ranges(&model, &beams, drawn),
            bars,
            bends: bends(&model, &bent.last().rest.beams, &walls, &bent_pipes),
            ground: Vec::new(),
            stiff,
            notes,
        },
        kept,
        way: FarWay::of(&bent),
    })
}

fn field(
    model: &Model,
    state: &FarState,
    held: &[Vec<Held>],
    walls: &[Option<PipeWall>],
    drawn: usize,
) -> Result<StaticResult, AnalysisError> {
    let now = state.now(model);
    let answers = reactions(&now, &state.rest, held)?;
    let skin = state.beam_skin(model, drawn).map_err(in_words)?;
    // The stress lies along the beams as they are now.
    let mut field = at_rest(&now, &state.rest, &skin, answers);
    // How the pipe is stressed goes by the axes it has, as it is drawn.
    on_skin(model, &state.rest.beams, walls, &skin, &mut field);
    match field.displacement.iter().all(|d| d.is_finite()) {
        true => Ok(field),
        false => Err(AnalysisError::Solve("the result is not finite".into())),
    }
}
