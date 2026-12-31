// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin Part study (docs/design/thin-part-case.md): each body as the shell in
//! the middle of its walls, or as a bar or a solid, welded where the analysis bonds them. What it asks
//! for and gives is `kangal_model::analysis::THIN`.

mod bends;
pub(super) mod bodies;
mod chosen;
mod outcome;
mod plies;
mod seen;
pub(super) mod walls;
mod window;
mod wound;

pub(crate) use seen::{seen, SeenWalls};
pub(super) use walls::{sizes, wall_table};
pub(super) use window::WINDOW;

use super::conditions::{welds, OnEach};
use super::sought::{check, settings, Seeks};
use super::told_first::beside_walls;
use crate::analysis::{bends_far, Analysis, Settings, Study, Support, THIN};
use crate::analysis_bodies::{is_structure, taking};
use crate::analysis_source::Source;
use crate::engines::behaviour::behaviour;
use crate::engines::plies::warmer;
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use crate::mesh_doubts::Doubt;
pub(super) use bodies::Taken;
use kangal_analysis::structure::nonlinear::Behaviour;
use kangal_analysis::thin::mixed::{
    compute_mixed, compute_mixed_buckling, compute_mixed_modes, MixedPart, MixedResult,
};
use kangal_analysis::thin::{
    compute_thin_far, compute_thin_parts, compute_thin_parts_buckling, compute_thin_parts_modes,
    FarAsked, FarWall, ThinPart, ThinResult, Weld,
};
use kangal_analysis::{free_motions, AnalysisError, Watch};
use std::collections::BTreeSet;

struct ThinEngine;

/// Every body with what holds and loads it.
fn parts<'a>(
    job: &'a Job<'a>,
    bodies: &'a [BodyOf<'a>],
    all: &'a [Taken],
    seeks: Seeks,
) -> Result<Vec<MixedPart<'a>>, AnalysisError> {
    let on = OnEach::new(job, bodies);
    let held = on.restraints()?;
    let loads = match seeks {
        Seeks::Frequencies(_) => vec![Vec::new(); bodies.len()],
        _ => on.loads(|n, faces| all[n].area_of(&bodies[n], faces))?,
    };
    let each = bodies.iter().zip(all).zip(held.into_iter().zip(loads));
    each.map(|((body, own), (restraints, loads))| own.part(body, restraints, loads))
        .collect()
}

/// Refuses a single body that its restraints leave free, before its mesh is made.
fn check_held(job: &Job, bodies: &[BodyOf], seeks: Seeks) -> Result<(), AnalysisError> {
    let ([body], false) = (bodies, matches!(seeks, Seeks::Frequencies(_))) else {
        return Ok(());
    };
    let held = OnEach::new(job, bodies).restraints()?;
    match free_motions(&body.solid.solid, &held[0]) {
        0 => Ok(()),
        n => Err(AnalysisError::FreeToMove(n)),
    }
}

/// Refuses faces that are held or loaded beside all walls, by their names: only
/// the mesh knows the walls of a body that is not laid from plies.
fn check_faces(
    job: &Job,
    bodies: &[BodyOf],
    all: &[Taken],
    seeks: Seeks,
) -> Result<(), AnalysisError> {
    let on = OnEach::new(job, bodies);
    let mut asked: Vec<(&str, Vec<Support>)> = (job.study.restraints.iter())
        .map(|r| (r.name.as_str(), on.supports(r)))
        .collect();
    if !matches!(seeks, Seeks::Frequencies(_)) {
        let own = job.study.loads.iter();
        // What acts on the whole body, and the axis it turns about, stand on no wall.
        let own = own.filter(|l| !matches!(on.acts(l), Ok(None)));
        asked.extend(own.map(|l| (l.name.as_str(), on.supports(l))));
    }
    let mut off: Vec<BTreeSet<usize>> = Vec::with_capacity(bodies.len());
    for (n, (body, own)) in bodies.iter().zip(all).enumerate() {
        let faces = asked.iter().flat_map(|(_, s)| on.faces(s).swap_remove(n));
        let faces: BTreeSet<usize> = faces.collect();
        let faces: Vec<usize> = faces.into_iter().collect();
        off.push(match own.walls().filter(|_| !faces.is_empty()) {
            Some(w) => w.mesh.not_taken(&body.solid.solid, &faces)?,
            None => BTreeSet::new(),
        });
    }
    let is_off = |s: &&Support| {
        let one = on.faces(std::slice::from_ref(*s));
        one.iter()
            .zip(&off)
            .any(|(f, off)| f.iter().any(|f| off.contains(f)))
    };
    let mut why = Vec::new();
    for (name, supports) in &asked {
        let beside: Vec<String> = (supports.iter().filter(is_off))
            .map(|s| s.label.clone())
            .collect();
        if !beside.is_empty() {
            why.push(beside_walls(name, &beside));
        }
    }
    match why.is_empty() {
        true => Ok(()),
        false => Err(AnalysisError::Condition(why.join("; "))),
    }
}

/// Why Bends Far does not follow such bodies: `walls`: all are computed as walls,
/// `laid`: some are of plies.
pub(super) fn refused_far(asked: &Settings, walls: bool, laid: bool) -> Option<&'static str> {
    if !bends_far(asked) {
        return None;
    }
    match () {
        _ if !walls => Some(FAR_WALLS),
        _ if laid && warmer(asked) != 0.0 => Some(FAR_WARM),
        _ => None,
    }
}

const FAR_WALLS: &str =
    "Bends Far follows bodies computed as walls only: take bars and solids out, \
                         or compute bars in a Frame study";
const FAR_WARM: &str = "the stresses plies have from hardening are not followed far: set Warmer \
                        than when cured to 0";

/// All bodies as walls, or `None` when one is something else.
fn as_walls<'a>(parts: &[MixedPart<'a>]) -> Option<Vec<ThinPart<'a>>> {
    let wall = |p: &MixedPart<'a>| match p {
        MixedPart::Wall { part, .. } => Some(ThinPart {
            case: part.case.clone(),
            ..*part
        }),
        _ => None,
    };
    parts.iter().map(wall).collect()
}

/// Do plies carry stresses from their hardening?
fn warm_plies(all: &[Taken]) -> bool {
    let own = |t: &Taken| {
        let plies = t.walls().and_then(|w| w.plies.as_ref());
        plies.is_some_and(|p| p.strained)
    };
    all.iter().any(own)
}

/// What of the plies the study takes its walls from cannot be judged, since a
/// strength is missing: the names of the materials, and what of each.
pub(crate) fn plies_not_judged(study: &Study, a: &Analysis, source: &Source) -> Vec<Doubt> {
    let own = study.kind.form().filter(|f| f.of.id == THIN.id);
    let judged = own.is_some_and(|f| {
        let s = &f.settings;
        s.chosen("walls") == "layup" && s.chosen("seeks") == "stresses"
    });
    if !judged {
        return Vec::new();
    }
    let bodies: Vec<_> = match is_structure(a) {
        true => taking(a, source).iter().map(|t| t.solid.feature).collect(),
        false => {
            let own = source.solid(a.mesh_of(study).body);
            own.map(|s| s.feature).into_iter().collect()
        }
    };
    let laid = bodies.into_iter().filter_map(|b| source.layup(b));
    let mut out: Vec<Doubt> = Vec::new();
    for body in laid.filter_map(|l| l.laid.as_ref().ok()) {
        for (name, what) in plies::left_out(body) {
            let own = Doubt::NotJudged(name, what);
            if !out.contains(&own) {
                out.push(own);
            }
        }
    }
    out
}

/// All bodies at rest, and what the bars among them carry.
fn at_rest(
    parts: &[MixedPart],
    welds: &[Weld],
    watch: &mut Watch,
) -> Result<MixedResult, AnalysisError> {
    match as_walls(parts) {
        Some(walls) => Ok(MixedResult {
            all: compute_thin_parts(&walls, welds, watch)?,
            bars: Vec::new(),
        }),
        None => compute_mixed(parts, welds, watch),
    }
}

/// The bodies held as they are, without their loads: what heat leaves in the
/// plies, which does not grow with the loads.
fn unloaded(
    mut parts: Vec<MixedPart>,
    welds: &[Weld],
    watch: &mut Watch,
) -> Result<ThinResult, AnalysisError> {
    for part in &mut parts {
        match part {
            MixedPart::Wall { part, .. } => part.case.loads.clear(),
            MixedPart::Bar(part) => part.loads.clear(),
            MixedPart::Solid(part) => part.loads.clear(),
        }
    }
    // The progress counts one solution.
    let mut own = Watch {
        stage: &mut |_| true,
        stopped: watch.stopped,
    };
    Ok(at_rest(&parts, welds, &mut own)?.all)
}

/// How the walls of each body answer when they bend far, and what is to be said.
fn far_walls(
    job: &Job,
    bodies: &[BodyOf],
    asked: &Settings,
) -> Result<(Vec<FarWall>, Vec<String>), AnalysisError> {
    let of_plies = asked.chosen("walls") == "layup";
    let mut notes = Vec::new();
    if !of_plies && asked.is_on("yields") {
        let mut out = Vec::with_capacity(bodies.len());
        for body in bodies {
            let own = body.material.as_deref();
            let own = own.ok_or(AnalysisError::BadInput("the material"))?;
            // Rubber stays elastic here, and is told.
            let (own, note) = behaviour(own, [true, false], job.kelvin());
            notes.extend(note);
            out.push(match own {
                Behaviour::Plastic(hardening) => {
                    let (points, bends) = (asked.count("points"), bends::cold(job, body, asked));
                    match bends.is_empty() {
                        true => FarWall::Yielding { hardening, points },
                        false => FarWall::Bent {
                            hardening,
                            points,
                            bends,
                        },
                    }
                }
                _ => FarWall::Elastic,
            });
        }
        return Ok((out, notes));
    }
    let own = match asked.is_on("cloth") {
        true => FarWall::Cloth,
        false => FarWall::Elastic,
    };
    Ok((vec![own; bodies.len()], notes))
}

/// All bodies as they bend far.
fn far(
    found: &outcome::Found,
    parts: &[MixedPart],
    welds: &[Weld],
    asked: &Settings,
    watch: &mut Watch,
) -> Outcome {
    let refused = |why: &str| Err(AnalysisError::Condition(why.into()));
    let Some(walls) = as_walls(parts) else {
        return refused(FAR_WALLS);
    };
    if warm_plies(found.taken) {
        return refused(FAR_WARM);
    }
    let (own, notes) = far_walls(found.job, found.bodies, asked)?;
    let how = FarAsked {
        walls: own,
        largest: asked.get("far_step"),
    };
    let mut r = compute_thin_far(&walls, welds, &how, watch)?;
    r.last.notes.extend(notes);
    found.far(r, asked.is_on("every"))
}

impl OnBodies for ThinEngine {
    /// The mesh, the equations and, for stresses, those.
    fn stages(&self, study: &Study) -> usize {
        match study.kind.form().map(|f| Seeks::of(&f.settings)) {
            Some(Seeks::Stresses) => 3,
            _ => 2,
        }
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let asked = settings(job, &THIN)?;
        let seeks = Seeks::of(&asked);
        check(job, seeks)?;
        check_held(job, bodies, seeks)?;
        let mut welds = welds(job);
        welds.iter_mut().for_each(|w| w.gap = asked.get("gap"));
        let mut all = Vec::with_capacity(bodies.len());
        for (n, body) in bodies.iter().enumerate() {
            let made = if n == 0 {
                Taken::of(job, body, &asked, watch)
            } else {
                // The progress has one step for all meshes.
                let mut quiet = |_| true;
                let mut own = Watch {
                    stage: &mut quiet,
                    stopped: watch.stopped,
                };
                Taken::of(job, body, &asked, &mut own)
            };
            all.push(made.map_err(|e| match e {
                AnalysisError::Condition(why) => {
                    AnalysisError::Condition(format!("{}: {why}", body.name))
                }
                e => e,
            })?);
        }
        check_faces(job, bodies, &all, seeks)?;
        let parts = parts(job, bodies, &all, seeks)?;
        let found = outcome::Found {
            job,
            bodies,
            taken: &all,
        };
        Ok(match seeks {
            Seeks::Stresses if bends_far(&asked) => far(&found, &parts, &welds, &asked, watch)?,
            Seeks::Stresses => {
                let r = at_rest(&parts, &welds, watch)?;
                let still = match warm_plies(&all) {
                    true => Some(unloaded(parts, &welds, watch)?),
                    false => None,
                };
                found.stresses(r, still.as_ref(), asked.is_on("every"))?
            }
            Seeks::Frequencies(count) => found.modes(match as_walls(&parts) {
                Some(walls) => compute_thin_parts_modes(&walls, &welds, count, watch)?,
                None => compute_mixed_modes(&parts, &welds, count, watch)?,
            }),
            Seeks::Factors(count) => {
                let r = match as_walls(&parts) {
                    Some(walls) => compute_thin_parts_buckling(&walls, &welds, count, watch)?,
                    None => compute_mixed_buckling(&parts, &welds, count, watch)?,
                };
                found.factors(r, count)
            }
        })
    }
}
