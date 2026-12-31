// SPDX-License-Identifier: AGPL-3.0-or-later
//! Displacements and stresses of bodies from their slice, as a static case of
//! the whole bodies gives them.

use super::acting::{self, HeldLine};
use super::joints::joint_result;
use super::{Section, SliceWay};
use crate::compute::start;
use crate::reactions::{split, Gripped};
use crate::structure::{Fastened, Load, Structure, StructureResult};
use crate::{AnalysisError, Extreme, Reaction, Stage, StaticResult, Watch};
use glam::DVec3;
use kangal_fe::flat::{mises, solve, Ends, FlatCase, FlatError, FlatSolution, Slice};
use kangal_field::flat::Extent;
use kangal_linsolve::SolveError;

fn in_words(e: FlatError, structure: &Structure) -> AnalysisError {
    match e {
        FlatError::Solve(SolveError::Stopped) => AnalysisError::Stopped,
        FlatError::Solve(SolveError::TooLarge(_)) => AnalysisError::TooLarge(e.to_string()),
        FlatError::Solve(_) => AnalysisError::Solve(e.to_string()),
        FlatError::BadMaterial(b) if b < structure.bodies.len() => {
            AnalysisError::Condition(format!(
                "{}: its elastic values cannot be used",
                structure.bodies[b].name
            ))
        }
        e => AnalysisError::Condition(e.to_string()),
    }
}

/// The middle of the triangles of a slice.
fn middle(section: &Section) -> [f64; 2] {
    let (mut sum, mut area) = ([0.0; 2], 0.0);
    for t in 0..section.mesh.triangles.len() {
        for p in section.mesh.triangle(t).points().into_iter().flatten() {
            area += p.area;
            (0..2).for_each(|k| sum[k] += p.area * p.place[k]);
        }
    }
    sum.map(|s| s / area)
}

/// `structure` under `loads` on its slice; `grown` is the strain a field of
/// temperatures gives the bodies, at the six nodes of each triangle.
/// [`Stage::Solve`] and [`Stage::Stress`] come once each.
pub fn compute_slice(
    structure: &Structure,
    loads: &[Load],
    way: SliceWay,
    section: &Section,
    grown: Option<Vec<[f64; 6]>>,
    watch: &mut Watch,
) -> Result<StructureResult, AnalysisError> {
    acting::check(structure)?;
    let slice = match (way, &section.extent) {
        (SliceWay::Round, _) => Slice::Round,
        (_, Extent::Round) => return Err(AnalysisError::BadInput("the slice")),
        (SliceWay::FlatStress, Extent::Thick(all)) => Slice::FlatStress {
            thickness: all.clone(),
        },
        (SliceWay::FlatStrain, Extent::Thick(all)) => Slice::FlatStrain { depth: all[0] },
        (SliceWay::FlatEnds, Extent::Thick(all)) => Slice::FlatEnds {
            depth: all[0],
            ends: Ends::free(middle(section)),
        },
    };
    let mut case = FlatCase::new(&section.mesh, slice, acting::bodies(structure)?);
    let mut held = Vec::with_capacity(structure.restraints.len());
    for r in &structure.restraints {
        held.push(acting::hold(section, r, way, &mut case)?);
    }
    for l in loads {
        acting::load(section, l, &mut case)?;
    }
    case.grown = grown_with(section, grown, &acting::rises(structure, loads)?)?;
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let r = solve(&case, &move || stopped()).map_err(|e| in_words(e, structure))?;
    start(watch, Stage::Stress)?;
    Ok(whole(structure, section, way, &r, &held))
}

/// The field of temperatures and the even warmth of each body together.
fn grown_with(
    section: &Section,
    field: Option<Vec<[f64; 6]>>,
    rises: &[f64],
) -> Result<Option<Vec<[f64; 6]>>, AnalysisError> {
    if field.is_none() && rises.iter().all(|r| *r == 0.0) {
        return Ok(None);
    }
    let bodies = &section.mesh.bodies;
    let mut out = field.unwrap_or_else(|| vec![[0.0; 6]; bodies.len()]);
    if out.len() != bodies.len() {
        return Err(AnalysisError::BadInput("the temperatures"));
    }
    for (own, b) in out.iter_mut().zip(bodies) {
        own.iter_mut().for_each(|e| *e += rises[*b as usize]);
    }
    Ok(Some(out))
}

fn largest(values: impl Iterator<Item = f64>, nodes: &[DVec3]) -> Extreme {
    let mut out = Extreme {
        value: 0.0,
        at: nodes.first().copied().unwrap_or(DVec3::ZERO),
    };
    for (value, at) in values.zip(nodes) {
        if value > out.value || value.is_nan() {
            out = Extreme { value, at: *at };
        }
    }
    out
}

/// The force of each restraint on the nodes it holds, in the slice.
fn by_node(section: &Section, r: &FlatSolution, held: &[Vec<HeldLine>]) -> Vec<Vec<(u32, DVec3)>> {
    let mut on: Vec<(usize, u32, Vec<DVec3>)> = Vec::new();
    // Where two hold the same direction the later one moves the node.
    for (i, lines) in held.iter().enumerate().rev() {
        for (name, [x, y]) in lines {
            let along = [(DVec3::X, x), (DVec3::Y, y)].into_iter();
            let along: Vec<DVec3> = along.filter(|a| *a.1).map(|a| a.0).collect();
            let nodes = section.mesh.line_nodes(name).unwrap_or_default();
            on.extend(nodes.into_iter().map(|n| (i, n, along.clone())));
        }
    }
    let grips = on
        .iter()
        .map(|(_, n, along)| (*n as usize, Some(&along[..])));
    let grips: Vec<Gripped> = grips.collect();
    let acting = r.reaction.iter().map(|f| DVec3::new(f[0], f[1], 0.0));
    let acting: Vec<DVec3> = acting.collect();
    let mut out = vec![Vec::new(); held.len()];
    for ((i, n, _), force) in on.iter().zip(split(&grips, &acting)) {
        out[*i].push((*n, force));
    }
    out
}

/// What each restraint carries.
fn reactions(section: &Section, r: &FlatSolution, held: &[Vec<HeldLine>]) -> Vec<Reaction> {
    let round = section.is_round();
    let of = |(lines, own): (&Vec<HeldLine>, Vec<(u32, DVec3)>)| {
        let (mut sum, mut length) = ([0.0; 2], 0.0);
        for &(t, k) in lines.iter().flat_map(|l| &section.mesh.sides[&l.0]) {
            for p in section.mesh.triangle(t as usize).side(usize::from(k)) {
                let own = p.normal[0].hypot(p.normal[1]);
                length += own;
                (0..2).for_each(|k| sum[k] += own * p.place[k]);
            }
        }
        let mut at = if length > 0.0 {
            sum.map(|s| s / length)
        } else {
            [0.0; 2]
        };
        if round {
            at[0] = 0.0;
        }
        let (mut force, mut moment) = ([0.0; 2], 0.0);
        for (n, f) in own {
            let p = section.mesh.nodes[n as usize];
            force[1] += f.y;
            // Round the axis what goes outwards has no sum.
            if !round {
                force[0] += f.x;
                moment += (p[0] - at[0]) * f.y - (p[1] - at[1]) * f.x;
            }
        }
        Reaction {
            at: section.place(at),
            force: section.frame.x * force[0] + section.frame.y * force[1],
            moment: section.frame.z * moment,
        }
    };
    let each = held.iter().zip(by_node(section, r, held));
    each.map(of).collect()
}

/// What the ends of a long body do.
fn of_ends(way: SliceWay, r: &FlatSolution) -> Option<String> {
    match way {
        SliceWay::FlatStrain => Some(format!(
            "The ends, which do not give, carry {:.4e} N along the length, positive when they pull",
            r.end_forces[0]
        )),
        SliceWay::FlatEnds => Some(format!(
            "The body stretches by {:.4e} of its length, and its ends tilt by {:.4e} and {:.4e} \
             rad for each mm of length",
            r.ends[0], r.ends[1], r.ends[2]
        )),
        SliceWay::FlatStress | SliceWay::Round => None,
    }
}

fn whole(
    structure: &Structure,
    section: &Section,
    way: SliceWay,
    r: &FlatSolution,
    held: &[Vec<HeldLine>],
) -> StructureResult {
    let shown = section.shown();
    let node = |t: usize, k: usize| section.mesh.triangles[t][k] as usize;
    let displacement = shown.vectors(|t, k| r.displacement[node(t, k)]);
    let stress = shown.stresses(|t, k| r.stress[t][k]);
    let von_mises = shown.values(|t, k| mises(&r.stress[t][k]));
    let in_space = |v: [f64; 2]| section.frame.x * v[0] + section.frame.y * v[1];
    let mut notes = section.notes.clone();
    if section.touching() {
        notes.push("Bodies that touch are joined as one in the slice".into());
    }
    notes.extend(of_ends(way, r));
    StructureResult {
        joints: (structure.joints.iter())
            .map(|j| joint_result(section, r, j))
            .collect(),
        fastened: Fastened::default(),
        pressure: vec![0.0; shown.nodes.len()],
        steps: 1,
        notes,
        field: StaticResult {
            max_displacement: largest(displacement.iter().map(|u| u.length()), &shown.nodes),
            max_von_mises: largest(von_mises.iter().copied(), &shown.nodes),
            nodes: shown.nodes,
            displacement,
            von_mises,
            stress,
            skin: shown.skin,
            elements: section.mesh.triangles.len(),
            energy: r.energy,
            applied: in_space(r.balance.loads),
            reaction: in_space(r.balance.reactions),
            reactions: reactions(section, r, held),
            error: None,
        },
        bodies: shown.bodies,
    }
}
