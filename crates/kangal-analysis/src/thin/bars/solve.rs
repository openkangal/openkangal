// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars at rest, their frequencies, and the loads that buckle them.

use super::build::{build, named, warps_unevenly, Built};
use super::ground::{Bedded, GroundResult};
use super::pipes::{bends, on_skin, BendResult};
use super::{Asked, BarPart};
use crate::compute::start;
use crate::structure::{BodyRange, BucklingShape};
use crate::thin::answers::reactions;
use crate::thin::frame::counted;
use crate::thin::in_words;
use crate::thin::on_beams::{at_rest, factors, grounds, modes, still, strained};
use crate::thin::several::Weld;
use crate::{AnalysisError, FrequencyResult, Stage, StaticResult, Watch};
use glam::DVec3;
use kangal_shell::pipe::PipeWall;
use kangal_shell::view::beam_skin;
use kangal_shell::{BeamForces, Model, Remark, Section, ShellError};
use std::ops::Range;

/// Stretches a beam is drawn with.
const DRAWN: usize = 2;
/// Places on a beam its stresses are looked at.
const LOOKED: [f64; 3] = [0.0, 0.5, 1.0];

/// The forces inside a bar at a place on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarPlace {
    /// From the first end, mm.
    pub x: f64,
    pub tension: f64,
    /// N·mm, about the two principal axes of the section: the first one bends it
    /// along the axis at [`Section::angle`].
    pub moments: [f64; 2],
    /// Along both principal axes.
    pub across: [f64; 2],
    pub torque: f64,
    /// The largest von Mises stress of the section, with its shear.
    pub von_mises: f64,
}

#[derive(Clone, Debug)]
pub struct BarResult {
    /// At its first end.
    pub section: Section,
    pub length: f64,
    /// By rising `x`; two at a joint, before and behind it.
    pub places: Vec<BarPlace>,
}

impl BarResult {
    /// Where the stress is largest.
    pub fn worst(&self) -> Option<&BarPlace> {
        let own = self.places.iter();
        own.max_by(|a, b| a.von_mises.total_cmp(&b.von_mises))
    }
}

#[derive(Clone, Debug)]
pub struct BarsResult {
    /// On the skin of the bars. Its stress is that along them; the places of
    /// [`BarResult`] have the shear in theirs.
    pub field: StaticResult,
    /// What of the fields belongs to each bar.
    pub bodies: Vec<BodyRange>,
    pub bars: Vec<BarResult>,
    /// Bends of pipes, drawn or laid in.
    pub bends: Vec<BendResult>,
    /// Bars in soil that follows a curve.
    pub ground: Vec<GroundResult>,
    /// Corners of pipes that were taken as stiff, and what a bend there would do.
    pub stiff: Option<String>,
    /// What the user should know, in words.
    pub notes: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct BarsModes {
    pub field: FrequencyResult,
    pub bodies: Vec<BodyRange>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct BarsBuckling {
    pub nodes: Vec<DVec3>,
    pub skin: Vec<[u32; 3]>,
    pub bodies: Vec<BodyRange>,
    pub elements: usize,
    /// By rising factor.
    pub factors: Vec<BucklingShape>,
    /// `false`: fewer than asked for were found though there may be more.
    pub complete: bool,
    pub notes: Vec<String>,
}

/// What of the skin, drawn with `drawn` stretches a beam, belongs to each bar.
pub(super) fn ranges(model: &Model, beams: &[Range<usize>], drawn: usize) -> Vec<BodyRange> {
    let mut last = BodyRange::default();
    let mut out = Vec::with_capacity(beams.len());
    for own in beams {
        let of = |beam: &kangal_shell::Beam| -> usize {
            model.bars[beam.bar]
                .section
                .outline
                .iter()
                .map(Vec::len)
                .sum()
        };
        let around: usize = model.beams[own.clone()].iter().map(of).sum();
        last = BodyRange {
            nodes: last.nodes.end..last.nodes.end + around * (drawn + 1),
            skin: last.skin.end..last.skin.end + 2 * around * drawn,
        };
        out.push(last.clone());
    }
    out
}

pub(super) fn bar(
    part: &BarPart,
    model: &Model,
    forces: &[BeamForces],
    walls: &[Option<PipeWall>],
    own: Range<usize>,
) -> BarResult {
    let mut places = Vec::new();
    let mut from = 0.0;
    for n in own {
        let [a, b] = model.beams[n].ends.map(|p| model.points[p as usize]);
        let length = a.distance(b);
        let f = &forces[n];
        // That of the stretch: a bend is a pipe of its own.
        let section = &model.bars[model.beams[n].bar].section;
        let von_mises = |t: f64| match &walls[n] {
            Some(wall) => wall.von_mises(section, f, t),
            None => f.von_mises(section, t),
        };
        places.extend(LOOKED.map(|t| BarPlace {
            x: from + t * length,
            tension: f.tension,
            moments: f.moment(t),
            across: f.across(t),
            torque: f.torque_at(t),
            von_mises: von_mises(t),
        }));
        from += length;
    }
    BarResult {
        section: part.shape.section.clone(),
        length: from,
        places,
    }
}

/// Why the equations were not solved, with what may be the reason where ends are let go.
fn unsolved<'a>(parts: &'a [BarPart<'a>]) -> impl Fn(ShellError) -> AnalysisError + 'a {
    move |e| match e {
        ShellError::NotHeld if parts.iter().any(|p| !p.hinges.is_empty()) => {
            AnalysisError::Condition(
                "something can move freely: a bar with ends that are let go, or a joint at which \
                 every bar is; leave one bar at each joint without an End Hinge, or hold more"
                    .into(),
            )
        }
        e => in_words(e),
    }
}

/// The remarks in words; that of a twisted beam once for its bar. An open section that
/// changes or bends must not be twisted.
pub(super) fn remarks(
    parts: &[BarPart],
    beams: &[Range<usize>],
    all: &[Remark],
) -> Result<Vec<String>, AnalysisError> {
    let mut out: Vec<String> = Vec::new();
    for remark in all {
        let text = match remark {
            Remark::OpenTwist { beam, .. } => {
                let bar = beams.iter().position(|own| own.contains(beam)).unwrap_or(0);
                if warps_unevenly(parts[bar].shape) {
                    return Err(named(
                        parts[bar].name,
                        "it has an open section that changes or bends along it, and it is twisted: \
                         beams do not know how that warps; compute it as a Thin Part",
                    ));
                }
                format!(
                    "{} has an open section and is twisted: how far depends on whether its ends \
                     can warp, so check what is said about them",
                    parts[bar].name
                )
            }
            r => r.to_string(),
        };
        if !out.contains(&text) {
            out.push(text);
        }
    }
    Ok(out)
}

/// Bars at rest. Restraints stand on their ends, or are elastic; loads stand on
/// any face.
pub fn compute_bars(
    parts: &[BarPart],
    welds: &[Weld],
    how: impl Into<Asked>,
    watch: &mut Watch,
) -> Result<BarsResult, AnalysisError> {
    let Built {
        mut model,
        loads,
        held,
        beams,
        walls,
        bends: bent,
        ground,
        stiff,
        mut notes,
    } = build(parts, welds, &how.into(), &[])?;
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let mut in_ground = Vec::new();
    let mut extra = DVec3::ZERO;
    let rest = if ground.is_empty() {
        let mut found = model.rest(&[loads], &stopped).map_err(unsolved(parts))?;
        found.remove(0)
    } else {
        let bedded = Bedded {
            model: &model,
            loads: &loads,
            ground: &ground,
            stopped: &stopped,
        };
        let settled = bedded.rest()?;
        in_ground = bedded.results(&settled)?;
        extra = settled.extra;
        model = settled.model;
        settled.rest
    };
    start(watch, Stage::Stress)?;
    let verdict = model.judge(&rest).map_err(in_words)?;
    notes.extend(remarks(parts, &beams, &verdict.remarks)?);
    let answers = reactions(&model, &rest, &held)?;
    let skin = beam_skin(&model, rest.values(), &rest.beams, DRAWN).map_err(in_words)?;
    let mut field = at_rest(&model, &rest, &skin, answers);
    on_skin(&model, &rest.beams, &walls, &skin, &mut field);
    // Loads that stood for the curves of the soil are its answer.
    field.applied -= extra;
    field.reaction += extra;
    if !field.displacement.iter().all(|d| d.is_finite()) {
        return Err(AnalysisError::Solve("the result is not finite".into()));
    }
    let bars = parts.iter().zip(&beams);
    Ok(BarsResult {
        bars: bars
            .map(|(p, own)| bar(p, &model, &rest.beams, &walls, own.clone()))
            .collect(),
        bodies: ranges(&model, &beams, DRAWN),
        bends: bends(&model, &rest.beams, &walls, &bent),
        ground: in_ground,
        stiff,
        field,
        notes,
    })
}

/// Soil that follows a curve has no one stiffness.
pub(super) fn refuse_curves(built: &Built) -> Result<(), AnalysisError> {
    if built.ground.is_empty() {
        return Ok(());
    }
    Err(AnalysisError::Condition(
        "clay follows a curve, which only stresses without Bends Far follow: take an even bed"
            .into(),
    ))
}

/// The lowest `count` frequencies; loads do not count.
pub fn compute_bars_modes(
    parts: &[BarPart],
    welds: &[Weld],
    how: impl Into<Asked>,
    count: usize,
    watch: &mut Watch,
) -> Result<BarsModes, AnalysisError> {
    counted(count)?;
    if !parts.iter().all(|p| p.density > 0.0) {
        return Err(AnalysisError::BadInput("the density"));
    }
    let built = build(parts, welds, &how.into(), &[])?;
    refuse_curves(&built)?;
    let Built {
        model,
        beams,
        stiff,
        mut notes,
        ..
    } = built;
    notes.extend(stiff);
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let found = model.vibrate(count, &stopped).map_err(unsolved(parts))?;
    let skin = still(&model, DRAWN)?;
    Ok(BarsModes {
        field: FrequencyResult {
            modes: modes(&model, &found, DRAWN)?,
            nodes: skin.points,
            skin: skin.triangles,
            elements: model.beams.len(),
            // t to kg.
            mass: 1000.0 * found.mass,
            free: 0,
        },
        bodies: ranges(&model, &beams, DRAWN),
        notes,
    })
}

/// The lowest `count` factors on the loads at which the bars buckle.
pub fn compute_bars_buckling(
    parts: &[BarPart],
    welds: &[Weld],
    how: impl Into<Asked>,
    count: usize,
    watch: &mut Watch,
) -> Result<BarsBuckling, AnalysisError> {
    counted(count)?;
    if let Some(p) = parts.iter().find(|p| warps_unevenly(p.shape)) {
        return Err(named(
            p.name,
            "it has an open section that changes or bends along it: how such a bar gives way \
             sideways beams do not know; compute it as a Thin Part",
        ));
    }
    let built = build(parts, welds, &how.into(), &[])?;
    refuse_curves(&built)?;
    let Built {
        model,
        loads,
        beams,
        stiff,
        mut notes,
        ..
    } = built;
    notes.extend(stiff);
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let found = model
        .buckle(&loads, count, &stopped)
        .map_err(unsolved(parts))?;
    let found = strained(found)?;
    notes.extend(grounds(&model));
    let skin = still(&model, DRAWN)?;
    Ok(BarsBuckling {
        factors: factors(&model, &found, DRAWN)?,
        complete: found.complete,
        bodies: ranges(&model, &beams, DRAWN),
        elements: model.beams.len(),
        nodes: skin.points,
        skin: skin.triangles,
        notes,
    })
}
