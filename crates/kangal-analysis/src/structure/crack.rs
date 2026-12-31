// SPDX-License-Identifier: AGPL-3.0-or-later
//! A static case of bodies one of which has a crack (docs/design/cracks.md,
//! "In the mesh"): the crack is put into the mesh of its body, the case is
//! solved as any other, and the front is read from the solution.

use super::loads::{of_body, uneven_strain};
use super::nonlinear::{
    compute_nonlinear_on, Behaviour, Ending, Nonlinear, NonlinearStep, Progress, Stage,
};
use super::{compute_structure_on, BodyRange, Load, Structure, StructureResult};
use crate::heat::warming::on_mesh;
use crate::loads::{free_strain, PER_MM3};
use crate::{Action, AnalysisError, Between, Meshed, Watch, MAX_CORNER_NODES};
use glam::DVec3;
use kangal_crack::front::{lines, measure, FrontPoint, Line, Reading, Solved, Yields};
use kangal_crack::{put_in, Asked, Contour, CrackError, FrontPiece};
use kangal_fe::conditions::NEWTON;
use kangal_volmesh::quality::angles;
use std::sync::Arc;

/// Two loads this near each other, as a part, are the same.
const ENDED: f64 = 1e-9;
/// Places along each line of the front.
const PLACES: usize = 41;

/// A crack in one of the bodies.
#[derive(Clone, Debug)]
pub struct CrackAt {
    pub body: usize,
    pub contour: Contour,
    /// The elements at its front, mm.
    pub size: f64,
    /// Tubes around each place of the front that are read.
    pub rings: usize,
    /// What stands in it and presses its faces apart, MPa.
    pub pressure: f64,
}

/// A line of the front with what it carries.
#[derive(Clone, Debug)]
pub struct FrontLine {
    pub points: Vec<FrontPoint>,
    pub closed: bool,
}

#[derive(Clone, Debug)]
pub struct CrackResult {
    pub result: StructureResult,
    /// The mesh of the body with the crack.
    pub meshed: Meshed,
    /// The longest one first; at least one.
    pub front: Vec<FrontLine>,
    /// Of one face of the crack, mm².
    pub area: f64,
}

impl From<CrackError> for AnalysisError {
    fn from(e: CrackError) -> AnalysisError {
        match e {
            CrackError::Stopped => AnalysisError::Stopped,
            other => AnalysisError::Condition(other.to_string()),
        }
    }
}

/// A case with its crack put into the mesh of one body.
struct Opened<'a> {
    structure: &'a Structure<'a>,
    crack: &'a CrackAt,
    /// The meshes of all bodies as they were without it.
    whole: Vec<&'a Meshed>,
    with: Meshed,
    front: Vec<FrontPiece>,
    area: f64,
    loads: Vec<Load>,
}

impl<'a> Opened<'a> {
    fn new(
        structure: &'a Structure,
        meshed: &[&'a Meshed],
        loads: &[Load],
        crack: &'a CrackAt,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Opened<'a>, AnalysisError> {
        const BODY: AnalysisError = AnalysisError::BadInput("the body with the crack");
        let own = meshed.get(crack.body).ok_or(BODY)?;
        if structure.bodies.len() != meshed.len() {
            return Err(AnalysisError::BadInput("not every body has its mesh"));
        }
        super::by_place::refuse_any(structure, "a crack")?;
        let asked = Asked {
            size: crack.size,
            most_nodes: MAX_CORNER_NODES,
            stopped,
        };
        let cracked = put_in(&own.mesh, &crack.contour, &asked)?;
        let with = with_mesh(own, cracked.mesh);
        let carried = |l: &Load| -> Result<Load, AnalysisError> {
            let Load::Warmed { strain } = l else {
                return Ok(l.clone());
            };
            let mut strain = strain.to_vec();
            let before = strain.get(crack.body).ok_or(BODY)?;
            strain[crack.body] = on_mesh(own, before, &with, Between::Elements)?;
            Ok(Load::Warmed {
                strain: Arc::new(strain),
            })
        };
        let mut all = loads.iter().map(carried).collect::<Result<Vec<_>, _>>()?;
        if crack.pressure != 0.0 {
            all.push(Load::Opened {
                body: crack.body,
                pressure: crack.pressure,
                sides: Arc::new(cracked.sides),
            });
        }
        Ok(Opened {
            structure,
            crack,
            whole: meshed.to_vec(),
            with,
            front: cracked.front,
            area: cracked.area,
            loads: all,
        })
    }

    fn meshes(&self) -> Vec<&Meshed> {
        let mut out = self.whole.clone();
        out[self.crack.body] = &self.with;
        out
    }

    /// Reads the front, when `part` of the loads moved the body with the crack
    /// by `displacement`.
    fn read(
        &self,
        displacement: &[DVec3],
        part: f64,
        yields: Option<&Yields>,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<FrontLine>, AnalysisError> {
        let crack = self.crack;
        let material = self.structure.bodies[crack.body].material;
        let on_volume = of_body(self.structure, crack.body, &self.loads)?;
        let mut uneven = uneven_strain(&self.loads, crack.body);
        uneven.iter_mut().for_each(|e| *e *= part);
        let solved = Solved {
            mesh: &self.with.mesh,
            displacement,
            young: material.young,
            poisson: material.poisson,
            free: part * free_strain(&on_volume),
            uneven: &uneven,
            yields,
            pressure: part * crack.pressure,
            pull: &|p| part * on_volume.iter().map(|l| pull(&l.action, p)).sum::<DVec3>(),
        };
        let reading = Reading {
            size: crack.size,
            places: PLACES,
            rings: crack.rings,
        };
        let read = |line: Line| -> Result<FrontLine, AnalysisError> {
            let contour = &crack.contour;
            let points = measure(&solved, contour, &self.front, &line, reading, stopped)?;
            Ok(FrontLine {
                points,
                closed: line.closed,
            })
        };
        lines(&self.front).into_iter().map(read).collect()
    }
}

/// Computes `structure` under `loads` with `crack`, from the `meshed` bodies
/// without it. The stages are those of [`compute_structure_on`].
pub fn compute_crack_on(
    structure: &Structure,
    meshed: &[&Meshed],
    loads: &[Load],
    crack: &CrackAt,
    watch: &mut Watch,
) -> Result<CrackResult, AnalysisError> {
    let stopped = watch.stopped;
    let of = Opened::new(structure, meshed, loads, crack, &stopped)?;
    let result = compute_structure_on(structure, &of.meshes(), &of.loads, watch)?;
    let nodes = result.bodies[crack.body].nodes.clone();
    let moved = &result.field.displacement[nodes];
    Ok(CrackResult {
        front: of.read(moved, 1.0, None, &stopped)?,
        area: of.area,
        result,
        meshed: of.with,
    })
}

/// How a crack in metal that yields is loaded.
#[derive(Clone, Debug)]
pub struct Yielding {
    /// How each body answers. Only that of the body with the crack may be
    /// other than elastic or plastic.
    pub behaviours: Vec<Behaviour>,
    /// The front is read when the loads have risen to so many times those of
    /// the case; rising.
    pub loads: Vec<f64>,
}

/// A front under a part of the loads.
#[derive(Clone, Debug)]
pub struct Loaded {
    /// Times the loads of the case.
    pub times: f64,
    pub front: Vec<FrontLine>,
}

#[derive(Clone, Debug)]
pub struct YieldingResult {
    /// By rising loads; at least one.
    pub steps: Vec<Loaded>,
    /// The number of the last one that is not above the load of the case, or
    /// of the first, and the bodies then.
    pub shown: usize,
    pub state: NonlinearStep,
    pub bodies: Vec<BodyRange>,
    pub meshed: Meshed,
    pub area: f64,
    /// Why the loads could not rise to the end, in words.
    pub ended: Option<String>,
}

/// [`compute_crack_on`] where metal yields while the loads rise, for small
/// displacements. J holds as long as nothing unloads.
pub fn compute_yielding_crack_on(
    structure: &Structure,
    meshed: &[&Meshed],
    loads: &[Load],
    crack: &CrackAt,
    how: &Yielding,
    watch: &mut Watch,
    progress: &mut dyn FnMut(&Progress) -> bool,
) -> Result<YieldingResult, AnalysisError> {
    let yields =
        match how.behaviours.get(crack.body) {
            Some(Behaviour::Elastic) => None,
            Some(Behaviour::Plastic(curve)) => Some(Yields::new(curve.points.clone())?),
            _ => return Err(AnalysisError::Condition(
                "the front of a crack is read in a metal that is elastic or yields, not in rubber \
                 or in what creeps"
                    .into(),
            )),
        };
    let rises = how.loads.windows(2).all(|w| w[1] > w[0]);
    let sound = how.loads.iter().all(|l| *l > 0.0 && l.is_finite());
    if how.loads.is_empty() || !rises || !sound {
        return Err(AnalysisError::BadInput("the parts of the loads"));
    }
    let stopped = watch.stopped;
    let of = Opened::new(structure, meshed, loads, crack, &stopped)?;
    let sets = of.loads.len();
    let bolted = |j: &super::Joint| matches!(j.kind, super::JointKind::Bolt(_));
    let tightened = structure.joints.iter().any(bolted);
    let first = usize::from(tightened);
    let mut stages = Vec::new();
    if tightened {
        stages.push(Stage::tighten("Bolts", sets, 0.0));
    }
    stages.extend(how.loads.iter().map(|l| Stage::all("The loads", sets, *l)));
    let asked = Nonlinear {
        behaviours: how.behaviours.clone(),
        stages,
        ..Nonlinear::default()
    };
    let r = compute_nonlinear_on(structure, &of.meshes(), &of.loads, &asked, watch, progress)?;
    let ended = match &r.ending {
        Ending::Stopped => return Err(AnalysisError::Stopped),
        Ending::Complete => None,
        Ending::Limit(limit) => Some(limit.to_string()),
    };
    let nodes = r.bodies[crack.body].nodes.clone();
    let mut steps: Vec<Loaded> = Vec::with_capacity(how.loads.len());
    let mut state = None;
    for step in r.steps {
        // Only the end of a stage of the loads stands for one of them.
        let at = r.history[step.history].at;
        let load = at.stage.checked_sub(first).and_then(|i| how.loads.get(i));
        let Some(times) = load.copied().filter(|_| at.part >= 1.0 - ENDED) else {
            continue;
        };
        let moved = &step.field.displacement[nodes.clone()];
        steps.push(Loaded {
            times,
            front: of.read(moved, times, yields.as_ref(), &stopped)?,
        });
        if times <= 1.0 + ENDED || state.is_none() {
            state = Some((steps.len() - 1, step));
        }
    }
    let Some((shown, state)) = state else {
        return Err(AnalysisError::Condition(format!(
            "not even the first part of the loads finds its balance with this crack: {}",
            ended.unwrap_or_default()
        )));
    };
    Ok(YieldingResult {
        steps,
        shown,
        state,
        bodies: r.bodies,
        area: of.area,
        meshed: of.with,
        ended,
    })
}

/// The force of a load of the mass at a point, N/mm³.
fn pull(action: &Action, p: DVec3) -> DVec3 {
    match *action {
        Action::Gravity { pull, density } => pull * (density * PER_MM3 * NEWTON),
        Action::Spin {
            point,
            direction,
            speed,
            spin_up,
            density,
        } => {
            let axis = direction.normalize_or_zero();
            let arm = (p - point).reject_from_normalized(axis);
            // What moves in a circle pulls outwards, and back when it speeds
            // up.
            let pulled = arm * speed * speed - axis.cross(arm) * spin_up;
            pulled * (density * PER_MM3 * NEWTON)
        }
        _ => DVec3::ZERO,
    }
}

/// `own` with the elements of `mesh`.
fn with_mesh(own: &Meshed, mesh: kangal_field::Mesh) -> Meshed {
    let mut stats = own.stats().clone();
    let (least, most, radius, below) = angles(&mesh);
    stats.nodes = mesh.nodes.len();
    stats.tets = mesh.element_count();
    stats.boundary_triangles = mesh.outer_faces().len();
    stats.min_dihedral = least;
    stats.max_dihedral = most;
    stats.max_radius_edge = radius;
    stats.below_10_deg = below;
    Meshed::from_parts(mesh, stats, own.unmet().to_vec())
}
