// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the wheel does between its speeds, as the numbers, tables, charts
//! and pictures of the study.

use super::endurance::{Endures, Goodman};
use super::stream;
use crate::analysis::{FieldValues, FormCell, FormValues, ItemId, Line, Values, Weight};
use crate::analysis::{SAFEST, WHEEL_RESPONSE};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{Computed, Job, Parts};
use glam::DVec3;
use kangal_analysis::structure::skin_of;
use kangal_analysis::structure::wheel_response::{
    amplitudes, signed_means, Crossing, ResponsePlan, WheelAnswer,
};
use kangal_analysis::Meshed;
use kangal_response::round::limit;
use std::f64::consts::TAU;
use std::sync::Arc;

/// More than this part left of the equations is reported.
const GOOD: f64 = 1e-4;
/// Below this safety the verdict is a warning.
const ENOUGH: f64 = 1.5;

pub(super) struct Found<'a> {
    pub(super) endures: Endures,
    pub(super) plan: &'a ResponsePlan,
    pub(super) answer: WheelAnswer,
}

/// A resonance with what a picture shows of it: its worst sector when they
/// are not equal.
struct Shown<'a> {
    met: &'a Crossing,
    /// Von Mises, the largest over a swing, MPa.
    swinging: Vec<f64>,
    /// Signed: below zero where it presses.
    standing: Vec<f64>,
    /// 1 over the safety, at each node; empty when it is not judged.
    used: Vec<f64>,
}

fn per_minute(speed: f64) -> f64 {
    60.0 * speed / TAU
}

pub(super) fn way(runs: i8) -> &'static str {
    match runs {
        0 => "-",
        1.. => "with the turning",
        _ => "against the turning",
    }
}

fn most(all: &[f64]) -> f64 {
    all.iter().copied().fold(0.0, kangal_field::larger)
}

/// The place of the largest of `all`.
fn place_of_most(all: &[f64]) -> usize {
    let own = all.iter().enumerate();
    let found = own.max_by(|a, b| a.1.total_cmp(b.1));
    found.map_or(0, |(i, _)| i)
}

/// How much of what is endured a stress uses that swings on one that stands,
/// node by node.
fn used(line: Goodman, swinging: &[f64], standing: &[f64]) -> Vec<f64> {
    let both = swinging.iter().zip(standing);
    both.map(|(a, m)| 1.0 / line.safety(*a, *m).max(1.0 / SAFEST))
        .collect()
}

/// The field of what is used, when it is judged.
fn field(used: Vec<f64>) -> Vec<FieldValues> {
    match used.is_empty() {
        true => Vec::new(),
        false => vec![FieldValues::plain(WHEEL_RESPONSE.fields[0], used)],
    }
}

impl<'a> Shown<'a> {
    fn new(met: &'a Crossing, endures: &Endures) -> Shown<'a> {
        let stress = met.unequal.as_ref().map_or(&met.stress, |u| &u.stress);
        let swinging = amplitudes(stress);
        let standing = signed_means(&met.standing);
        Shown {
            used: (endures.line).map_or_else(Vec::new, |l| used(l, &swinging, &standing)),
            met,
            swinging,
            standing,
        }
    }

    /// How many times the swing of the equal wheel the worst sector has.
    fn more(&self) -> f64 {
        let own = self.met.unequal.as_ref();
        own.and_then(|u| u.factors.last()).copied().unwrap_or(1.0)
    }

    fn swing(&self) -> f64 {
        self.more() * self.met.swing
    }

    fn safety(&self) -> Option<f64> {
        (!self.used.is_empty()).then(|| 1.0 / most(&self.used))
    }

    fn row(&self) -> Vec<FormCell> {
        let c = self.met;
        vec![
            FormCell::from(c.order as f64),
            FormCell::from(c.diameters as f64),
            FormCell::from(way(c.runs).to_owned()),
            FormCell::from(c.number as f64),
            FormCell::from(per_minute(c.speed)),
            FormCell::from(c.frequency),
            FormCell::from(self.swing()),
            FormCell::from(most(&self.swinging)),
            FormCell::from(self.more()),
            self.safety()
                .map_or_else(|| "-".to_owned().into(), FormCell::from),
        ]
    }

    fn step(&self) -> Step {
        // Of the two moments of a swing the one that moves more.
        let [now, later] = (self.met.unequal.as_ref()).map_or(&self.met.shape, |u| &u.shape);
        let size = |v: &[DVec3]| v.iter().map(|d| d.length()).fold(0.0, kangal_field::larger);
        let more = if size(now) >= size(later) { now } else { later };
        Step {
            at: self.met.frequency,
            displacement: more.clone(),
            von_mises: self.swinging.clone(),
            forms: field(self.used.clone()),
            ..Step::default()
        }
    }
}

impl Found<'_> {
    /// The frequencies over the speed and how often the loads come.
    fn met_chart(&self) -> Vec<Line> {
        let speeds: Vec<f64> = self.plan.speeds.iter().map(|s| per_minute(*s)).collect();
        let curve = |c: &kangal_analysis::structure::wheel_response::CurveOf| {
            let mut name = format!("{} waves, {}", c.diameters, c.number);
            if c.runs != 0 {
                name += &format!(", {}", way(c.runs));
            }
            let points = speeds.iter().zip(&c.frequencies).map(|(s, f)| [*s, *f]);
            (name, points.collect())
        };
        let mut out: Vec<Line> = self.answer.curves.iter().map(curve).collect();
        let mut orders: Vec<usize> = self.answer.crossings.iter().map(|c| c.order).collect();
        orders.sort_unstable();
        orders.dedup();
        out.extend(orders.into_iter().map(|o| {
            let line = speeds.iter().map(|s| [*s, o as f64 * s / 60.0]);
            (format!("{o} a turn"), line.collect())
        }));
        out
    }

    /// How many of the wheels computed swing no more than so.
    fn scatter(met: &Crossing) -> Option<Line> {
        let all = &met.unequal.as_ref()?.factors;
        if all.len() < 2 {
            return None;
        }
        let share = |i: usize| (i + 1) as f64 / all.len() as f64;
        let points = all.iter().enumerate().map(|(i, f)| [*f, share(i)]);
        let name = format!("{} a turn, {:.0} Hz", met.order, met.frequency);
        Some((name, points.collect()))
    }

    fn values(&self, shown: &[Shown]) -> FormValues {
        let standing = signed_means(&self.answer.standing);
        let standing = standing
            .iter()
            .map(|s| s.abs())
            .fold(0.0, kangal_field::larger);
        let mut rows: Vec<Vec<FormCell>> = shown.iter().map(Shown::row).collect();
        // The first picture is the wheel without the swinging.
        let none = || FormCell::from("-".to_owned());
        let mut still = vec![none(); WHEEL_RESPONSE.tables[0].columns.len()];
        still[2] = "at rest on the wheel".to_owned().into();
        rows.insert(0, still);
        let mut out = FormValues::of(&WHEEL_RESPONSE)
            .number("standing", standing)
            .table("met", rows)
            .chart("met", self.met_chart())
            .first_shown(usize::from(!shown.is_empty()));
        if let Some(worst) = shown.first() {
            let swings = shown.iter().map(Shown::swing);
            out = out
                .number("stress", most(&worst.swinging))
                .number("speed", per_minute(worst.met.speed))
                .number("swing", swings.fold(0.0, kangal_field::larger));
        }
        if self.plan.deviations.is_some() && !shown.is_empty() {
            let factors = shown.iter().map(Shown::more);
            out = out
                .number("more", factors.fold(0.0, kangal_field::larger))
                .number("known_most", limit(self.plan.wheel.sectors));
        }
        let lines: Vec<Line> = (self.answer.crossings.iter())
            .filter_map(Self::scatter)
            .collect();
        if !lines.is_empty() {
            out = out.chart("scatter", lines);
        }
        if let Some(line) = self.endures.line {
            let point = |s: &Shown| {
                let i = place_of_most(&s.used);
                let name = format!("{} a turn, {:.0} Hz", s.met.order, s.met.frequency);
                (name, vec![[s.standing[i], s.swinging[i]]])
            };
            let points = shown.iter().map(point);
            out = out.chart(
                "endurance",
                std::iter::once(line.drawn()).chain(points).collect(),
            );
        }
        for (weight, text) in self.said(shown) {
            out = out.say(weight, text);
        }
        out = stream::told(out, self.plan, &self.answer);
        let safety = shown.iter().filter_map(Shown::safety).reduce(f64::min);
        out.number("safety", safety.unwrap_or(f64::NAN))
    }

    fn said(&self, shown: &[Shown]) -> Vec<(Weight, String)> {
        let mut out = Vec::new();
        if shown.is_empty() && self.answer.fed == 0 {
            out.push((
                Weight::Good,
                "Between these speeds the loads meet none of the motions computed that they \
                 can drive."
                    .to_owned(),
            ));
        }
        let least = shown
            .iter()
            .filter_map(|s| Some((s, s.safety()?)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((s, n)) = least {
            let weight = match n {
                n if n < 1.0 => Weight::Critical,
                n if n < ENOUGH => Weight::Warning,
                _ => Weight::Good,
            };
            let does = if n < 1.0 { "breaks in time" } else { "lasts" };
            out.push((
                weight,
                format!(
                    "Kept at {:.0} 1/min, where the loads that come {} times a turn meet a \
                     motion of {:.0} Hz, it {does}: safety {n:.2} against endless swinging.",
                    per_minute(s.met.speed),
                    s.met.order,
                    s.met.frequency
                ),
            ));
        }
        out.extend(stream::said(self.plan, &self.answer));
        out.push((Weight::Note, self.endures.note.clone()));
        if self.plan.deviations.is_some() {
            out.push((
                Weight::Note,
                format!(
                    "Stresses and pictures are those of the worst sector of the wheels \
                     computed. With one motion per sector none could swing more than {:.2} \
                     times as much as in the equal wheel.",
                    limit(self.plan.wheel.sectors)
                ),
            ));
        }
        if self.answer.left_out > 0 {
            out.push((
                Weight::Note,
                format!(
                    "{} more resonances swing less and are not listed.",
                    self.answer.left_out
                ),
            ));
        }
        if self.answer.remainder > GOOD {
            let left = self.answer.remainder;
            out.push((
                Weight::Warning,
                format!("The equations are met only to {left:.1e}: do not trust the numbers."),
            ));
        }
        out
    }

    /// `bodies`: the one body, when the analysis lists its bodies.
    pub(super) fn computed(self, job: &Job, meshed: &Meshed, bodies: &[ItemId]) -> Computed {
        let crossings = self.answer.crossings.iter();
        let mut shown: Vec<Shown> = crossings.map(|c| Shown::new(c, &self.endures)).collect();
        // The first is the worst: by the safety where it is known.
        let worse = |s: &Shown| s.safety().map_or(-most(&s.swinging), |n| n);
        shown.sort_by(|a, b| worse(a).total_cmp(&worse(b)));
        let standing = signed_means(&self.answer.standing);
        let still = vec![0.0; standing.len()];
        let line = self.endures.line;
        let mut steps = vec![Step {
            displacement: self.answer.displacement.clone(),
            forms: field(line.map_or_else(Vec::new, |l| used(l, &still, &standing))),
            von_mises: standing.iter().map(|s| s.abs()).collect(),
            stress: self.answer.standing.clone(),
            ..Step::default()
        }];
        steps.extend(shown.iter().map(Shown::step));
        let drawn = skin_of(&[meshed]);
        Computed {
            values: Values::Form(self.values(&shown)),
            elements: meshed.elements(),
            meshes: Vec::new(),
            parts: Parts {
                bodies: solved_bodies(bodies, &drawn.bodies),
                joints: Vec::new(),
                notes: vec!["one sector is shown".into()],
            },
            fields: Fields {
                skin: Arc::new(Skin {
                    nodes: drawn.nodes,
                    triangles: drawn.triangles,
                    parabolic: job.parabolic(),
                    faces: Vec::new(),
                }),
                steps,
            },
        }
    }
}
