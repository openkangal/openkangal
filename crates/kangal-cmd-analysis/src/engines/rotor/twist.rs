// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shaft of a rotor case that twists about its axis, with the machines
//! coupled to it (docs/design/shaft-line-twisting.md).

use super::{between, failed, nearest, per_minute, per_second, Turning};
use crate::analysis::{
    CriticalValue, Item, Load, RotorValues, Speeds, TorqueSwing, TwistValues, COUPLED_MACHINE,
};
use crate::analysis_fields::{Fields, Step};
use crate::engines::Job;
use glam::DVec3;
use kangal_analysis::structure::{RotorModel, RotorPlan};
use kangal_analysis::AnalysisError;
use kangal_rotor::{Coupled, ShaftLine, ShaftPiece, SwingingTorque, TwistMode};
use std::f64::consts::{PI, TAU};

/// kg·m² in t·mm², and N·m in N·mm.
const KILO: f64 = 1e3;
/// The speeds computed between rest and the highest one, besides the critical
/// ones.
const STEPS: usize = 200;

/// What lies between two discs of a machine, by name.
struct Between {
    name: String,
    link: usize,
}

/// The shaft with its machines and torques.
struct Line {
    line: ShaftLine,
    torques: Vec<SwingingTorque>,
    between: Vec<Between>,
}

/// The torque a load brings to disc `disc`, which turns `ratio` times as fast
/// as the shaft; none of size 0.
fn torque(load: &Load, disc: usize) -> Option<SwingingTorque> {
    let Load::Form(own) = load else { return None };
    let s = own.settings;
    let size = KILO * s.get("torque");
    (size > 0.0).then(|| SwingingTorque {
        disc,
        size,
        order: s.get("order"),
        angle: s.get("angle"),
    })
}

/// The discs of a machine as they were typed.
fn discs(load: &Item<Load>) -> Result<Vec<Coupled>, AnalysisError> {
    if !load.what.rows_form().is_some_and(|f| f.takes(&load.rows)) {
        let why = "has no table of its discs, or one with a gear without a ratio";
        return Err(AnalysisError::Condition(format!("{} {why}", load.name)));
    }
    let of = |r: &Vec<f64>| Coupled {
        inertia: KILO * r[0],
        stiffness: KILO * r[1],
        damping: KILO * r[2],
        ratio: r[3],
    };
    Ok(load.rows.iter().map(of).collect())
}

impl Line {
    fn of(job: &Job, turning: &Turning, model: &RotorModel) -> Result<Line, AnalysisError> {
        let mut out = Line {
            line: ShaftLine::of(&model.rotor).map_err(failed)?,
            torques: Vec::new(),
            between: Vec::new(),
        };
        for (load, along) in job.study.loads.iter().zip(&turning.loads) {
            let at = nearest(&model.rotor, *along);
            let mut last = at;
            if load.what.is_form(COUPLED_MACHINE.id) {
                let made = out.line.couple(at, &discs(load)?).map_err(failed)?;
                last = made.last().map_or(at, |m| m.0);
                let links = made.iter().enumerate();
                out.between.extend(links.filter_map(|(i, (_, link))| {
                    let name = format!("{}, disc {}", load.name, i + 1);
                    link.map(|link| Between { name, link })
                }));
            }
            out.torques.extend(torque(&load.what, last));
        }
        Ok(out)
    }

    /// How many times a turn it is driven: by its torques, by what the study
    /// says besides, and once when nothing else is known.
    fn orders(&self, also: f64) -> Vec<f64> {
        let own = self.torques.iter().map(|t| t.order);
        let mut all: Vec<f64> = own.chain((also > 0.0).then_some(also)).collect();
        if all.is_empty() {
            all.push(1.0);
        }
        all.sort_unstable_by(f64::total_cmp);
        all.dedup();
        all
    }
}

/// The speeds at which something that comes so often meets a motion.
fn criticals(modes: &[TwistMode], orders: &[f64], most: f64) -> Vec<(CriticalValue, usize)> {
    let mut out = Vec::new();
    for order in orders {
        for (i, m) in modes.iter().enumerate() {
            let speed = m.omega / order;
            if speed <= most {
                let value = CriticalValue {
                    speed: per_minute(speed),
                    sense: 0.0,
                    damping: m.damping_ratio,
                    order: *order,
                };
                out.push((value, i));
            }
        }
    }
    out.sort_by(|a, b| a.0.speed.total_cmp(&b.0.speed));
    out
}

/// Shear at the outside of a round piece under the torque `t`, both in N and
/// mm.
fn shear(p: &ShaftPiece, t: f64) -> f64 {
    16.0 * t * p.outer / (PI * (p.outer.powi(4) - p.inner.powi(4)))
}

/// How far the torque swings at each place, over the speed.
fn swings(
    own: &Line,
    model: &RotorModel,
    speeds: Speeds,
    criticals: &[(CriticalValue, usize)],
    stopped: fn() -> bool,
) -> Result<(Vec<TorqueSwing>, f64), AnalysisError> {
    if own.torques.is_empty() {
        return Ok((Vec::new(), 0.0));
    }
    let most = per_second(speeds.most);
    let runs = speeds.runs().map(per_second);
    let is_run = |speed: f64| runs[0] > 0.0 && (runs[0]..=runs[1]).contains(&speed);
    let mut at: Vec<f64> = (1..=STEPS)
        .map(|i| most * i as f64 / STEPS as f64)
        .collect();
    at.extend(runs.into_iter().filter(|s| *s > 0.0));
    // Without damping a peak has no height.
    if own.line.is_damped() {
        at.extend(criticals.iter().map(|c| per_second(c.0.speed)));
    }
    at.sort_unstable_by(f64::total_cmp);
    at.dedup();
    let shaft = &model.rotor.shaft;
    let mut names = vec!["Shaft".to_owned()];
    names.extend(own.between.iter().map(|b| b.name.clone()));
    let mut out: Vec<TorqueSwing> = (names.into_iter())
        .map(|name| TorqueSwing {
            name,
            running: None,
            most: 0.0,
            at: 0.0,
            shear: None,
            over_speed: Vec::with_capacity(at.len()),
        })
        .collect();
    out[0].shear = Some(0.0);
    let mut remainder = 0.0;
    for speed in at {
        if stopped() {
            return Err(AnalysisError::Stopped);
        }
        let found = own.line.twisted(speed, &own.torques).map_err(failed)?;
        remainder = kangal_field::larger(remainder, found.remainder);
        // The links of the shaft come first, one for each of its pieces.
        let along = &found.torques[..shaft.len()];
        let on_shaft = along.iter().copied().fold(0.0, kangal_field::larger);
        let behind = own.between.iter().map(|b| found.torques[b.link]);
        let all = std::iter::once(on_shaft).chain(behind);
        for (o, t) in out.iter_mut().zip(all) {
            let t = t / KILO;
            // What is beyond the highest speed is only looked at.
            if speed <= most {
                o.over_speed.push([per_minute(speed), t]);
                if t > o.most {
                    (o.most, o.at) = (t, per_minute(speed));
                }
            }
            if is_run(speed) {
                o.running = Some(o.running.map_or(t, |r| r.max(t)));
            }
        }
        if speed <= most {
            let own = shaft.iter().zip(along).map(|(p, t)| shear(p, *t));
            out[0].shear = Some(own.fold(out[0].shear.unwrap_or(0.0), kangal_field::larger));
        }
    }
    Ok((out, remainder))
}

/// The bodies turned about the axis as the shaft is twisted; the largest way
/// is 1.
fn shape(plan: &RotorPlan, model: &RotorModel, mode: &TwistMode, nodes: &[DVec3]) -> Vec<DVec3> {
    let axis = plan.direction.normalize();
    let stations = &model.rotor.stations;
    // The discs of the shaft come first, one for each station.
    let angles: Vec<DVec3> = (mode.shape[..stations.len()].iter())
        .map(|a| axis * *a)
        .collect();
    let turned = |p: &DVec3| {
        let from = *p - plan.point;
        between(stations, &angles, from.dot(axis)).cross(from)
    };
    let mut out: Vec<DVec3> = nodes.iter().map(turned).collect();
    let most = out
        .iter()
        .map(|d| d.length())
        .fold(0.0, kangal_field::larger);
    if most > 0.0 {
        out.iter_mut().for_each(|d| *d /= most);
    }
    out
}

/// The numbers, and the shape at each critical speed.
pub(super) fn compute(
    job: &Job,
    turning: &Turning,
    model: &RotorModel,
    speeds: Speeds,
    nodes: &[DVec3],
    stopped: fn() -> bool,
) -> Result<(RotorValues, Vec<Step>), AnalysisError> {
    let own = Line::of(job, turning, model)?;
    let modes = own.line.modes(speeds.motions as usize).map_err(failed)?;
    let orders = own.orders(speeds.also);
    let found = criticals(&modes, &orders, per_second(speeds.most));
    let (torques, remainder) = swings(&own, model, speeds, &found, stopped)?;
    let shapes = found.iter().map(|(c, mode)| {
        let moved = shape(&turning.plan, model, &modes[*mode], nodes);
        (c.speed, moved)
    });
    let steps = Fields::shapes(shapes);
    let hertz = |m: &TwistMode| m.omega / TAU;
    let line = |m: &TwistMode| [0.0, speeds.most].map(|s| [s, hertz(m)]).to_vec();
    let values = RotorValues {
        criticals: found.iter().map(|c| c.0).collect(),
        lines: modes.iter().map(line).collect(),
        stable_up_to: None,
        remainder,
        twist: Some(TwistValues {
            frequencies: modes.iter().map(hertz).collect(),
            orders,
            torques,
        }),
        map: Vec::new(),
    };
    Ok((values, steps))
}
