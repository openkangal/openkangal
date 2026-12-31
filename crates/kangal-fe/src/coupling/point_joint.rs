// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two points joined in directions of their own: stiff in some motions, held
//! or driven in others, free in the rest. One type for a bushing, a spring
//! between two places, a piece of a weld and the joints of a mechanism.
//! Design: `docs/design/mesh-connections.md`, "Joints between points".

use super::assemble::Layout;
use super::equations::ConstraintSet;
use super::error::CouplingError;
use super::model::{Model, Point};
use super::vec3::{add_scaled, cross, dot, norm, sub, turn_rows, AXES, V3};
use kangal_linsolve::Coo;

/// Six numbers, for the motions along the three axes, then about them.
pub type Six = [f64; 6];

/// A joint between two points, or between a point and the ground. What
/// counts is how the second one moves against the first, measured at `at` as
/// if both were rigid up to there; so forces and moments balance wherever the
/// points lie. Small motions: the axes do not turn with the parts.
#[derive(Clone, Debug, PartialEq)]
pub struct PointJoint {
    pub name: String,
    pub from: usize,
    /// `None`: the ground.
    pub to: Option<usize>,
    pub at: V3,
    /// Unit vectors at right angles.
    pub axes: [V3; 3],
    /// Force for each motion: symmetric, nowhere negative.
    pub stiffness: [Six; 6],
    /// The force it has while nothing moves: that of a tightened spring.
    pub at_rest: Six,
    /// Motions it does not leave free but gives a value, usually zero.
    pub held: [Option<f64>; 6],
}

/// What a joint between points carries.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointJointForces {
    /// The force and the moment about `at` on the first point, along the
    /// axes of the joint: a stretched spring pulls it forward.
    pub force: Six,
    /// The motion of the second point against the first.
    pub motion: Six,
}

/// The stiffness of a joint between the freedoms of its points, in the axes of
/// the space.
#[derive(Clone, Debug)]
pub(crate) struct PointBlock {
    /// Six of each point.
    pub freedoms: Vec<u32>,
    /// Row-major.
    pub stiffness: Vec<f64>,
    /// What it pulls with against each freedom while nothing moves.
    pub at_rest: Vec<f64>,
}

/// Axes further from right angles than this are refused.
const SQUARE: f64 = 1e-9;

impl PointJoint {
    /// Free in every motion, along the axes of the space.
    pub fn new(name: impl Into<String>, from: usize, to: Option<usize>, at: V3) -> Self {
        PointJoint {
            name: name.into(),
            from,
            to,
            at,
            axes: AXES,
            stiffness: [[0.0; 6]; 6],
            at_rest: [0.0; 6],
            held: [None; 6],
        }
    }

    /// Turns the axes so that the first one lies along `direction`.
    pub fn along(mut self, direction: V3) -> Self {
        let first = direction.map(|x| x / norm(direction));
        let least = (0..3).fold(0, |b, k| {
            if first[k].abs() < first[b].abs() {
                k
            } else {
                b
            }
        });
        let second = cross(first, AXES[least]);
        let second = second.map(|x| x / norm(second));
        self.axes = [first, second, cross(first, second)];
        self
    }

    /// Its own stiffness in each motion.
    pub fn stiff(mut self, by_motion: Six) -> Self {
        for (k, v) in by_motion.into_iter().enumerate() {
            self.stiffness[k][k] = v;
        }
        self
    }

    fn hold(mut self, motions: &[usize]) -> Self {
        motions.iter().for_each(|&k| self.held[k] = Some(0.0));
        self
    }

    /// Both parts can only turn about `axis` against each other.
    pub fn hinge(name: &str, ends: (usize, Option<usize>), at: V3, axis: V3) -> Self {
        let free = Self::new(name, ends.0, ends.1, at).along(axis);
        free.hold(&[0, 1, 2, 4, 5])
    }

    /// Both parts turn about `at` in every direction.
    pub fn ball(name: &str, ends: (usize, Option<usize>), at: V3) -> Self {
        Self::new(name, ends.0, ends.1, at).hold(&[0, 1, 2])
    }

    /// Both parts can only slide along `axis`.
    pub fn slider(name: &str, ends: (usize, Option<usize>), at: V3, axis: V3) -> Self {
        let free = Self::new(name, ends.0, ends.1, at).along(axis);
        free.hold(&[1, 2, 3, 4, 5])
    }

    /// Both parts slide along `axis` and turn about it.
    pub fn sleeve(name: &str, ends: (usize, Option<usize>), at: V3, axis: V3) -> Self {
        let free = Self::new(name, ends.0, ends.1, at).along(axis);
        free.hold(&[1, 2, 4, 5])
    }

    /// Both parts move as one.
    pub fn fixed(name: &str, ends: (usize, Option<usize>), at: V3) -> Self {
        Self::new(name, ends.0, ends.1, at).hold(&[0, 1, 2, 3, 4, 5])
    }

    /// A spring between two points at different places, which pulls along the
    /// line between them, with this tension while nothing moves.
    pub fn spring(
        name: &str,
        [from, to]: [usize; 2],
        points: &[Point],
        stiffness: f64,
        tension: f64,
    ) -> Option<Self> {
        let (a, b) = (points.get(from)?.place, points.get(to)?.place);
        let line = sub(b, a);
        // Points at one place give no direction.
        (norm(line) > 0.0).then(|| {
            let mut out = Self::new(name, from, Some(to), a).along(line);
            out.stiffness[0][0] = stiffness;
            out.at_rest[0] = tension;
            out
        })
    }

    /// The motion `k` as a sum over the freedoms of both points.
    pub(super) fn row(&self, k: usize, points: &[Point], layout: &Layout) -> Vec<(usize, f64)> {
        let axis = self.axes[k % 3];
        let ends = [(Some(self.from), -1.0), (self.to, 1.0)];
        let mut out = Vec::with_capacity(12);
        for (point, sign) in ends {
            let Some(point) = point else { continue };
            let first = layout.of_point(point);
            if k >= 3 {
                out.extend((0..3).map(|i| (first + 3 + i, sign * axis[i])));
                continue;
            }
            out.extend((0..3).map(|i| (first + i, sign * axis[i])));
            // u + θ × arm, along the axis.
            let arms = turn_rows(sub(self.at, points[point].place));
            let turn = (0..3).fold([0.0; 3], |s, i| add_scaled(s, axis[i], arms[i]));
            out.extend((0..3).map(|i| (first + 3 + i, sign * turn[i])));
        }
        out.retain(|t| t.1 != 0.0);
        out
    }

    pub(crate) fn block(&self, points: &[Point], layout: &Layout) -> PointBlock {
        let ends = std::iter::once(self.from).chain(self.to);
        let freedoms: Vec<u32> = ends
            .flat_map(|p| (0..6).map(move |k| (layout.of_point(p) + k) as u32))
            .collect();
        let size = freedoms.len();
        let rows: [Vec<f64>; 6] = std::array::from_fn(|k| {
            let mut out = vec![0.0; size];
            for (i, c) in self.row(k, points, layout) {
                let at = freedoms.iter().position(|f| *f as usize == i);
                out[at.expect("a freedom of its points")] = c;
            }
            out
        });
        let mut stiffness = vec![0.0; size * size];
        let mut at_rest = vec![0.0; size];
        for (a, (own, rest)) in rows.iter().zip(self.stiffness.iter().zip(&self.at_rest)) {
            at_rest.iter_mut().zip(a).for_each(|(o, c)| *o += c * rest);
            for (b, k) in rows.iter().zip(own).filter(|x| *x.1 != 0.0) {
                for (row, c) in stiffness.chunks_exact_mut(size).zip(a) {
                    row.iter_mut().zip(b).for_each(|(o, d)| *o += c * k * d);
                }
            }
        }
        PointBlock {
            freedoms,
            stiffness,
            at_rest,
        }
    }

    pub(super) fn motion(&self, points: &[Point], layout: &Layout, u: &[f64]) -> Six {
        std::array::from_fn(|k| {
            let row = self.row(k, points, layout);
            row.iter().map(|(i, c)| c * u[*i]).sum()
        })
    }

    fn check(&self, points: usize) -> Result<(), CouplingError> {
        let known = |p: usize| p < points;
        let numbers = self.stiffness.iter().flatten().chain(&self.at_rest);
        let numbers = numbers.chain(self.held.iter().flatten()).chain(&self.at);
        let square = (0..3).all(|i| {
            (i..3).all(|j| {
                let want = if i == j { 1.0 } else { 0.0 };
                (dot(self.axes[i], self.axes[j]) - want).abs() <= SQUARE
            })
        });
        let good = known(self.from)
            && self.to.is_none_or(|to| known(to) && to != self.from)
            && square
            && numbers.into_iter().all(|v| v.is_finite())
            && stores_energy(&self.stiffness);
        if good {
            Ok(())
        } else {
            Err(CouplingError::BadReference(self.name.clone()))
        }
    }
}

/// Is `k` symmetric, and does no motion give energy? By elimination with
/// the largest diagonal first.
fn stores_energy(k: &[Six; 6]) -> bool {
    // Motions along and about axes have different units: compare each entry
    // with its own diagonals.
    let size = |i: usize, j: usize| (k[i][i].abs() * k[j][j].abs()).sqrt();
    let every = |good: &dyn Fn(usize, usize) -> bool| (0..6).all(|i| (0..6).all(|j| good(i, j)));
    let symmetric = every(&|i, j| (k[i][j] - k[j][i]).abs() <= 1e-9 * size(i, j));
    if !symmetric || (0..6).any(|i| k[i][i] < 0.0) {
        return false;
    }
    let scale: Six = std::array::from_fn(|i| if k[i][i] > 0.0 { k[i][i].sqrt() } else { 1.0 });
    let mut a: [Six; 6] =
        std::array::from_fn(|i| std::array::from_fn(|j| k[i][j] / (scale[i] * scale[j])));
    let mut left: Vec<usize> = (0..6).collect();
    while let Some(at) = (0..left.len()).max_by(|p, q| {
        let of = |n: &usize| a[left[*n]][left[*n]];
        of(p).total_cmp(&of(q))
    }) {
        let p = left.swap_remove(at);
        if a[p][p] <= 1e-9 {
            // Nothing left but rounding, on and off the diagonal.
            let small = |i: &usize| left.iter().chain([&p]).all(|j| a[*i][*j].abs() <= 1e-9);
            return a[p][p] >= -1e-9 && left.iter().chain([&p]).all(small);
        }
        for &i in &left {
            let part = a[i][p] / a[p][p];
            for &j in &left {
                a[i][j] -= part * a[p][j];
            }
        }
    }
    true
}

impl Model {
    /// The stiffness of the joints between points.
    pub(super) fn add_point_joints(
        &self,
        layout: &Layout,
        out: &mut Coo,
    ) -> Result<(), CouplingError> {
        for joint in &self.joints {
            joint.check(self.points.len())?;
            let rows: [_; 6] = std::array::from_fn(|k| joint.row(k, &self.points, layout));
            for (a, own) in rows.iter().zip(&joint.stiffness) {
                for (b, k) in rows.iter().zip(own).filter(|x| *x.1 != 0.0) {
                    for (i, c) in a {
                        b.iter().for_each(|(j, d)| out.push(*i, *j, c * k * d));
                    }
                }
            }
        }
        Ok(())
    }

    /// The forces the joints have while nothing moves, on both their points.
    pub(super) fn add_rest(&self, layout: &Layout, load: &mut [f64]) {
        for joint in &self.joints {
            for (k, f) in joint.at_rest.iter().enumerate().filter(|x| *x.1 != 0.0) {
                for (i, c) in joint.row(k, &self.points, layout) {
                    load[i] -= c * f;
                }
            }
        }
    }

    /// The motions a joint holds or drives, as equations of `group`.
    pub(super) fn relate_joint(
        &self,
        joint: usize,
        layout: &Layout,
        set: &mut ConstraintSet,
        group: u32,
    ) {
        let joint = &self.joints[joint];
        for (k, value) in joint.held.iter().enumerate() {
            if let Some(value) = value {
                set.relate(
                    group,
                    joint.row(k, &self.points, layout),
                    *value,
                    Vec::new(),
                );
            }
        }
    }

    /// What each joint carries at the displacements `u`. `holding` are the
    /// forces of its equations on its first point, about that point.
    pub(crate) fn joint_forces(
        &self,
        layout: &Layout,
        u: &[f64],
        holding: &[(V3, V3)],
    ) -> Vec<PointJointForces> {
        let of = |(joint, (force, moment)): (&PointJoint, &(V3, V3))| {
            let motion = joint.motion(&self.points, layout, u);
            let arm = sub(self.points[joint.from].place, joint.at);
            let moment = add_scaled(*moment, 1.0, cross(arm, *force));
            let mut out: Six = std::array::from_fn(|k| {
                let elastic: f64 = joint.stiffness[k]
                    .iter()
                    .zip(&motion)
                    .map(|(k, r)| k * r)
                    .sum();
                elastic + joint.at_rest[k]
            });
            for (i, axis) in joint.axes.iter().enumerate() {
                out[i] += dot(*axis, *force);
                out[3 + i] += dot(*axis, moment);
            }
            PointJointForces { force: out, motion }
        };
        self.joints.iter().zip(holding).map(of).collect()
    }
}
