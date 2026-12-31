// SPDX-License-Identifier: AGPL-3.0-or-later
//! A study of heat whose walls a flow passes (docs/design/heat.md, "With a
//! flow"): the films of a flow case as a condition, and the two computed in
//! turns until the walls have one temperature.

use super::{flow, BodyOf, Fed, Job, Telling};
use crate::analysis::{ItemId, Study, FILM};
use crate::analysis_bodies::is_structure;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::forms::in_turns;
use kangal_analysis::flow::{AtWall, Does, FlowRoom, OfWalls, WallState};
use kangal_analysis::heat::{
    film_by_place, settle_part_with_flow, FaceAction, HeatCondition, HeatResult, HeatStructure,
    Moment, WithFlow, WithFlowOptions,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::{AnalysisError, Meshed, Watch};

/// The flow that goes into the study.
pub(super) struct Wet {
    pub study: ItemId,
    /// The number of its condition.
    pub condition: usize,
    pub both_ways: bool,
    /// Where the rounds begin, K.
    begin: f64,
}

fn refused(why: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

/// The study `fed` comes from, when it is about the same bodies.
pub(super) fn about_the_same<'a>(job: &Job<'a>, fed: &Fed) -> Result<&'a Study, AnalysisError> {
    let from = job.a.study(fed.input.from);
    let from = from.ok_or(AnalysisError::BadInput("another study"))?;
    let shown = |s| job.a.mesh_of(s).body;
    if !is_structure(job.a) && shown(from) != shown(job.study) {
        return Err(refused(format!("{} is about another solid", from.name)));
    }
    Ok(from)
}

/// Puts the films of the flow on `structure`, whose bodies are `bodies` in
/// number; none when no flow goes into the study. Faces that already have a
/// temperature or a film keep it.
pub(super) fn wet(
    job: &Job,
    bodies: usize,
    structure: &mut HeatStructure,
) -> Result<Option<Wet>, AnalysisError> {
    let Some(fed) = job.fed.iter().find(|f| f.input.what == FILM) else {
        return Ok(None);
    };
    let from = about_the_same(job, fed)?;
    let walls = fed.fields.steps.last().and_then(|s| s.walls.as_deref());
    let walls = walls.ok_or_else(|| {
        refused(format!(
            "{} has kept nothing of its walls: compute it again",
            from.name
        ))
    })?;
    let faces = free_faces(walls, bodies, structure);
    if faces.is_empty() {
        return Err(refused(format!(
            "{} touches no face that is free: all have a temperature or a film of their own",
            from.name
        )));
    }
    let warm = &walls.around;
    let begin = warm.iter().sum::<f64>() / warm.len().max(1) as f64;
    structure.conditions.push(HeatCondition {
        name: from.name.clone(),
        action: film_by_place(walls, &faces)?,
        faces,
    });
    Ok(Some(Wet {
        study: from.id,
        condition: structure.conditions.len() - 1,
        both_ways: fed.input.both_ways,
        begin,
    }))
}

/// The faces the fluid touches, each once, without those of `structure` that
/// have a temperature or a film.
fn free_faces(walls: &WallState, bodies: usize, structure: &HeatStructure) -> Vec<BodyFace> {
    let has_own = |f: &BodyFace| {
        structure.conditions.iter().any(|c| {
            let holds = matches!(
                c.action,
                FaceAction::Temperature(_)
                    | FaceAction::TemperatureBy(..)
                    | FaceAction::Convection { .. }
                    | FaceAction::NaturalConvection { .. }
                    | FaceAction::ConvectionBy(_)
                    | FaceAction::ConvectionOver(_)
            );
            holds && c.faces.contains(f)
        })
    };
    let mut all: Vec<(u32, u32)> = walls.pieces.iter().map(|p| (p.body, p.face)).collect();
    all.sort_unstable();
    all.dedup();
    all.into_iter()
        .map(|(body, face)| BodyFace {
            body: body as usize,
            face: face as usize,
        })
        .filter(|f| f.body < bodies && !has_own(f))
        .collect()
}

/// Computes the heat of the part under given conditions.
pub(super) type PartHeat<'a> =
    dyn FnMut(&HeatStructure, &mut Watch) -> Result<HeatResult, AnalysisError> + 'a;

/// The part and the flow in agreement; `part` computes the part.
pub(super) fn settled(
    job: &Job,
    structure: &HeatStructure,
    wet: &Wet,
    meshed: &[&Meshed],
    watch: &mut Watch,
    part: &mut PartHeat,
) -> Result<HeatResult, AnalysisError> {
    let study = job.a.study(wet.study);
    let study = study.ok_or(AnalysisError::BadInput("the flow"))?;
    super::heat_places::refuse_beside_a_flow(structure)?;
    let of_flow = Job {
        a: job.a,
        study,
        source: job.source,
        fed: Vec::new(),
        meshes_from: Vec::new(),
        brought: Vec::new(),
        last: None,
        earlier: None,
        rounds: Default::default(),
        telling: Telling {
            line: String::new(),
            before: job.telling.before,
        },
    };
    let options = WithFlowOptions::default();
    let stopped = watch.stopped;
    let mut settle = |stream: &mut OfWalls| {
        settle_part_with_flow(
            structure,
            wet.condition,
            meshed,
            wet.begin,
            &options,
            watch,
            part,
            stream,
        )
    };
    let both = match study.kind.flowing() {
        Some(own) => with_room(&of_flow, own.warms_solid(), structure, stopped, &mut settle)?,
        None => {
            let given: Vec<(BodyFace, f64)> = (even(structure))
                .flat_map(|(faces, kelvin)| faces.iter().map(move |f| (*f, kelvin)))
                .collect();
            in_turns(&of_flow, &given, stopped, &mut settle)?
        }
    };
    let mut out = both.heat;
    out.notes.push(format!(
        "{} was computed {} times with the temperatures of the walls until both agreed. Its own \
         results are those of the walls as it has them",
        study.name,
        both.changes.len()
    ));
    let whole = out.flows.conditions.get(wet.condition).copied();
    let whole = whole.unwrap_or(0.0).abs();
    if both.left.abs() > 0.02 * whole {
        out.notes.push(format!(
            "{:.1} % of the heat between the part and {} does not balance: finer cells and elements \
             at the walls tell more",
            100.0 * both.left.abs() / whole.max(f64::MIN_POSITIVE),
            study.name
        ));
    }
    Ok(out)
}

/// The faces of the part that have a temperature from the start on, K.
fn even<'a>(structure: &'a HeatStructure<'_>) -> impl Iterator<Item = (&'a [BodyFace], f64)> {
    structure.conditions.iter().filter_map(|c| match &c.action {
        FaceAction::Temperature(kelvin) => Some((&c.faces[..], kelvin.at(Moment::From(0.0)))),
        _ => None,
    })
}

/// Hands `settle` the flow in the room of `job`, to be computed for any temperature of the
/// walls.
fn with_room(
    job: &Job,
    warms_solid: bool,
    structure: &HeatStructure,
    stopped: fn() -> bool,
    settle: &mut dyn FnMut(&mut OfWalls) -> Result<WithFlow, AnalysisError>,
) -> Result<WithFlow, AnalysisError> {
    if warms_solid {
        return Err(refused(format!(
            "{} computes the heat in the bodies itself: switch that off there, or do not compute it \
             again here",
            job.study.name
        )));
    }
    let bodies = job.bodies()?;
    // The room knows only the bodies that are walls.
    let (kept, zones) = flow::parted_as_drawn(job, &bodies)?;
    let walls: Vec<BodyOf> = kept.iter().map(|b| bodies[*b].clone()).collect();
    let in_room = |body: usize| kept.iter().position(|b| *b == body);
    let mut case = flow::case(job, &walls, zones)?;
    if case.time.is_some() {
        return Err(refused(format!(
            "{} runs over time: only a steady flow can be computed in turns with the part",
            job.study.name
        )));
    }
    // Here the study of heat says how warm the walls are.
    case.walls.retain(|w| !is_warmth(&w.does));
    case.walls
        .extend(even(structure).filter_map(|(faces, kelvin)| {
            let faces = faces.iter().filter_map(|f| {
                let body = in_room(f.body)?;
                Some(BodyFace { body, ..*f })
            });
            let faces: Vec<BodyFace> = faces.collect();
            (!faces.is_empty()).then(|| AtWall {
                faces,
                does: Does::Temperature(kelvin - ZERO_CELSIUS),
            })
        }));
    // The rounds have no end that could be told: only stopping counts.
    let mut inner = Watch {
        stage: &mut |_| true,
        stopped,
    };
    let room = FlowRoom::new(&case, &mut inner)?;
    let mut last = None;
    let mut stream = |walls: &WallState| {
        let mut walls = walls.clone();
        for piece in &mut walls.pieces {
            let own = in_room(piece.body as usize);
            piece.body = own.ok_or(AnalysisError::BadInput("the walls of the flow"))? as u32;
        }
        let found = room.solve(Some(&walls), last.take(), &mut inner)?;
        last = Some(found.as_start());
        let mut out = room.at_walls(&found);
        for piece in &mut out.pieces {
            piece.body = kept[piece.body as usize] as u32;
        }
        Ok(out)
    };
    settle(&mut stream)
}

/// Does it say how warm a wall is, or what heat passes it?
fn is_warmth(does: &Does) -> bool {
    matches!(
        does,
        Does::Temperature(_) | Does::Flux(_) | Does::Heat(_) | Does::Film(..)
    )
}
