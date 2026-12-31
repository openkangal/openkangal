// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin parts in a blow: they fly against a hard flat wall, or a rigid block
//! strikes them. Their walls bend far, yield, fold and touch each other; the
//! motion is followed by `kangal-impact` (docs/design/walls-in-a-blow.md).
//! Bodies that are not thin go along as solids, long ones as bars or ropes
//! (`bars.rs`). `study.rs` makes the study of the
//! engine, `stands.rs` reads the restraints, `joins.rs` joins solids to the rest and
//! `drawn.rs` draws all of it.

mod bars;
mod drawn;
mod joins;
mod stands;
mod study;

use super::mixed::MixedPart;
use super::several::Weld;
use super::studies::mesh_notes;
use super::{ThinPart, Wall};
use crate::compute::{largest, start};
use crate::off_face::{self, Own};
use crate::structure::BodyRange;
use crate::{AnalysisError, Stage, StaticResult, Watch};
use drawn::{skin, Drawn};
use glam::DVec3;
use kangal_fe::nonlinear::Hardening;
use kangal_impact::{run, Ending, Outcome, Progress};
use study::study;

/// What meets the parts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Striker {
    /// They fly, all with the same speed, against a flat wall without end.
    Wall,
    /// A rigid flat block of this mass, kg, flies against them and does not tilt.
    Block { mass: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct BlowAsked {
    pub striker: Striker,
    /// The way of what flies; any length.
    pub toward: DVec3,
    /// mm/s.
    pub speed: f64,
    pub friction: f64,
    /// The curve of each body by which it yields; `None`: it stays elastic.
    pub yields: Vec<Option<Hardening>>,
    /// Which bodies are ropes: bars that only pull. None when it is empty.
    pub ropes: Vec<bool>,
    /// Places through the thickness.
    pub points: usize,
    /// How long it is followed, s.
    pub time: f64,
    /// Points of the history and kept states.
    pub samples: usize,
    pub frames: usize,
}

/// One moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BlowMoment {
    /// s.
    pub time: f64,
    /// Between the parts and what they hit, N: the mean since the moment before.
    pub force: f64,
    /// Energies, N mm: of all motion, kept by elastic strain and by contacts, and
    /// taken by yielding and friction.
    pub motion: f64,
    pub kept: f64,
    pub taken: f64,
    /// How far the block has come, mm; 0 without one.
    pub way: f64,
}

/// A state that is kept.
#[derive(Clone, Debug)]
pub struct BlowState {
    pub time: f64,
    /// On both sides of the walls and all through the solids.
    pub field: StaticResult,
    pub plastic_strain: Vec<f64>,
}

#[derive(Clone, Debug)]
pub struct ThinBlow {
    pub states: Vec<BlowState>,
    pub history: Vec<BlowMoment>,
    pub bodies: Vec<BodyRange>,
    /// Of the wall at each node, mm; 0 in others.
    pub thickness: Vec<f64>,
    /// The energy that is missing or too much, as a part of what was given.
    pub off: f64,
    /// It ended before its time: why, in words.
    pub early: Option<String>,
    /// Gaps that begin smaller than they are drawn, in words.
    pub warnings: Vec<String>,
    /// What the user should know, in words.
    pub notes: Vec<String>,
}

impl ThinBlow {
    /// The mean force over the way of the block, N: what the parts took of its
    /// motion until it had come furthest, over that way. `None` without a way.
    pub fn mean_force(&self) -> Option<f64> {
        let mut work = 0.0;
        let mut best = (0.0, 0.0);
        for w in self.history.windows(2) {
            work += w[1].force * (w[1].way - w[0].way);
            if w[1].way > best.0 {
                best = (w[1].way, work);
            }
        }
        (best.0 > 0.0).then(|| best.1 / best.0)
    }
}

fn refuse<T>(what: impl Into<String>) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(what.into()))
}

fn check(parts: &[MixedPart], asked: &BlowAsked) -> Result<DVec3, AnalysisError> {
    let positive = |v: f64| v > 0.0 && v.is_finite();
    let Some(toward) = asked.toward.try_normalize() else {
        return refuse("the way of what flies needs a direction");
    };
    if !positive(asked.speed) || !positive(asked.time) {
        return refuse("a blow needs a speed and a time above zero");
    }
    if let Striker::Block { mass } = asked.striker {
        if !positive(mass) {
            return refuse("the block needs a mass above zero");
        }
    }
    if asked.yields.len() != parts.len() || parts.is_empty() {
        return Err(AnalysisError::BadInput("how the walls yield"));
    }
    for part in parts {
        let (name, density, loads) = match part {
            MixedPart::Wall { part, .. } => {
                if !matches!(part.case.wall, Wall::Even { .. }) {
                    return refuse(format!(
                        "{}: walls of plies are not followed in a blow, only those of one material",
                        part.name
                    ));
                }
                (part.name, part.density, &part.case.loads)
            }
            MixedPart::Solid(part) => (part.name, part.density, &part.loads),
            MixedPart::Bar(part) => (part.name, part.density, &part.loads),
        };
        if !loads.is_empty() {
            return refuse("no load acts beside a blow on thin parts");
        }
        if !positive(density) {
            return refuse(format!("{name} needs a density"));
        }
    }
    Ok(toward)
}

/// The notes of the meshes of the walls.
fn wall_notes(parts: &[MixedPart]) -> Vec<String> {
    let walls = parts.iter().filter_map(|p| match p {
        MixedPart::Wall { part, .. } => Some(ThinPart {
            case: part.case.clone(),
            ..*part
        }),
        _ => None,
    });
    mesh_notes(&walls.collect::<Vec<_>>())
}

fn standing<'a>(part: &'a MixedPart<'_>) -> Own<'a> {
    let (name, solid, mesh) = match part {
        MixedPart::Wall { part, .. } => (part.name, part.case.solid, None),
        MixedPart::Bar(part) => (part.name, part.solid, None),
        MixedPart::Solid(part) => (part.name, part.solid, Some(&*part.mesh.mesh)),
    };
    Own { name, solid, mesh }
}

/// The gaps that begin smaller than drawn. `apart` counts the bodies as the engine
/// does, `seats` says where each part is among them.
fn too_near(parts: &[MixedPart], seats: &[usize], apart: &[[usize; 2]]) -> Vec<String> {
    let own: Vec<Own> = parts.iter().map(standing).collect();
    let part = |seat: usize| seats.iter().position(|s| *s == seat);
    let apart = (apart.iter()).filter_map(|[a, b]| Some([part(*a)?, part(*b)?]));
    off_face::warnings(&own, &apart.collect::<Vec<_>>())
}

/// Follows a blow on welded bodies: walls, bars and solids. `progress` is told at every
/// point of the history; `false` ends it.
pub fn compute_thin_blow(
    parts: &[MixedPart],
    welds: &[Weld],
    asked: &BlowAsked,
    watch: &mut Watch,
    progress: &mut dyn FnMut(&Progress) -> bool,
) -> Result<ThinBlow, AnalysisError> {
    let toward = check(parts, asked)?;
    let mut made = study(parts, welds, asked, toward)?;
    let warnings = too_near(parts, &made.seats, &made.study.apart);
    start(watch, Stage::Solve)?;
    let mut own = kangal_impact::Watch {
        progress,
        stopped: &watch.stopped,
    };
    let out = run(&made.study, &mut own).map_err(|e| AnalysisError::Condition(e.to_string()))?;
    if out.ending == Ending::Stopped {
        return Err(AnalysisError::Stopped);
    }
    let mut bonds = made.bonds.iter().zip(&out.bonded);
    if let Some((name, _)) = bonds.find(|b| *b.1 == 0) {
        return refuse(format!("{name}: its faces do not lie on each other"));
    }
    start(watch, Stage::Stress)?;
    let mut lines = std::mem::take(&mut made.lines).into_iter();
    let drawn = parts.iter().filter_map(|p| Drawn::of(p, &mut lines));
    let drawn: Vec<Drawn> = drawn.collect();
    let mut told = wall_notes(parts);
    told.append(&mut made.notes);
    let verdict = out.verdict();
    told.extend(verdict.doubts.iter().map(ToString::to_string));
    let (skin, bodies) = skin(&drawn);
    let nodes: Vec<DVec3> = drawn.iter().flat_map(Drawn::nodes).collect();
    let each = (out.frames.iter()).map(|f| state(f, &made.seats, &drawn, (&nodes, &skin)));
    let states: Result<Vec<BlowState>, AnalysisError> = each.collect();
    Ok(ThinBlow {
        states: states?,
        history: history(&out, asked, toward),
        bodies,
        thickness: drawn.iter().flat_map(Drawn::thickness).collect(),
        off: out.balance().share(),
        early: early(&out, parts, &made.seats),
        warnings,
        notes: told,
    })
}

fn state(
    frame: &kangal_impact::Frame,
    seats: &[usize],
    drawn: &[Drawn],
    (nodes, skin): (&[DVec3], &[[u32; 3]]),
) -> Result<BlowState, AnalysisError> {
    let own = || seats.iter().map(|s| &frame.bodies[*s]).zip(drawn);
    let displacement: Vec<DVec3> = own().flat_map(|(f, d)| d.moved(f)).collect();
    let stress: Vec<[f64; 6]> = own().flat_map(|(f, d)| d.stress(f)).collect();
    let von_mises: Vec<f64> = stress.iter().map(kangal_fe::von_mises).collect();
    if !displacement.iter().all(|d| d.is_finite()) || !von_mises.iter().all(|v| v.is_finite()) {
        return Err(AnalysisError::Solve("the result is not finite".into()));
    }
    Ok(BlowState {
        time: frame.time,
        plastic_strain: own().flat_map(|(f, d)| d.plastic(f)).collect(),
        field: StaticResult {
            max_displacement: largest(nodes, displacement.iter().map(|d| d.length())),
            max_von_mises: largest(nodes, von_mises.iter().copied()),
            energy: 0.0,
            applied: DVec3::ZERO,
            reaction: DVec3::ZERO,
            reactions: Vec::new(),
            error: None,
            skin: skin.to_vec(),
            elements: drawn.iter().map(Drawn::elements).sum(),
            nodes: nodes.to_vec(),
            displacement,
            von_mises,
            stress,
        },
    })
}

fn history(out: &Outcome, asked: &BlowAsked, toward: DVec3) -> Vec<BlowMoment> {
    let speed = |h: &kangal_impact::HistoryPoint| DVec3::from_array(h.speed[0]).dot(toward);
    let mut all = Vec::with_capacity(out.history.len());
    let mut before: Option<&kangal_impact::HistoryPoint> = None;
    for h in &out.history {
        let force = match (asked.striker, before) {
            (Striker::Wall, _) => {
                (h.floors.first()).map_or(0.0, |f| DVec3::from_array(*f).length())
            }
            (Striker::Block { mass }, Some(last)) => {
                let time = h.time - last.time;
                1e-3 * mass * (speed(last) - speed(h)) / time.max(f64::MIN_POSITIVE)
            }
            _ => 0.0,
        };
        let e = &h.energies;
        let way = h.watched.first();
        all.push(BlowMoment {
            time: h.time,
            force,
            motion: e.kinetic,
            kept: e.elastic + e.contact,
            taken: e.plastic + e.friction,
            way: way.map_or(0.0, |w| DVec3::from_array(w[0]).dot(toward)),
        });
        before = Some(h);
    }
    all
}

/// Why it ended before its time.
fn early(out: &Outcome, parts: &[MixedPart], seats: &[usize]) -> Option<String> {
    let name = |body: usize| {
        let own = seats.iter().position(|s| *s == body);
        own.map_or("the block", |n| match &parts[n] {
            MixedPart::Wall { part, .. } => part.name,
            MixedPart::Solid(part) => part.name,
            MixedPart::Bar(part) => part.name,
        })
    };
    let place = |at: &[f64; 3]| format!("({:.1}, {:.1}, {:.1})", at[0], at[1], at[2]);
    match &out.ending {
        Ending::Crushed(at) => Some(format!(
            "an element of {} was pressed to nothing at {} of the part as drawn: take smaller \
             elements",
            name(at.body),
            place(&at.at)
        )),
        Ending::BeyondCurve { at, last } => Some(format!(
            "{} was strained beyond the end of its stress-strain curve ({:.1} %) at {} of the part \
             as drawn: nothing tears here, so nothing is told of what follows",
            name(at.body),
            100.0 * last,
            place(&at.at)
        )),
        Ending::Unstable => Some("the numbers grew without bound: take smaller elements".into()),
        Ending::NoAnswer { fault, .. } => Some(format!("a material gave no answer: {fault}")),
        Ending::Complete | Ending::Left | Ending::Stopped => None,
    }
}
