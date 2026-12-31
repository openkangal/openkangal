// SPDX-License-Identifier: AGPL-3.0-or-later
//! The matrices of a model: stiffness and loads of all bodies and bolts,
//! and the equations of supports and connections, resolved.
//! Design: `docs/design/mesh-connections.md`.

use super::beam::Beam;
use super::equations::ConstraintSet;
use super::error::CouplingError;
use super::interface::Interface;
use super::links::{self, End, LinkKind, Linked};
use super::model::{Body, Model};
use super::point_joint::Six;
use super::surface::Patch;
use super::tie::{add_equations, close_gaps, plan, FaceRef, Held, TiePlan, TieReport};
use super::transform::Transform;
use super::vec3::{AXES, V3};
use crate::slide::{self, orthogonal};
use crate::{load_vector, FeError, Material, Problem};
use kangal_field::Mesh;
use kangal_linsolve::{never, Csr};
use std::collections::{BTreeMap, BTreeSet};

/// Where the freedoms of bodies and points stand in the global vectors:
/// three per node, body after body, then six per point.
#[derive(Clone, Debug)]
pub struct Layout {
    /// Number of the first node of each body, and the count of all nodes.
    pub first_node: Vec<usize>,
    bodies: Vec<String>,
    points: Vec<String>,
}

impl Layout {
    pub(crate) fn of(model: &Model) -> Layout {
        let mut first_node = vec![0];
        for b in &model.bodies {
            first_node.push(first_node[first_node.len() - 1] + b.mesh.nodes.len());
        }
        Layout {
            first_node,
            bodies: model.bodies.iter().map(|b| b.name.clone()).collect(),
            points: model.points.iter().map(|p| p.name.clone()).collect(),
        }
    }

    pub fn nodes(&self) -> usize {
        self.first_node[self.bodies.len()]
    }

    /// Number of all freedoms.
    pub fn freedoms(&self) -> usize {
        3 * self.nodes() + 6 * self.points.len()
    }

    /// The freedoms of the nodes of a body.
    pub fn of_body(&self, body: usize) -> std::ops::Range<usize> {
        3 * self.first_node[body]..3 * self.first_node[body + 1]
    }

    /// First freedom of a point: `x y z`, then the rotations.
    pub fn of_point(&self, point: usize) -> usize {
        3 * self.nodes() + 6 * point
    }

    /// A freedom in words.
    pub fn name(&self, freedom: usize) -> String {
        let axis = ["x", "y", "z"][freedom % 3];
        let node = freedom / 3;
        if node < self.nodes() {
            let body = self.first_node.partition_point(|&f| f <= node) - 1;
            let local = node - self.first_node[body];
            return format!("{}, node {local}, {axis}", self.bodies[body]);
        }
        let at = freedom - 3 * self.nodes();
        let what = if at % 6 < 3 { "along" } else { "about" };
        match self.points.get(at / 6) {
            Some(p) => format!("{p}, {what} {axis}"),
            None => format!("freedom {freedom}"),
        }
    }

    /// The body or point a freedom belongs to.
    pub fn owner(&self, freedom: usize) -> &str {
        let node = freedom / 3;
        if node < self.nodes() {
            return &self.bodies[self.first_node.partition_point(|&f| f <= node) - 1];
        }
        let point = self.points.get((freedom - 3 * self.nodes()) / 6);
        point.map_or("", String::as_str)
    }
}

/// What a group of equations stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    Support(usize),
    Unused,
    Tie(usize),
    Link(usize),
    Point(usize),
    /// A joint between points.
    Joint(usize),
}

/// The assembled model. Other studies on the same bodies reduce their own
/// matrices (mass, geometric stiffness) with the same `transform`.
#[derive(Clone, Debug)]
pub struct System {
    pub layout: Layout,
    /// The meshes with gaps between tied faces closed.
    pub meshes: Vec<Mesh>,
    pub stiffness: Csr,
    pub load: Vec<f64>,
    pub constraints: ConstraintSet,
    pub transform: Transform,
    pub ties: Vec<TieReport>,
    pub(crate) owners: Vec<Owner>,
    pub(crate) beams: Vec<Beam>,
    /// Where the points of the joints are.
    pub(crate) points: Vec<V3>,
    /// Per tie.
    pub(crate) tied: Vec<Interface>,
}

impl System {
    /// Where a node lies, by its number over all bodies.
    pub(super) fn place(&self, node: usize) -> V3 {
        let body = self.layout.first_node.partition_point(|&f| f <= node) - 1;
        self.meshes[body].nodes[node - self.layout.first_node[body]]
    }
}

impl Model {
    /// Builds matrices, loads and equations.
    pub fn assemble(&self) -> Result<System, CouplingError> {
        self.assemble_with(&never)
    }

    /// [`Model::assemble`], which ends with `SolveError::Stopped` soon after
    /// `stopped` says so.
    pub fn assemble_with(&self, stopped: &dyn Fn() -> bool) -> Result<System, CouplingError> {
        self.assembled(stopped, true)
    }

    /// [`Model::assemble_with`], where what the joints hold has no equations:
    /// for joints that turn, whose equations would change on the way.
    pub(crate) fn assemble_loose(
        &self,
        stopped: &dyn Fn() -> bool,
    ) -> Result<System, CouplingError> {
        self.assembled(stopped, false)
    }

    fn assembled(&self, stopped: &dyn Fn() -> bool, joints: bool) -> Result<System, CouplingError> {
        let layout = Layout::of(self);
        for b in &self.bodies {
            check_material(&b.problem.material, &b.name)?;
        }
        let mut meshes: Vec<Mesh> = self.bodies.iter().map(|b| b.mesh.clone()).collect();
        let plans = self.plan_ties(&layout, &mut meshes)?;
        let beams = self.beams()?;
        let used = used_nodes(&meshes, &layout);
        let stiffness = self.stiffness(&layout, &meshes, &beams, stopped)?;
        let load = self.loads(&layout, &meshes, &used)?;

        let mut set = ConstraintSet::default();
        let mut owners = Vec::new();
        let mut held = Held::new();
        for (i, b) in self.bodies.iter().enumerate() {
            let group = set.group(format!("Supports of {}", b.name));
            owners.push(Owner::Support(i));
            let first = layout.first_node[i];
            supports(b, first, &used, &mut set, group, &mut held)?;
            directions(b, first, &used, &mut set, group, &mut held)?;
        }
        let group = set.group("Nodes without elements");
        owners.push(Owner::Unused);
        for (n, _) in used.iter().enumerate().filter(|u| !u.1) {
            for k in 0..3 {
                set.fix(group, 3 * n + k, 0.0);
            }
        }
        let place = |node: usize| {
            let body = layout.first_node.partition_point(|&f| f <= node) - 1;
            meshes[body].nodes[node - layout.first_node[body]]
        };
        for (i, (tie, plan)) in self.ties.iter().zip(&plans).enumerate() {
            let group = set.group(tie.name.clone());
            owners.push(Owner::Tie(i));
            add_equations(plan, tie.kind, &mut set, group, &mut held, &place);
        }
        for i in 0..self.links.len() {
            owners.push(Owner::Link(i));
            self.relate_link(i, &layout, &meshes, &mut set)?;
        }
        for (i, joint) in self.joints.iter().enumerate() {
            let group = set.group(joint.name.clone());
            owners.push(Owner::Joint(i));
            if joints {
                self.relate_joint(i, &layout, &mut set, group);
            }
        }
        for (i, p) in self.points.iter().enumerate() {
            let group = set.group(format!("Support of {}", p.name));
            owners.push(Owner::Point(i));
            for (k, value) in p.held.iter().enumerate() {
                if let Some(v) = value {
                    let f = layout.of_point(i) + k;
                    set.relate(group, vec![(f, 1.0)], *v, vec![f]);
                }
            }
        }
        let transform = set.resolve(layout.freedoms(), &|i| layout.name(i))?;
        let (ties, tied) = plans.into_iter().map(|p| (p.report, p.interface)).unzip();
        Ok(System {
            layout,
            meshes,
            stiffness,
            load,
            constraints: set,
            transform,
            ties,
            owners,
            beams,
            points: self.points.iter().map(|p| p.place).collect(),
            tied,
        })
    }

    /// The equations of a link, as a group of their own.
    fn relate_link(
        &self,
        link: usize,
        layout: &Layout,
        meshes: &[Mesh],
        set: &mut ConstraintSet,
    ) -> Result<(), CouplingError> {
        let own = &self.links[link];
        let group = set.group(own.name.clone());
        let point = self.points.get(own.point).ok_or_else(|| {
            CouplingError::BadReference(format!("point {} of {}", own.point, own.name))
        })?;
        let end = End {
            place: point.place,
            freedom: layout.of_point(own.point),
        };
        let nodes = self.linked_nodes(link, layout, meshes)?;
        match own.kind {
            LinkKind::Rigid => links::rigid(set, group, end, &nodes),
            LinkKind::Spreading => links::spreading(set, group, end, &nodes)?,
        }
        Ok(())
    }

    /// The points as the nodes of their faces lead them, by the links alone.
    fn led_points(&self, layout: &Layout) -> Result<Transform, CouplingError> {
        let meshes: Vec<Mesh> = self.bodies.iter().map(|b| b.mesh.clone()).collect();
        let mut set = ConstraintSet::default();
        for i in 0..self.links.len() {
            self.relate_link(i, layout, &meshes, &mut set)?;
        }
        set.resolve(layout.freedoms(), &|i| layout.name(i))
    }

    /// The motion `shape` of the nodes, three values each, with that of the
    /// points that have a mass and follow faces by spreading links.
    pub(crate) fn with_points(&self, shape: &[f64]) -> Result<Vec<f64>, CouplingError> {
        let heavy = |p: &super::model::Point| p.mass != 0.0 || p.inertia != [0.0; 3];
        if !self.points.iter().any(heavy) {
            return Ok(shape.to_vec());
        }
        let transform = self.led_points(&Layout::of(self))?;
        let mut out = expanded(&transform, shape);
        // Nodes that follow a point keep what was given for them.
        out[..shape.len()].copy_from_slice(shape);
        Ok(out)
    }

    /// How the joints between points move when the nodes move by each of
    /// `shapes`, three values for each node, body after body. Their points
    /// must follow faces by spreading links.
    pub fn joint_motions(&self, shapes: &[&[f64]]) -> Result<Vec<Vec<Six>>, CouplingError> {
        let layout = Layout::of(self);
        let transform = self.led_points(&layout)?;
        let of = |shape: &&[f64]| {
            let u = expanded(&transform, shape);
            (self.joints.iter())
                .map(|j| j.motion(&self.points, &layout, &u))
                .collect()
        };
        Ok(shapes.iter().map(of).collect())
    }

    /// How far each joint between points opens along its first direction by
    /// each number of the motion of the nodes, three for each, body after
    /// body; the points follow faces as in [`Model::joint_motions`]. The same
    /// numbers say which forces on the nodes a force in the joint is.
    pub fn joint_pulls(&self) -> Result<Vec<Vec<f64>>, CouplingError> {
        let layout = Layout::of(self);
        let transform = self.led_points(&layout)?;
        let of = |joint: &super::PointJoint| {
            let mut row = vec![0.0; layout.freedoms()];
            for (i, c) in joint.row(0, &self.points, &layout) {
                row[i] += c;
            }
            let mut out = vec![0.0; 3 * layout.nodes()];
            for (i, v) in transform.free.iter().zip(transform.gather(&row)) {
                if let Some(to) = out.get_mut(*i) {
                    *to = v;
                }
            }
            out
        };
        Ok(self.joints.iter().map(of).collect())
    }

    /// The faces of a joint on `meshes`, and the numbers of the first nodes
    /// of their bodies.
    pub(crate) fn facing(
        &self,
        faces: [&FaceRef; 2],
        layout: &Layout,
        meshes: &[Mesh],
    ) -> Result<([Patch; 2], [usize; 2]), CouplingError> {
        let offsets = faces.map(|f| layout.first_node.get(f.body).copied().unwrap_or(0));
        let patch = |i: usize| self.patch_on(faces[i], meshes, offsets[i]);
        Ok(([patch(0)?, patch(1)?], offsets))
    }

    /// Meets the faces of every tie and closes their gaps in `meshes`.
    fn plan_ties(
        &self,
        layout: &Layout,
        meshes: &mut [Mesh],
    ) -> Result<Vec<TiePlan>, CouplingError> {
        let mut plans = Vec::with_capacity(self.ties.len());
        for tie in &self.ties {
            let ([a, b], offsets) = self.facing([&tie.first, &tie.second], layout, meshes)?;
            plans.push(plan(tie, [&a, &b], offsets)?);
        }
        if !plans.is_empty() {
            let mut nodes: Vec<V3> = meshes.iter().flat_map(|m| m.nodes.clone()).collect();
            close_gaps(&mut plans, &mut nodes)?;
            for (mesh, &first) in meshes.iter_mut().zip(&layout.first_node) {
                let count = mesh.nodes.len();
                mesh.nodes.copy_from_slice(&nodes[first..first + count]);
            }
        }
        Ok(plans)
    }

    /// The meshes of the bodies with the gaps between tied faces closed.
    pub(crate) fn closed_meshes(&self) -> Result<Vec<Mesh>, CouplingError> {
        let mut meshes: Vec<Mesh> = self.bodies.iter().map(|b| b.mesh.clone()).collect();
        self.plan_ties(&Layout::of(self), &mut meshes)?;
        Ok(meshes)
    }

    fn beams(&self) -> Result<Vec<Beam>, CouplingError> {
        self.bolts
            .iter()
            .map(|b| {
                let place = |i: usize| self.points.get(i).map(|p| p.place);
                let (Some(from), Some(to)) = (place(b.ends[0]), place(b.ends[1])) else {
                    return Err(CouplingError::BadReference(format!(
                        "a point of {}",
                        b.name
                    )));
                };
                check_material(&b.material, &b.name)?;
                if b.preload.is_some_and(|f| !f.is_finite()) {
                    return Err(CouplingError::BadBolt(b.name.clone()));
                }
                Beam::new(from, to, &b.section, &b.material)
                    .ok_or_else(|| CouplingError::BadBolt(b.name.clone()))
            })
            .collect()
    }

    fn loads(
        &self,
        layout: &Layout,
        meshes: &[Mesh],
        used: &[bool],
    ) -> Result<Vec<f64>, CouplingError> {
        let mut load = vec![0.0; layout.freedoms()];
        for (i, (body, mesh)) in self.bodies.iter().zip(meshes).enumerate() {
            let own = load_vector(mesh, &body.problem).map_err(|error| CouplingError::Engine {
                body: body.name.clone(),
                error,
            })?;
            load[layout.of_body(i)].copy_from_slice(&own);
        }
        let lost = |f: &usize| load[*f] != 0.0 && !used[*f / 3];
        if let Some(f) = (0..3 * layout.nodes()).find(lost) {
            return Err(CouplingError::BadReference(format!(
                "a load on {} (no element there)",
                layout.name(f)
            )));
        }
        for (i, p) in self.points.iter().enumerate() {
            let at = layout.of_point(i);
            load[at..at + 3].copy_from_slice(&p.force);
            load[at + 3..at + 6].copy_from_slice(&p.moment);
        }
        self.add_rest(layout, &mut load);
        if let Some(f) = (0..load.len()).find(|&f| !load[f].is_finite()) {
            return Err(CouplingError::BadReference(format!(
                "the load on {}",
                layout.name(f)
            )));
        }
        Ok(load)
    }

    /// The nodes of the face of a link with their share of its area: the
    /// nodal forces of a unit traction, so a pure force on a spreading
    /// link is a constant traction.
    pub(crate) fn linked_nodes(
        &self,
        link: usize,
        layout: &Layout,
        meshes: &[Mesh],
    ) -> Result<Vec<Linked>, CouplingError> {
        let link = &self.links[link];
        let refuse = || CouplingError::BadReference(format!("the face of {}", link.name));
        let mesh = meshes.get(link.face.body).ok_or_else(refuse)?;
        let patch = Patch::new(mesh, &link.face.set, 0).ok_or_else(refuse)?;
        let nodes: BTreeSet<usize> = patch
            .faces
            .iter()
            .flat_map(|f| f.nodes())
            .copied()
            .collect();
        let shares = match link.zone {
            Some(zone) => zone.shares(&patch).0,
            None => {
                let mut unit = Problem::new(self.bodies[link.face.body].problem.material);
                unit.traction_on_side_set(mesh, &link.face.set, AXES[0])
                    .map_err(|_| refuse())?;
                let all = load_vector(mesh, &unit).map_err(|_| refuse())?;
                nodes.iter().map(|&n| (n, all[3 * n])).collect()
            }
        };
        // The corners of straight 6-node faces have no share but rounding.
        let floor = 1e-12 * patch.area;
        let first = layout.first_node[link.face.body];
        Ok(shares
            .into_iter()
            .map(|(n, share)| {
                let share = if share.abs() > floor { share } else { 0.0 };
                (first + n, mesh.nodes[n], share)
            })
            .collect())
    }
}

/// All freedoms when the nodes move by `shape`.
fn expanded(transform: &Transform, shape: &[f64]) -> Vec<f64> {
    let value = |i: &usize| shape.get(*i).copied().unwrap_or(0.0);
    transform.expand(&transform.free.iter().map(value).collect::<Vec<f64>>())
}

fn check_material(m: &Material, name: &str) -> Result<(), CouplingError> {
    let good = m.e > 0.0 && m.e.is_finite() && m.nu > -1.0 && m.nu < 0.5;
    if good {
        Ok(())
    } else {
        Err(CouplingError::BadMaterial(name.to_string()))
    }
}

fn used_nodes(meshes: &[Mesh], layout: &Layout) -> Vec<bool> {
    let mut used = vec![false; layout.nodes()];
    for (mesh, &first) in meshes.iter().zip(&layout.first_node) {
        for &n in mesh.blocks.iter().flat_map(|b| &b.conn) {
            if let Some(u) = used.get_mut(first + n as usize) {
                *u = true;
            }
        }
    }
    used
}

/// The restraints and slides of a body as equations. The same freedom
/// restrained twice to one value (the common edge of two faces) is one
/// support; to two values it is a contradiction.
fn supports(
    body: &Body,
    first: usize,
    used: &[bool],
    set: &mut ConstraintSet,
    group: u32,
    held: &mut Held,
) -> Result<(), CouplingError> {
    let refuse = |error| CouplingError::Engine {
        body: body.name.clone(),
        error,
    };
    let count = body.mesh.nodes.len();
    let turned = slide::node_axes(&body.problem).map_err(refuse)?;
    let mut fixed: BTreeMap<(usize, usize), f64> = BTreeMap::new();
    for r in &body.problem.restraints {
        if r.node as usize >= count || r.dof > 2 {
            return Err(refuse(FeError::BadReference));
        }
        let node = first + r.node as usize;
        if turned.contains_key(&r.node) || !used[node] {
            continue;
        }
        let k = r.dof as usize;
        if fixed.insert((node, k), r.value) != Some(r.value) {
            set.fix(group, 3 * node + k, r.value);
            let list = held.entry(node).or_default();
            if !list.contains(&AXES[k]) {
                list.push(AXES[k]);
            }
        }
    }
    for (&n, axes) in &turned {
        if n as usize >= count {
            return Err(refuse(FeError::BadReference));
        }
        let node = first + n as usize;
        if !used[node] {
            continue;
        }
        for row in &axes.rows[..axes.blocked] {
            let terms = (0..3)
                .filter(|&k| row[k] != 0.0)
                .map(|k| (3 * node + k, row[k]))
                .collect();
            let prefer = (0..3).map(|k| 3 * node + k).collect();
            set.relate(group, terms, 0.0, prefer);
        }
        held.insert(node, axes.rows[..axes.blocked].to_vec());
    }
    Ok(())
}

/// The supports of a body along directions of their own as equations.
fn directions(
    body: &Body,
    first: usize,
    used: &[bool],
    set: &mut ConstraintSet,
    group: u32,
    held: &mut Held,
) -> Result<(), CouplingError> {
    let nodes = (body.supports.directions(body.mesh.nodes.len())).map_err(|error| {
        CouplingError::Support {
            body: body.name.clone(),
            error,
        }
    })?;
    for (&n, of_node) in &nodes {
        let node = first + n as usize;
        if !used[node] {
            continue;
        }
        let freedoms = [0, 1, 2].map(|k| 3 * node + k);
        for (direction, value) in &of_node.held {
            let terms = freedoms.into_iter().zip(*direction);
            let terms = terms.filter(|t| t.1 != 0.0).collect();
            set.relate(group, terms, *value, freedoms.to_vec());
            let list = held.entry(node).or_default();
            list.extend(orthogonal(*direction, list));
        }
    }
    Ok(())
}
