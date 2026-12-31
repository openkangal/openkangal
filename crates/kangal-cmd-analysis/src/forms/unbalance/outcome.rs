// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the shaft swings, as the numbers, tables and pictures of the study.

use super::passage::Run;
use super::{left, swing, Asked, MASS};
use crate::analysis::{
    good, FormCell, FormValues, Line, Restraint, Values, Weight, LEFT, UNBALANCE,
};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::rotor::{across, carried_along, per_minute, Turning};
use crate::engines::{on_faces, Computed, Job, Parts};
use glam::DVec3;
use kangal_analysis::structure::{skin_of, RotorModel};
use kangal_analysis::Meshed;
use kangal_rotor::{Unbalance, Whirled};
use std::sync::Arc;

pub(super) struct Found<'a> {
    pub(super) turning: &'a Turning<'a>,
    pub(super) asked: Asked,
    pub(super) model: RotorModel,
    /// t.
    pub(super) mass: f64,
    pub(super) masses: Vec<Unbalance>,
    /// By rising speed.
    pub(super) all: Vec<Whirled>,
    pub(super) running: Whirled,
    /// Where it swings most; none without damping.
    pub(super) worst: Option<Whirled>,
    /// Over the time, when that is asked for.
    pub(super) run: Option<Run>,
}

/// The running speed is near the worst one within this part of it.
const CLOSE: f64 = 0.15;
/// A piece that is gone but still counted is told of above this part of the
/// mass.
const HEAVY: f64 = 0.02;

/// The names of the bearings in the order of the plan.
fn bearings<'j>(job: &'j Job) -> Vec<&'j str> {
    let seat = |r: &Restraint| matches!(r, Restraint::ShaftBearing { .. });
    let all = job.study.restraints.iter();
    all.filter(|r| seat(&r.what))
        .map(|r| r.name.as_str())
        .collect()
}

/// The names of the bearings, then of the masses off the axis.
pub(super) fn names(job: &Job) -> Vec<String> {
    let masses = job.study.loads.iter().filter(|l| l.what.is_form(MASS));
    let own = bearings(job).into_iter();
    let mut out: Vec<String> = (own.chain(masses.map(|l| l.name.as_str())))
        .map(str::to_owned)
        .collect();
    // What another case left behind comes last among the masses.
    if job.study.input(LEFT).is_some() {
        out.push("What was let go".to_owned());
    }
    out
}

impl Found<'_> {
    /// A line over the speed for each of `names`; `of` reads the value of
    /// the one with this number.
    fn lines(&self, names: &[&str], of: &dyn Fn(&Whirled, usize) -> f64) -> Vec<Line> {
        let line = |(i, name): (usize, &&str)| {
            let points = self.all.iter().map(|w| [per_minute(w.speed), of(w, i)]);
            ((*name).to_owned(), points.collect())
        };
        names.iter().enumerate().map(line).collect()
    }

    /// The swing at each bearing and at each unbalance.
    fn swings(&self, job: &Job) -> Vec<Line> {
        let bearings = self.model.rotor.bearings.iter().map(|b| b.station);
        let stations: Vec<usize> = bearings
            .chain(self.masses.iter().map(|m| m.station))
            .collect();
        let names = names(job);
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        self.lines(&names, &|w, i| w.orbits[stations[i]].major)
    }

    fn table(&self, job: &Job) -> Vec<Vec<FormCell>> {
        let row = |(i, name): (usize, &str)| {
            let force = |w: &&Whirled| w.bearing_forces[i];
            let all = self.all.iter().chain(&self.worst);
            let most = all.max_by(|a, b| force(a).total_cmp(&force(b)));
            let station = self.model.rotor.bearings[i].station;
            vec![
                FormCell::from(name.to_owned()),
                FormCell::from(self.running.orbits[station].major),
                FormCell::from(self.running.bearing_forces[i]),
                FormCell::from(most.as_ref().map_or(0.0, force)),
                FormCell::from(most.map_or(0.0, |w| per_minute(w.speed))),
            ]
        };
        let names = bearings(job).into_iter().enumerate();
        names.map(row).collect()
    }

    /// The speeds of the pictures: the running one, then the worst.
    fn shown(&self) -> impl Iterator<Item = &Whirled> {
        std::iter::once(&self.running).chain(&self.worst)
    }

    fn values(&self, job: &Job) -> FormValues {
        let running = &self.running;
        let forces = running.bearing_forces.iter().copied();
        let row = |speed, swing: f64| vec![FormCell::from(per_minute(speed)), swing.into()];
        let mut shown: Vec<_> = self.shown().map(|w| row(w.speed, swing(w))).collect();
        shown.extend(self.run.as_ref().map(|r| row(r.own.speed, r.own.swing)));
        let mut out = FormValues::of(&UNBALANCE)
            .number("running_swing", swing(running))
            .number("running_force", forces.fold(0.0, kangal_field::larger))
            // t to kg.
            .number("mass", 1000.0 * self.mass)
            .table("bearings", self.table(job))
            .table("speeds", shown)
            .chart("swing", self.swings(job))
            .chart(
                "force",
                self.lines(&bearings(job), &|w, i| w.bearing_forces[i]),
            );
        if let Some(w) = &self.worst {
            out = out
                .number("worst_swing", swing(w))
                .number("worst_speed", per_minute(w.speed));
        }
        if let Some(run) = &self.run {
            out = run.into_values(out, &bearings(job));
        }
        for (weight, text) in self.said() {
            out = out.say(weight, text);
        }
        let mass = 1000.0 * self.mass;
        if let Some(piece) = left::still_there(job).filter(|m| *m > HEAVY * mass) {
            let text = format!(
                "The shaft is computed with the piece that broke off still in its mass, {:.0} % \
                 of it: its critical speeds are somewhat higher without it.",
                100.0 * piece / mass
            );
            out = out.say(Weight::Warning, text);
        }
        out
    }

    fn said(&self) -> Vec<(Weight, String)> {
        let mut out = Vec::new();
        if let Some(run) = &self.run {
            out.extend(run.said(&self.asked, self.worst.as_ref().map(swing)));
        }
        let room = self.asked.room;
        // Followed over the time it does not stay at the speeds below.
        if room > 0.0 && self.run.is_none() {
            // It passes every speed below on the way up.
            let below = self.all.iter().chain(&self.worst);
            let below = below.filter(|w| w.speed <= self.asked.running);
            let most = below
                .map(swing)
                .fold(swing(&self.running), kangal_field::larger);
            let text = format!(
                "On the way up to the running speed the shaft swings by {most:.4} mm; it has \
                 {room:.4} mm of room."
            );
            out.push(match most < room {
                true => good("the swing", most, text),
                false => (Weight::Critical, text),
            });
        }
        match &self.worst {
            Some(w) if (w.speed / self.running.speed - 1.0).abs() < CLOSE => out.push((
                Weight::Warning,
                format!(
                    "It runs near the speed at which it swings most, {:.0} 1/min.",
                    per_minute(w.speed)
                ),
            )),
            Some(_) => {}
            None => out.push((
                Weight::Note,
                "No bearing has damping: at a critical speed the swing has no end, and the \
                 height of the peaks in the curves means nothing."
                    .to_owned(),
            )),
        }
        out
    }

    /// The nodes at the moment the mark on the shaft passes x.
    fn step(&self, w: &Whirled, nodes: &[DVec3]) -> Step {
        let bent: Vec<[f64; 2]> = w.orbits.iter().map(|o| o.at_mark).collect();
        self.bent(w.speed, &bent, nodes)
    }

    /// The nodes when each station is off its place by its part of `bent`.
    fn bent(&self, speed: f64, bent: &[[f64; 2]], nodes: &[DVec3]) -> Step {
        let [x, y] = across(self.turning);
        let bent: Vec<DVec3> = bent.iter().map(|b| b[0] * x + b[1] * y).collect();
        Step {
            at: per_minute(speed),
            displacement: carried_along(
                &self.turning.plan,
                &self.model.rotor.stations,
                &bent,
                nodes,
            ),
            ..Step::default()
        }
    }

    pub(super) fn computed(self, job: &Job, meshed: &[&Meshed]) -> Computed {
        let drawn = skin_of(meshed);
        let mut steps: Vec<Step> = self.shown().map(|w| self.step(w, &drawn.nodes)).collect();
        let run = self.run.as_ref().map(|r| &r.own);
        steps.extend(run.map(|r| self.bent(r.speed, &r.shape, &drawn.nodes)));
        let values = Values::Form(self.values(job));
        let skin = Skin {
            nodes: drawn.nodes,
            triangles: drawn.triangles,
            parabolic: job.parabolic(),
            faces: Vec::new(),
        };
        let fields = Fields {
            skin: Arc::new(skin),
            steps,
        };
        Computed {
            values,
            elements: meshed.iter().map(|m| m.elements()).sum(),
            meshes: Vec::new(),
            parts: Parts {
                bodies: solved_bodies(&self.turning.ids, &drawn.bodies),
                joints: Vec::new(),
                notes: self.model.notes,
            },
            fields: on_faces(fields, meshed),
        }
    }
}
