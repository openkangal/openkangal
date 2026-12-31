// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces of a solid moved, turned or given another radius, whatever made the
//! solid; their neighbours are run on or cut back
//! (docs/design/move-face.md).
//!
//! As long as the build of faces and edges stays the same, the solid is laid
//! on its new surfaces ([`rebuild`]). That is tried along the whole way and
//! not only at its end, since edges that have passed through each other can
//! look right again. Where the build changes, flat faces go a hair past the
//! place by a volume added or taken away
//! ([`replace_faces`](crate::defeature::replace_faces)), and the rest of the
//! way starts from there.

mod error;
mod rebuild;
mod round;
#[cfg(test)]
mod tests;

pub use error::MoveError;

use crate::boolean::split::plane_cutter;
use crate::brep::{FaceId, Solid};
use crate::check::{check_solid, check_solid_deep};
use crate::defeature::{replace_faces, HealedFace};
use crate::shell::offset::solve_rows;
use crate::surface::{Cylinder, Surface};
use crate::tol;
use crate::transform::Transform;
use glam::DVec3;
use rebuild::{rebuild, Change};
use round::{ball, between, contact, one_cylinder, radius, smooth_neighbours, supports};

/// How the faces move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    /// By a vector (mm).
    Shift(DVec3),
    /// About the axis through `origin` along `dir`, by `angle` radians.
    Turn {
        origin: DVec3,
        dir: DVec3,
        angle: f64,
    },
    /// Bores, pins and rounds take this radius (mm) where they are.
    Radius(f64),
}

/// A request to move faces.
#[derive(Clone, Debug, PartialEq)]
pub struct MoveSpec {
    pub faces: Vec<FaceId>,
    pub motion: Motion,
    /// Faces that run smoothly on from the moved ones move with them;
    /// otherwise they are refused.
    pub smooth: bool,
}

/// Where a face of the result comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MovedFace {
    pub face: FaceId,
    /// It was asked to move, or moves with a smooth neighbour.
    pub moved: bool,
}

/// The solid with its faces moved. Passes
/// [`check_solid`]; `faces` tells where each of its faces comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub solid: Solid,
    pub faces: Vec<MovedFace>,
    /// How often the build of faces and edges changed on the way.
    pub events: usize,
}

/// The places at which the way is tried.
const STEPS: usize = 16;
/// Halvings between the last good place and the first bad one.
const HALVINGS: usize = 30;
/// The most changes of the build on one way.
const MOST_EVENTS: usize = 16;
/// A solid of more faces is looked through for crossing faces at a few places
/// only.
const LARGE: usize = 200;

/// `solid` with the faces of `spec` moved.
pub fn move_faces(solid: &Solid, spec: &MoveSpec) -> Result<Moved, MoveError> {
    crate::diag::refused(module_path!(), "move_faces", move_in(solid, spec))
}

fn move_in(solid: &Solid, spec: &MoveSpec) -> Result<Moved, MoveError> {
    let motion = validate(solid, spec)?;
    let mut state = State {
        faces: (0..solid.faces.len())
            .map(|face| MovedFace { face, moved: false })
            .collect(),
        solid: solid.clone(),
    };
    for f in group(solid, spec, &motion)? {
        state.faces[f].moved = true;
    }
    let lumps = solid.lumps.len();
    let mut done = 0.0;
    for events in 0..=MOST_EVENTS {
        let stop = match state.reach(&motion, done) {
            Ok(solid) => {
                return Ok(Moved {
                    solid,
                    faces: state.faces,
                    events,
                })
            }
            Err(stop) => stop,
        };
        // Nothing of the way fits: the reason itself says more.
        let flat = state.flat();
        if stop.good <= 1e-9 && !flat {
            return Err(state.named(stop.why));
        }
        if !flat || events == MOST_EVENTS {
            return Err(state.named(match stop.why {
                MoveError::DoesNotFit { faces, .. } | MoveError::Unsupported { faces, .. } => {
                    MoveError::DoesNotFit {
                        faces,
                        reached: stop.good,
                    }
                }
                other => other,
            }));
        }
        done = state.cross(&motion, done, &stop)?;
        if state.solid.lumps.len() > lumps {
            return Err(MoveError::Apart { reached: stop.good });
        }
        if done >= 1.0 {
            check_solid(&state.solid).map_err(MoveError::InvalidResult)?;
            return Ok(Moved {
                solid: state.solid,
                faces: state.faces,
                events: events + 1,
            });
        }
    }
    Err(MoveError::Nothing)
}

/// Checks the request; a shift of flat faces alone comes back without its
/// part along them.
fn validate(solid: &Solid, spec: &MoveSpec) -> Result<Motion, MoveError> {
    if spec.faces.is_empty() {
        return Err(MoveError::NoFaces);
    }
    check_solid(solid).map_err(MoveError::InvalidInput)?;
    if let Some(&f) = spec.faces.iter().find(|&&f| f >= solid.faces.len()) {
        return Err(MoveError::UnknownFace(f));
    }
    match spec.motion {
        Motion::Shift(s) => {
            if !s.is_finite() || s.length() >= tol::MODEL_SIZE {
                return Err(MoveError::BadValue("the way must be a finite length"));
            }
            if s.length() <= 10.0 * tol::LINEAR {
                return Err(MoveError::BadValue("the way must not be zero"));
            }
            let normals = spec.faces.iter().map(|&f| solid.faces[f].plane());
            let normals: Option<Vec<DVec3>> = normals.map(|p| Some(p?.normal())).collect();
            let Some(normals) = normals else {
                return Ok(spec.motion);
            };
            let rows: Vec<(DVec3, f64)> = normals.iter().map(|&n| (n, n.dot(s))).collect();
            if rows.iter().all(|r| r.1.abs() < 1e-6 * s.length()) {
                return Err(MoveError::Nothing);
            }
            Ok(Motion::Shift(solve_rows(&rows)))
        }
        Motion::Turn { origin, dir, angle } => {
            let dir = dir.try_normalize();
            match dir {
                Some(dir) if origin.is_finite() && angle.abs() < std::f64::consts::PI => {
                    if angle.abs() < 1e-9 {
                        return Err(MoveError::BadValue("the angle must not be zero"));
                    }
                    Ok(Motion::Turn { origin, dir, angle })
                }
                _ => Err(MoveError::BadValue(
                    "the turn needs an axis and an angle below 180 degrees",
                )),
            }
        }
        Motion::Radius(r) => {
            if !(r > 10.0 * tol::LINEAR && r < tol::MODEL_SIZE) {
                return Err(MoveError::BadValue("the radius must be greater than zero"));
            }
            let round = |&&f: &&FaceId| radius(&solid.faces[f].surface).is_none();
            match spec.faces.iter().find(round) {
                Some(&face) => Err(MoveError::NotRound { face }),
                None => Ok(spec.motion),
            }
        }
    }
}

/// The faces that move: those asked for, with the other pieces of their
/// cylinders and planes and, when wanted, the faces that run on from them. For
/// a new radius: the whole run of rounds of one radius.
fn group(solid: &Solid, spec: &MoveSpec, motion: &Motion) -> Result<Vec<FaceId>, MoveError> {
    let mut out = spec.faces.clone();
    let mut at = 0;
    while at < out.len() {
        let f = out[at];
        at += 1;
        let s = &solid.faces[f].surface;
        for (_, g) in smooth_neighbours(solid, f) {
            if out.contains(&g) {
                continue;
            }
            let t = &solid.faces[g].surface;
            let one =
                one_cylinder(s, t) || matches!((s, t), (Surface::Plane(_), Surface::Plane(_)));
            let with = match motion {
                Motion::Radius(_) => {
                    let run = is_round(solid, f) && is_round(solid, g);
                    let same = |a: f64, b: f64| (a - b).abs() < 1e-4;
                    one || (run && radius(s).zip(radius(t)).is_some_and(|(a, b)| same(a, b)))
                }
                _ => {
                    // A round is laid anew; a face it slides along stays.
                    let after = s.transformed(&transform(motion, 0.0, 1.0));
                    let stays = is_round(solid, g) || contact(&after, t).is_some();
                    if !(one || stays || spec.smooth) {
                        return Err(MoveError::Smooth { faces: [f, g] });
                    }
                    one || (spec.smooth && !stays)
                }
            };
            if with {
                out.push(g);
            }
        }
    }
    Ok(out)
}

/// A round between two faces, or the ball where such rounds meet.
fn is_round(solid: &Solid, f: FaceId) -> bool {
    match solid.faces[f].surface {
        Surface::Sphere(_) => rounds_at(solid, f).len() >= 2,
        _ => supports(solid, f).is_some(),
    }
}

/// The straight rounds that end at the ball `f`.
fn rounds_at(solid: &Solid, f: FaceId) -> Vec<FaceId> {
    let Some(r) = radius(&solid.faces[f].surface) else {
        return Vec::new();
    };
    let round = |g: &FaceId| match &solid.faces[*g].surface {
        Surface::Cylinder(c) => (c.radius - r).abs() < 1e-4,
        _ => false,
    };
    let all = smooth_neighbours(solid, f).into_iter().map(|n| n.1);
    all.filter(round).collect()
}

/// The motion from the share `from` to the share `to` of its way.
fn transform(motion: &Motion, from: f64, to: f64) -> Transform {
    match *motion {
        Motion::Shift(s) => Transform::translation(s * (to - from)),
        Motion::Turn { origin, dir, angle } => {
            Transform::rotation(origin, dir, angle * (to - from)).unwrap_or_default()
        }
        Motion::Radius(_) => Transform::identity(),
    }
}

/// Where the way stops: the last good share of it, and why.
struct Stop {
    good: f64,
    why: MoveError,
}

struct State {
    solid: Solid,
    faces: Vec<MovedFace>,
}

impl State {
    /// The solid at the end of the way, tried at places from `done` on.
    fn reach(&self, motion: &Motion, done: f64) -> Result<Solid, Stop> {
        let all = self.solid.faces.len() <= LARGE;
        let mut good = done;
        let mut bad = None;
        let mut last = None;
        for k in 1..=STEPS {
            crate::interrupt::stopped();
            let q = done + (1.0 - done) * k as f64 / STEPS as f64;
            match self.at(motion, done, q, all || k % 4 == 0) {
                Ok(solid) => {
                    good = q;
                    last = Some(solid);
                }
                Err(why) => {
                    bad = Some((q, why));
                    break;
                }
            }
        }
        let Some((mut to, mut why)) = bad else {
            return last.ok_or(Stop {
                good,
                why: MoveError::Nothing,
            });
        };
        for _ in 0..HALVINGS {
            if crate::interrupt::stopped() {
                break;
            }
            let q = 0.5 * (good + to);
            match self.at(motion, done, q, true) {
                Ok(_) => good = q,
                Err(e) => (to, why) = (q, e),
            }
        }
        Err(Stop { good, why })
    }

    /// The solid at the share `q`, the state being that at `done`.
    fn at(&self, motion: &Motion, done: f64, q: f64, deep: bool) -> Result<Solid, MoveError> {
        let by = transform(motion, done, q);
        let carried: Vec<bool> = self.faces.iter().map(|f| f.moved).collect();
        let surfaces = self.surfaces(motion, &by, done, q)?;
        let rigid = !matches!(motion, Motion::Radius(_));
        let none = vec![false; carried.len()];
        let change = Change {
            surfaces,
            carried: if rigid { &carried } else { &none },
            by,
        };
        rebuild(&self.solid, &change, deep)
    }

    /// The new surfaces: of the moved faces, then of the rounds beside them.
    fn surfaces(
        &self,
        motion: &Motion,
        by: &Transform,
        done: f64,
        q: f64,
    ) -> Result<Vec<Option<Surface>>, MoveError> {
        let solid = &self.solid;
        let old = |f: FaceId| &solid.faces[f].surface;
        // The radius on the way to the one asked for.
        let size = |f: FaceId| {
            let r = radius(old(f)).unwrap_or(0.0);
            match motion {
                Motion::Radius(to) if self.faces[f].moved => {
                    r + (to - r) * ((q - done) / (1.0 - done))
                }
                _ => r,
            }
        };
        let n = solid.faces.len();
        let held: Vec<Option<[FaceId; 2]>> = (0..n).map(|f| supports(solid, f)).collect();
        let mut new: Vec<Option<Surface>> = vec![None; n];
        for f in (0..n).filter(|&f| self.faces[f].moved) {
            new[f] = match (motion, old(f)) {
                (Motion::Radius(_), Surface::Cylinder(c)) if held[f].is_none() => {
                    Some(Surface::Cylinder(Cylinder {
                        radius: size(f),
                        ..*c
                    }))
                }
                (Motion::Radius(_), _) => None,
                (_, s) => Some(s.transformed(by)),
            };
        }
        let resized = matches!(motion, Motion::Radius(_));
        // A round may lean on a face that is a round itself.
        for _ in 0..4 {
            let before = new.clone();
            for f in 0..n {
                let own = self.faces[f].moved;
                if own && !resized {
                    continue;
                }
                let now = |g: FaceId| new[g].as_ref().unwrap_or(old(g));
                let made = match (old(f), held[f]) {
                    (Surface::Sphere(s), _) => {
                        let rounds = rounds_at(solid, f);
                        if !(own || rounds.iter().any(|&g| new[g].is_some())) {
                            continue;
                        }
                        let axes = rounds.iter().filter_map(|&g| match now(g) {
                            Surface::Cylinder(c) => Some(c),
                            _ => None,
                        });
                        ball(s, &axes.collect::<Vec<_>>(), size(f))
                    }
                    (s, Some([a, b])) => {
                        if !(own || new[a].is_some() || new[b].is_some()) {
                            continue;
                        }
                        between(s, [old(a), old(b)], [now(a), now(b)], size(f))
                    }
                    (Surface::Cylinder(_), None) => continue,
                    _ if own => None,
                    _ => continue,
                };
                new[f] = Some(made.ok_or(MoveError::Round { face: f })?);
            }
            if new == before {
                break;
            }
        }
        Ok(new)
    }

    /// Are the moved faces flat, with no round beside them to lay anew?
    fn flat(&self) -> bool {
        let moved = (0..self.faces.len()).filter(|&f| self.faces[f].moved);
        moved.into_iter().all(|f| {
            self.solid.faces[f].plane().is_some()
                && smooth_neighbours(&self.solid, f)
                    .iter()
                    .all(|&(_, g)| self.faces[g].moved)
        })
    }

    /// Goes from a hair before the place where the build changes to a hair
    /// behind it, by a volume; the share of the way reached.
    fn cross(&mut self, motion: &Motion, done: f64, stop: &Stop) -> Result<f64, MoveError> {
        let whole = transform(motion, 0.0, 1.0);
        let mut travel: f64 = 0.0;
        for f in (0..self.faces.len()).filter(|&f| self.faces[f].moved) {
            for ce in self.solid.faces[f].loops.iter().flatten() {
                let p = self.solid.vertices[self.solid.edges[ce.edge].start];
                travel = travel.max(whole.point(p).distance(p));
            }
        }
        let hair = (0.01 * travel).clamp(0.01, 0.5) / travel.max(tol::LINEAR);
        let from = (stop.good - hair).max(done);
        let to = (stop.good + hair).min(1.0);
        if from > done {
            self.solid = self
                .at(motion, done, from, true)
                .map_err(|e| self.named(e))?;
        }
        let by = transform(motion, from, to);
        let mut left: Vec<FaceId> = (0..self.faces.len())
            .filter(|&f| self.faces[f].moved)
            .collect();
        while let Some(&f) = left.first() {
            let plane = self.solid.faces[f].plane().ok_or(MoveError::Nothing)?;
            // The pieces of one plane go together.
            let same = |&g: &FaceId| {
                self.solid.faces[g].plane().is_some_and(|p| {
                    let n = plane.normal();
                    p.normal().cross(n).length() < 1e-9
                        && (p.origin - plane.origin).dot(n).abs() <= tol::LINEAR
                })
            };
            let (these, rest): (Vec<FaceId>, Vec<FaceId>) = left.iter().partition(|g| same(*g));
            let goal = plane.transformed(&by);
            let no = MoveError::DoesNotFit {
                faces: these.iter().map(|&g| self.faces[g].face).collect(),
                reached: stop.good,
            };
            let sheet = plane_cutter(goal.origin, goal.normal(), &self.solid).ok_or(no.clone())?;
            let healed =
                replace_faces(&self.solid, &these, &sheet, false).map_err(|e| match e {
                    crate::defeature::DefeatureError::NotCovered { .. } => {
                        MoveError::UsedUp { reached: stop.good }
                    }
                    _ => no.clone(),
                })?;
            let first = self.faces[f].face;
            let mut next = Vec::new();
            for (i, o) in healed.faces.iter().enumerate() {
                if let HealedFace::Input { face, .. } = *o {
                    if rest.contains(&face) {
                        next.push(i);
                    }
                }
            }
            self.faces = healed
                .faces
                .iter()
                .map(|o| match *o {
                    HealedFace::Input { face, .. } => self.faces[face],
                    HealedFace::Extended { neighbour } => self.faces[neighbour],
                    HealedFace::Replacing { .. } => MovedFace {
                        face: first,
                        moved: true,
                    },
                })
                .collect();
            self.solid = healed.solid;
            left = next;
        }
        check_solid_deep(&self.solid).map_err(MoveError::InvalidResult)?;
        Ok(to)
    }

    /// The same with the faces of the input.
    fn named(&self, mut e: MoveError) -> MoveError {
        let faces: &mut [FaceId] = match &mut e {
            MoveError::Round { face } | MoveError::NotRound { face } => std::slice::from_mut(face),
            MoveError::Smooth { faces } => faces,
            MoveError::Unsupported { faces, .. } | MoveError::DoesNotFit { faces, .. } => faces,
            _ => &mut [],
        };
        for f in faces {
            *f = self.faces.get(*f).map_or(0, |m| m.face);
        }
        e
    }
}

/// The faces like `face`: bores, pins or rounds of the same radius and side,
/// bores and pins with parallel axes and as many edges. Without the pieces of
/// `face` itself.
pub fn alike(solid: &Solid, face: FaceId) -> Vec<FaceId> {
    let Some(of) = solid.faces.get(face) else {
        return Vec::new();
    };
    let Some(r) = radius(&of.surface) else {
        return Vec::new();
    };
    let round = is_round(solid, face);
    let edges = |f: FaceId| {
        let all = solid.faces[f].loops.iter().flatten();
        all.filter(|ce| !solid.edges[ce.edge].seam).count()
    };
    let like = |g: FaceId| {
        let other = &solid.faces[g];
        let same = radius(&other.surface).is_some_and(|x| (x - r).abs() < 1e-4)
            && other.reversed == of.reversed
            && is_round(solid, g) == round;
        same && match (&of.surface, &other.surface) {
            _ if round => true,
            (Surface::Cylinder(a), Surface::Cylinder(b)) => {
                a.frame.z.cross(b.frame.z).length() < 1e-6
                    && edges(face) == edges(g)
                    && !one_cylinder(&of.surface, &other.surface)
            }
            _ => false,
        }
    };
    (0..solid.faces.len())
        .filter(|&g| g != face && like(g))
        .collect()
}
