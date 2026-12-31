// SPDX-License-Identifier: AGPL-3.0-or-later
//! How long it lasts, in words: the verdict with the weakest place, the
//! numbers, the tables and the pictures.

use super::over_time::OverTime;
use super::Asked;
use crate::analysis::creep_life::{BY_CREEP, BY_CYCLES, GROWN, RUNS, USED};
use crate::analysis::{FieldValues, FormCell, FormValues, Values, Weight, CREEP_LIFE, LONGEST};
use crate::analysis_fields::{Fields, Step};
use crate::engines::{Computed, Fed, Job, Outcome, Parts};
use kangal_analysis::fatigue::creep::{Interaction, Piece};
use std::collections::BTreeSet;

/// What the wanted runs do to a node.
#[derive(Clone, Copy)]
pub(super) struct Node {
    pub(super) creep: f64,
    pub(super) cycles: f64,
    pub(super) used: f64,
    pub(super) strain: f64,
    pub(super) outside: bool,
}

/// Where a body breaks first.
pub(super) struct Worst {
    pub(super) name: String,
    pub(super) node: usize,
    pub(super) of: Node,
    /// The largest creep strain of the body, wherever it is, and the runs
    /// until it is what it may be.
    pub(super) most_strain: f64,
    pub(super) runs_to_strain: f64,
    /// K.
    pub(super) reserve: f64,
    pub(super) pieces: Vec<Piece>,
}

/// All bodies, one after the other.
#[derive(Default)]
pub(super) struct Whole {
    pub(super) nodes: Vec<Node>,
    pub(super) worst: Vec<Worst>,
    /// The largest of the run.
    pub(super) stress: Vec<f64>,
    pub(super) temperature: Vec<f64>,
    pub(super) notes: Vec<String>,
    pub(super) sources: BTreeSet<String>,
    pub(super) lacks_rate: bool,
}

impl Whole {
    pub(super) fn say(&mut self, body: &str, notes: Vec<String>) {
        let own = notes.into_iter().map(|n| format!("{body}: {n}"));
        self.notes.extend(own);
    }
}

pub(super) struct Found<'a> {
    pub(super) job: &'a Job<'a>,
    pub(super) fed: &'a Fed<'a>,
    pub(super) asked: &'a Asked,
    pub(super) over_time: &'a OverTime<'a>,
    pub(super) whole: Whole,
}

/// A share of the life below which it does not matter where the tests end.
const SMALL: f64 = 1e-3;
/// Shares above this are shown as this.
const MOST_USED: f64 = 1e6;
/// An error of the stresses, %, from which it is said.
const ROUGH: f64 = 5.0;

fn share(v: f64) -> f64 {
    v.min(MOST_USED)
}

/// Hours or runs as they are read.
fn plain(v: f64) -> String {
    match v {
        v if v >= 1e6 => format!("{v:.1e}"),
        v if v >= 100.0 => format!("{v:.0}"),
        v => format!("{v:.3}"),
    }
}

/// A number, or a dash for one there is none of.
fn or_none(v: f64) -> FormCell {
    match v.is_finite() {
        true => FormCell::from(v),
        false => FormCell::from("-".to_owned()),
    }
}

impl Found<'_> {
    fn worst(&self) -> &Worst {
        let all = self.whole.worst.iter();
        let most = all.max_by(|a, b| a.of.used.total_cmp(&b.of.used));
        most.expect("a study has a body")
    }

    /// How much hotter all bodies may be, K: another one than the weakest
    /// can allow the least.
    fn reserve(&self) -> f64 {
        let all = self.whole.worst.iter().map(|w| w.reserve);
        all.fold(f64::INFINITY, f64::min)
    }

    /// Runs until rupture.
    fn runs(&self, used: f64) -> f64 {
        self.asked.wanted / used
    }

    fn values(&self) -> FormValues {
        let worst = self.worst();
        let hours = self.over_time.hours;
        let life = self.runs(worst.of.used);
        let strains = self.whole.worst.iter();
        let (strain, to_strain) = strains.fold((0.0f64, f64::INFINITY), |(most, runs), w| {
            (most.max(w.most_strain), runs.min(w.runs_to_strain))
        });
        let known = self.asked.strain > 0.0 && !self.whole.lacks_rate;
        let mut out = FormValues::of(&CREEP_LIFE)
            .number("used", share(worst.of.used))
            .number("life_runs", life)
            .number("life_hours", life * hours)
            .number("by_creep", share(worst.of.creep))
            .number("by_cycles", share(worst.of.cycles))
            .number("reserve", self.reserve())
            .table("pieces", self.pieces(worst))
            .table("bodies", self.bodies())
            .chart("used", vec![(worst.name.clone(), gathered(&worst.pieces))]);
        if known {
            out = out
                .number("strain", 100.0 * strain)
                .number("strain_hours", to_strain * hours);
        }
        let out = self.verdict(out, worst);
        let out = match known {
            true => self.growth(out, strain, to_strain),
            false => out,
        };
        self.doubts(out)
    }

    fn pieces(&self, worst: &Worst) -> Vec<Vec<FormCell>> {
        let all: f64 = worst.pieces.iter().map(|p| p.damage).sum();
        let row = |p: &Piece| {
            vec![
                FormCell::from(p.hours[0]),
                FormCell::from(p.hours[1]),
                FormCell::from(p.stress[0].max(p.stress[1])),
                FormCell::from(p.temperature[0].max(p.temperature[1])),
                or_none(100.0 * p.damage / all),
            ]
        };
        worst.pieces.iter().map(row).collect()
    }

    fn bodies(&self) -> Vec<Vec<FormCell>> {
        let row = |w: &Worst| {
            let strain = match self.asked.strain > 0.0 && w.runs_to_strain.is_finite() {
                true => 100.0 * w.most_strain,
                false => f64::NAN,
            };
            vec![
                FormCell::from(w.name.clone()),
                or_none(self.runs(w.of.used)),
                FormCell::from(share(w.of.used)),
                or_none(strain),
            ]
        };
        self.whole.worst.iter().map(row).collect()
    }

    fn verdict(&self, out: FormValues, worst: &Worst) -> FormValues {
        let at = self.fed.fields.skin.nodes[worst.node];
        let place = format!(
            "{} at ({:.1}, {:.1}, {:.1}) mm",
            worst.name, at.x, at.y, at.z
        );
        let (life, wanted) = (self.runs(worst.of.used), self.asked.wanted);
        let hours = |runs: f64| plain(runs * self.over_time.hours);
        let by = match (worst.of.creep, worst.of.cycles) {
            (_, 0.0) => "by creep",
            (creep, cycles) if creep > 3.0 * cycles => "mostly by creep",
            (creep, cycles) if cycles > 3.0 * creep => "mostly by the cycles",
            _ => "by creep and cycles together",
        };
        if worst.of.used <= 0.0 {
            return out.say(Weight::Good, "Neither creep nor cycles use its life.");
        }
        let lasts = format!(
            "{} runs, {} h, {by}. Weakest place: {place}.",
            plain(life),
            hours(life)
        );
        let out = if worst.of.used >= 1.0 {
            out.say(
                Weight::Critical,
                format!(
                    "It breaks before the {} runs, {} h, it has to stand: after {lasts}",
                    plain(wanted),
                    hours(wanted)
                ),
            )
        } else {
            out.say(
                Weight::Good,
                format!(
                    "It stands the {} runs, {} h, asked for and lasts {lasts}",
                    plain(wanted),
                    hours(wanted)
                ),
            )
        };
        let reserve = self.reserve();
        if worst.of.used < 1.0 && reserve.is_finite() {
            let weight = if reserve < 10.0 {
                Weight::Warning
            } else {
                Weight::Note
            };
            return out.say(
                weight,
                format!("It could be {reserve:.0} K hotter all the time and still stand them."),
            );
        }
        out
    }

    fn growth(&self, out: FormValues, strain: f64, to_strain: f64) -> FormValues {
        let most = 100.0 * self.asked.strain;
        let grown = 100.0 * strain;
        if strain > self.asked.strain {
            let after = plain(to_strain * self.over_time.hours);
            return out.say(
                Weight::Critical,
                format!("It creeps by {grown:.2} %, more than {most} %, which it reaches after {after} h."),
            );
        }
        out.say(
            Weight::Good,
            format!("It creeps by {grown:.2} % at most, less than {most} %."),
        )
    }

    fn doubts(&self, mut out: FormValues) -> FormValues {
        let mut say = |weight, text: String| out = std::mem::take(&mut out).say(weight, text);
        if self.whole.lacks_rate {
            say(
                Weight::Warning,
                "How far it creeps is not known: a material has no creep rate. The time to \
                 rupture does not need one."
                    .into(),
            );
        }
        let nodes = self.whole.nodes.iter();
        let outside = nodes.filter(|n| n.outside && n.creep > SMALL).count();
        if outside > 0 {
            say(
                Weight::Warning,
                format!(
                    "At {outside} nodes the stress or the temperature lies outside the tests of \
                     the material: the life there is a guess."
                ),
            );
        }
        if self.over_time.scales_yielding {
            say(
                Weight::Warning,
                "The stresses of a nonlinear case are taken to grow with the loads, which they \
                 do not once something has yielded."
                    .into(),
            );
        }
        let error = self.fed.solution.as_static().and_then(|v| v.error);
        if let Some(error) = error.filter(|e| *e > ROUGH) {
            say(
                Weight::Warning,
                format!(
                    "The stresses are {error:.0} % unsure; the life goes with a high power of \
                     them. A finer mesh tells more."
                ),
            );
        }
        if !self.asked.counts_cycles() {
            let text = "Cycles are not counted: only creep uses the life here.";
            say(Weight::Note, text.into());
        }
        say(Weight::Note, self.rule());
        out
    }

    /// The rules it was worked out by.
    fn rule(&self) -> String {
        let below = self.asked.settings.get("errors");
        let sources: Vec<&str> = self.whole.sources.iter().map(String::as_str).collect();
        let mut text = format!(
            "Rule: time to rupture by Larson and Miller, {below} standard errors below the mean \
             of the tests ({}); shares of it add up over the run (Robinson 1952). The stresses do \
             not relax, which is on the safe side.",
            sources.join("; ")
        );
        if self.asked.counts_cycles() {
            text += " Cycles by rainflow and Miner at the hottest temperature; both damages ";
            text += &match self.asked.together {
                Interaction::Sum => "add up to 1.".to_owned(),
                Interaction::Corner { fatigue, creep } => {
                    format!("go along two lines through {fatigue} of cycles and {creep} of creep.")
                }
            };
        }
        if self
            .asked
            .settings
            .chosen("together")
            .starts_with("corner_")
        {
            text += " The corner is that of ASME III, division 5, HBB-T, as papers print it; it goes with the design curves of that code, which this study does not use.";
        }
        text
    }

    pub(super) fn computed(self) -> Outcome {
        let values = Values::Form(self.values());
        let nodes = &self.whole.nodes;
        let of = |f: &dyn Fn(&Node) -> f64| -> Vec<f64> { nodes.iter().map(f).collect() };
        let mut forms = vec![
            FieldValues::plain(&USED, of(&|n| share(n.used))),
            FieldValues::plain(&RUNS, of(&|n| self.runs(n.used).min(LONGEST))),
            FieldValues::plain(&BY_CREEP, of(&|n| share(n.creep))),
        ];
        if self.asked.counts_cycles() {
            forms.push(FieldValues::plain(&BY_CYCLES, of(&|n| share(n.cycles))));
        }
        if self.asked.strain > 0.0 && !self.whole.lacks_rate {
            let grown = of(&|n| (100.0 * n.strain).min(MOST_USED));
            forms.push(FieldValues::plain(&GROWN, grown));
        }
        let from = self.job.a.study(self.fed.input.from);
        let mut notes = vec![format!(
            "from the stresses of {}",
            from.map_or("", |s| s.name.as_str())
        )];
        notes.extend(self.whole.notes);
        Ok(Computed {
            values,
            elements: self.fed.solution.elements,
            meshes: Vec::new(),
            parts: Parts {
                bodies: self.fed.solution.bodies.clone(),
                joints: Vec::new(),
                notes,
            },
            fields: Fields {
                skin: self.fed.fields.skin.clone(),
                steps: vec![Step {
                    von_mises: self.whole.stress,
                    temperature: self.whole.temperature,
                    forms,
                    ..Step::default()
                }],
            },
        })
    }
}

/// How the creep damage of one run comes together, %, over its hours.
fn gathered(pieces: &[Piece]) -> Vec<[f64; 2]> {
    let all: f64 = pieces.iter().map(|p| p.damage).sum();
    let mut out = vec![[0.0, 0.0]];
    let mut sum = 0.0;
    for p in pieces.iter().filter(|_| all > 0.0) {
        sum += p.damage;
        out.push([p.hours[1], 100.0 * sum / all]);
    }
    out
}
