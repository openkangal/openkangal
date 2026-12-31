// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls, bars and solids in one model (docs/design/thin-part-case.md,
//! "Walls, bars and solids in one study").
//!
//! Each body is meshed, held and loaded as its own kind does it: walls by
//! `several.rs`, bars by `bars/`, solids by `solids.rs`. `joins.rs` ties the
//! kinds together on what `ground.rs` finds, `fields.rs` puts the results back
//! in the order of the bodies. They are those of a Thin Part study, so all
//! that reads one reads these.

mod fields;
pub(super) mod ground;
mod joins;
pub(super) mod solids;

pub use super::bars::BarMost;

use super::answers::{reactions, Held};
use super::bars::{bars, most, BarPart};
use super::faces::Faces;
use super::frame::counted;
use super::in_words;
use super::several::{whole, ThinPart, Weld};
use super::studies::{longest_one, ThinBuckling, ThinModes, ThinResult};
use crate::compute::start;
use crate::frequency::Mode;
use crate::structure::leaning::open_rim;
use crate::structure::BucklingShape;
use crate::thin::on_beams::strained;
use crate::{
    AnalysisError, FrequencyResult, Load, Material, Meshed, Restraint, Stage, StaticResult, Watch,
};
use fields::{Kind, View};
use glam::DVec3;
use joins::Body;
use kangal_geom::brep::{FaceId, Solid};
use kangal_shell::pipe::PipeWall;
use kangal_shell::{Load as Own, Model};
use std::ops::Range;

/// A body that is computed as the solid it is.
#[derive(Clone, Debug)]
pub struct SolidPart<'a> {
    /// What it is called in messages.
    pub name: &'a str,
    pub solid: &'a Solid,
    pub mesh: &'a Meshed,
    pub material: Material,
    /// kg/m³.
    pub density: f64,
    /// Those of the whole, in the same order for every body; one without a face
    /// on this body does nothing here.
    pub restraints: Vec<Restraint>,
    pub loads: Vec<Load>,
}

/// A body and what it is taken as.
pub enum MixedPart<'a> {
    Wall {
        part: ThinPart<'a>,
        /// How wide the joint of its ends to a solid is, mm; `None`: as thick
        /// as the wall. A fillet weld on both sides makes it wider.
        joint: Option<f64>,
    },
    Bar(BarPart<'a>),
    Solid(SolidPart<'a>),
}

/// Bodies at rest.
#[derive(Clone, Debug)]
pub struct MixedResult {
    /// All bodies in their order. [`ThinResult::under`] is `u32::MAX` and
    /// [`ThinResult::thickness`] is 0 where there is no wall.
    pub all: ThinResult,
    /// What each bar carries, with its number among the bodies.
    pub bars: Vec<(usize, BarMost)>,
}

/// The area of faces of a solid on its mesh, mm².
pub fn area_of(mesh: &Meshed, faces: &[FaceId]) -> Result<f64, AnalysisError> {
    let nodes = &mesh.mesh.nodes;
    let own = solids::triangles(&mesh.mesh, faces)?.into_iter().map(|t| {
        let [a, b, c] = t.map(|n| DVec3::from(nodes[n as usize]));
        0.5 * (b - a).cross(c - a).length()
    });
    Ok(own.sum())
}

struct Whole<'a> {
    model: Model,
    loads: Vec<Own>,
    /// Of each restraint.
    held: Vec<Vec<Held>>,
    /// Of each body.
    kinds: Vec<Kind>,
    /// The bars with their numbers among the bodies and their beams.
    bars: Vec<(usize, Range<usize>)>,
    /// Of each beam, where it is a pipe that is bent or under pressure.
    pipes: Vec<Option<PipeWall>>,
    notes: Vec<String>,
    walls: Vec<Faces<'a>>,
}

/// The welds between bodies that are all in `own`, with their numbers there.
pub(super) fn among(welds: &[Weld], own: &[usize]) -> Vec<Weld> {
    let number = |b: usize| own.iter().position(|o| *o == b);
    let one = |w: &Weld| {
        let bodies = [number(w.bodies[0])?, number(w.bodies[1])?];
        Some(Weld {
            bodies,
            ..w.clone()
        })
    };
    welds.iter().filter_map(one).collect()
}

fn put_together<'a>(parts: &[MixedPart<'a>], welds: &[Weld]) -> Result<Whole<'a>, AnalysisError> {
    if welds
        .iter()
        .any(|w| w.bodies.iter().any(|b| *b >= parts.len()))
    {
        return Err(AnalysisError::BadInput("the bodies of a weld"));
    }
    let (mut wall_parts, mut bar_parts) = (Vec::new(), Vec::new());
    let (mut of_walls, mut of_bars) = (Vec::new(), Vec::new());
    let mut count = 0;
    for (n, part) in parts.iter().enumerate() {
        count = count.max(match part {
            MixedPart::Wall { part, .. } => part.case.restraints.len(),
            MixedPart::Bar(part) => part.restraints.len(),
            MixedPart::Solid(part) => part.restraints.len(),
        });
        match part {
            MixedPart::Wall { part, .. } => {
                of_walls.push(n);
                wall_parts.push(ThinPart {
                    case: part.case.clone(),
                    ..*part
                });
            }
            MixedPart::Bar(part) => {
                of_bars.push(n);
                bar_parts.push(part.clone());
            }
            MixedPart::Solid(_) => {}
        }
    }
    let mut out = Whole {
        model: Model::default(),
        loads: Vec::new(),
        held: vec![Vec::new(); count],
        kinds: vec![Kind::Solid(0); parts.len()],
        bars: Vec::new(),
        pipes: Vec::new(),
        notes: Vec::new(),
        walls: Vec::new(),
    };
    let mut warm = false;
    let mut firsts = Vec::new();
    if !wall_parts.is_empty() {
        let own = whole(&wall_parts, &among(welds, &of_walls))?;
        // The first in the model: its numbers stay.
        out.model = own.model;
        for (all, held) in out.held.iter_mut().zip(own.held) {
            all.extend(held);
        }
        for load in own.loads {
            match load {
                Own::Free(_) => warm = true,
                load => out.loads.push(load),
            }
        }
        for (n, shells) in of_walls.iter().zip(own.shells) {
            out.kinds[*n] = Kind::Wall(shells);
        }
        firsts = own.starts.iter().map(|s| s.point).collect();
        out.walls = own.walls;
        for part in &wall_parts {
            let own = part.mesh.notes().into_iter();
            out.notes
                .extend(own.map(|note| format!("{}: {note}", part.name)));
        }
    }
    if !bar_parts.is_empty() {
        let own = bars(&bar_parts, &among(welds, &of_bars))?;
        let start = out.model.append(own.model);
        for (all, held) in out.held.iter_mut().zip(own.held) {
            let own = held.into_iter();
            all.extend(own.map(|h| h.behind(start.point, start.spring)));
        }
        for load in own.loads {
            match load {
                Own::Free(_) => warm = true,
                load => out.loads.push(start.load(load)),
            }
        }
        for (n, beams) in of_bars.iter().zip(own.beams) {
            let beams = beams.start + start.beam..beams.end + start.beam;
            out.kinds[*n] = Kind::Bar(beams.clone());
            out.bars.push((*n, beams));
        }
        out.pipes.resize(start.beam, None);
        out.pipes.extend(own.walls);
        out.notes.extend(own.notes);
    }
    for (n, part) in parts.iter().enumerate() {
        if let MixedPart::Solid(part) = part {
            out.kinds[n] = Kind::Solid(out.model.solids.len());
            let own = solids::add(&mut out.model, &mut out.loads, &mut out.held, part);
            warm |= own.map_err(|e| match e {
                AnalysisError::Condition(why) => {
                    AnalysisError::Condition(format!("{}: {why}", part.name))
                }
                e => e,
            })?;
        }
    }
    if warm {
        out.loads.push(Own::Free(1.0));
    }
    let mut walls = out.walls.iter().zip(&firsts);
    let mut bodies = Vec::with_capacity(parts.len());
    for (part, kind) in parts.iter().zip(&out.kinds) {
        bodies.push(match (part, kind) {
            (MixedPart::Wall { joint, .. }, _) => {
                let (faces, first) = walls.next().ok_or(AnalysisError::BadInput("a wall"))?;
                Body::Wall {
                    faces,
                    first: *first,
                    width: *joint,
                }
            }
            (MixedPart::Bar(part), Kind::Bar(beams)) => {
                let own = &out.model.beams[beams.clone()];
                let mut line: Vec<u32> = own.iter().map(|b| b.ends[0]).collect();
                line.extend(own.last().map(|b| b.ends[1]));
                Body::Bar {
                    shape: part.shape,
                    line,
                }
            }
            (MixedPart::Solid(part), Kind::Solid(body)) => Body::Solid {
                part,
                body: *body as u32,
            },
            _ => return Err(AnalysisError::BadInput("a body")),
        });
    }
    let alike = |w: &&Weld| {
        let [a, b] = w.bodies;
        [&of_walls, &of_bars]
            .iter()
            .any(|own| own.contains(&a) && own.contains(&b))
    };
    let own: Vec<Weld> = welds.iter().filter(|w| !alike(w)).cloned().collect();
    joins::join(&mut out.model, &bodies, &own)?;
    Ok(out)
}

/// Bodies of all three kinds that are bonded together, at rest.
pub fn compute_mixed(
    parts: &[MixedPart],
    welds: &[Weld],
    watch: &mut Watch,
) -> Result<MixedResult, AnalysisError> {
    let own = put_together(parts, welds)?;
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let mut found = (own.model.rest(&[own.loads], &stopped)).map_err(in_words)?;
    let rest = found.remove(0);
    let model = own.model;
    start(watch, Stage::Stress)?;
    let verdict = model.judge(&rest).map_err(in_words)?;
    let view = View::new(&model, &own.kinds)?;
    let (stress, solids_off) = view.stress((&model, &rest, &own.pipes), parts, watch)?;
    let displacement = view.moved(&model, rest.values())?;
    let von_mises: Vec<f64> = stress.iter().map(kangal_fe::von_mises).collect();
    if !displacement.iter().all(|d| d.is_finite()) || !von_mises.iter().all(|s| s.is_finite()) {
        return Err(AnalysisError::Solve("the result is not finite".into()));
    }
    let off = match model.shells.is_empty() {
        true => solids_off,
        false => solids_off.max(100.0 * verdict.error),
    };
    let field = StaticResult {
        max_displacement: view.largest(displacement.iter().map(|d| d.length())),
        max_von_mises: view.largest(von_mises.iter().copied()),
        energy: rest.energy,
        applied: rest.load,
        reaction: rest.support,
        reactions: reactions(&model, &rest, &own.held)?,
        error: Some(off),
        skin: view.skin.clone(),
        elements: view.elements,
        nodes: view.nodes.clone(),
        displacement,
        von_mises,
        stress,
    };
    let mut notes = own.notes;
    notes.extend(verdict.remarks.iter().map(|r| r.to_string()));
    let bars = own.bars.iter().filter_map(|(n, beams)| match &parts[*n] {
        MixedPart::Bar(_) => {
            let most = most(&model, beams.clone(), (&rest.beams, &own.pipes));
            Some((*n, most))
        }
        _ => None,
    });
    Ok(MixedResult {
        bars: bars.collect(),
        all: ThinResult {
            field,
            under: view.under.clone(),
            bodies: view.bodies.clone(),
            thickness: view.thickness.clone(),
            verdict,
            model,
            rest,
            notes,
        },
    })
}

/// The lowest `count` frequencies; `parts` without loads.
pub fn compute_mixed_modes(
    parts: &[MixedPart],
    welds: &[Weld],
    count: usize,
    watch: &mut Watch,
) -> Result<ThinModes, AnalysisError> {
    counted(count)?;
    let heavy = |p: &MixedPart| match p {
        MixedPart::Wall { part, .. } => part.density > 0.0,
        MixedPart::Bar(part) => part.density > 0.0,
        MixedPart::Solid(part) => part.density > 0.0,
    };
    if !parts.iter().all(heavy) {
        return Err(AnalysisError::BadInput("the density"));
    }
    let own = put_together(parts, welds)?;
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let found = own.model.vibrate(count, &stopped).map_err(in_words)?;
    let view = View::new(&own.model, &own.kinds)?;
    let mut modes = Vec::with_capacity(found.modes.len());
    for m in &found.modes {
        modes.push(Mode {
            frequency: m.frequency,
            shape: longest_one(view.moved(&own.model, &m.shape)?),
            participation: m.share.to_array(),
        });
    }
    Ok(ThinModes {
        field: FrequencyResult {
            free: 0,
            modes,
            nodes: view.nodes,
            skin: view.skin,
            elements: view.elements,
            // t to kg.
            mass: 1000.0 * found.mass,
        },
        bodies: view.bodies,
        thickness: view.thickness,
        notes: own.notes,
    })
}

/// The lowest `count` factors on the loads at which the bodies buckle.
pub fn compute_mixed_buckling(
    parts: &[MixedPart],
    welds: &[Weld],
    count: usize,
    watch: &mut Watch,
) -> Result<ThinBuckling, AnalysisError> {
    counted(count)?;
    let own = put_together(parts, welds)?;
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let mut on_solids = Vec::new();
    for (part, kind) in parts.iter().zip(&own.kinds) {
        if let (MixedPart::Solid(part), Kind::Solid(body)) = (part, kind) {
            on_solids.extend(solids::pressures(part, *body)?);
        }
    }
    let found = (own.model)
        .buckle_pressed(&own.loads, &on_solids, count, &stopped)
        .map_err(in_words)?;
    let found = strained(found)?;
    let view = View::new(&own.model, &own.kinds)?;
    let (stress, _) = view.stress((&own.model, &found.rest, &own.pipes), parts, watch)?;
    let mut factors = Vec::with_capacity(found.modes.len());
    for m in &found.modes {
        factors.push(BucklingShape {
            factor: m.factor,
            shape: longest_one(view.moved(&own.model, &m.shape)?),
            remainder: m.remainder,
        });
    }
    let mut notes = own.notes;
    if found.keeps {
        notes.push(open_rim(!found.modes.is_empty()).into());
    }
    notes.push(
        "the factor is that of bodies without faults; thin curved walls buckle at a third of it or \
         less"
            .into(),
    );
    Ok(ThinBuckling {
        factors,
        beyond: found.beyond,
        complete: found.complete,
        stress: (stress.iter().map(kangal_fe::von_mises)).fold(0.0, kangal_field::larger),
        elements: view.elements,
        nodes: view.nodes,
        skin: view.skin,
        bodies: view.bodies,
        thickness: view.thickness,
        notes,
    })
}
