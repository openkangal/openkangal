// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the speeds mean: the verdict with the weakest place, the numbers, the
//! table of the bodies and the picture.

use super::{Judged, Places, Spin};
use crate::analysis::burst::{YIELD_SPEED, YIELD_USED};
use crate::analysis::{FieldValues, FormCell, FormValues, Line, Values, Weight, BURST};
use crate::analysis_fields::{Fields, Step};
use crate::engines::{Computed, Fed, Job, Outcome, Parts};
use kangal_rotor::burst::Set;

pub(super) struct Found<'a> {
    pub(super) job: &'a Job<'a>,
    pub(super) fed: &'a Fed<'a>,
    pub(super) spin: Spin,
    /// The speed asked for over the one it turns with.
    pub(super) over: f64,
    pub(super) metals: bool,
    pub(super) stays: Option<&'a [[f64; 6]]>,
    pub(super) bodies: Vec<Judged>,
    pub(super) set: Set,
    /// The speed at which the bore yields.
    pub(super) bore: f64,
    pub(super) places: Places,
}

/// Points of a line of the diagram.
const POINTS: u32 = 40;
/// An error of the stresses, %, from which it is said.
const ROUGH: f64 = 10.0;

fn or_none(v: f64) -> FormCell {
    match v.is_finite() && v > 0.0 {
        true => FormCell::from(v),
        false => FormCell::from("-".to_owned()),
    }
}

impl Found<'_> {
    /// The node that yields first.
    fn first(&self) -> usize {
        let all = self.places.yield_speed.iter().enumerate();
        all.min_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |(i, _)| i)
    }

    fn yields(&self) -> f64 {
        self.bodies
            .iter()
            .map(|b| b.yields)
            .fold(f64::INFINITY, f64::min)
    }

    fn rows(&self) -> Vec<Vec<FormCell>> {
        let row = |(i, b): (usize, &Judged)| {
            vec![
                FormCell::from(b.name.clone()),
                FormCell::from(b.turning.section.ring),
                or_none(b.turning.mean_hoop(self.spin.speed)),
                FormCell::from(b.turning.tensile),
                or_none(self.set.burst_alone(i)),
                or_none(b.yields),
            ]
        };
        self.bodies.iter().enumerate().map(row).collect()
    }

    /// Mean hoop stress, what it may be, and the stress where it yields first.
    fn lines(&self, burst: f64) -> Vec<Line> {
        let end = 1.1 * burst.max(self.over * self.spin.speed);
        let line = |of: &dyn Fn(f64) -> f64| -> Vec<[f64; 2]> {
            let at = |i: u32| end * f64::from(i) / f64::from(POINTS);
            (0..=POINTS).map(|i| [at(i), of(at(i))]).collect()
        };
        let bears = self.set.mean_hoop(burst);
        let n = self.first();
        let still = self.stays.map_or([0.0; 6], |s| s[n]);
        let turning: [f64; 6] = std::array::from_fn(|k| self.places.stress[n][k] - still[k]);
        let local = |speed: f64| {
            let times = (speed / self.spin.speed).powi(2);
            let all = std::array::from_fn(|k| still[k] + times * turning[k]);
            kangal_post::von_mises(&all)
        };
        let mut elastic = line(&local);
        // Beyond, it yields and this line no longer holds.
        elastic.retain(|p| p[0] <= self.yields());
        let mut out = vec![
            (
                "mean hoop stress".to_owned(),
                line(&|v| self.set.mean_hoop(v)),
            ),
            ("what it may be".to_owned(), line(&|_| bears)),
        ];
        if elastic.len() > 1 {
            out.push(("von Mises where it yields first".to_owned(), elastic));
        }
        out
    }

    fn values(&self) -> FormValues {
        let (speed, burst, yields) = (self.spin.speed, self.set.burst_speed(), self.yields());
        let out = FormValues::of(&BURST)
            .number("running", speed)
            .number("burst_speed", burst)
            .number("burst_times", burst / speed)
            .number("yield_speed", yields)
            .number("yield_times", yields / speed)
            .number("bore_speed", self.bore)
            .number("mean_hoop", self.set.mean_hoop(speed))
            .number(
                "section",
                self.bodies.iter().map(|b| b.turning.section.ring).sum(),
            )
            .table("bodies", self.rows())
            .chart("stress", self.lines(burst));
        self.verdict(out, burst, yields)
    }

    fn verdict(&self, out: FormValues, burst: f64, yields: f64) -> FormValues {
        let speed = self.spin.speed;
        let wanted = self.over * speed;
        let place = self.fed.fields.skin.nodes[self.first()];
        let body = self
            .bodies
            .iter()
            .min_by(|a, b| a.yields.total_cmp(&b.yields));
        let weakest = format!(
            "{} at ({:.1}, {:.1}, {:.1}) mm",
            body.map_or("", |b| b.name.as_str()),
            place.x,
            place.y,
            place.z
        );
        let times = burst / speed;
        let out = if burst < wanted {
            out.say(
                Weight::Critical,
                format!(
                    "It may burst at {burst:.0} 1/min, {times:.2} times its speed: less than the \
                     {wanted:.0} 1/min it has to stand. Weakest place: {weakest}."
                ),
            )
        } else {
            out.say(
                Weight::Good,
                format!(
                    "It bursts at about {burst:.0} 1/min, {times:.2} times its speed, and has to \
                     stand {wanted:.0} 1/min. Weakest place: {weakest}."
                ),
            )
        };
        let out = if yields < speed {
            out.say(
                Weight::Warning,
                format!("It yields there from {yields:.0} 1/min on, below its speed."),
            )
        } else if yields < wanted {
            out.say(
                Weight::Warning,
                format!(
                    "It yields there from {yields:.0} 1/min on: after a run at {wanted:.0} 1/min \
                     its size has changed."
                ),
            )
        } else if yields.is_finite() {
            let text = format!("Nothing yields below {yields:.0} 1/min.");
            out.say(Weight::Good, text)
        } else {
            out
        };
        self.doubts(out, wanted)
    }

    /// What the rule leaves out.
    fn doubts(&self, mut out: FormValues, wanted: f64) -> FormValues {
        let mut say = |weight, text: String| out = std::mem::take(&mut out).say(weight, text);
        if self.bodies.len() > 1 {
            let alone = (0..self.bodies.len()).filter(|i| self.set.burst_alone(*i) < wanted);
            let names: Vec<&str> = alone.map(|i| self.bodies[i].name.as_str()).collect();
            if !names.is_empty() {
                say(
                    Weight::Warning,
                    format!(
                        "Without the others {} would not stand it: what joins them has to hold up \
                         to the burst speed.",
                        names.join(", ")
                    ),
                );
            }
        }
        if !self.spin.others.is_empty() {
            say(
                Weight::Warning,
                format!(
                    "{} of the turning case is taken to grow with the square of the speed: put \
                     what does not into a case of its own and choose that as what stays.",
                    self.spin.others.join(", ")
                ),
            );
        }
        if !self.metals {
            say(
                Weight::Warning,
                "The rule was measured on metals; a body of another material can burst earlier."
                    .into(),
            );
        }
        let error = self.fed.solution.as_static().and_then(|v| v.error);
        if let Some(error) = error.filter(|e| *e > ROUGH) {
            say(
                Weight::Warning,
                format!(
                    "The stresses of the turning case are {error:.0} % unsure, and so is where it \
                     yields. The burst speed does not depend on them."
                ),
            );
        }
        say(
            Weight::Note,
            format!(
                "Rule: it bursts when the mean hoop stress over its section reaches {:.2} of the \
                 tensile strength (Robinson 1944). Sound metal discs that were burst reached 0.76 \
                 to 1.0 (NACA TN 1667). An estimate: a burst test decides.",
                self.set.factor
            ),
        );
        out
    }

    pub(super) fn computed(self) -> Outcome {
        let values = Values::Form(self.values());
        let Places {
            yield_speed,
            used,
            stress,
        } = self.places;
        let step = Step {
            von_mises: stress.iter().map(kangal_post::von_mises).collect(),
            stress,
            forms: vec![
                FieldValues::plain(&YIELD_SPEED, yield_speed),
                FieldValues::plain(&YIELD_USED, used),
            ],
            ..Step::default()
        };
        Ok(Computed {
            values,
            elements: self.fed.solution.elements,
            meshes: Vec::new(),
            parts: Parts {
                bodies: self.fed.solution.bodies.clone(),
                joints: Vec::new(),
                notes: vec![format!(
                    "from the stresses of {}",
                    self.job
                        .a
                        .study(self.fed.input.from)
                        .map_or("", |s| s.name.as_str())
                )],
            },
            fields: Fields {
                skin: self.fed.fields.skin.clone(),
                steps: vec![step],
            },
        })
    }
}
