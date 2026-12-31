// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flow over time whose walls are moved as told: a valve that closes, a piston, a plate
//! that flaps, a wheel that turns; or as the flow pushes them (`pushed.rs`). The bodies are stiff
//! here.

use super::pushed::{Loose, Push, Pushed};
use super::speeds::Going;
use crate::flow::moved::{told_flow, MovedRoom};
use crate::flow::wet_skin::{doubt, lacks, refused};
use crate::flow::{Course, CoursePoint, FlowCase, FlowOutcome, FlowTime, Grade, Seal, PER_MM};
use crate::{AnalysisError, Stage, Watch};
use glam::{DMat3, DVec3};
use kangal_flow::{Agreement, Flow, MovingFlow, Options, Place, Pose, Sweeps, Volumes, WallValue};

const ROUNDS_A_STEP: usize = 40;
/// A step in which walls move farther than so many cells is said.
const FAR: f64 = 1.0;
/// How often a step is tried until the flow and the bodies it moves agree, and what may be left
/// then: of the motion in the step, and of a cell.
const TRIES: usize = 20;
const LEFT_OF_STEP: f64 = 2e-3;
const LEFT_OF_CELL: f64 = 1e-4;

/// Which way bodies move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moves {
    /// Along a direction; the course is in mm.
    Along(DVec3),
    /// About the line through a point, mm, by the right hand; the course is in rad.
    About(DVec3, DVec3),
    /// In all ways; only as the flow pushes it.
    Freely,
}

/// Bodies that move together.
#[derive(Clone, Debug, PartialEq)]
pub struct Mover {
    /// By their numbers in the case.
    pub bodies: Vec<usize>,
    pub moves: Moves,
    pub course: Way,
    /// Its faces that shut a gap before they touch.
    pub seals: Vec<Seal>,
}

/// How far over time.
#[derive(Clone, Debug, PartialEq)]
pub enum Way {
    /// To both sides so far, so often a second, from where it is drawn.
    Swings(f64, f64),
    /// Times, s, by rising time, and how far then; between them it runs smoothly, and rests
    /// before the first and after the last.
    Told(Vec<[f64; 2]>),
    /// On and on, so far a second.
    Steady(f64),
    /// As the flow, its weight and a spring push it.
    Pushed(Pushed),
}

pub struct MovingWalls<'a> {
    /// Followed over time; its bodies stand as drawn.
    pub flow: FlowCase<'a>,
    pub movers: Vec<Mover>,
}

/// A mover at the end of a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MoverPoint {
    /// s.
    pub at: f64,
    /// How far it is, mm or rad.
    pub far: f64,
    /// The push of the flow on it, N.
    pub push: DVec3,
    /// Of the flow about the line it turns about, N m; zero for one that is shifted.
    pub turning: f64,
    /// What it takes to move it against the flow, W.
    pub power: f64,
    /// Out through all openings less in, m³/s.
    pub pressed_out: f64,
    /// Of a body the flow moves: m/s or rad/s, and what a stop holds it with, N or N m.
    pub speed: f64,
    pub held: f64,
}

pub struct WallsMoved {
    /// At the end, with the course; the force over time is that on the movers alone. Its
    /// skins are as drawn.
    pub flow: FlowOutcome,
    /// Of each moment kept the way of the nodes of the skins, mm.
    pub displacement: Vec<Vec<DVec3>>,
    /// Of each mover step by step.
    pub movers: Vec<Vec<MoverPoint>>,
    pub volumes: Volumes,
    /// The largest part of what passes that a step made or lost.
    pub mass: f64,
    /// Steps the rounds of the flow did not settle in.
    pub open: usize,
    /// Steps in which the flow and the bodies it moves did not agree, and the most tries.
    pub apart: usize,
    pub tries: usize,
    /// Steps in which a gap was shut.
    pub shut: usize,
    /// Of each mover: so much of its skin was missing among the cells that its push is wrong.
    pub lacks: Vec<bool>,
}

impl Way {
    fn check(&self) -> Result<(), AnalysisError> {
        let good = match self {
            Way::Swings(far, often) => far.is_finite() && often.is_finite() && *often >= 0.0,
            Way::Steady(rate) => rate.is_finite(),
            Way::Pushed(own) => {
                let good = |v: f64| v.is_finite() && v >= 0.0;
                let [low, high] = own.stops;
                let gap = low.zip(high).is_none_or(|(l, h)| l < h);
                own.mass > 0.0
                    && own.mass.is_finite()
                    && own.inertia.determinant() > 0.0
                    && good(own.spring)
                    && good(own.damping)
                    && (0.0..=1.0).contains(&own.bounce)
                    && gap
                    && low.is_none_or(|l| l <= 0.0)
                    && high.is_none_or(|h| h >= 0.0)
            }
            Way::Told(rows) => {
                !rows.is_empty()
                    && rows.iter().flatten().all(|v| v.is_finite())
                    && rows.windows(2).all(|p| p[1][0] > p[0][0])
            }
        };
        match good {
            true => Ok(()),
            false => Err(AnalysisError::Condition(match self {
                Way::Pushed(_) => "a part the flow moves needs a mass above 0, a spring and a \
                                   damping of 0 or more, and stops on both sides of where it is \
                                   drawn"
                    .into(),
                _ => "how a part moves over time needs rows by rising time".into(),
            })),
        }
    }

    pub fn at(&self, t: f64) -> f64 {
        let rows = match self {
            Way::Swings(far, often) => return far * (std::f64::consts::TAU * often * t).sin(),
            Way::Steady(rate) => return rate * t,
            // Not told: found step by step.
            Way::Pushed(_) => return 0.0,
            Way::Told(rows) => rows,
        };
        let n = rows.partition_point(|r| r[0] <= t);
        let (Some(a), Some(b)) = (n.checked_sub(1).map(|i| rows[i]), rows.get(n)) else {
            return rows[n.min(rows.len() - 1)][1];
        };
        let (long, s) = (b[0] - a[0], (t - a[0]) / (b[0] - a[0]));
        let [from, to] = [slope(rows, n - 1), slope(rows, n)].map(|m| m * long);
        let (s2, s3) = (s * s, s * s * s);
        a[1] * (2.0 * s3 - 3.0 * s2 + 1.0)
            + from * (s3 - 2.0 * s2 + s)
            + b[1] * (3.0 * s2 - 2.0 * s3)
            + to * (s3 - s2)
    }
}

/// The speed at a row: none at the ends and where it turns back, else between those before
/// and after, so that it never runs beyond a row (F. N. Fritsch, J. Butland, SIAM J. Sci.
/// Stat. Comput. 5 (1984) 300).
pub(super) fn slope(rows: &[[f64; 2]], i: usize) -> f64 {
    if i == 0 || i + 1 >= rows.len() {
        return 0.0;
    }
    let of = |a: [f64; 2], b: [f64; 2]| (b[1] - a[1]) / (b[0] - a[0]);
    let (before, after) = (of(rows[i - 1], rows[i]), of(rows[i], rows[i + 1]));
    match before * after > 0.0 {
        true => {
            let (h, k) = (rows[i][0] - rows[i - 1][0], rows[i + 1][0] - rows[i][0]);
            let part = (h + 2.0 * k) / (3.0 * (h + k));
            before * after / (part * after + (1.0 - part) * before)
        }
        false => 0.0,
    }
}

impl Mover {
    fn pose(&self, t: f64) -> Pose {
        let far = self.course.at(t);
        match self.moves {
            Moves::Freely => Pose::DRAWN,
            Moves::Along(way) => Pose {
                shift: way.normalize_or_zero() * far * PER_MM,
                ..Pose::DRAWN
            },
            Moves::About(through, axis) => Pose {
                turn: DMat3::from_axis_angle(axis.normalize_or(DVec3::Z), far),
                about: through * PER_MM,
                ..Pose::DRAWN
            },
        }
    }
}

/// `given`: of each mover the pose it has whatever the time says.
pub(super) fn poses(case: &MovingWalls, t: f64, given: &[Option<Pose>]) -> Vec<Pose> {
    let mut out = vec![Pose::DRAWN; case.flow.bodies.len()];
    for (m, given) in case.movers.iter().zip(given) {
        let pose = given.unwrap_or_else(|| m.pose(t));
        m.bodies.iter().for_each(|b| out[*b] = pose);
    }
    out
}

/// The room of a case that makes sense, with the gaps that shut.
pub(super) fn room_of<'a>(
    case: &'a MovingWalls<'a>,
    watch: &mut Watch,
) -> Result<MovedRoom<'a>, AnalysisError> {
    check_movers(case)?;
    let mut room = MovedRoom::new(&case.flow, watch)?;
    let seals = case.movers.iter().flat_map(|m| m.seals.iter().cloned());
    room.seal(seals.collect())?;
    Ok(room)
}

fn check(case: &MovingWalls) -> Result<FlowTime, AnalysisError> {
    let time = case.flow.time.ok_or_else(|| {
        AnalysisError::Condition("a part moves in it: the flow has to be followed over time".into())
    })?;
    if !(time.runs > 0.0 && time.runs.is_finite()) || time.steps == 0 {
        return Err(AnalysisError::BadInput("how long the flow runs"));
    }
    Ok(time)
}

fn check_movers(case: &MovingWalls) -> Result<(), AnalysisError> {
    let mut count = vec![0; case.flow.bodies.len()];
    for m in &case.movers {
        m.course.check()?;
        if m.moves == Moves::Freely && !matches!(m.course, Way::Pushed(_)) {
            return Err(AnalysisError::BadInput(
                "a part free in all ways that is told its way",
            ));
        }
        for b in &m.bodies {
            let own = count.get_mut(*b);
            *own.ok_or(AnalysisError::BadInput("a part that moves"))? += 1;
        }
    }
    match count.iter().any(|n| *n > 1) {
        true => Err(AnalysisError::Condition(
            "a part can move in one way only: it stands in two".into(),
        )),
        false => Ok(()),
    }
}

impl Mover {
    /// What the flow does to it, while its places move with `speed`.
    fn point(
        &self,
        room: &MovedRoom,
        flow: &Flow,
        (at, far): (f64, f64),
        speed: &dyn Fn(Place, DVec3) -> DVec3,
    ) -> MoverPoint {
        let own = |p: Place| room.whose(p).is_some_and(|b| self.bodies.contains(&b));
        let (about, axis) = match self.moves {
            Moves::About(through, axis) => (through * PER_MM, axis.normalize_or_zero()),
            Moves::Along(_) | Moves::Freely => (DVec3::ZERO, DVec3::ZERO),
        };
        let push = flow.force(own, about);
        let power = |w: &WallValue| {
            let force = w.area * w.pressure + w.shear * w.area.length();
            -force.dot(speed(w.place, w.centre))
        };
        let into = flow.openings.iter().map(|o| o.volume_flow);
        MoverPoint {
            at,
            far,
            push: push.total(),
            turning: push.moment.dot(axis),
            power: (flow.walls.iter())
                .filter(|w| own(w.place))
                .map(power)
                .sum(),
            pressed_out: -into.sum::<f64>(),
            ..MoverPoint::default()
        }
    }
}

/// The poses of what the flow moves with the motions `x`.
fn posed(loose: &[Option<Loose>], x: &[Vec<f64>]) -> Vec<Option<Pose>> {
    let each = loose.iter().zip(x);
    each.map(|(l, x)| l.as_ref().map(|l| l.pose(x))).collect()
}

/// The largest difference of two lists of ways, m.
fn between(a: &[f64], b: &[f64]) -> f64 {
    let each = a.iter().zip(b).map(|(a, b)| (a - b).abs());
    each.fold(0.0, kangal_field::larger)
}

/// The farthest place of the skin of `m` from its line or its centre, mm.
fn rim(room: &MovedRoom, m: &Mover, own: &Pushed) -> f64 {
    let away = |p: &DVec3| match m.moves {
        Moves::About(through, axis) => {
            let v = *p - through;
            let axis = axis.normalize_or(DVec3::Z);
            (v - axis * v.dot(axis)).length()
        }
        _ => p.distance(own.centre),
    };
    let skins = room.drawn();
    let ranges = m.bodies.iter().filter_map(|b| skins.of_bodies.get(*b));
    let nodes = ranges.flat_map(|[nodes, _]| &skins.nodes[nodes[0]..nodes[1]]);
    nodes.map(away).fold(0.0, kangal_field::larger)
}

/// Says when it happened: where the parts stood then is what makes the cells or the flow fail.
fn at_time(why: AnalysisError, at: f64) -> AnalysisError {
    match why {
        AnalysisError::Condition(why) => AnalysisError::Condition(format!("at {at:.4} s {why}")),
        AnalysisError::Solve(why) => AnalysisError::Solve(format!("at {at:.4} s {why}")),
        other => other,
    }
}

/// Follows the flow while the walls move. [`Stage::Solve`] comes with each step.
pub fn moving(case: &MovingWalls, watch: &mut Watch) -> Result<WallsMoved, AnalysisError> {
    let time = check(case)?;
    let mut room = room_of(case, watch)?;
    let step = time.runs / time.steps as f64;
    let mut loose: Vec<Option<Loose>> = (case.movers.iter())
        .map(|m| match &m.course {
            Way::Pushed(own) => Some(Loose::new(own, m.moves, rim(&room, m, own))),
            _ => None,
        })
        .collect();
    let is_loose = loose.iter().any(Option::is_some);
    let moved: Vec<usize> = (case.movers.iter())
        .flat_map(|m| m.bodies.iter().copied())
        .collect();
    let mut agree = Agreement::new(0.5);
    let mut past = vec![poses(case, 0.0, &vec![None; case.movers.len()])];
    room.pose(&past[0], watch)?;
    let start = match time.from_rest {
        true => None,
        false => Some(room.steady(None, watch)?.as_start()),
    };
    let options = Options {
        rounds: ROUNDS_A_STEP,
        tolerance: 1e-5,
        ..Options::default()
    };
    let made = MovingFlow::new(room.mesh.clone(), room.case()?, options, step, start);
    let mut flow = made.map_err(told_flow)?;
    let every = time.steps.div_ceil(time.kept.max(1));
    let mut movers: Vec<Vec<MoverPoint>> = vec![Vec::new(); case.movers.len()];
    let mut course = Course {
        from: Some(time.from()),
        ..Course::default()
    };
    let mut displacement = Vec::new();
    let (mut mass, mut farthest, mut open) = (0.0f64, 0.0f64, 0);
    let (mut apart, mut most, mut shut) = (0, 1, 0);
    let mut last = None;
    let mut missing = vec![0.0f64; case.movers.len()];
    for n in 1..=time.steps {
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let at = n as f64 * step;
        // The cells are made once, for where the last speeds bring what the flow moves.
        let mut x: Vec<Vec<f64>> = (loose.iter())
            .map(|l| l.as_ref().map_or(Vec::new(), |l| l.expected(step)))
            .collect();
        let made = poses(case, at, &posed(&loose, &x));
        let (new, old) = flow.weights();
        let when = |e: AnalysisError| at_time(e, at);
        room.pose(&made, watch).map_err(when)?;
        let skin = room.wet_skin(&moved);
        // Where a gap is shut no fluid is wanted at the skin.
        if room.shut() == 0 {
            for (part, m) in missing.iter_mut().zip(&case.movers) {
                let now = room.missing(&skin, &m.bodies);
                // Never go on with a motion that comes from a wrong push.
                if lacks(now) && matches!(m.course, Way::Pushed(_)) {
                    return Err(when(refused(now, room.cell())));
                }
                *part = kangal_field::larger(*part, now);
            }
        }
        let enough = |x: &[f64], from: &[f64]| {
            (LEFT_OF_STEP * between(x, from)).max(LEFT_OF_CELL * room.cell())
        };
        let begun = x.concat();
        let mut tries = 0;
        let (found, now, pushes) = loop {
            let now = poses(case, at, &posed(&loose, &x));
            let going = Going {
                case,
                at,
                made: &made,
                now: &now,
                past: &past,
                weights: (new, old),
            };
            let speed = |place: Place, p: DVec3| {
                let body = room.whose(place);
                body.map_or(DVec3::ZERO, |b| going.speed(b, p))
            };
            let drawn = going.sweeps(&skin, &|w| room.whose(w.place));
            let stopped = watch.stopped;
            let mut inner = kangal_flow::Watch {
                stopped: &stopped,
                round: &mut |_| {},
            };
            let found = flow
                .attempt(&room.mesh, &speed, Sweeps::AsDrawn(&drawn), &mut inner)
                .map_err(|e| when(told_flow(e)))?;
            tries += 1;
            // The push counts about where the walls of these cells stand.
            let pushes: Vec<Push> = (case.movers.iter().zip(&loose))
                .map(|(m, l)| {
                    let Some(l) = l else { return Push::default() };
                    let own = |p: Place| room.whose(p).is_some_and(|b| m.bodies.contains(&b));
                    let pose = m.bodies.first().map_or(Pose::DRAWN, |b| made[*b]);
                    let push = found.force(own, l.about(&pose));
                    Push {
                        force: push.total(),
                        moment: push.moment,
                    }
                })
                .collect();
            if !is_loose {
                break (found, now, pushes);
            }
            let wants: Vec<Vec<f64>> = (loose.iter().zip(&x).zip(&pushes))
                .map(|((l, x), push)| {
                    let own = l.as_ref();
                    own.map_or(Vec::new(), |l| l.wants((new, old), x, push))
                })
                .collect();
            let (tried, wanted) = (x.concat(), wants.concat());
            let left = between(&tried, &wanted);
            let agreed = left <= enough(&wanted, &begun);
            if agreed || tries >= TRIES || !left.is_finite() {
                apart += usize::from(!agreed);
                break (found, now, pushes);
            }
            let next = agree.next(&tried, &wanted);
            let mut rest = &next[..];
            for own in &mut x {
                let (first, after) = rest.split_at(own.len());
                own.copy_from_slice(first);
                rest = after;
            }
        };
        flow.accept();
        agree.end_step();
        most = tries.max(most);
        shut += usize::from(room.shut() > 0);
        let going = Going {
            case,
            at,
            made: &made,
            now: &now,
            past: &past,
            weights: (new, old),
        };
        let speed = |place: Place, p: DVec3| {
            let body = room.whose(place);
            body.map_or(DVec3::ZERO, |b| going.speed(b, p))
        };
        mass = mass.max(found.mass_error.abs());
        open += usize::from(!found.converged);
        for (k, (m, own)) in case.movers.iter().zip(&mut movers).enumerate() {
            let ended = (loose[k].as_mut()).map(|l| l.take((new, old), step, &x[k], &pushes[k]));
            let far = ended.map_or_else(|| m.course.at(at), |e| e.far);
            let mut point = m.point(&room, &found, (at, far), &speed);
            if let Some(e) = ended {
                (point.speed, point.held) = (e.speed, e.held);
            }
            own.push(point);
        }
        farthest = (room.mesh.bounds.iter())
            .map(|b| speed(b.place, room.mesh.bound_centre(b)).length() * step)
            .fold(farthest, f64::max);
        course.points.push(CoursePoint {
            at,
            force: movers.iter().filter_map(|m| Some(m.last()?.push)).sum(),
            loss: room.passes(&found).map_or(0.0, |p| p.0),
            ..CoursePoint::default()
        });
        if n % every == 0 || n == time.steps {
            course.moments.push(room.moment(at, &found));
            let moved = room.skins().nodes.iter().zip(&room.drawn().nodes);
            displacement.push(moved.map(|(a, b)| *a - *b).collect());
        }
        last = Some(found);
        past.insert(0, now);
        past.truncate(2);
        // One that hit a stop goes on as if it had always come from there.
        for (m, l) in case.movers.iter().zip(&loose) {
            let Some(l) = l else { continue };
            for (was, pose) in past.iter_mut().zip(l.before()) {
                m.bodies.iter().for_each(|b| was[*b] = pose);
            }
        }
    }
    let last = last.ok_or(AnalysisError::BadInput("the steps"))?;
    let mut out = room.outcome(&last);
    out.skins = room.drawn().clone();
    out.notes
        .extend(crate::flow::told_over_time::where_walls_move(&time));
    out.course = Some(course);
    let worst = missing.iter().copied().fold(0.0, kangal_field::larger);
    if lacks(worst) {
        out.quality.grade = Grade::Doubtful;
        out.quality.doubts.push(doubt(worst));
    }
    let cells = farthest / room.cell();
    if cells > FAR {
        out.notes.push(format!(
            "The parts run through {cells:.1} cells in a step at their fastest: more steps follow \
             the motion better"
        ));
    }
    Ok(WallsMoved {
        flow: out,
        displacement,
        movers,
        volumes: flow.volumes(),
        mass,
        open,
        apart,
        tries: most,
        shut,
        lacks: missing.into_iter().map(lacks).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_told_way_never_runs_beyond_its_rows() {
        let way = Way::Told(vec![[1.0, 0.0], [2.0, 5.0], [3.0, 5.0], [5.0, 1.0]]);
        way.check().unwrap();
        assert_eq!([way.at(0.0), way.at(1.0), way.at(9.0)], [0.0, 0.0, 1.0]);
        let mut last = 0.0;
        for i in 0..=1000 {
            let x = way.at(1.0 + i as f64 * 1e-3);
            assert!(x >= last - 1e-12 && x <= 5.0 + 1e-12);
            last = x;
        }
        assert!((way.at(2.5) - 5.0).abs() < 1e-12);
        // It begins and ends without a jolt.
        assert!((way.at(1.001) - way.at(1.0)) / 1e-3 < 0.05);
        assert!(Way::Told(vec![[1.0, 0.0], [1.0, 2.0]]).check().is_err());
        assert_eq!(Way::Swings(2.0, 0.25).at(1.0), 2.0);
    }
}
