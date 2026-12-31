// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rolling Bearing study: the row of balls or rollers at every speed, and at
//! the running speed under more and less load.

use super::support::{only, support};
use super::{computed, failed, row, settings, Speeds};
use crate::analysis::{
    FormCell, FormValues, Line, Settings, LIFE_FACTORS, ROLLING_BEARING, SPEEDS,
};
use crate::engines::rotor::per_minute;
use crate::engines::{Job, Outcome};
use kangal_analysis::AnalysisError;
use kangal_bearing::{
    Answer, Friction, Kind, Life, Modified, Oil, Rolling, State, Support, Working, CERAMIC,
    RELIABILITIES, STEEL,
};

/// How clean the oil is, by the choices of Life Factors: the middle of the
/// range usual for each, for bearings below 100 mm.
const CLEAN: [f64; 7] = [1.0, 0.7, 0.55, 0.4, 0.2, 0.05, 0.0];
/// The loads of the curve over the load, in parts of the given one.
const LOADS: [f64; 2] = [0.1, 4.0];
const LOAD_STEPS: usize = 39;

/// What the study asks about.
pub(super) struct Asked {
    pub bearing: Rolling,
    pub work: Working,
    pub support: Option<Support>,
    /// mm²/s.
    pub viscosity: f64,
    pub oil: Oil,
    /// The dynamic load rating its maker gives, N.
    pub rating: Option<f64>,
    /// How clean the oil is, and the part of the bearings that is to last.
    pub factors: Option<[f64; 2]>,
}

/// The bearing at one speed.
pub(super) struct At {
    pub state: State,
    /// With its soft support.
    pub answer: Answer,
    pub friction: Friction,
    pub life: Option<Life>,
}

/// All that was computed.
pub(super) struct Found {
    pub asked: Asked,
    pub all: Vec<At>,
    /// Which of them is the running speed.
    pub running: usize,
    pub modified: Option<Modified>,
}

fn bearing(s: &Settings) -> Rolling {
    let kind = match s.chosen("rolls") {
        "balls" => Kind::Balls {
            grooves: [s.get("inner_groove"), s.get("outer_groove")],
            angle: s.get("angle"),
        },
        "cones" => Kind::Cones {
            length: s.get("length"),
            angles: [s.get("cone_inner"), s.get("cone_outer")],
            rib: s.get("cone_rib"),
        },
        _ => Kind::Rollers {
            length: s.get("length"),
        },
    };
    Rolling {
        kind,
        diameter: s.get("element"),
        circle: s.get("circle"),
        count: s.count("count"),
        clearance: s.get("clearance"),
        crown: s.get("crown"),
        element: match s.chosen("made_of") {
            "ceramic" => CERAMIC,
            _ => STEEL,
        },
        rings: STEEL,
    }
}

/// Does it carry along the axis?
fn holds_along(b: &Rolling) -> bool {
    !matches!(b.kind, Kind::Rollers { .. })
}

impl Asked {
    fn of(job: &Job, s: &Settings) -> Result<Asked, AnalysisError> {
        let bearing = bearing(s);
        // What is not asked for keeps its value, and does not count.
        let along = |id: &str| match holds_along(&bearing) {
            true => s.get(id),
            false => 0.0,
        };
        let rating = s.get("rating");
        let factors = only(job, LIFE_FACTORS.id)?;
        Ok(Asked {
            work: Working {
                radial: s.get("radial"),
                axial: along("axial"),
                preload: along("preload"),
                fixed: s.chosen("preload_by") == "nut" && along("preload") > 0.0,
                tilt: s.get("tilt"),
            },
            bearing,
            support: support(job)?,
            viscosity: s.get("viscosity"),
            oil: match s.chosen("oil") {
                "bath" => Oil::Bath,
                _ => Oil::Little,
            },
            rating: (rating > 0.0).then_some(rating),
            factors: factors
                .map(|f| [CLEAN[f.count("clean")], RELIABILITIES[f.count("reached")].0]),
        })
    }

    /// Under `times` the load.
    fn state(&self, times: f64, speed: f64) -> Result<State, AnalysisError> {
        let work = Working {
            radial: times * self.work.radial,
            axial: times * self.work.axial,
            ..self.work
        };
        self.bearing.at(&work, speed).map_err(failed)
    }

    fn with_support(&self, own: Answer, speed: f64) -> Result<Answer, AnalysisError> {
        let both = self.support.map(|s| s.with(&own, speed));
        both.unwrap_or(Ok(own)).map_err(failed)
    }

    fn at(&self, speed: f64) -> Result<At, AnalysisError> {
        let state = self.state(1.0, speed)?;
        let friction = (self.bearing)
            .friction(&state, self.work.radial, self.viscosity, self.oil)
            .map_err(failed)?;
        Ok(At {
            answer: self.with_support(state.answer, speed)?,
            friction,
            // None when nothing presses on the balls.
            life: self.bearing.life(&state, self.rating).ok(),
            state,
        })
    }
}

pub(super) fn compute(job: &Job) -> Outcome {
    let s = settings(job, &ROLLING_BEARING)?;
    let asked = Asked::of(job, &s)?;
    let speeds = Speeds::of(&s);
    let mut all = Vec::with_capacity(speeds.all.len());
    for (i, speed) in speeds.all.iter().enumerate() {
        if !job.telling.part(i as f64 / speeds.all.len() as f64, 1) {
            return Err(AnalysisError::Stopped);
        }
        all.push(asked.at(*speed)?);
    }
    let running = speeds.all.iter().position(|v| *v == speeds.running);
    let running = running.unwrap_or(all.len() - 1);
    let now = &all[running];
    let modified = match (asked.factors, &now.life) {
        (Some([clean, reached]), Some(life)) => Some(
            (asked.bearing)
                .modified(life, &now.state, asked.viscosity, clean, reached)
                .map_err(failed)?,
        ),
        _ => None,
    };
    let found = Found {
        asked,
        all,
        running,
        modified,
    };
    computed(found.values()?)
}

impl Found {
    pub(super) fn now(&self) -> &At {
        &self.all[self.running]
    }

    /// A line over the speed; where there is no value it has none.
    fn over(&self, name: &str, of: impl Fn(&At) -> Option<f64>) -> Line {
        let point = |a: &At| Some([per_minute(a.state.speed), of(a)?]);
        (name.to_owned(), self.all.iter().filter_map(point).collect())
    }

    /// Two lines, for the inner and the outer race.
    fn races(&self, of: impl Fn(&At) -> [f64; 2]) -> Vec<Line> {
        let line = |(i, name)| self.over(name, |a| Some(of(a)[i]));
        [(0, "Inner race"), (1, "Outer race")].map(line).to_vec()
    }

    fn stiffnesses(&self) -> Vec<Line> {
        let across = |i: usize| move |a: &At| Some(a.answer.stiffness[i][i]);
        let mut out = vec![
            self.over("Along the load", across(0)),
            self.over("Across the load", across(1)),
        ];
        if holds_along(&self.asked.bearing) {
            out.push(self.over("Along the axis", |a| Some(a.state.axial_stiffness)));
        }
        if self.asked.support.is_some() {
            let own = |a: &At| Some(a.state.answer.stiffness[0][0]);
            out.push(self.over("Along the load, without the support", own));
        }
        // A curve on a logarithmic scale has no zero.
        for line in &mut out {
            line.1.retain(|p| p[1] > 0.0);
        }
        out
    }

    /// The stiffness at the running speed under more and less load.
    fn over_load(&self) -> Result<Vec<Line>, AnalysisError> {
        let speed = self.now().state.speed;
        let mut out = ["Along the load", "Across the load"].map(|n| (n.to_owned(), Vec::new()));
        for i in 0..=LOAD_STEPS {
            let part = i as f64 / LOAD_STEPS as f64;
            let times = LOADS[0] + part * (LOADS[1] - LOADS[0]);
            // Where it finds no place under a load, the curve has a gap.
            let Ok(state) = self.asked.state(times, speed) else {
                continue;
            };
            let answer = self.asked.with_support(state.answer, speed)?;
            for (k, line) in out.iter_mut().enumerate() {
                line.1.push([times, answer.stiffness[k][k]]);
            }
        }
        Ok(out.to_vec())
    }

    fn balls(&self) -> Vec<Vec<FormCell>> {
        let row = |e: &kangal_bearing::Element| {
            let all = [e.forces, e.angles, e.pressures];
            let all = std::iter::once(e.around).chain(all.into_iter().flatten());
            let all = all.chain([e.rib]);
            all.map(FormCell::from).collect()
        };
        self.now().state.elements.iter().map(row).collect()
    }

    fn values(&self) -> Result<FormValues, AnalysisError> {
        let (b, now) = (&self.asked.bearing, self.now());
        let (state, speed) = (&now.state, now.state.speed);
        let largest = |v: [f64; 2]| v[0].max(v[1]);
        let mut out = FormValues::of(&ROLLING_BEARING)
            .number("stiffness", now.answer.stiffness[0][0])
            .number("pressure", largest(state.most_pressed()))
            .number("force", largest(state.most_loaded()))
            .number("heat", now.friction.heat)
            // N·mm to N·m.
            .number("moment", 1e-3 * now.friction.moment())
            .number("moved", state.moved[1])
            .number("dynamic", self.asked.rating.unwrap_or(b.dynamic()))
            .number("at_rest", b.at_rest())
            .number("speed_value", b.speed_value(speed))
            .table("balls", self.balls())
            .table(
                SPEEDS,
                (self.all.iter().map(|a| row(a.state.speed, &a.answer))).collect(),
            )
            .chart("stiffness", self.stiffnesses())
            .chart("stiffness_of_load", self.over_load()?)
            .chart("forces", self.races(|a| a.state.most_loaded()))
            .chart("pressures", self.races(|a| a.state.most_pressed()))
            .chart(
                "lives",
                vec![self.over("Basic life", |a| a.life.and_then(|l| l.hours))],
            )
            .chart("heat", vec![self.over("Heat", |a| Some(a.friction.heat))]);
        if let Some(hours) = now.life.and_then(|l| l.hours) {
            out = out.number("life", hours);
        }
        if let Some(hours) = self.modified.and_then(|m| m.hours) {
            out = out.number("modified_life", hours);
        }
        if self.asked.work.tilt != 0.0 {
            // N·mm to N·m.
            out = out.number("tilting", 1e-3 * state.moment);
        }
        if holds_along(b) {
            // The first one is in the direction of the load.
            let first = |a: &At| a.state.elements.first().map_or([0.0; 2], |e| e.angles);
            out = out
                .number("axial_stiffness", state.axial_stiffness)
                .number("axial_moved", state.moved[0])
                .number("held_force", state.axial)
                .chart("angles", self.races(first));
        }
        if self.asked.support.is_some() {
            let of = |i: usize| move |a: &At| Some(a.answer.damping[i][i]);
            let lines = vec![
                self.over("Along the load", of(0)),
                self.over("Across the load", of(1)),
            ];
            out = out.chart("damping", lines);
        }
        Ok(self.say(out))
    }
}
