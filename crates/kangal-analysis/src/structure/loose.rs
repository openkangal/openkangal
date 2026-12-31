// SPDX-License-Identifier: AGPL-3.0-or-later
//! What can still move, found on the geometry before any meshing: each held
//! or joined point blocks a direction of the rigid motions of the bodies,
//! and what no point blocks is free (docs/design/analysis-bodies.md, "What
//! can move").
//!
//! A joint that can part blocks nothing for certain. Bodies that need it are
//! computed with weak springs; a motion that is free even while everything
//! touches is no fault as long as no load drives it.

use super::check::refuse;
use super::fastener::{Connector, Motion};
use super::floating::Pin;
use super::{BodyFace, FaceJoint, Joint, JointKind, Structure};
use crate::motion::{blocked, blocked_by, points};
use crate::symmetric::eigenvalues;
use crate::{AnalysisError, Hold};
use glam::DVec3;
use kangal_geom::geom::Mesh as Triangles;
use kangal_geom::tess::tessellate;

/// A pivot below this part of the largest one is a free motion.
const FREE: f64 = 1e-7;
/// The work of the loads along a free motion, against their size, that
/// counts as none.
const NO_WORK: f64 = 1e-6;

/// A turn whose axis passes a body within this many of its radii is called a
/// turn; about an axis further off it hardly differs from a slide.
const NEAR_AXIS: f64 = 10.0;

/// A small rigid motion: a shift at the centre of the body and a turn about
/// it, in units of its radius.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Rigid {
    pub shift: DVec3,
    pub turn: DVec3,
}

/// A motion of the bodies that nothing blocks.
#[derive(Clone, Debug)]
pub(super) struct FreeMotion {
    pub of_body: Vec<Rigid>,
}

/// The middle and radius of a body.
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    pub centre: DVec3,
    pub radius: f64,
}

/// The free motions of a structure.
#[derive(Clone, Debug)]
pub(super) struct Freedom {
    pub frames: Vec<Frame>,
    /// Free even while every joint touches.
    pub always: Vec<FreeMotion>,
    /// The bodies that only joints which can part hold, or nothing.
    pub floating: Vec<bool>,
}

/// How joints that can part count.
#[derive(Clone, Copy, PartialEq)]
enum Parting {
    Closed,
    Open,
}

/// One blocked direction: how each body moves along it.
type Block = Vec<(usize, [f64; 6])>;

struct Shapes<'a> {
    structure: &'a Structure<'a>,
    tess: Vec<Triangles>,
    frames: Vec<Frame>,
    /// Places of the first body held along a direction beside the restraints.
    pins: Vec<Pin>,
}

/// Finds what is free in a structure with restraints. Refuses a body that
/// is joined to nothing, and restraints that leave the whole free.
pub(super) fn freedom(structure: &Structure) -> Result<Freedom, AnalysisError> {
    let shapes = Shapes::of(structure);
    if let Some(name) = alone(structure) {
        return Err(refuse(format!(
            "{name} is joined to nothing and nothing holds it"
        )));
    }
    match shapes.free_as_one() {
        0 => {}
        n => return Err(AnalysisError::FreeToMove(n)),
    }
    Ok(shapes.freedom())
}

/// The same without asking for restraints.
pub(super) fn freedom_unheld(structure: &Structure) -> Result<Freedom, AnalysisError> {
    freedom_pinned(structure, &[])
}

/// The same with the first body held at `pins` as well: all bodies as one
/// cannot move then.
pub(super) fn freedom_pinned(
    structure: &Structure,
    pins: &[Pin],
) -> Result<Freedom, AnalysisError> {
    if structure.bodies.len() > 1 {
        if let Some(name) = alone(structure) {
            return Err(refuse(format!("{name} is joined to nothing")));
        }
    }
    let shapes = Shapes {
        pins: pins.to_vec(),
        ..Shapes::of(structure)
    };
    Ok(shapes.freedom())
}

/// The motions the restraints leave to all bodies as one, about the middle of
/// them all.
pub(super) fn motions_as_one(structure: &Structure) -> (Frame, Vec<Rigid>) {
    let (frame, gram) = Shapes::of(structure).gram_as_one();
    let free = null_vectors(gram.into_iter().flatten().collect(), 6);
    let motion = |v: &Vec<f64>| Rigid {
        shift: DVec3::from_slice(v),
        turn: DVec3::from_slice(&v[3..]),
    };
    (frame, free.iter().map(motion).collect())
}

/// Is something held from outside?
pub(super) fn grounded(structure: &Structure) -> bool {
    !structure.restraints.is_empty() || structure.joints.iter().any(to_ground)
}

/// Does the joint hold on to the ground?
fn to_ground(joint: &Joint) -> bool {
    joint.kind.sides()[1].is_empty()
}

/// A body without any joint or restraint.
fn alone<'a>(structure: &'a Structure) -> Option<&'a str> {
    let mut met = vec![false; structure.bodies.len()];
    let mut meet = |faces: &[BodyFace]| faces.iter().for_each(|f| met[f.body] = true);
    for joint in &structure.joints {
        let sides = joint.kind.sides();
        sides.iter().for_each(|s| meet(s));
    }
    let held = structure.restraints.iter().flat_map(|r| r.by_body());
    held.for_each(|(b, _)| met[b] = true);
    let at = met.iter().position(|m| !m)?;
    Some(&structure.bodies[at].name)
}

impl<'a> Shapes<'a> {
    fn of(structure: &'a Structure) -> Shapes<'a> {
        let tess: Vec<Triangles> = (structure.bodies.iter())
            .map(|b| tessellate(b.solid))
            .collect();
        let frame = |t: &Triangles| {
            let (lo, hi) = t.bounds().unwrap_or((DVec3::ZERO, DVec3::ZERO));
            Frame {
                centre: 0.5 * (lo + hi),
                radius: (0.5 * lo.distance(hi)).max(1e-9),
            }
        };
        Shapes {
            structure,
            frames: tess.iter().map(frame).collect(),
            tess,
            pins: Vec::new(),
        }
    }

    fn freedom(self) -> Freedom {
        let certain = self.free(Parting::Open);
        let count = self.frames.len();
        let floating = (0..count).map(|b| certain.iter().any(|m| m.amount(b) > 1e-6));
        Freedom {
            floating: floating.collect(),
            always: self.free(Parting::Closed),
            frames: self.frames,
        }
    }

    /// How body `b` moves along `n` at `p`, by its six motions.
    fn row(&self, b: usize, p: DVec3, n: DVec3) -> [f64; 6] {
        let Frame { centre, radius } = self.frames[b];
        let m = ((p - centre) / radius).cross(n);
        [n.x, n.y, n.z, m.x, m.y, m.z]
    }

    fn against(&self, [a, b]: [usize; 2], p: DVec3, n: DVec3) -> Block {
        vec![(a, self.row(a, p, n)), (b, self.row(b, p, -n))]
    }

    /// The same as [`Shapes::against`] for a turn about `n`.
    fn turning(&self, [a, b]: [usize; 2], n: DVec3) -> Block {
        let row = |b: usize, n: DVec3| {
            let m = n / self.frames[b].radius * self.frames[a].radius;
            (b, [0.0, 0.0, 0.0, m.x, m.y, m.z])
        };
        vec![row(a, n), row(b, -n)]
    }

    fn of_restraints(&self) -> Vec<Vec<Block>> {
        let mut out = Vec::new();
        for r in &self.structure.restraints {
            for (b, own) in r.by_body() {
                let held = blocked_by(self.structure.bodies[b].solid, &self.tess[b], &own);
                let row = |(p, n): (DVec3, DVec3)| vec![(b, self.row(b, p, n))];
                out.push(held.into_iter().map(row).collect());
            }
        }
        // Each as firm as a restraint.
        let pins = self.pins.iter();
        out.extend(pins.map(|(p, n)| vec![vec![(0, self.row(0, *p, *n))]]));
        out
    }

    /// The middle of the display points of `faces`.
    fn middle(&self, faces: &[BodyFace]) -> DVec3 {
        let all: Vec<DVec3> = by_body(faces)
            .into_iter()
            .flat_map(|(b, f)| points(self.structure.bodies[b].solid, &self.tess[b], &f))
            .map(|p| p.0)
            .collect();
        all.iter().sum::<DVec3>() / all.len().max(1) as f64
    }

    fn of_joint(&self, joint: &Joint, parting: Parting) -> Vec<Block> {
        match &joint.kind {
            JointKind::Faces {
                first,
                second,
                behaviour,
                ..
            } => {
                if behaviour.opens() && parting == Parting::Open {
                    return Vec::new();
                }
                self.of_faces(first, second[0].body, *behaviour)
            }
            JointKind::Bolt(bolt) => {
                let pair = [bolt.ends[0][0].body, bolt.ends[1][0].body];
                let middle = 0.5 * (bolt.axis[0] + bolt.axis[1]);
                let shifts = DVec3::AXES.map(|n| self.against(pair, middle, n));
                let turns = DVec3::AXES.map(|n| self.turning(pair, n));
                shifts.into_iter().chain(turns).collect()
            }
            JointKind::Weld(weld) => {
                let pair = [weld.ends[0][0].body, weld.ends[1][0].body];
                let places = weld.shape.places();
                let middle = places.iter().sum::<DVec3>() / places.len() as f64;
                let shifts = DVec3::AXES.map(|n| self.against(pair, middle, n));
                let turns = DVec3::AXES.map(|n| self.turning(pair, n));
                shifts.into_iter().chain(turns).collect()
            }
            JointKind::Connector(connector) => self.of_connector(connector),
            JointKind::Strut(strut) => {
                let pair = [strut.ends[0][0].body, strut.ends[1][0].body];
                let ends = [self.middle(&strut.ends[0]), self.middle(&strut.ends[1])];
                let line = (ends[1] - ends[0]).normalize_or_zero();
                vec![self.against(pair, ends[0], line)]
            }
            JointKind::Spring(spring) => {
                let a = spring.ends[0][0].body;
                let at = self.middle(&spring.ends[0]);
                let mut out = Vec::new();
                for (k, n) in DVec3::AXES.into_iter().enumerate() {
                    let ground = |mut block: Block| {
                        if spring.ends[1].is_empty() {
                            block.truncate(1);
                        }
                        block
                    };
                    let pair = [a, spring.ends[1].first().map_or(a, |f| f.body)];
                    if spring.stiffness[k] > 0.0 {
                        out.push(ground(self.against(pair, at, n)));
                    }
                    if spring.turning[k] > 0.0 {
                        out.push(ground(self.turning(pair, n)));
                    }
                }
                out
            }
        }
    }

    fn of_connector(&self, connector: &Connector) -> Vec<Block> {
        let [first, second] = &connector.ends;
        let ground = second.is_empty();
        let pair = [
            first[0].body,
            second.first().map_or(first[0].body, |f| f.body),
        ];
        let middle = || {
            // As in the element layer: the mean of the two middles.
            let own = self.middle(first);
            if ground {
                own
            } else {
                0.5 * (own + self.middle(second))
            }
        };
        let at = connector.at.unwrap_or_else(middle);
        let axes = connector.axes().unwrap_or(DVec3::AXES);
        let holds = |m: &Motion| !matches!(m, Motion::Free) && *m != Motion::Elastic(0.0);
        let held = (0..6).filter(|k| holds(&connector.motions[*k]));
        held.map(|k| {
            let mut block = if k < 3 {
                self.against(pair, at, axes[k])
            } else {
                self.turning(pair, axes[k - 3])
            };
            if ground {
                block.truncate(1);
            }
            block
        })
        .collect()
    }

    fn of_faces(&self, first: &[BodyFace], other: usize, behaviour: FaceJoint) -> Vec<Block> {
        let slides = matches!(behaviour, FaceJoint::Sliding | FaceJoint::Touching)
            || behaviour == FaceJoint::Friction(0.0);
        let hold = if slides { Hold::Slide } else { Hold::Clamp };
        let mut out = Vec::new();
        for (b, faces) in by_body(first) {
            let solid = self.structure.bodies[b].solid;
            for (p, n) in blocked(solid, &self.tess[b], hold, &faces) {
                out.push(self.against([b, other], p, n));
            }
        }
        out
    }

    fn free(&self, parting: Parting) -> Vec<FreeMotion> {
        let joints = self.structure.joints.iter();
        let groups = joints.map(|j| self.of_joint(j, parting));
        let n = 6 * self.frames.len();
        let mut gram = vec![0.0; n * n];
        for group in self.of_restraints().into_iter().chain(groups) {
            // Every joint counts the same, however many points it has.
            let weight = 1.0 / group.len().max(1) as f64;
            for block in group {
                for (a, x) in &block {
                    for (b, y) in &block {
                        for (i, x) in x.iter().enumerate() {
                            for (j, y) in y.iter().enumerate() {
                                gram[(6 * a + i) * n + 6 * b + j] += weight * x * y;
                            }
                        }
                    }
                }
            }
        }
        null_vectors(gram, n)
            .iter()
            .map(|v| FreeMotion::of(v))
            .collect()
    }

    /// How many motions the restraints leave to all bodies as one.
    fn free_as_one(&self) -> usize {
        let values = eigenvalues(self.gram_as_one().1);
        let largest = values.iter().copied().fold(0.0, f64::max);
        values.iter().filter(|v| !(**v > FREE * largest)).count()
    }

    /// What the restraints do to each pair of motions of all bodies as one,
    /// and the frame these are about.
    fn gram_as_one(&self) -> (Frame, [[f64; 6]; 6]) {
        let lows = self.frames.iter().map(|f| f.centre - f.radius);
        let highs = self.frames.iter().map(|f| f.centre + f.radius);
        let (lo, hi) = (
            lows.fold(DVec3::MAX, DVec3::min),
            highs.fold(DVec3::MIN, DVec3::max),
        );
        let frame = Frame {
            centre: 0.5 * (lo + hi),
            radius: 0.5 * lo.distance(hi),
        };
        let whole = Shapes {
            structure: self.structure,
            tess: self.tess.clone(),
            frames: vec![frame; self.frames.len()],
            pins: self.pins.clone(),
        };
        let springs = self.structure.joints.iter().filter(|j| to_ground(j));
        let springs = springs.map(|j| whole.of_joint(j, Parting::Closed));
        let mut gram = [[0.0; 6]; 6];
        for group in whole.of_restraints().into_iter().chain(springs) {
            let weight = 1.0 / group.len().max(1) as f64;
            for (_, row) in group.into_iter().flatten() {
                for (g, a) in gram.iter_mut().zip(row) {
                    for (x, b) in g.iter_mut().zip(row) {
                        *x += weight * a * b;
                    }
                }
            }
        }
        (frame, gram)
    }
}

impl Rigid {
    /// The displacement of the point `p` of a body, or of all as one.
    pub fn at(&self, frame: &Frame, p: DVec3) -> DVec3 {
        self.shift + self.turn.cross((p - frame.centre) / frame.radius)
    }

    /// A turn about the line that stays where it is, or a slide. The middle
    /// of a lever goes further than the lever turns, and yet it turns.
    fn in_words(&self, frame: &Frame) -> String {
        let Rigid { shift, turn } = *self;
        let along = turn.try_normalize().map_or(0.0, |t| shift.dot(t).abs());
        let far = shift.length() > NEAR_AXIS * turn.length();
        if turn == DVec3::ZERO || far || along >= turn.length() {
            return format!("slide along {}", direction(shift));
        }
        let off = turn.cross(shift) / turn.length_squared();
        let about = format!("turn about {}", direction(turn));
        if off.length() < 1e-3 {
            return about;
        }
        let p = frame.centre + frame.radius * off;
        // Without a minus before zero.
        let [x, y, z] = p.to_array().map(|x| (10.0 * x).round() / 10.0 + 0.0);
        format!("{about} through ({x:.1}, {y:.1}, {z:.1})")
    }
}

impl FreeMotion {
    fn of(v: &[f64]) -> FreeMotion {
        let of_body = v.chunks_exact(6).map(|v| Rigid {
            shift: DVec3::from_slice(v),
            turn: DVec3::from_slice(&v[3..]),
        });
        FreeMotion {
            of_body: of_body.collect(),
        }
    }

    /// How far body `b` moves.
    pub fn amount(&self, b: usize) -> f64 {
        self.of_body[b]
            .shift
            .length()
            .max(self.of_body[b].turn.length())
    }

    /// The displacement of a point of body `b`.
    pub fn at(&self, b: usize, frame: &Frame, p: DVec3) -> DVec3 {
        self.of_body[b].at(frame, p)
    }

    /// The names of the bodies that move and how, for a message.
    pub fn in_words(&self, structure: &Structure, frames: &[Frame]) -> (String, String) {
        let count = structure.bodies.len();
        let largest = (0..count).map(|b| self.amount(b)).fold(0.0, f64::max);
        let moving: Vec<usize> = (0..count)
            .filter(|b| self.amount(*b) > 0.3 * largest)
            .collect();
        let names: Vec<&str> = (moving.iter().take(3))
            .map(|b| structure.bodies[*b].name.as_str())
            .collect();
        let mut names = names.join(", ");
        if moving.len() > 3 {
            names += &format!(" and {} more", moving.len() - 3);
        }
        let how = moving
            .first()
            .map(|b| self.of_body[*b].in_words(&frames[*b]));
        (names, how.unwrap_or_default())
    }
}

/// A direction in words.
fn direction(d: DVec3) -> String {
    let d = d.normalize_or_zero();
    for (name, axis) in ["X", "Y", "Z"].into_iter().zip(DVec3::AXES) {
        if d.dot(axis).abs() > 0.9999 {
            return name.to_string();
        }
    }
    format!("the direction ({:.3}, {:.3}, {:.3})", d.x, d.y, d.z)
}

/// Refuses loads that drive a free motion; else says what is free.
/// `forces` gives the force on each node of each body, `nodes` where it is.
pub(super) fn unloaded_motions(
    structure: &Structure,
    freedom: &Freedom,
    nodes: &[Vec<DVec3>],
    forces: &[Vec<DVec3>],
) -> Result<Vec<String>, AnalysisError> {
    let mut notes = Vec::new();
    for motion in &freedom.always {
        let (mut work, mut size) = (0.0, 0.0);
        for (b, frame) in freedom.frames.iter().enumerate() {
            for (p, f) in nodes[b].iter().zip(&forces[b]) {
                let u = motion.at(b, frame, *p);
                work += u.dot(*f);
                size += f.length() * motion.amount(b);
            }
        }
        let (names, how) = motion.in_words(structure, &freedom.frames);
        if work.abs() > NO_WORK * size {
            return Err(refuse(format!(
                "{names} can {how}: nothing holds it against the loads"
            )));
        }
        notes.push(format!(
            "{names} can {how}; no load does that, so it stays where it is"
        ));
    }
    Ok(notes)
}

/// The faces of each body among `faces`, in the order they come.
pub(super) fn by_body(faces: &[BodyFace]) -> Vec<(usize, Vec<usize>)> {
    let mut out: Vec<(usize, Vec<usize>)> = Vec::new();
    for f in faces {
        match out.iter_mut().find(|o| o.0 == f.body) {
            Some(o) => o.1.push(f.face),
            None => out.push((f.body, vec![f.face])),
        }
    }
    out
}

/// The vectors a symmetric positive semidefinite matrix takes to zero, by
/// elimination with the largest pivot first.
fn null_vectors(mut a: Vec<f64>, n: usize) -> Vec<Vec<f64>> {
    let mut left: Vec<usize> = (0..n).collect();
    let mut done: Vec<usize> = Vec::new();
    let largest = (0..n).fold(0.0f64, |m, i| m.max(a[i * n + i]));
    while let Some(at) =
        (0..left.len()).max_by(|&i, &j| a[left[i] * (n + 1)].total_cmp(&a[left[j] * (n + 1)]))
    {
        let p = left[at];
        let pivot = a[p * (n + 1)];
        if !(pivot > FREE * largest) {
            break;
        }
        left.swap_remove(at);
        for j in 0..n {
            a[p * n + j] /= pivot;
        }
        for i in (0..n).filter(|i| *i != p) {
            let f = a[i * n + p];
            if f != 0.0 {
                for j in 0..n {
                    a[i * n + j] -= f * a[p * n + j];
                }
            }
        }
        done.push(p);
    }
    let vector = |&free: &usize| {
        let mut v = vec![0.0; n];
        v[free] = 1.0;
        done.iter().for_each(|&p| v[p] = -a[p * n + free]);
        let largest = v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        v.iter_mut().for_each(|x| *x /= largest);
        v
    };
    left.iter().map(vector).collect()
}

#[cfg(test)]
#[path = "loose_tests.rs"]
mod tests;
