// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces of a part moved step by step until a result is better
//! (docs/design/improve-shape.md). Every step goes along the changes with the
//! shape, is computed anew on the mesh that went along, and is kept only when
//! it is truly better and the other side of the trade holds.
//!
//! The movement of each corner is a mean of its neighbours', so that no mesh
//! shows on the surface: M. Hojjat, E. Stavropoulou, K.-U. Bletzinger, "The
//! Vertex Morphing method for node-based shape optimization", Comput. Methods
//! Appl. Mech. Engrg. 268 (2014). The first direction is that of the steepest
//! descent along the limit: J. B. Rosen, "The gradient projection method for
//! nonlinear programming", J. SIAM 8 (1960). Where a result is to become smaller
//! the later ones follow what the steps before them showed (`course.rs`).

mod course;
mod surface;

use super::statics::{by_nodes, ByNode};
use super::told::Followed;
use super::{refuse, side_sets};
use crate::compute::{condition_error, volume};
use crate::{AnalysisError, Meshed, StaticCase, Watch};
use course::{dot, Course};
use glam::DVec3;
use kangal_fe::adjoint::{least_volume_kept, moved_mesh, on_corners};
use surface::Surface;

/// What is to become better, and what of the other must hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    /// The result smaller, with at most so many times the volume there is.
    Smaller { volume: f64 },
    /// The volume smaller, with the result at most this; none: as it is.
    Lighter { most: Option<f64> },
}

/// Which faces may move, and how.
pub struct Reshape<'a> {
    pub what: Followed,
    pub aim: Aim,
    /// The faces that may move.
    pub faces: &'a [u32],
    /// How much of the way a place of them may go, 0 to 1: less towards a rim
    /// that stays.
    pub share: &'a dyn Fn(DVec3) -> f64,
    /// The farthest inwards and outwards, mm.
    pub reach: [f64; 2],
    /// No wall becomes thinner than this, nor a gap narrower, mm.
    pub wall: f64,
    /// Over so many mm the movement is smooth.
    pub radius: f64,
    /// The most steps that are computed.
    pub steps: usize,
}

/// A step that was computed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub value: f64,
    /// What the steps are judged by where the result is to become smaller: for
    /// the largest stress, which jumps from node to node, a mean of the highest
    /// ones, else the value.
    pub smooth: f64,
    /// mm³.
    pub volume: f64,
    /// Was it better?
    pub kept: bool,
}

/// Why the steps ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// No small movement of these faces makes it better.
    Settled,
    /// The steps became too small to show anything.
    Small,
    /// All steps are computed.
    Steps,
}

pub struct Moved {
    /// The mesh with the faces moved.
    pub meshed: Meshed,
    /// The moved faces as they were, in triangles, with the way each corner
    /// went outward, mm.
    pub skin: Vec<([DVec3; 3], [f64; 3])>,
    /// The part as it is first.
    pub rounds: Vec<Round>,
    /// Which of the rounds `meshed` is.
    pub best: usize,
    pub ended: Ended,
    /// The farthest a corner went, mm.
    pub farthest: f64,
    pub remarks: Vec<String>,
}

impl Moved {
    pub fn first(&self) -> Round {
        self.rounds[0]
    }

    /// The best one: what `meshed` has.
    pub fn last(&self) -> Round {
        self.rounds[self.best]
    }
}

/// The first step, the largest and the least, as parts of the side of an element.
const STEPS: [f64; 3] = [0.25, 0.6, 0.01];
const WIDER: f64 = 1.4;
/// Less than this part is no gain.
const TRULY: f64 = 1e-4;
/// A limit may be passed by this part.
const SLACK: f64 = 1e-3;
/// Less of the steepest way than this part is left along the limit.
const SETTLED: f64 = 1e-3;
/// A step of what was learnt that is shorter than this part of the side of an
/// element is none.
const NO_WAY: f64 = 2e-3;
/// The first step after what was learnt led nowhere, as a part of that side.
const AFRESH: f64 = 0.1;
/// An element keeps at least this part of its volume.
const VOLUME_KEPT: f64 = 0.15;

/// A shape that is computed.
struct State {
    /// The way of each corner, mm outward.
    way: Vec<f64>,
    meshed: Meshed,
    value: f64,
    smooth: f64,
    volume: f64,
    /// Of the result (of `smooth` where that is judged) and of the volume with
    /// each way.
    by_way: [Vec<f64>; 2],
    remarks: Vec<String>,
}

/// A way to go.
struct Step {
    by: Vec<f64>,
    /// The same before it is spread over the faces.
    spread: Vec<f64>,
    /// What the goal gives for a bit more of what is limited.
    price: f64,
}

fn farthest(all: &[f64]) -> f64 {
    all.iter().fold(0.0f64, |m, v| m.max(v.abs()))
}

struct Work<'a, 'w> {
    asked: &'a Reshape<'a>,
    case: &'a StaticCase<'a>,
    start: &'a Meshed,
    surface: Surface,
    stopped: fn() -> bool,
    watch: &'a mut Watch<'w>,
}

impl Work<'_, '_> {
    /// The mesh with the ways `way`.
    fn mesh(&self, way: &[f64]) -> Result<Meshed, AnalysisError> {
        let before = &self.start.mesh;
        let given = self.surface.given(before.nodes.len(), way);
        let moved = moved_mesh(before, &given, &self.surface.free, &self.stopped);
        let moved = moved.map_err(condition_error)?;
        let kept = least_volume_kept(&moved, before).map_err(condition_error)?;
        if !(kept > VOLUME_KEPT) {
            return Err(refuse("an element would be pressed flat"));
        }
        let (stats, unmet) = (self.start.stats().clone(), self.start.unmet().to_vec());
        Ok(Meshed::from_parts(moved, stats, unmet))
    }

    fn computed(&mut self, way: Vec<f64>) -> Result<State, AnalysisError> {
        let meshed = self.mesh(&way)?;
        let own = by_nodes(&meshed, self.case, None, self.asked.what, self.watch)?;
        let ByNode {
            value,
            smooth,
            change,
            still,
            remarks,
            ..
        } = own;
        let mesh = &meshed.mesh;
        let corners = on_corners(mesh, change, &side_sets(mesh), &still, &self.stopped);
        let corners = corners.map_err(condition_error)?;
        let mut by_way = self.surface.by_way(&corners);
        if matches!(self.asked.aim, Aim::Smaller { .. }) && value != 0.0 {
            by_way[0].iter_mut().for_each(|v| *v *= smooth / value);
        }
        Ok(State {
            volume: volume(mesh)?,
            by_way,
            way,
            value,
            smooth,
            remarks,
            meshed,
        })
    }

    /// The goal and the limited one of a state, and the limit.
    fn sides(&self, s: &State, first: &Round) -> ([f64; 2], f64) {
        match self.asked.aim {
            Aim::Smaller { volume } => ([s.smooth, s.volume], volume * first.volume),
            Aim::Lighter { most } => ([s.volume, s.value], most.unwrap_or(first.value)),
        }
    }

    /// The way to go from `s`, no corner farther than `size`; none: there is
    /// nothing left to gain.
    fn direction(&self, s: &State, first: &Round, size: f64) -> Option<Step> {
        let ([_, limited], limit) = self.sides(s, first);
        let [goal, other] = match self.asked.aim {
            Aim::Smaller { .. } => [&s.by_way[0], &s.by_way[1]],
            Aim::Lighter { .. } => [&s.by_way[1], &s.by_way[0]],
        };
        // Corners at the end of their way do not go farther.
        let open = |by: &[f64]| self.surface.open(&s.way, by);
        let spread = [goal, other].map(|by| self.surface.spread(by));
        let [down, along] = [&spread[0], &spread[1]].map(|s| self.surface.ways(s));
        let down: Vec<f64> = open(&down.iter().map(|v| -v).collect::<Vec<_>>());
        let steepest = -dot(goal, &down);
        if !(steepest > 0.0) {
            return None;
        }
        let stiff = dot(other, &along);
        let room = limit - limited;
        let mut way = down;
        let raises = dot(other, &way);
        let mut back = vec![0.0; way.len()];
        let (mut price, mut used) = (0.0, 0.0);
        if stiff > 0.0 && (raises > 0.0 || room < 0.0) {
            price = raises.max(0.0) / stiff;
            way.iter_mut()
                .zip(&along)
                .for_each(|(w, a)| *w -= price * a);
            // What is left of the limit is used up, or what is passed made good.
            used = room / stiff;
            back = along.iter().map(|a| a * used).collect();
        }
        let way = open(&way);
        let left = -dot(goal, &way) / steepest;
        let more = farthest(&back);
        if left < SETTLED && more < STEPS[2] * self.surface.side {
            return None;
        }
        let scale = match left < SETTLED {
            true => 0.0,
            false => size / farthest(&way).max(f64::MIN_POSITIVE),
        };
        let back_scale = if more > size { size / more } else { 1.0 };
        let both = way.iter().zip(&back);
        let each = spread[0].iter().zip(&spread[1]);
        Some(Step {
            by: both.map(|(w, b)| scale * w + back_scale * b).collect(),
            spread: each
                .map(|(g, o)| back_scale * used * o - scale * (g + price * o))
                .collect(),
            price,
        })
    }

    /// The same by what the steps so far showed: the lowest place of the bowl
    /// they saw, on the limit where that is passed.
    fn learnt(&self, s: &State, first: &Round, size: f64, course: &Course) -> Option<Step> {
        let ([_, limited], limit) = self.sides(s, first);
        let [goal, other] = [0, 1].map(|k| self.surface.spread(&s.by_way[k]));
        let (down, along) = (course.way_for(&goal), course.way_for(&other));
        let stiff = dot(&other, &along);
        let price = match stiff > 0.0 {
            true => (-(dot(&other, &down) + limit - limited) / stiff).max(0.0),
            false => 0.0,
        };
        let both = down.iter().zip(&along);
        let spread: Vec<f64> = both.map(|(d, a)| -(d + price * a)).collect();
        let way = self.surface.open(&s.way, &self.surface.ways(&spread));
        let far = farthest(&way);
        if !(far > NO_WAY * self.surface.side) {
            return None;
        }
        let part = (size / far).min(1.0);
        Some(Step {
            by: way.iter().map(|w| part * w).collect(),
            spread: spread.iter().map(|w| part * w).collect(),
            price,
        })
    }

    /// Takes up what the step `by` from `s` to `next` showed.
    fn learn(&self, course: &mut Course, s: &State, next: &State, by: Step) {
        let of = |s: &State| -> Vec<f64> {
            let [goal, other] = [0, 1].map(|k| self.surface.spread(&s.by_way[k]));
            let both = goal.iter().zip(&other);
            both.map(|(g, o)| g + by.price * o).collect()
        };
        let change = of(next).iter().zip(of(s)).map(|(a, b)| a - b).collect();
        course.learn(by.spread, change);
    }

    /// `way` brought back to the limit, `over` too much of what is limited.
    fn corrected(&self, s: &State, way: &[f64], over: f64) -> Option<Vec<f64>> {
        let other = match self.asked.aim {
            Aim::Smaller { .. } => &s.by_way[1],
            Aim::Lighter { .. } => &s.by_way[0],
        };
        let along = self.surface.smooth(other);
        let stiff: f64 = other.iter().zip(&along).map(|(a, b)| a * b).sum();
        let by = over / stiff;
        by.is_finite().then(|| {
            self.surface
                .held(way.iter().zip(&along).map(|(w, a)| w - by * a))
        })
    }

    /// The step to `way` from `s`: computed, and once more where it passes the
    /// limit.
    fn tried(
        &mut self,
        s: &State,
        way: Vec<f64>,
        first: &Round,
        rounds: &mut Vec<Round>,
    ) -> Result<Option<State>, AnalysisError> {
        let mut way = way;
        if let Aim::Smaller { volume: most } = self.asked.aim {
            // The volume is known without a solution.
            for _ in 0..3 {
                let over = volume(&self.mesh(&way)?.mesh)? - most * first.volume;
                if over <= 0.1 * SLACK * first.volume {
                    break;
                }
                match self.corrected(s, &way, over) {
                    Some(next) => way = next,
                    None => break,
                }
            }
        }
        let ([before, _], limit) = self.sides(s, first);
        let mut own = self.computed(way)?;
        for again in [true, false] {
            let ([goal, limited], _) = self.sides(&own, first);
            let holds = limited <= limit + SLACK * limit.abs();
            let kept = holds && goal < before - TRULY * before.abs();
            rounds.push(Round {
                value: own.value,
                smooth: own.smooth,
                volume: own.volume,
                kept,
            });
            if kept {
                return Ok(Some(own));
            }
            if holds || !again || rounds.len() > self.asked.steps {
                break;
            }
            let over = limited - limit;
            match self.corrected(s, &own.way, 1.1 * over) {
                Some(next) => own = self.computed(next)?,
                None => break,
            }
        }
        Ok(None)
    }
}

/// Moves the faces of `asked` on the part of `case`, meshed as `meshed`.
pub fn reshape(
    meshed: &Meshed,
    case: &StaticCase,
    asked: &Reshape,
    watch: &mut Watch,
) -> Result<Moved, AnalysisError> {
    let is_bad = |v: f64| !(v.is_finite() && v >= 0.0);
    if asked.reach.into_iter().any(is_bad) || is_bad(asked.wall) || !(asked.radius > 0.0) {
        return Err(AnalysisError::BadInput("how far the faces may go"));
    }
    let bound = |f: &usize| asked.faces.contains(&(*f as u32));
    if case.restraints.iter().flat_map(|r| &r.faces).any(bound) {
        return Err(refuse("a face that may move is held: such faces stay"));
    }
    let mesh = &meshed.mesh;
    let stopped = watch.stopped;
    let sides = side_sets(mesh);
    let nothing = vec![[0.0; 3]; mesh.nodes.len()];
    let corners = on_corners(mesh, nothing, &sides, &[], &stopped).map_err(condition_error)?;
    let surface = Surface::new(mesh, &sides, corners, asked)?;
    let side = surface.side;
    let mut work = Work {
        asked,
        case,
        start: meshed,
        stopped,
        watch,
        surface,
    };
    let start = vec![0.0; work.surface.corners.len()];
    let mut own = work.computed(start)?;
    let first = Round {
        value: own.value,
        smooth: own.smooth,
        volume: own.volume,
        kept: true,
    };
    let mut rounds = vec![first];
    let mut size = STEPS[0] * side;
    let mut ended = Ended::Steps;
    // Where the largest value is not judged itself it can rise again.
    let learns = matches!(asked.aim, Aim::Smaller { .. });
    let mut course = Course::default();
    let (mut best, mut best_way) = (0, own.way.clone());
    let mut remarks = own.remarks.clone();
    let too_much = |r: &Round| match asked.aim {
        Aim::Smaller { volume } => r.volume > (1.0 + SLACK) * volume * first.volume,
        Aim::Lighter { .. } => false,
    };
    while rounds.len() <= asked.steps {
        let step = match course.is_new() {
            true => work.direction(&own, &first, size),
            false => work.learnt(&own, &first, size, &course),
        };
        let Some(step) = step else {
            if course.is_new() {
                ended = Ended::Settled;
                break;
            }
            course.forget();
            size = AFRESH * side;
            continue;
        };
        let to = work
            .surface
            .held(own.way.iter().zip(&step.by).map(|(a, b)| a + b));
        match work.tried(&own, to, &first, &mut rounds) {
            Ok(Some(next)) => {
                if learns {
                    work.learn(&mut course, &own, &next, step);
                }
                own = next;
                if !learns || own.value < rounds[best].value || too_much(&rounds[best]) {
                    // The last round is the one that was kept.
                    best = rounds.len() - 1;
                    best_way.clone_from(&own.way);
                    remarks.clone_from(&own.remarks);
                }
                size = (WIDER * size).min(STEPS[1] * side);
                continue;
            }
            Ok(None) => {}
            Err(AnalysisError::Stopped) => return Err(AnalysisError::Stopped),
            // A shape that cannot be computed is no step.
            Err(_) => {}
        }
        if !course.is_new() {
            size = size.min(farthest(&step.by));
        }
        size *= 0.4;
        if size < STEPS[2] * side {
            if !course.is_new() {
                course.forget();
                size = AFRESH * side;
                continue;
            }
            ended = Ended::Small;
            break;
        }
    }
    let meshed = match best_way == own.way {
        true => own.meshed,
        false => work.mesh(&best_way)?,
    };
    Ok(Moved {
        skin: work.surface.skin(mesh, &sides, &best_way),
        farthest: farthest(&best_way),
        meshed,
        remarks,
        rounds,
        best,
        ended,
    })
}
