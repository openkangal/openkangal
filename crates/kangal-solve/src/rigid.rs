// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rigid bodies in space (assembly constraints, docs/design/assembly.md
//! "Constraints").
//!
//! Each free body has six unknowns: a translation and a rotation vector
//! applied on top of its current orientation, taken back to zero after
//! every step (the orientation is kept as a matrix, so no angle set ever
//! reaches a singularity). [`Relation`]s between points, lines, planes and
//! directions of the bodies give the equations. Solving is a damped Newton
//! iteration with minimum-norm steps, through the same factorisation of the
//! transposed Jacobian the sketch solver uses ([`Qrcp`]): it also gives the
//! redundant equations (over-constrained), and its null space the freedom
//! each body keeps (its remaining degrees of freedom).

use crate::linalg::Qrcp;
use crate::system::{max_abs, Status};

pub type V3 = [f64; 3];

pub(crate) fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub(crate) fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(crate) fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub(crate) fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(crate) fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub(crate) fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
pub(crate) fn unit(a: V3) -> V3 {
    let n = norm(a);
    if n > 0.0 {
        scale(a, 1.0 / n)
    } else {
        a
    }
}

/// Two unit vectors across `d` (and across each other).
pub(crate) fn across(d: V3) -> (V3, V3) {
    let d = unit(d);
    let seed = if d[0].abs() <= d[1].abs() && d[0].abs() <= d[2].abs() {
        [1.0, 0.0, 0.0]
    } else if d[1].abs() <= d[2].abs() {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let e1 = unit(sub(seed, scale(d, dot(seed, d))));
    (e1, cross(d, e1))
}

/// A rotation matrix (rows) times a vector.
fn mul(r: &[[f64; 3]; 3], v: V3) -> V3 {
    [dot(r[0], v), dot(r[1], v), dot(r[2], v)]
}

pub(crate) fn matmul(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}

/// The rotation by the rotation vector `w` (Rodrigues).
pub fn rotation(w: V3) -> [[f64; 3]; 3] {
    let angle = norm(w);
    if angle < 1e-15 {
        return [[1.0, -w[2], w[1]], [w[2], 1.0, -w[0]], [-w[1], w[0], 1.0]];
    }
    let k = scale(w, 1.0 / angle);
    let (s, c) = angle.sin_cos();
    let t = 1.0 - c;
    [
        [
            c + k[0] * k[0] * t,
            k[0] * k[1] * t - k[2] * s,
            k[0] * k[2] * t + k[1] * s,
        ],
        [
            k[1] * k[0] * t + k[2] * s,
            c + k[1] * k[1] * t,
            k[1] * k[2] * t - k[0] * s,
        ],
        [
            k[2] * k[0] * t - k[1] * s,
            k[2] * k[1] * t + k[0] * s,
            c + k[2] * k[2] * t,
        ],
    ]
}

/// Where a body is: a point `p` of it is at `rot · p + t`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// The rows of a rotation matrix.
    pub rot: [[f64; 3]; 3],
    pub t: V3,
}

impl Pose {
    pub const IDENTITY: Pose = Pose {
        rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        t: [0.0; 3],
    };

    pub fn point(&self, p: V3) -> V3 {
        add(mul(&self.rot, p), self.t)
    }

    pub fn direction(&self, d: V3) -> V3 {
        mul(&self.rot, d)
    }

    /// Point `p` of space in the body's own coordinates.
    pub(crate) fn local(&self, p: V3) -> V3 {
        let d = sub(p, self.t);
        std::array::from_fn(|k| (0..3).map(|i| self.rot[i][k] * d[i]).sum())
    }

    /// The pose after the step `(dt, w)`: turned by `w` about the body's
    /// origin as it is now, then moved by `dt`.
    fn stepped(&self, x: &[f64]) -> Pose {
        let r = rotation([x[3], x[4], x[5]]);
        Pose {
            rot: matmul(&r, &self.rot),
            t: add(self.t, [x[0], x[1], x[2]]),
        }
    }
}

/// A rigid body: where it is, and whether it may move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub pose: Pose,
    pub fixed: bool,
}

/// A point of body `.0`, in the body's own coordinates.
pub type At = (usize, V3);
/// A line or plane of body `.0`: a point and a direction (the plane's
/// normal), in the body's own coordinates.
pub type Through = (usize, V3, V3);

/// What must hold between two bodies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Relation {
    /// Two points coincide (3 equations).
    PointPoint { a: At, b: At },
    /// A point lies on a line (2 equations).
    PointLine { a: At, b: Through },
    /// A point is at the signed distance `d` from a plane, along its
    /// normal (1 equation).
    PointPlane { a: At, b: Through, d: f64 },
    /// A point is at the distance `d` from a line, on whichever side it is
    /// (1 equation).
    LineDistance { a: At, b: Through, d: f64 },
    /// Two directions are parallel (2 equations); `sign` +1 the same way,
    /// -1 opposite, `None` either way (the nearer).
    Parallel {
        a: (usize, V3),
        b: (usize, V3),
        sign: Option<f64>,
    },
    /// The cosine of the angle between two directions (1 equation).
    Cosine {
        a: (usize, V3),
        b: (usize, V3),
        cos: f64,
    },
    /// A planar angle: direction `a` is direction `b` turned by `angle`
    /// (radians, right-handed) about `axis`, a direction of `b`'s body;
    /// `b` is first projected across the axis (2 equations).
    Turned {
        a: (usize, V3),
        b: (usize, V3),
        axis: V3,
        angle: f64,
    },
    /// Two bodies are bent to each other but not twisted: each brings two
    /// directions at right angles, across its own axis. `x1 . y2 - y1 . x2 = 0`
    /// (1 equation), which is `(1 + cos bend) sin twist`.
    Untwisted {
        a: (usize, V3, V3),
        b: (usize, V3, V3),
    },
    /// Joint coordinates held, driven or moving together (joint.rs; 1
    /// equation).
    Linked(crate::joint::Linked),
    /// On, along or between curves (track.rs).
    Curved(crate::track::Curved),
}

/// Where a `Turned` relation wants its direction `a`, at `poses`.
pub(crate) fn turned_target(poses: &[Pose], b: (usize, V3), axis: V3, angle: f64) -> V3 {
    let k = unit(poses[b.0].direction(axis));
    let db = poses[b.0].direction(b.1);
    let across_k = unit(sub(db, scale(k, dot(db, k))));
    mul(&rotation(scale(k, angle)), across_k)
}

/// The part across direction `dir` of `d`: its length and its direction (any
/// across `dir` when the length is nil).
pub(crate) fn off_line(d: V3, dir: V3) -> (f64, V3) {
    let k = unit(dir);
    let off = sub(d, scale(k, dot(d, k)));
    let l = norm(off);
    if l < 1e-12 {
        (0.0, across(dir).0)
    } else {
        (l, scale(off, 1.0 / l))
    }
}

impl Relation {
    fn count(&self) -> usize {
        match self {
            Relation::PointPoint { .. } => 3,
            Relation::PointLine { .. } | Relation::Parallel { .. } | Relation::Turned { .. } => 2,
            Relation::PointPlane { .. }
            | Relation::LineDistance { .. }
            | Relation::Cosine { .. }
            | Relation::Untwisted { .. }
            | Relation::Linked(_) => 1,
            Relation::Curved(c) => c.count(),
        }
    }
}

/// Solver settings.
#[derive(Clone, Copy, Debug)]
pub struct RigidOptions {
    /// Largest residual that counts as satisfied (mm, or radians times
    /// `length`).
    pub tolerance: f64,
    pub max_iterations: usize,
    /// A length that makes a rotation comparable with a translation (about
    /// the size of the assembly, mm).
    pub length: f64,
}

impl Default for RigidOptions {
    fn default() -> Self {
        RigidOptions {
            tolerance: 1e-9,
            max_iterations: 100,
            length: 100.0,
        }
    }
}

/// What solving found.
#[derive(Clone, Debug, PartialEq)]
pub struct RigidReport {
    pub status: Status,
    /// Every relation holds.
    pub converged: bool,
    pub iterations: usize,
    /// The largest residual left.
    pub residual: f64,
    /// For each body: the degrees of freedom it keeps with the other bodies
    /// held where they are (0 for a fixed one).
    pub dof: Vec<usize>,
    /// Tags of relations some of whose equations repeat others.
    pub redundant: Vec<u32>,
    /// Tags of relations that cannot hold with the others.
    pub conflicting: Vec<u32>,
}

/// Bodies and the relations between them.
#[derive(Clone, Debug, Default)]
pub struct Rigid {
    pub bodies: Vec<Body>,
    /// Each relation with the caller's tag (a constraint id).
    pub relations: Vec<(Relation, u32)>,
    /// The curves of the relations on them.
    pub curves: crate::track::Curves,
}

/// The frozen across-vectors of the relations that need them, per
/// iteration (a basis that switched within a finite difference would
/// spoil the Jacobian).
pub(crate) type Bases = Vec<Option<(V3, V3)>>;

impl Rigid {
    pub fn new() -> Rigid {
        Rigid::default()
    }

    pub fn body(&mut self, pose: Pose, fixed: bool) -> usize {
        self.bodies.push(Body { pose, fixed });
        self.bodies.len() - 1
    }

    pub fn relate(&mut self, relation: Relation, tag: u32) {
        self.relations.push((relation, tag));
    }

    /// The column of each free body's first unknown.
    pub(crate) fn columns(&self) -> (Vec<Option<usize>>, usize) {
        let mut next = 0;
        let cols = self
            .bodies
            .iter()
            .map(|b| {
                (!b.fixed).then(|| {
                    next += 6;
                    next - 6
                })
            })
            .collect();
        (cols, next)
    }

    pub(crate) fn bases(&self, poses: &[Pose]) -> Bases {
        self.relations
            .iter()
            .map(|(r, _)| match *r {
                Relation::PointLine { b, .. } => Some(across(poses[b.0].direction(b.2))),
                Relation::Parallel { b, .. } => Some(across(poses[b.0].direction(b.1))),
                Relation::Turned { b, axis, angle, .. } => {
                    Some(across(turned_target(poses, b, axis, angle)))
                }
                Relation::Curved(c) => c.basis(&self.curves, poses),
                _ => None,
            })
            .collect()
    }

    /// The residuals at `poses`, one per equation, with the index of the
    /// relation each comes from.
    pub(crate) fn residuals(
        &self,
        poses: &[Pose],
        bases: &Bases,
        out: &mut Vec<f64>,
        owner: &mut Vec<usize>,
    ) {
        out.clear();
        owner.clear();
        for (k, (r, _)) in self.relations.iter().enumerate() {
            let mut push = |v: f64| {
                out.push(v);
                owner.push(k);
            };
            match *r {
                Relation::PointPoint { a, b } => {
                    let d = sub(poses[a.0].point(a.1), poses[b.0].point(b.1));
                    d.iter().for_each(|&v| push(v));
                }
                Relation::PointLine { a, b } => {
                    let (e1, e2) = bases[k].expect("a basis");
                    let d = sub(poses[a.0].point(a.1), poses[b.0].point(b.1));
                    push(dot(e1, d));
                    push(dot(e2, d));
                }
                Relation::PointPlane { a, b, d } => {
                    let n = unit(poses[b.0].direction(b.2));
                    let v = sub(poses[a.0].point(a.1), poses[b.0].point(b.1));
                    push(dot(n, v) - d);
                }
                Relation::LineDistance { a, b, d } => {
                    let v = sub(poses[a.0].point(a.1), poses[b.0].point(b.1));
                    push(off_line(v, poses[b.0].direction(b.2)).0 - d);
                }
                Relation::Parallel { a, .. } => {
                    let (e1, e2) = bases[k].expect("a basis");
                    let da = unit(poses[a.0].direction(a.1));
                    push(dot(e1, da));
                    push(dot(e2, da));
                }
                Relation::Cosine { a, b, cos } => {
                    let da = unit(poses[a.0].direction(a.1));
                    let db = unit(poses[b.0].direction(b.1));
                    push(dot(da, db) - cos);
                }
                Relation::Untwisted { a, b } => {
                    let (pa, pb) = (&poses[a.0], &poses[b.0]);
                    let one = dot(pa.direction(a.1), pb.direction(b.2));
                    push(one - dot(pa.direction(a.2), pb.direction(b.1)));
                }
                Relation::Turned { a, b, axis, angle } => {
                    let (e1, e2) = bases[k].expect("a basis");
                    let d = sub(
                        unit(poses[a.0].direction(a.1)),
                        turned_target(poses, b, axis, angle),
                    );
                    push(dot(e1, d));
                    push(dot(e2, d));
                }
                Relation::Linked(l) => push(l.residual(poses)),
                Relation::Curved(c) => c.residuals(&self.curves, poses, bases[k], &mut push),
            }
        }
    }

    pub(crate) fn poses_at(&self, x: &[f64], cols: &[Option<usize>], length: f64) -> Vec<Pose> {
        self.bodies
            .iter()
            .zip(cols)
            .map(|(b, c)| match c {
                Some(c) => {
                    let mut step = [0.0; 6];
                    step.copy_from_slice(&x[*c..*c + 6]);
                    for v in &mut step[3..] {
                        *v /= length;
                    }
                    b.pose.stepped(&step)
                }
                None => b.pose,
            })
            .collect()
    }

    /// Turns a free body of each `Parallel` (and `Turned`) whose
    /// directions start far apart onto its target, the least turn about
    /// the body's origin, so Newton starts near it. Across (90 degrees) the
    /// residual of a parallel is at its largest and its slope is nil, so
    /// Newton cannot leave; the wrong way round (oriented) it would land
    /// on the opposite side. An unoriented one goes to the nearer side.
    fn orient(&mut self) {
        // Nearer than this (cosine of 60 degrees), Newton finds it.
        const NEAR: f64 = 0.5;
        for k in 0..self.relations.len() {
            let (r, _) = self.relations[k];
            let poses: Vec<Pose> = self.bodies.iter().map(|b| b.pose).collect();
            if let Relation::Cosine { a, b, cos } = r {
                self.orient_cosine(&poses, a, b, cos);
                continue;
            }
            let (a, b, db, sign) = match r {
                Relation::Parallel { a, b, sign } => (a, b, poses[b.0].direction(b.1), sign),
                Relation::Turned { a, b, axis, angle } => {
                    (a, b, turned_target(&poses, b, axis, angle), Some(1.0))
                }
                _ => continue,
            };
            let (da, db) = (unit(poses[a.0].direction(a.1)), unit(db));
            let c = dot(da, db);
            let sign = sign.unwrap_or(if c < 0.0 { -1.0 } else { 1.0 });
            if c * sign >= NEAR {
                continue;
            }
            // The body that turns, its direction and where it should go.
            let (turn, from, to) = if !self.bodies[a.0].fixed {
                (a.0, da, scale(db, sign))
            } else if !self.bodies[b.0].fixed && matches!(r, Relation::Parallel { .. }) {
                (b.0, db, scale(da, sign))
            } else {
                continue;
            };
            let axis = cross(from, to);
            let s = norm(axis);
            let w = if s < 1e-12 {
                // Opposite: half a turn about any direction across.
                scale(across(from).0, std::f64::consts::PI)
            } else {
                scale(axis, s.atan2(dot(from, to)) / s)
            };
            let pose = self.bodies[turn].pose;
            self.bodies[turn].pose = Pose {
                rot: matmul(&rotation(w), &pose.rot),
                t: pose.t,
            };
        }
    }

    /// An angle that starts where its cosine has (almost) no slope, the
    /// two directions parallel or opposite, and does not hold: Newton
    /// cannot leave it (as a parallel across). The free body is
    /// turned to the angle first, about a direction across both.
    fn orient_cosine(&mut self, poses: &[Pose], a: (usize, V3), b: (usize, V3), cos: f64) {
        // Slope below this (sine of about 6 degrees): turn first.
        const FLAT: f64 = 0.1;
        let (da, db) = (
            unit(poses[a.0].direction(a.1)),
            unit(poses[b.0].direction(b.1)),
        );
        let c = dot(da, db).clamp(-1.0, 1.0);
        let target = cos.clamp(-1.0, 1.0);
        if (c - target).abs() < 1e-9 || (1.0 - c * c).sqrt() >= FLAT {
            return;
        }
        let (turn, from, to) = if !self.bodies[a.0].fixed {
            (a.0, da, db)
        } else if !self.bodies[b.0].fixed {
            (b.0, db, da)
        } else {
            return;
        };
        // A turn about from x to by +phi brings `from` nearer `to`.
        let n = cross(from, to);
        let axis = if norm(n) < 1e-12 {
            across(from).0
        } else {
            scale(n, 1.0 / norm(n))
        };
        let phi = c.acos() - target.acos();
        let pose = self.bodies[turn].pose;
        self.bodies[turn].pose = Pose {
            rot: matmul(&rotation(scale(axis, phi)), &pose.rot),
            t: pose.t,
        };
    }

    /// Moves the free bodies until every relation holds, as near as can be
    /// to where they are (minimum-norm steps), and reports. Bodies that can
    /// get there by translations alone are not turned: a minimum-norm step
    /// that mixes in a turn about each body's origin (where the part was
    /// modelled, not a property of the assembly) would leave them turned
    /// by a little for nothing, as when an axis is put on another one.
    ///
    /// When the relations cannot all be made to hold (or a pose would not be
    /// finite) the bodies are put back where they were before the call; the
    /// report still describes the attempt (its residual and the relations
    /// in conflict).
    pub fn solve(&mut self, options: &RigidOptions) -> RigidReport {
        let original = self.poses();
        self.orient();
        let start = self.poses();
        let (iterations, residual) = self.iterate(options, false);
        let mut report = if residual <= options.tolerance {
            self.report(options, iterations, residual)
        } else {
            for (body, p) in self.bodies.iter_mut().zip(start) {
                body.pose = p;
            }
            let (more, residual) = self.iterate(options, true);
            self.report(options, iterations + more, residual)
        };
        let finite = self.bodies.iter().all(|b| {
            b.pose.t.iter().all(|v| v.is_finite())
                && b.pose.rot.iter().flatten().all(|v| v.is_finite())
        });
        if !finite {
            report.converged = false;
            report.status = Status::Inconsistent;
        }
        if !report.converged {
            for (body, p) in self.bodies.iter_mut().zip(original) {
                body.pose = p;
            }
        }
        report
    }

    /// Damped minimum-norm steps until the relations hold or no step
    /// helps; `turn` false keeps the orientations. The iterations made and
    /// the last largest residual.
    pub(crate) fn iterate(&mut self, options: &RigidOptions, turn: bool) -> (usize, f64) {
        let length = options.length.max(1e-9);
        let (cols, n) = self.columns();
        let mut iterations = 0;
        let mut residual = f64::INFINITY;
        while iterations < options.max_iterations {
            let bases = self.bases(&self.poses());
            let (r, _, mut jt) = self.linearise(&bases, length);
            residual = max_abs(r.iter().copied());
            if residual <= options.tolerance || n == 0 {
                break;
            }
            if !turn {
                // Each free body's columns are its translation, then its
                // rotation (`columns`).
                for row in &mut jt {
                    for (j, v) in row.iter_mut().enumerate() {
                        if j % 6 >= 3 {
                            *v = 0.0;
                        }
                    }
                }
            }
            let qr = Qrcp::with_tolerance(n, &jt, 1e-9);
            let b: Vec<f64> = r.iter().map(|v| -v).collect();
            let step = qr.min_norm_solve(&b);
            // Damped: halve until the residual goes down.
            let before: f64 = r.iter().map(|v| v * v).sum();
            let mut alpha = 1.0;
            let mut taken = false;
            for _ in 0..30 {
                let x: Vec<f64> = step.iter().map(|v| v * alpha).collect();
                let poses = self.poses_at(&x, &cols, length);
                let (mut rr, mut o) = (Vec::new(), Vec::new());
                self.residuals(&poses, &self.bases(&poses), &mut rr, &mut o);
                let after: f64 = rr.iter().map(|v| v * v).sum();
                if after < before {
                    for (body, p) in self.bodies.iter_mut().zip(poses) {
                        body.pose = p;
                    }
                    taken = true;
                    break;
                }
                alpha *= 0.5;
            }
            iterations += 1;
            if !taken {
                break;
            }
        }
        (iterations, residual)
    }

    pub(crate) fn poses(&self) -> Vec<Pose> {
        self.bodies.iter().map(|b| b.pose).collect()
    }

    /// The state at the current poses without moving anything: whether the
    /// relations hold, the freedom left and the redundant relations.
    pub fn analyse(&self, options: &RigidOptions) -> RigidReport {
        let bases = self.bases(&self.poses());
        let (r, _, _) = self.linearise(&bases, options.length.max(1e-9));
        let residual = max_abs(r.iter().copied());
        self.report(options, 0, residual)
    }

    fn report(&self, options: &RigidOptions, iterations: usize, _last: f64) -> RigidReport {
        let length = options.length.max(1e-9);
        let (cols, n) = self.columns();
        let bases = self.bases(&self.poses());
        let (r, owner, jt) = self.linearise(&bases, length);
        let residual = max_abs(r.iter().copied());
        let converged = residual <= options.tolerance * 10.0;
        let tag = |i: usize| self.relations[owner[i]].1;
        let mut dof = vec![0; self.bodies.len()];
        let (mut redundant, mut conflicting) = (Vec::new(), Vec::new());
        // The freedom of each body with the others held where they are:
        // six less the rank of its columns of J.
        for (body, c) in cols.iter().enumerate() {
            let Some(c) = c else { continue };
            let block: Vec<Vec<f64>> = jt.iter().map(|row| row[*c..*c + 6].to_vec()).collect();
            let rank = if block.is_empty() {
                0
            } else {
                Qrcp::with_tolerance(6, &block, 1e-7).rank
            };
            dof[body] = 6 - rank.min(6);
        }
        if n > 0 && !jt.is_empty() {
            let qr = Qrcp::with_tolerance(n, &jt, 1e-7);
            for group in qr.dependencies() {
                let tags: Vec<u32> = group.iter().map(|&i| tag(i)).collect();
                // Only a group with an equation that does not hold is in
                // conflict: a redundant group elsewhere in a system that
                // fails (two pins seated twice over) still holds.
                let failing = group
                    .iter()
                    .any(|&i| r[i].is_nan() || r[i].abs() > options.tolerance * 10.0);
                for t in tags {
                    let list = if failing {
                        &mut conflicting
                    } else {
                        &mut redundant
                    };
                    if !list.contains(&t) {
                        list.push(t);
                    }
                }
            }
        }
        if !converged {
            for (i, v) in r.iter().enumerate() {
                // A NaN residual conflicts too.
                if (v.is_nan() || v.abs() > options.tolerance * 10.0)
                    && !conflicting.contains(&tag(i))
                {
                    conflicting.push(tag(i));
                }
            }
        }
        // A relation between two fixed bodies has zero columns in J, so no
        // dependency names it; when it does not hold, its own residual put
        // it in conflict above. One that holds is never blamed for a
        // failure elsewhere: nothing can move it, so it cannot be the cause.
        redundant.retain(|t| !conflicting.contains(t));
        redundant.sort_unstable();
        conflicting.sort_unstable();
        let status = if !converged {
            Status::Inconsistent
        } else if !redundant.is_empty() {
            Status::Over
        } else if dof.iter().any(|&d| d > 0) {
            Status::Under
        } else {
            Status::Iso
        };
        RigidReport {
            status,
            converged,
            iterations,
            residual,
            dof,
            redundant,
            conflicting,
        }
    }

    /// The largest residual of each tag's relations at the current poses,
    /// by tag (NaN when one of them is NaN). Any tags: the size follows the
    /// relations, not the tag values.
    pub fn tag_residuals(&self) -> std::collections::BTreeMap<u32, f64> {
        // `f64::max` would drop a NaN.
        self.by_tag(|most, v| {
            if v.is_nan() || most.is_nan() {
                f64::NAN
            } else {
                most.max(v.abs())
            }
        })
    }

    /// The Euclidean norm of the residuals of each tag's relations at the
    /// current poses, by tag: for a point off a line, its distance, however
    /// the two directions across the line are chosen.
    pub fn tag_norms(&self) -> std::collections::BTreeMap<u32, f64> {
        self.by_tag(f64::hypot)
    }

    /// The residuals of each tag's relations folded from 0 with `fold`.
    fn by_tag(&self, fold: impl Fn(f64, f64) -> f64) -> std::collections::BTreeMap<u32, f64> {
        let bases = self.bases(&self.poses());
        let (mut r, mut owner) = (Vec::new(), Vec::new());
        self.residuals(&self.poses(), &bases, &mut r, &mut owner);
        let mut out: std::collections::BTreeMap<u32, f64> =
            self.relations.iter().map(|(_, t)| (*t, 0.0)).collect();
        for (v, k) in r.iter().zip(owner) {
            let slot = out.entry(self.relations[k].1).or_insert(0.0);
            *slot = fold(*slot, *v);
        }
        out
    }

    /// [`Rigid::tag_residuals`] as a list indexed by tag, for tags counted
    /// 0, 1, 2, ... (at most one per relation). Its length never exceeds the
    /// number of relations, whatever the tags: a tag at or past that (tags
    /// that are not counted from 0) is not in the list; read such tags with
    /// [`Rigid::tag_residuals`].
    pub fn residuals_by_tag(&self) -> Vec<f64> {
        let by_tag = self.tag_residuals();
        let count = by_tag
            .keys()
            .next_back()
            .map_or(0, |&t| (t as usize).saturating_add(1))
            .min(self.relations.len());
        let mut out = vec![0.0f64; count];
        for (t, v) in by_tag.range(..count as u32) {
            out[*t as usize] = *v;
        }
        out
    }

    /// The number of equations.
    pub fn equations(&self) -> usize {
        self.relations.iter().map(|(r, _)| r.count()).sum()
    }

    /// The motions body `body` keeps with the other bodies held where they
    /// are (its degrees of freedom):
    /// the translations it keeps first, then the turns, each about an axis
    /// through a point (the translations it keeps taken out of them).
    /// Empty for a fixed body; six motions for a body nothing relates.
    pub fn freedoms(&self, body: usize, options: &RigidOptions) -> Vec<Freedom> {
        let length = options.length.max(1e-9);
        let (cols, _) = self.columns();
        let Some(Some(c)) = cols.get(body).copied() else {
            return Vec::new();
        };
        let bases = self.bases(&self.poses());
        let (_, _, jt) = self.linearise(&bases, length);
        // The null space of the body's columns: the steps (dt, w L) that
        // change no equation to first order.
        let mut m = [[0.0; 6]; 6];
        for row in &jt {
            for i in 0..6 {
                for j in 0..6 {
                    m[i][j] += row[c + i] * row[c + j];
                }
            }
        }
        let (values, vectors) = symmetric_eigen(m);
        let top = values.iter().fold(1.0f64, |a, v| a.max(v.abs()));
        let null: Vec<[f64; 6]> = (0..6)
            .filter(|&k| values[k].abs() <= 1e-10 * top)
            .map(|k| std::array::from_fn(|i| vectors[i][k]))
            .collect();
        if null.is_empty() {
            return Vec::new();
        }
        // Within it, the steps that do not turn: the null space of their
        // turning parts.
        let n = null.len();
        let mut g = [[0.0; 6]; 6];
        for i in 0..n {
            for j in 0..n {
                g[i][j] = (3..6).map(|r| null[i][r] * null[j][r]).sum();
            }
        }
        let (gv, ga) = symmetric_eigen(g);
        let mut moves: Vec<V3> = Vec::new();
        let mut turns: Vec<[f64; 6]> = Vec::new();
        for k in 0..n {
            let mix: [f64; 6] =
                std::array::from_fn(|r| (0..n).map(|i| ga[i][k] * null[i][r]).sum());
            if gv[k].abs() <= 1e-10 {
                // Gram-Schmidt against those found.
                let mut t = [mix[0], mix[1], mix[2]];
                for m in &moves {
                    t = sub(t, scale(*m, dot(t, *m)));
                }
                if norm(t) > 1e-9 {
                    moves.push(unit(t));
                }
            } else {
                turns.push(mix);
            }
        }
        let origin = self.bodies[body].pose.t;
        let mut out: Vec<Freedom> = moves
            .iter()
            .map(|&t| Freedom::Translation(tidy(t)))
            .collect();
        for v in turns {
            let w = [v[3] / length, v[4] / length, v[5] / length];
            let mut dt = [v[0], v[1], v[2]];
            for m in &moves {
                dt = sub(dt, scale(*m, dot(dt, *m)));
            }
            let ww = dot(w, w);
            if ww <= 0.0 {
                continue;
            }
            let point = add(origin, scale(cross(w, dt), 1.0 / ww));
            out.push(Freedom::Rotation {
                point: point.map(|x| if x.abs() < 1e-7 { 0.0 } else { x }),
                axis: tidy(unit(w)),
            });
        }
        out
    }
}

/// A motion a body keeps ([`Rigid::freedoms`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Freedom {
    /// Along a direction (unit).
    Translation(V3),
    /// About the line through `point` along `axis` (unit).
    Rotation { point: V3, axis: V3 },
}

/// A unit direction with the components that are noise set to zero and
/// its sign chosen so that its largest component is positive.
fn tidy(d: V3) -> V3 {
    let d = d.map(|x| if x.abs() < 1e-9 { 0.0 } else { x });
    let big = d
        .iter()
        .copied()
        .fold(0.0f64, |a, x| if x.abs() > a.abs() + 1e-12 { x } else { a });
    if big < 0.0 {
        scale(d, -1.0).map(|x| x + 0.0)
    } else {
        d
    }
}

/// The eigenvalues and eigenvectors (the columns) of a symmetric 6 x 6
/// matrix, by cyclic Jacobi rotations.
fn symmetric_eigen(mut a: [[f64; 6]; 6]) -> ([f64; 6], [[f64; 6]; 6]) {
    let mut v = [[0.0; 6]; 6];
    for (i, row) in v.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for _ in 0..100 {
        let off: f64 = (0..6)
            .flat_map(|i| (0..6).filter(move |&j| j != i).map(move |j| (i, j)))
            .map(|(i, j)| a[i][j] * a[i][j])
            .sum();
        if off < 1e-30 {
            break;
        }
        for p in 0..6 {
            for q in p + 1..6 {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..6 {
                    let (akp, akq) = (a[k][p], a[k][q]);
                    a[k][p] = c * akp - s * akq;
                    a[k][q] = s * akp + c * akq;
                }
                for k in 0..6 {
                    let (apk, aqk) = (a[p][k], a[q][k]);
                    a[p][k] = c * apk - s * aqk;
                    a[q][k] = s * apk + c * aqk;
                }
                for row in v.iter_mut() {
                    let (vp, vq) = (row[p], row[q]);
                    row[p] = c * vp - s * vq;
                    row[q] = s * vp + c * vq;
                }
            }
        }
    }
    (std::array::from_fn(|i| a[i][i]), v)
}

#[cfg(test)]
mod tests {
    use super::*;

    const X: V3 = [1.0, 0.0, 0.0];
    const Y: V3 = [0.0, 1.0, 0.0];
    const Z: V3 = [0.0, 0.0, 1.0];
    const O: V3 = [0.0, 0.0, 0.0];

    fn near(a: V3, b: V3) -> bool {
        norm(sub(a, b)) < 1e-7
    }

    /// A far start: turned about a skew axis and moved away.
    fn far() -> Pose {
        Pose {
            rot: rotation([0.7, -1.9, 0.4]),
            t: [140.0, -75.0, 260.0],
        }
    }

    #[test]
    fn a_shaft_in_a_hole_with_its_shoulder_on_the_face_converges_from_far_away() {
        let mut s = Rigid::new();
        let ground = s.body(Pose::IDENTITY, true);
        let shaft = s.body(far(), false);
        // The hole's axis: through (45, 20, 0) along z; the face z = 8,
        // normal +z. The shaft's axis: its z axis; its shoulder z = 5,
        // normal -z (out of the material below the collar... facing down).
        let axis = (ground, [45.0, 20.0, 0.0], Z);
        s.relate(
            Relation::Parallel {
                a: (shaft, Z),
                b: (ground, Z),
                sign: Some(1.0),
            },
            1,
        );
        s.relate(
            Relation::PointLine {
                a: (shaft, O),
                b: axis,
            },
            1,
        );
        s.relate(
            Relation::Parallel {
                a: (shaft, [0.0, 0.0, -1.0]),
                b: (ground, Z),
                sign: Some(-1.0),
            },
            2,
        );
        s.relate(
            Relation::PointPlane {
                a: (shaft, [0.0, 0.0, 5.0]),
                b: (ground, [0.0, 0.0, 8.0], Z),
                d: 0.0,
            },
            2,
        );
        let report = s.solve(&RigidOptions::default());
        assert!(report.converged, "{report:?}");
        let p = s.bodies[shaft].pose;
        assert!(near(p.direction(Z), Z), "{:?}", p.direction(Z));
        let on_axis = p.point(O);
        assert!((on_axis[0] - 45.0).abs() < 1e-7 && (on_axis[1] - 20.0).abs() < 1e-7);
        assert!((p.point([0.0, 0.0, 5.0])[2] - 8.0).abs() < 1e-7);
        // It can still turn about its axis: one degree of freedom. The
        // parallel normals repeat the parallel axes: redundant (Over).
        assert_eq!(report.dof, vec![0, 1]);
        assert_eq!(report.status, Status::Over);
        assert_eq!(report.redundant, vec![1, 2]);
    }

    #[test]
    fn axes_that_start_across_each_other_line_up_and_the_held_body_stays() {
        // A screw standing up (axis z) put in a bore along x: the axes
        // start at 90 degrees, where a parallel has no slope. Only the
        // screw moves; the jaw is held.
        for sign in [None, Some(1.0), Some(-1.0)] {
            let mut r = Rigid::new();
            let screw = r.body(
                Pose {
                    rot: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                    t: [40.0, 30.0, 60.0],
                },
                false,
            );
            let jaw = r.body(Pose::IDENTITY, true);
            r.relate(
                Relation::Parallel {
                    a: (screw, [0.0, 0.0, 1.0]),
                    b: (jaw, [1.0, 0.0, 0.0]),
                    sign,
                },
                0,
            );
            r.relate(
                Relation::PointLine {
                    a: (screw, [0.0, 0.0, 0.0]),
                    b: (jaw, [80.0, 30.0, 35.0], [1.0, 0.0, 0.0]),
                },
                0,
            );
            let report = r.solve(&RigidOptions::default());
            assert!(report.converged, "{sign:?}: {report:?}");
            let axis = r.bodies[screw].pose.direction([0.0, 0.0, 1.0]);
            let want = sign.unwrap_or(1.0);
            assert!(near(axis, [want, 0.0, 0.0]), "{sign:?}: {axis:?}");
            let at = r.bodies[screw].pose.t;
            assert!(
                (at[1] - 30.0).abs() < 1e-6 && (at[2] - 35.0).abs() < 1e-6,
                "{at:?}"
            );
            assert_eq!(r.bodies[jaw].pose.t, [0.0, 0.0, 0.0]);
        }
    }

    #[test]
    fn degrees_of_freedom_count_down_as_relations_come() {
        let mut s = Rigid::new();
        let g = s.body(Pose::IDENTITY, true);
        let b = s.body(far(), false);
        assert_eq!(s.analyse(&RigidOptions::default()).dof, vec![0, 6]);
        // A plane on a plane: 3 left (slide two ways, turn about the normal).
        s.relate(
            Relation::Parallel {
                a: (b, Z),
                b: (g, Z),
                sign: Some(-1.0),
            },
            1,
        );
        s.relate(
            Relation::PointPlane {
                a: (b, O),
                b: (g, O, Z),
                d: 0.0,
            },
            1,
        );
        let r = s.solve(&RigidOptions::default());
        assert!(r.converged);
        assert_eq!(r.dof, vec![0, 3]);
        assert_eq!(r.status, Status::Under);
        // A point on the plane y = 10: 2 left (slide along x, turn).
        s.relate(
            Relation::PointPlane {
                a: (b, O),
                b: (g, [0.0, 10.0, 0.0], Y),
                d: 0.0,
            },
            2,
        );
        let r = s.solve(&RigidOptions::default());
        assert_eq!(r.dof, vec![0, 2]);
        // An angle of 30 degrees between an edge and x: 1 left (slide).
        s.relate(
            Relation::Cosine {
                a: (b, X),
                b: (g, X),
                cos: 30f64.to_radians().cos(),
            },
            3,
        );
        s.relate(
            Relation::PointPlane {
                a: (b, O),
                b: (g, [25.0, 0.0, 0.0], X),
                d: 0.0,
            },
            4,
        );
        let r = s.solve(&RigidOptions::default());
        assert!(r.converged, "{r:?}");
        assert_eq!(r.dof, vec![0, 0]);
        assert_eq!(r.status, Status::Iso);
        let p = s.bodies[b].pose;
        assert!(near(p.point(O), [25.0, 10.0, 0.0]));
        assert!((dot(p.direction(X), X) - 30f64.to_radians().cos()).abs() < 1e-9);
    }

    #[test]
    fn conflicting_offsets_are_reported_by_their_tags_and_nothing_converges() {
        let mut s = Rigid::new();
        let g = s.body(Pose::IDENTITY, true);
        let b = s.body(far(), false);
        s.relate(
            Relation::Parallel {
                a: (b, Z),
                b: (g, Z),
                sign: Some(1.0),
            },
            1,
        );
        s.relate(
            Relation::PointPlane {
                a: (b, O),
                b: (g, O, Z),
                d: 10.0,
            },
            1,
        );
        s.relate(
            Relation::PointPlane {
                a: (b, O),
                b: (g, O, Z),
                d: 25.0,
            },
            2,
        );
        s.relate(
            Relation::PointLine {
                a: (b, O),
                b: (g, O, Z),
            },
            3,
        );
        let r = s.solve(&RigidOptions::default());
        assert!(!r.converged);
        assert_eq!(r.status, Status::Inconsistent);
        assert!(
            r.conflicting.contains(&1) && r.conflicting.contains(&2),
            "{r:?}"
        );
        assert!(!r.conflicting.contains(&3), "{r:?}");
    }

    #[test]
    fn an_angle_between_faces_that_start_parallel_is_reached() {
        // The cosine of 0 has no slope; the free body is turned to
        // 30 degrees before Newton, and the fixed one stays.
        for start in [0.0f64, 180.0] {
            let mut s = Rigid::new();
            let g = s.body(Pose::IDENTITY, true);
            let turned = Pose {
                rot: rotation([0.0, 0.0, start.to_radians()]),
                t: [5.0, 0.0, 0.0],
            };
            let b = s.body(turned, false);
            s.relate(
                Relation::Cosine {
                    a: (b, X),
                    b: (g, X),
                    cos: 30f64.to_radians().cos(),
                },
                1,
            );
            let r = s.solve(&RigidOptions::default());
            assert!(r.converged, "from {start}: {r:?}");
            let d = s.bodies[b].pose.direction(X);
            assert!((dot(unit(d), X) - 30f64.to_radians().cos()).abs() < 1e-9);
            assert_eq!(s.bodies[g].pose.rot, Pose::IDENTITY.rot);
        }
    }

    #[test]
    fn a_redundant_pair_that_holds_is_not_blamed_for_a_conflict_elsewhere() {
        let mut s = Rigid::new();
        let g = s.body(Pose::IDENTITY, true);
        // A body that cannot hold offsets 10 and 25 from the ground.
        let b = s.body(far(), false);
        // A body seated twice over the same way: redundant, but it holds.
        let c = s.body(Pose::IDENTITY, false);
        let parallel = |a, t| {
            (
                Relation::Parallel {
                    a: (a, Z),
                    b: (g, Z),
                    sign: Some(1.0),
                },
                t,
            )
        };
        let (r1, t1) = parallel(b, 1);
        s.relate(r1, t1);
        for (d, tag) in [(10.0, 1), (25.0, 2)] {
            s.relate(
                Relation::PointPlane {
                    a: (b, O),
                    b: (g, O, Z),
                    d,
                },
                tag,
            );
        }
        let (r4, t4) = parallel(c, 4);
        s.relate(r4, t4);
        for tag in [5, 6] {
            s.relate(
                Relation::PointPlane {
                    a: (c, O),
                    b: (g, O, Z),
                    d: 0.0,
                },
                tag,
            );
        }
        let r = s.solve(&RigidOptions::default());
        assert!(!r.converged);
        assert!(
            r.conflicting.contains(&1) && r.conflicting.contains(&2),
            "{r:?}"
        );
        for t in [4, 5, 6] {
            assert!(!r.conflicting.contains(&t), "{t} holds: {r:?}");
        }
        assert!(
            r.redundant.contains(&5) || r.redundant.contains(&6),
            "{r:?}"
        );
    }

    #[test]
    fn two_free_bodies_and_a_point_on_a_point() {
        let mut s = Rigid::new();
        let g = s.body(Pose::IDENTITY, true);
        let a = s.body(far(), false);
        let b = s.body(
            Pose {
                rot: rotation([0.0, 0.3, 2.0]),
                t: [-30.0, 5.0, 9.0],
            },
            false,
        );
        s.relate(
            Relation::PointPoint {
                a: (a, [1.0, 2.0, 3.0]),
                b: (g, [10.0, 0.0, 0.0]),
            },
            1,
        );
        s.relate(
            Relation::PointPoint {
                a: (b, O),
                b: (a, [5.0, 5.0, 5.0]),
            },
            2,
        );
        let r = s.solve(&RigidOptions::default());
        assert!(r.converged);
        // Each with the others held: the second turns about its point; the
        // first about the line through its two points.
        assert_eq!(r.dof, vec![0, 1, 3]);
        let pa = s.bodies[a].pose;
        assert!(near(pa.point([1.0, 2.0, 3.0]), [10.0, 0.0, 0.0]));
        assert!(near(s.bodies[b].pose.point(O), pa.point([5.0, 5.0, 5.0])));
        // Rotations stay rotations.
        for row in pa.rot {
            assert!((norm(row) - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn a_planar_angle_turns_a_plane_about_the_axis_both_ways_round() {
        for (start, angle) in [(0.2, std::f64::consts::FRAC_PI_6), (0.2, -2.0), (3.0, 4.0)] {
            let mut s = Rigid::new();
            let g = s.body(Pose::IDENTITY, true);
            let b = s.body(
                Pose {
                    rot: rotation([0.0, start, 0.0]),
                    t: O,
                },
                false,
            );
            s.relate(
                Relation::Turned {
                    a: (b, X),
                    b: (g, X),
                    axis: Y,
                    angle,
                },
                1,
            );
            let r = s.solve(&RigidOptions::default());
            assert!(r.converged, "{start} {angle}");
            // One equation pair: turning about y is taken, 4 left.
            assert_eq!(r.dof, vec![0, 4]);
            let d = s.bodies[b].pose.direction(X);
            let want = mul(&rotation([0.0, angle, 0.0]), X);
            assert!(norm(sub(d, want)) < 1e-9, "{d:?} {want:?}");
        }
    }

    /// A shaft in the hole of a fixed housing (axis on axis)
    /// keeps a slide along the axis and a turn about it; its
    /// shoulder on the housing's face then leaves the turn alone.
    #[test]
    fn a_shaft_in_a_hole_keeps_a_slide_and_a_turn() {
        let mut s = Rigid::new();
        let ground = s.body(Pose::IDENTITY, true);
        let at = [45.0, 20.0, 0.0];
        let shaft = s.body(
            Pose {
                rot: rotation([0.0, 0.0, 0.0]),
                t: at,
            },
            false,
        );
        s.relate(
            Relation::Parallel {
                a: (shaft, Z),
                b: (ground, Z),
                sign: Some(1.0),
            },
            1,
        );
        s.relate(
            Relation::PointLine {
                a: (shaft, O),
                b: (ground, at, Z),
            },
            1,
        );
        let options = RigidOptions::default();
        assert!(s.freedoms(ground, &options).is_empty());
        let free = s.freedoms(shaft, &options);
        assert_eq!(free.len(), 2, "{free:?}");
        let Freedom::Translation(d) = free[0] else {
            panic!("{free:?}");
        };
        assert!(near(d, Z) || near(d, [0.0, 0.0, -1.0]), "{d:?}");
        let Freedom::Rotation { point, axis } = free[1] else {
            panic!("{free:?}");
        };
        assert!(near(axis, Z) || near(axis, [0.0, 0.0, -1.0]), "{axis:?}");
        // The axis goes through the hole's.
        let off = sub(point, at);
        assert!(norm([off[0], off[1], 0.0]) < 1e-6, "{point:?}");
        // The shoulder on the face: only the turn stays.
        s.relate(
            Relation::PointPlane {
                a: (shaft, O),
                b: (ground, [0.0, 0.0, 0.0], Z),
                d: 0.0,
            },
            2,
        );
        let free = s.freedoms(shaft, &options);
        assert_eq!(free.len(), 1, "{free:?}");
        assert!(matches!(free[0], Freedom::Rotation { .. }), "{free:?}");
        // A body nothing relates keeps all six.
        let loose = s.body(far(), false);
        assert_eq!(s.freedoms(loose, &options).len(), 6);
    }
}
