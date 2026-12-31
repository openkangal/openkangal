// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin parts at rest, their frequencies, and the loads that buckle them.

use super::answers::{reactions, Held};
use super::faces::Faces;
use super::on_beams::strained;
use super::several::{whole, ThinPart, Weld};
use super::{holds, in_words, loads, ThinCase, ThinMesh, Wall};
use crate::compute::{check_hold, check_material, check_restraints, largest, start};
use crate::frequency::{Mode, TONNE_PER_MM3};
use crate::skin::skin;
use crate::structure::leaning::open_rim;
use crate::structure::{BodyRange, BucklingShape};
use crate::{AnalysisError, FrequencyResult, Stage, StaticResult, Watch, MAX_MODES};
use glam::DVec3;
use kangal_midsurface::Midsurface;
use kangal_shell::view::ShellBody;
use kangal_shell::{Load as Own, Model, Ply, Rest, Verdict};
use std::ops::Range;

#[derive(Clone, Debug)]
pub struct ThinResult {
    /// On the walls with their thickness.
    pub field: StaticResult,
    /// The shell element (one of [`ThinMesh::cells`]) under each triangle of
    /// the skin.
    pub under: Vec<u32>,
    /// What of the fields belongs to each body.
    pub bodies: Vec<BodyRange>,
    /// Of the wall at each node, mm.
    pub thickness: Vec<f64>,
    pub verdict: Verdict,
    /// The model and its state, for the layers of a laminate.
    pub model: Model,
    pub rest: Rest,
    /// What the user should know, in words.
    pub notes: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ThinBuckling {
    pub nodes: Vec<DVec3>,
    pub skin: Vec<[u32; 3]>,
    /// What of the fields belongs to each body.
    pub bodies: Vec<BodyRange>,
    /// Of the wall at each node, mm.
    pub thickness: Vec<f64>,
    pub elements: usize,
    /// By rising factor.
    pub factors: Vec<BucklingShape>,
    /// Factors beyond this would strain the material by 100 %.
    pub beyond: f64,
    /// `false`: fewer than asked for were found though there may be more.
    pub complete: bool,
    /// The largest von Mises stress at factor 1, MPa. Where a factor times it
    /// is above the yield strength, the material gives way first.
    pub stress: f64,
    pub notes: Vec<String>,
}

/// The natural frequencies of thin bodies.
#[derive(Clone, Debug)]
pub struct ThinModes {
    pub field: FrequencyResult,
    /// What of the fields belongs to each body.
    pub bodies: Vec<BodyRange>,
    /// Of the wall at each node, mm.
    pub thickness: Vec<f64>,
    pub notes: Vec<String>,
}

pub(super) struct Built<'a> {
    pub model: Model,
    pub loads: Vec<Own>,
    /// Of each restraint.
    pub held: Vec<Held>,
    pub faces: Faces<'a>,
}

pub(super) fn build<'a>(part: &ThinPart<'a>) -> Result<Built<'a>, AnalysisError> {
    let (mesh, case, density) = (part.mesh, &part.case, part.density);
    (case.restraints.iter()).try_for_each(|r| check_hold(r.hold))?;
    let middle: &Midsurface = &mesh.middle;
    let mut model = match &case.wall {
        Wall::Even { material } => {
            check_material(*material)?;
            let ply = Ply::even(material.young, material.poisson, density * TONNE_PER_MM3);
            middle.model(ply, |_| DVec3::X)
        }
        Wall::Layered { layers, along, .. } => {
            // The thickness of the part gives way to that of the layers.
            let mut out = middle.model(Ply::even(1.0, 0.0, 0.0), |_| *along);
            if let Ok(model) = &mut out {
                model.layers = vec![layers.clone()];
                model.shells.iter_mut().for_each(|s| s.layers = 0);
            }
            out
        }
        Wall::Laid { layers, of, .. } => {
            let there =
                |(n, along): &(u32, DVec3)| (*n as usize) < layers.len() && along.is_finite();
            if of.len() != middle.cells.len() || !of.iter().all(there) {
                return Err(AnalysisError::BadInput("the layers of the walls"));
            }
            let mut out = middle.model(Ply::even(1.0, 0.0, 0.0), |_| DVec3::X);
            if let Ok(model) = &mut out {
                model.layers = layers.clone();
                for (shell, (n, along)) in model.shells.iter_mut().zip(of) {
                    (shell.layers, shell.along) = (*n as usize, *along);
                }
            }
            out
        }
    }
    .map_err(in_words)?;
    let own = model.shells.iter().map(|s| &model.layers[s.layers]);
    let offsets = own.clone().map(|l| l.offset).collect();
    let thicknesses = own.map(|l| l.thickness()).collect();
    let faces = Faces::new(case.solid, middle, offsets, thicknesses)?;
    let held = holds::add(&mut model, &faces, &case.restraints)?;
    let loads = loads::add(&mut model, &faces, &case.wall, &case.loads)?;
    Ok(Built {
        model,
        loads,
        held,
        faces,
    })
}

pub(super) fn body(model: &Model) -> Result<ShellBody, AnalysisError> {
    let body = ShellBody::new(model).map_err(in_words)?;
    body.ok_or(AnalysisError::BadInput("there is no wall"))
}

pub(super) fn places(body: &ShellBody) -> Vec<DVec3> {
    body.mesh.nodes.iter().copied().map(DVec3::from).collect()
}

/// What of the skin and its nodes belongs to each body.
pub(super) fn ranges(body: &ShellBody, under: &[u32], shells: &[Range<usize>]) -> Vec<BodyRange> {
    let mut last = BodyRange::default();
    let block = &body.mesh.blocks[0];
    let mut out = Vec::with_capacity(shells.len());
    for own in shells {
        // Shells, and with them nodes and triangles, come body by body.
        let is_own = |shell: &u32| (*shell as usize) < own.end;
        let elements = body.shells.iter().take_while(|s| is_own(s)).count();
        let nodes = block.conn[..4 * elements].iter().max();
        last = BodyRange {
            nodes: last.nodes.end..nodes.map_or(0, |n| *n as usize + 1),
            skin: last.skin.end..under.iter().take_while(|s| is_own(s)).count(),
        };
        out.push(last.clone());
    }
    out
}

/// The shell element under each triangle of the skin.
pub(super) fn under(body: &ShellBody) -> Vec<u32> {
    let faces = body.mesh.outer_faces().into_iter();
    faces
        .map(|(element, _)| body.shells[element as usize])
        .collect()
}

/// The remarks on the meshes, with the names of the bodies where there are
/// several.
pub(super) fn mesh_notes(parts: &[ThinPart]) -> Vec<String> {
    let mut out = Vec::new();
    for part in parts {
        out.extend(part.mesh.notes().into_iter().map(|note| match parts.len() {
            1 => note,
            _ => format!("{}: {note}", part.name),
        }));
    }
    out
}

/// A single part, which has to be held.
fn alone<'a>(
    mesh: &'a ThinMesh,
    case: &ThinCase<'a>,
    density: f64,
) -> Result<[ThinPart<'a>; 1], AnalysisError> {
    check_restraints(case.solid, &case.restraints)?;
    Ok([ThinPart {
        name: "",
        mesh,
        case: case.clone(),
        density,
    }])
}

/// Computes `case` on the walls found in its part.
pub fn compute_thin_on(
    mesh: &ThinMesh,
    case: &ThinCase,
    watch: &mut Watch,
) -> Result<ThinResult, AnalysisError> {
    compute_thin_parts(&alone(mesh, case, 0.0)?, &[], watch)
}

/// Computes several thin bodies that are welded together.
pub fn compute_thin_parts(
    parts: &[ThinPart],
    welds: &[Weld],
    watch: &mut Watch,
) -> Result<ThinResult, AnalysisError> {
    let all = whole(parts, welds)?;
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let mut found = (all.model.rest(&[all.loads], &stopped)).map_err(in_words)?;
    let rest = found.remove(0);
    let model = all.model;
    start(watch, Stage::Stress)?;
    let verdict = model.judge(&rest).map_err(in_words)?;
    let body = body(&model)?;
    let field = field(&model, &body, &rest, &all.held, &verdict)?;
    let mut notes = mesh_notes(parts);
    notes.extend(verdict.remarks.iter().map(|r| r.to_string()));
    let under = under(&body);
    Ok(ThinResult {
        field,
        bodies: ranges(&body, &under, &all.shells),
        thickness: body.thickness(&model),
        under,
        verdict,
        model,
        rest,
        notes,
    })
}

fn field(
    model: &Model,
    body: &ShellBody,
    rest: &Rest,
    held: &[Vec<Held>],
    verdict: &Verdict,
) -> Result<StaticResult, AnalysisError> {
    let nodes = places(body);
    let displacement = body.moved(rest.values());
    let stress = body.stress(model, rest);
    let von_mises: Vec<f64> = stress.iter().map(kangal_fe::von_mises).collect();
    if !displacement.iter().all(|d| d.is_finite()) || !von_mises.iter().all(|s| s.is_finite()) {
        return Err(AnalysisError::Solve("the result is not finite".into()));
    }
    Ok(StaticResult {
        max_displacement: largest(&nodes, displacement.iter().map(|d| d.length())),
        max_von_mises: largest(&nodes, von_mises.iter().copied()),
        energy: rest.energy,
        applied: rest.load,
        reaction: rest.support,
        reactions: reactions(model, rest, held)?,
        error: Some(100.0 * verdict.error),
        skin: skin(&body.mesh),
        elements: model.shells.len(),
        nodes,
        displacement,
        von_mises,
        stress,
    })
}

/// The lowest `count` frequencies; the loads of the case do not count.
/// `density` in kg/m³, that of layers is their own.
pub fn compute_thin_modes_on(
    mesh: &ThinMesh,
    case: &ThinCase,
    density: f64,
    count: usize,
    watch: &mut Watch,
) -> Result<FrequencyResult, AnalysisError> {
    let parts = alone(mesh, case, density)?;
    Ok(compute_thin_parts_modes(&parts, &[], count, watch)?.field)
}

/// The same for several bodies.
pub fn compute_thin_parts_modes(
    parts: &[ThinPart],
    welds: &[Weld],
    count: usize,
    watch: &mut Watch,
) -> Result<ThinModes, AnalysisError> {
    let heavy = |p: &ThinPart| p.density > 0.0 && p.density.is_finite();
    if !parts.iter().all(heavy) || !(1..=MAX_MODES).contains(&count) {
        return Err(AnalysisError::BadInput(
            "the density or the number of modes",
        ));
    }
    let still = parts.iter().map(|p| ThinPart {
        case: ThinCase {
            loads: Vec::new(),
            ..p.case.clone()
        },
        ..*p
    });
    let all = whole(&still.collect::<Vec<_>>(), welds)?;
    let model = all.model;
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let found = model.vibrate(count, &stopped).map_err(in_words)?;
    let body = body(&model)?;
    let modes = found.modes.iter().map(|m| Mode {
        frequency: m.frequency,
        shape: longest_one(body.moved(&m.shape)),
        participation: m.share.to_array(),
    });
    let field = FrequencyResult {
        modes: modes.collect(),
        nodes: places(&body),
        skin: skin(&body.mesh),
        elements: model.shells.len(),
        // t to kg.
        mass: 1000.0 * found.mass,
        free: 0,
    };
    Ok(ThinModes {
        field,
        bodies: ranges(&body, &under(&body), &all.shells),
        thickness: body.thickness(&model),
        notes: mesh_notes(parts),
    })
}

pub(super) fn longest_one(mut shape: Vec<DVec3>) -> Vec<DVec3> {
    let longest = shape.iter().map(|u| u.length()).fold(0.0, f64::max);
    if longest > 0.0 {
        shape.iter_mut().for_each(|u| *u /= longest);
    }
    shape
}

/// The lowest `count` factors on the loads of the case at which it buckles.
pub fn compute_thin_buckling_on(
    mesh: &ThinMesh,
    case: &ThinCase,
    count: usize,
    watch: &mut Watch,
) -> Result<ThinBuckling, AnalysisError> {
    compute_thin_parts_buckling(&alone(mesh, case, 0.0)?, &[], count, watch)
}

/// The same for several bodies.
pub fn compute_thin_parts_buckling(
    parts: &[ThinPart],
    welds: &[Weld],
    count: usize,
    watch: &mut Watch,
) -> Result<ThinBuckling, AnalysisError> {
    if !(1..=MAX_MODES).contains(&count) {
        return Err(AnalysisError::BadInput("the number of factors"));
    }
    let all = whole(parts, welds)?;
    let model = all.model;
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let found = model
        .buckle(&all.loads, count, &stopped)
        .map_err(in_words)?;
    let found = strained(found)?;
    let body = body(&model)?;
    let stress = body.stress(&model, &found.rest);
    let mut notes = mesh_notes(parts);
    notes.push(
        "the factor is that of a part without faults; thin curved walls buckle at a third of it \
         or less"
            .into(),
    );
    if found.keeps {
        notes.push(open_rim(!found.modes.is_empty()).into());
    }
    Ok(ThinBuckling {
        nodes: places(&body),
        skin: skin(&body.mesh),
        elements: model.shells.len(),
        factors: (found.modes.iter())
            .map(|m| BucklingShape {
                factor: m.factor,
                shape: longest_one(body.moved(&m.shape)),
                remainder: m.remainder,
            })
            .collect(),
        beyond: found.beyond,
        bodies: ranges(&body, &under(&body), &all.shells),
        thickness: body.thickness(&model),
        complete: found.complete,
        stress: stress
            .iter()
            .map(kangal_fe::von_mises)
            .fold(0.0, kangal_field::larger),
        notes,
    })
}
