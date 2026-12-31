// SPDX-License-Identifier: AGPL-3.0-or-later
//! Computing a static case: check, mesh, solve, recover the stresses
//! (docs/design/analysis-document.md, "Compute").

use crate::loads::{free_strain, load};
use crate::reactions::{reactions, Held, Stand};
use crate::refine::error_of;
use crate::rounding::Rounding;
use crate::supports::{hold, need_conditions, support, Into};
use crate::{
    free_motions, narrow, skin::skin, AnalysisError, Extreme, Hold, Load, Material, MeshSpec,
    Meshed, Restraint, Stage, StaticCase, StaticResult, Watch, DIRECT_CORNER_NODES,
    MAX_CORNER_NODES,
};
use glam::DVec3;
use kangal_fe::conditions::{
    body_force, solve_conditions_with, Bounds, ConditionError, Conditions, LoadVector, PerElement,
    NEWTON,
};
use kangal_fe::{FeError, Problem, SolveOptions};
use kangal_field::Mesh;
use kangal_geom::brep::{FaceId, Solid};
use kangal_linsolve::SolveError;
use kangal_volmesh::{MeshError, MeshOptions, Order, SizePoint};
use std::f64::consts::FRAC_PI_4;

/// Runs `case`, telling `watch` each stage. Refuses before meshing what
/// cannot give a result.
pub fn compute(case: &StaticCase, watch: &mut Watch) -> Result<StaticResult, AnalysisError> {
    check(case)?;
    let meshed = mesh(case.solid, &case.mesh, watch)?;
    compute_on(&meshed, case, watch)
}

/// Meshes `solid` once, for several cases on it.
pub fn mesh(solid: &Solid, spec: &MeshSpec, watch: &mut Watch) -> Result<Meshed, AnalysisError> {
    check_mesh(solid, spec)?;
    remesh(solid, spec, Vec::new(), watch)
}

/// Meshes `solid` with more sizes at `points`, as an error estimate asks.
pub(crate) fn remesh(
    solid: &Solid,
    spec: &MeshSpec,
    points: Vec<SizePoint>,
    watch: &mut Watch,
) -> Result<Meshed, AnalysisError> {
    start(watch, Stage::Mesh)?;
    let mut o = options(spec, watch.stopped);
    o.points = points;
    match kangal_volmesh::mesh_solid(solid, &o) {
        Ok(mesh) => {
            let made = Meshed::new(mesh);
            crate::solved::meshed(&made);
            Ok(made)
        }
        Err(MeshError::Stopped) => Err(AnalysisError::Stopped),
        Err(e) => Err(AnalysisError::Mesh(e)),
    }
}

/// Solves `case` on the mesh made of its solid with its mesh settings.
pub fn compute_on(
    meshed: &Meshed,
    case: &StaticCase,
    watch: &mut Watch,
) -> Result<StaticResult, AnalysisError> {
    check(case)?;
    let mesh: &Mesh = &meshed.mesh;
    start(watch, Stage::Solve)?;
    let mut problem = unloaded(case.material);
    let heat = load(&case.loads, mesh, &mut problem).map_err(condition_error)?;
    let forces = kangal_fe::load_vector(mesh, &problem).map_err(solve_error)?;
    let solved = solve(case, mesh, &mut problem, &forces, watch.stopped)?;
    start(watch, Stage::Stress)?;
    let solution = kangal_fe::Solution {
        displacement: solved.displacement,
        reaction: solved.held,
    };
    let free = free_strain(&case.loads);
    let mut stress = stresses(mesh, &problem, &solution, free, &watch.stopped)?;
    let rounding = Rounding::of(case.material, mesh, &solution.displacement, free);
    let idle = rounding.is_all(&stress);
    if idle {
        stress.fill([0.0; 6]);
    }
    let error = error_of(
        case.material,
        &case.loads,
        mesh,
        &solution.displacement,
        &watch.stopped,
    )
    .map(|e| if idle { 0.0 } else { e.percent() });
    if (watch.stopped)() {
        return Err(AnalysisError::Stopped);
    }
    let nodes: Vec<DVec3> = mesh.nodes.iter().copied().map(DVec3::from).collect();
    let displacement = vectors(&solution.displacement);
    let von_mises: Vec<f64> = stress.iter().map(kangal_fe::von_mises).collect();
    if !displacement.iter().all(|d| d.is_finite()) || !von_mises.iter().all(|s| s.is_finite()) {
        return Err(AnalysisError::Solve("the result is not finite".into()));
    }
    let along = |f: &[f64]| -> f64 {
        f.iter()
            .zip(&solution.displacement)
            .map(|(f, u)| f * u)
            .sum()
    };
    let mut energy = 0.5 * along(&forces);
    let mut holding = solution.reaction.clone();
    if let Some(springs) = &solved.springs {
        holding.iter_mut().zip(springs).for_each(|(a, b)| *a += b);
        energy += 0.5 * along(&holding);
    }
    energy += heat_energy(
        mesh,
        case.material,
        free,
        heat.as_ref(),
        &solution.displacement,
    )?;
    let holding = vectors(&holding);
    let of = |r: &Restraint| {
        let own = Stand::new(0, case.solid, mesh, r).map_err(solve_error)?;
        Ok(vec![own])
    };
    let held = case.restraints.iter().map(of);
    let held = held.collect::<Result<Vec<Held>, AnalysisError>>()?;
    Ok(StaticResult {
        max_displacement: largest(&nodes, displacement.iter().map(|d| d.length())),
        max_von_mises: largest(&nodes, von_mises.iter().copied()),
        energy,
        applied: rounding.clean(vectors(&forces).into_iter().sum()),
        reactions: rounding.clean_each(reactions(&held, &[mesh], &holding)?),
        reaction: rounding.clean(holding.into_iter().sum()),
        error,
        skin: skin(mesh),
        elements: mesh.element_count(),
        nodes,
        displacement,
        von_mises,
        stress,
    })
}

/// The stress at the nodes of a body that wants to take the strain `free` in
/// every direction, which carries no stress.
pub(crate) fn stresses(
    mesh: &Mesh,
    problem: &Problem,
    solution: &kangal_fe::Solution,
    free: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<[f64; 6]>, AnalysisError> {
    let found = kangal_fe::recover_with(mesh, problem, solution, stopped).map_err(solve_error)?;
    let mut stress = found.nodal;
    if free != 0.0 {
        let stiff = problem.material.e / (1.0 - 2.0 * problem.material.nu);
        for s in &mut stress {
            s[..3].iter_mut().for_each(|v| *v -= stiff * free);
        }
    }
    Ok(stress)
}

/// What the strain `free` of a heated body adds to the energy that forces
/// and displacements make.
pub(crate) fn heat_energy(
    mesh: &Mesh,
    material: Material,
    free: f64,
    heat: Option<&LoadVector>,
    displacement: &[f64],
) -> Result<f64, AnalysisError> {
    let Some(heat) = heat else { return Ok(0.0) };
    let stiff = material.young / (1.0 - 2.0 * material.poisson);
    let along: f64 = heat
        .values()
        .iter()
        .zip(displacement)
        .map(|(f, u)| f * u)
        .sum();
    Ok(1.5 * volume(mesh)? * stiff * free * free - along)
}

/// The displacements, the forces of the supports along what they hold, and
/// those of elastic supports.
struct Solved {
    displacement: Vec<f64>,
    held: Vec<f64>,
    springs: Option<Vec<f64>>,
}

fn solve(
    case: &StaticCase,
    mesh: &Mesh,
    problem: &mut Problem,
    forces: &[f64],
    stopped: fn() -> bool,
) -> Result<Solved, AnalysisError> {
    if !need_conditions(&case.restraints) {
        hold(case.solid, &case.restraints, mesh, problem).map_err(solve_error)?;
        let s =
            kangal_fe::solve_with(mesh, problem, &solve_options(&stopped)).map_err(solve_error)?;
        return Ok(Solved {
            displacement: s.displacement,
            held: s.reaction,
            springs: None,
        });
    }
    let bounds = Bounds {
        memory: kangal_limits::memory(),
        stopped: &stopped,
    };
    let solution = LoadVector::of(mesh, forces.to_vec()).and_then(|load| {
        let mut all = Conditions::new(mesh);
        all.load = load;
        support(
            case.solid,
            &case.restraints,
            mesh,
            case.material.young,
            Into {
                supports: &mut all.supports,
                springs: &mut all.springs,
                rests: &mut all.rests,
            },
        )?;
        let elastic = PerElement::One(problem.material.d_matrix());
        solve_conditions_with(mesh, elastic, &all, &bounds)
    });
    let s = solution.map_err(condition_error)?;
    Ok(Solved {
        displacement: s.displacement,
        held: s.reaction.values().to_vec(),
        springs: Some(s.spring.values().to_vec()),
    })
}

/// mm³ of the elements.
pub(crate) fn volume(mesh: &Mesh) -> Result<f64, AnalysisError> {
    let one = body_force(mesh, PerElement::One(1.0 / NEWTON), |_| [1.0, 0.0, 0.0]);
    let sum = one.and_then(|v| v.resultant(mesh, [0.0; 3]));
    Ok(sum.map_err(condition_error)?.force[0])
}

/// How the equations of a mesh are solved.
pub(crate) fn solve_options<'a>(stopped: &'a fn() -> bool) -> SolveOptions<'a> {
    SolveOptions {
        direct_corner_nodes: DIRECT_CORNER_NODES,
        memory: kangal_limits::memory(),
        stopped,
    }
}

pub(crate) fn start(watch: &mut Watch, stage: Stage) -> Result<(), AnalysisError> {
    if (watch.stopped)() || !(watch.stage)(stage) {
        return Err(AnalysisError::Stopped);
    }
    Ok(())
}

/// What can be refused without a mesh.
pub(crate) fn check(case: &StaticCase) -> Result<(), AnalysisError> {
    let bad = |what| Err(AnalysisError::BadInput(what));
    check_material(case.material)?;
    check_mesh(case.solid, &case.mesh)?;
    let stands = |l: &Load| l.action.on_body() || known(case.solid, &l.faces);
    if !case.loads.iter().all(stands) {
        return bad(NO_SUPPORT);
    }
    if !case.loads.iter().all(|l| l.action.is_usable()) {
        return bad("the value of a load");
    }
    check_restraints(case.solid, &case.restraints)
}

const NO_SUPPORT: &str = "a support is not a face of the solid";

pub(crate) fn known(solid: &Solid, faces: &[FaceId]) -> bool {
    !faces.is_empty() && faces.iter().all(|f| *f < solid.faces.len())
}

/// Do the restraints stand on faces of the solid and leave it no motion?
pub(crate) fn check_restraints(
    solid: &Solid,
    restraints: &[Restraint],
) -> Result<(), AnalysisError> {
    check_holds(solid, restraints)?;
    match free_motions(solid, restraints) {
        0 => Ok(()),
        n => Err(AnalysisError::FreeToMove(n)),
    }
}

/// The same for a study that a part may move in.
pub(crate) fn check_holds(solid: &Solid, restraints: &[Restraint]) -> Result<(), AnalysisError> {
    (restraints.iter()).try_for_each(|r| narrow::check(solid, r))?;
    restraints.iter().try_for_each(|r| check_hold(r.hold))
}

/// Are the values of the holds usable?
pub(crate) fn check_hold(hold: Hold) -> Result<(), AnalysisError> {
    let usable = match hold {
        Hold::Clamp | Hold::Slide | Hold::Carried => true,
        Hold::Directions { axes, values } => {
            axes.is_usable() && values.iter().flatten().all(|v| v.is_finite())
        }
        Hold::Resting { across, along } => {
            let stiff = |v: f64| v >= 0.0 && v.is_finite();
            across.is_none_or(stiff) && stiff(along)
        }
        Hold::Elastic { across, along } => {
            let stiff = |v: f64| v >= 0.0 && v.is_finite();
            stiff(across) && stiff(along)
        }
    };
    if usable {
        Ok(())
    } else {
        Err(AnalysisError::BadInput("the values of a restraint"))
    }
}

pub(crate) fn check_material(m: Material) -> Result<(), AnalysisError> {
    if !positive(m.young) || !(m.poisson > -1.0 && m.poisson < 0.5) {
        return Err(AnalysisError::BadInput("the material"));
    }
    Ok(())
}

pub(crate) fn positive(v: f64) -> bool {
    v > 0.0 && v.is_finite()
}

/// Faces are joined, and layers swept, in a mesh of a solid; `of` is another one.
pub(crate) fn joins_none(spec: &MeshSpec, of: &str) -> Result<(), AnalysisError> {
    if matches!(spec.detail.method, kangal_volmesh::Method::Swept(_)) {
        return Err(AnalysisError::Mesh(kangal_volmesh::MeshError::NotSwept(
            format!("this kind of case has a mesh of {of}"),
        )));
    }
    if !spec.detail.joined.is_set() {
        return Ok(());
    }
    Err(AnalysisError::Mesh(kangal_volmesh::MeshError::BadInput(
        format!(
            "faces are joined for the mesh, which a mesh of {of} does not do: take out Joined \
             Faces and Join slivers of the mesh, or give the case a mesh of its own"
        ),
    )))
}

pub(crate) fn check_mesh(solid: &Solid, spec: &MeshSpec) -> Result<(), AnalysisError> {
    let d = &spec.detail;
    let sizes = [spec.size, spec.sag].into_iter();
    let gaps = d.in_any_case.as_ref().and_then(|c| c.gaps);
    let mut sizes = (sizes.chain(d.min_size).chain(d.leave_out).chain(gaps))
        .chain(spec.local_sizes.iter().map(|l| l.1))
        .chain(d.edge_sizes.iter().map(|l| l.1));
    if !sizes.all(positive) {
        return Err(AnalysisError::BadInput("the element size"));
    }
    if d.growth.is_some_and(|g| !(1.05..=5.0).contains(&g)) {
        return Err(AnalysisError::BadInput("the growth of the elements"));
    }
    if d.per_circle.is_some_and(|n| !(3..=360).contains(&n)) {
        return Err(AnalysisError::BadInput("the elements around a circle"));
    }
    if d.across.is_some_and(|n| !(1..=20).contains(&n)) {
        return Err(AnalysisError::BadInput("the elements across a wall"));
    }
    if !spec.local_sizes.iter().all(|l| l.0 < solid.faces.len()) {
        return Err(AnalysisError::BadInput(
            "a local size is not on a face of the solid",
        ));
    }
    let edges = (d.edge_sizes.iter().map(|e| e.0)).chain(d.divisions.iter().map(|e| e.edge));
    if !edges.into_iter().all(|e| e < solid.edges.len()) {
        return Err(AnalysisError::BadInput(
            "a local size is not on an edge of the solid",
        ));
    }
    Ok(())
}

/// The mesher's options: at least eight elements around a full
/// circle, and no edge below an eighth of the size
/// (docs/design/analysis-behaviour.md, section 9).
pub(crate) fn options(spec: &MeshSpec, stopped: fn() -> bool) -> MeshOptions {
    let mut o = MeshOptions::new(spec.size);
    o.sag = Some(spec.sag);
    let d = &spec.detail;
    o.min_size = Some(d.min_size.unwrap_or(spec.size / 8.0).min(spec.size));
    o.max_turn = FRAC_PI_4;
    o.per_circle = d.per_circle;
    o.growth = d.growth.unwrap_or(o.growth);
    o.elements_across = d.across;
    o.leave_out = d.leave_out;
    o.joined = d.joined.clone();
    o.local_sizes = spec.local_sizes.clone();
    o.edge_sizes = d.edge_sizes.clone();
    o.divisions = d.divisions.clone();
    o.influences = d.influences.clone();
    o.bodies = d.bodies.clone();
    o.layers = d.layers.clone();
    o.rings = d.rings.clone();
    o.turned = d.turned.clone();
    o.method = d.method.clone();
    o.in_any_case = d.in_any_case.clone();
    o.order = if spec.parabolic {
        Order::Quadratic
    } else {
        Order::Linear
    };
    o.max_nodes = MAX_CORNER_NODES;
    o.stop = Some(stopped);
    o.tell = Some(crate::told_stages::mesh);
    o
}

/// A part of `material` with nothing on it.
pub(crate) fn unloaded(material: Material) -> Problem {
    Problem::new(kangal_fe::Material {
        e: material.young,
        nu: material.poisson,
    })
}

pub(crate) fn condition_error(e: ConditionError) -> AnalysisError {
    match e {
        ConditionError::Fe(e) => solve_error(e),
        ConditionError::FreeMotions(n) => AnalysisError::FreeToMove(n),
        e => AnalysisError::Condition(e.to_string()),
    }
}

pub(crate) fn solve_error(e: FeError) -> AnalysisError {
    AnalysisError::Solve(match e {
        FeError::Solve(SolveError::Stopped) => return AnalysisError::Stopped,
        FeError::Solve(SolveError::NotPositiveDefinite | SolveError::BadDiagonal) => {
            "the part or a separate piece of it is not held, or an element is degenerate".into()
        }
        FeError::Solve(SolveError::NoConvergence(left)) => format!(
            "the iteration did not converge (an error of {left:.1e} is left): \
             flat elements (use smaller ones in thin walls) or a Poisson's ratio near 0.5"
        ),
        FeError::Solve(SolveError::TooLarge(_)) => {
            let why = "the equations need too much memory; use larger elements";
            return AnalysisError::TooLarge(why.into());
        }
        FeError::BadMaterial => "the elastic constants of a material cannot be used".into(),
        FeError::BadElement(n) => format!("element {n} is degenerate"),
        FeError::UnknownSet(s) => format!("the mesh has no nodes on {s}"),
        e => e.to_string(),
    })
}

pub(crate) fn vectors(flat: &[f64]) -> Vec<DVec3> {
    flat.chunks_exact(3).map(DVec3::from_slice).collect()
}

/// The largest of `values` and where it is; the first one that is no number
/// when there is such a one.
pub(crate) fn largest(nodes: &[DVec3], values: impl Iterator<Item = f64>) -> Extreme {
    let mut out = Extreme {
        value: 0.0,
        at: nodes.first().copied().unwrap_or(DVec3::ZERO),
    };
    for (value, &at) in values.zip(nodes) {
        if value > out.value || value.is_nan() && !out.value.is_nan() {
            out = Extreme { value, at };
        }
    }
    out
}
