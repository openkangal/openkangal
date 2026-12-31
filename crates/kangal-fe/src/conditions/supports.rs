// SPDX-License-Identifier: AGPL-3.0-or-later
//! Supports: displacements held or enforced along any directions, in the
//! axes of the part, a local cartesian or a cylindrical system. Design:
//! `docs/design/fe-conditions.md`.

use super::vector::{add, cross, dot, finite, norm, perpendiculars, scale, sub, unit, V3};
use super::{position, Axis, AxisSystem, ConditionError};
use kangal_field::Mesh;
use std::collections::BTreeMap;

/// Two held directions closer than this (sine of the angle) count as one,
/// as for the sliders of [`crate::Problem`]: nodes on the seam of two
/// tangent faces get nearly equal normals.
const SAME_DIRECTION: f64 = 0.02;

/// Where a node must move this many times further than either support asks,
/// to satisfy two nearly parallel ones, they contradict each other.
const RUNAWAY: f64 = 10.0;

/// The held directions of the nodes and the displacement along each (mm).
/// Several supports may hold the same node.
#[derive(Clone, Debug, Default)]
pub struct Supports {
    held: BTreeMap<u32, Vec<(V3, f64)>>,
}

/// The directions of one node: held ones with their displacement, then the
/// free ones, together three perpendicular unit vectors.
#[derive(Clone, Debug)]
pub(crate) struct NodeDirections {
    pub held: Vec<(V3, f64)>,
    pub free: Vec<V3>,
}

impl Supports {
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// Every held node with a direction and its displacement.
    pub fn all(&self) -> impl Iterator<Item = (u32, V3, f64)> + '_ {
        let each = self.held.iter();
        each.flat_map(|(n, list)| list.iter().map(|(d, value)| (*n, *d, *value)))
    }

    /// Adds the supports of `other`.
    pub fn add(&mut self, other: &Supports) {
        for (node, list) in &other.held {
            self.held.entry(*node).or_default().extend(list);
        }
    }

    /// Moves `node` by `value` along `direction` (any length but zero) and
    /// leaves it free across it.
    pub fn hold(
        &mut self,
        node: u32,
        direction: [f64; 3],
        value: f64,
    ) -> Result<(), ConditionError> {
        let direction = unit(direction).ok_or(ConditionError::BadValue("the direction"))?;
        if !value.is_finite() {
            return Err(ConditionError::BadValue("the displacement"));
        }
        self.held.entry(node).or_default().push((direction, value));
        Ok(())
    }

    /// Holds the nodes in all directions.
    pub fn clamp(&mut self, mesh: &Mesh, nodes: &[u32]) -> Result<(), ConditionError> {
        self.enforce(mesh, nodes, &AxisSystem::GLOBAL, [Some(0.0); 3])
    }

    /// Gives the nodes a displacement (mm) along each direction of `axes`
    /// that has a value; `None` leaves the direction free. In a cylindrical
    /// system the directions are radial, tangential and axial at each node.
    pub fn enforce(
        &mut self,
        mesh: &Mesh,
        nodes: &[u32],
        axes: &AxisSystem,
        values: [Option<f64>; 3],
    ) -> Result<(), ConditionError> {
        if nodes.is_empty() {
            return Err(ConditionError::Empty("nodes"));
        }
        for &node in nodes {
            let directions = match (axes.at(position(mesh, node)?), axes) {
                (Some(d), _) => d,
                // On the axis "radial" and "tangential" mean something only
                // when both are held or both are free.
                (None, AxisSystem::Cylindrical(axis))
                    if values[..2] == [None; 2] || values[..2] == [Some(0.0); 2] =>
                {
                    let [u, v] = perpendiculars(axis.direction);
                    [u, v, axis.direction]
                }
                _ => return Err(ConditionError::NodeOnAxis(node)),
            };
            for (direction, value) in directions.into_iter().zip(values) {
                if let Some(value) = value {
                    self.hold(node, direction, value)?;
                }
            }
        }
        Ok(())
    }

    /// Moves the nodes as a rigid body: `shift` (mm) and a small turn
    /// `angle` (rad, as a vector along the axis) about `centre`.
    pub fn move_rigidly(
        &mut self,
        mesh: &Mesh,
        nodes: &[u32],
        shift: [f64; 3],
        angle: [f64; 3],
        centre: [f64; 3],
    ) -> Result<(), ConditionError> {
        if nodes.is_empty() {
            return Err(ConditionError::Empty("nodes"));
        }
        for &node in nodes {
            let u = add(shift, cross(angle, sub(position(mesh, node)?, centre)));
            for (k, value) in u.into_iter().enumerate() {
                let mut direction = [0.0; 3];
                direction[k] = 1.0;
                self.hold(node, direction, value)?;
            }
        }
        Ok(())
    }

    /// The other half of the part is behind the plane: its nodes stay in it.
    pub fn symmetry_plane(
        &mut self,
        mesh: &Mesh,
        nodes: &[u32],
        point: [f64; 3],
        normal: [f64; 3],
    ) -> Result<(), ConditionError> {
        if nodes.is_empty() {
            return Err(ConditionError::Empty("nodes"));
        }
        let normal = unit(normal)
            .filter(|_| finite(point))
            .ok_or(ConditionError::BadValue("the plane"))?;
        let size = mesh
            .nodes
            .iter()
            .map(|p| norm(sub(*p, point)))
            .fold(0.0, f64::max);
        for &node in nodes {
            let off = dot(sub(position(mesh, node)?, point), normal);
            if off.abs() > 1e-5 * size {
                return Err(ConditionError::NodeOffPlane(node));
            }
            self.hold(node, normal, 0.0)?;
        }
        Ok(())
    }

    /// A pin through the cylinder around `axis`: no movement towards or away
    /// from the axis; along it only when `axial` is false, around it only
    /// when `tangential` is false.
    pub fn pin(
        &mut self,
        mesh: &Mesh,
        nodes: &[u32],
        axis: &Axis,
        axial: bool,
        tangential: bool,
    ) -> Result<(), ConditionError> {
        let hold = |on: bool| on.then_some(0.0);
        let values = [Some(0.0), hold(tangential), hold(axial)];
        self.enforce(mesh, nodes, &AxisSystem::Cylindrical(*axis), values)
    }

    /// The perpendicular directions of every supported node.
    pub(crate) fn directions(
        &self,
        node_count: usize,
    ) -> Result<BTreeMap<u32, NodeDirections>, ConditionError> {
        let mut out = BTreeMap::new();
        for (&node, list) in &self.held {
            if node as usize >= node_count {
                return Err(crate::FeError::BadReference.into());
            }
            out.insert(node, perpendicular_set(node, list)?);
        }
        Ok(out)
    }
}

/// Turns the held directions of a node into perpendicular ones that ask for
/// the same movement.
fn perpendicular_set(node: u32, list: &[(V3, f64)]) -> Result<NodeDirections, ConditionError> {
    let largest = list.iter().fold(0.0f64, |m, h| m.max(h.1.abs()));
    let mut held: Vec<(V3, f64)> = Vec::with_capacity(3);
    for &(direction, value) in list {
        let (mut w, mut left) = (direction, value);
        // Twice, so the result is perpendicular to rounding.
        for _ in 0..2 {
            for (h, v) in &held {
                let along = dot(w, *h);
                w = sub(w, scale(*h, along));
                left -= along * v;
            }
        }
        let rest = norm(w);
        if rest > SAME_DIRECTION {
            let value = left / rest;
            if value.abs() > RUNAWAY * largest {
                return Err(ConditionError::Conflict(node));
            }
            held.push((scale(w, 1.0 / rest), value));
        } else if left.abs() > 2.0 * SAME_DIRECTION * largest {
            return Err(ConditionError::Conflict(node));
        }
    }
    let first = held[0].0;
    let free = match held.len() {
        1 => perpendiculars(first).to_vec(),
        2 => vec![cross(first, held[1].0)],
        _ => Vec::new(),
    };
    Ok(NodeDirections { held, free })
}
