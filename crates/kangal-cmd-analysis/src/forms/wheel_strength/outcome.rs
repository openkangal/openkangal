// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the loaded wheel gave, as the numbers, tables and pictures of the
//! study.

use crate::analysis::{FormCell, FormValues, ItemId, Values, Weight, WHEEL_STRENGTH};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{Computed, Job, Parts};
use glam::DVec3;
use kangal_analysis::structure::{skin_of, WheelBuckled, WheelBuckles, WheelLoaded, WheelState};
use kangal_analysis::Meshed;
use std::sync::Arc;

/// More than this part left of the equations is reported.
const GOOD: f64 = 1e-4;
/// More than this part of the turning of the pressed faces left out is told.
const OPEN: f64 = 1e-3;
/// Stresses that differ by less than this part are the same.
const SAME: f64 = 1e-9;

/// Of a pressed face whose rim can move the turning is left out as a whole.
fn kept(out: FormValues, b: &WheelBuckles) -> FormValues {
    let said = format!(
        "A face under pressure has a free rim: {:.1} % of what its turning does has no balance. So \
         the pressure was taken to keep its direction where that is on the safe side, or where the \
         other way finds shapes that are none.",
        100.0 * b.one_sided
    );
    out.say(Weight::Warning, said)
}

/// What was computed.
pub(super) enum Answer {
    /// All sectors do the same; with the factors of buckling.
    Alike(WheelState, Option<WheelBuckles>),
    Unlike(WheelLoaded),
}

impl Answer {
    /// Von Mises and the stress at the nodes of every sector that was kept.
    pub(super) fn stresses(&self) -> Vec<(&[f64], &[[f64; 6]])> {
        match self {
            Answer::Alike(s, _) => vec![(&s.von_mises, &s.stress)],
            Answer::Unlike(w) => (w.shown.iter())
                .map(|s| (&s.von_mises[..], &s.stress[..]))
                .collect(),
        }
    }
}

pub(super) struct Found {
    pub(super) sectors: usize,
    /// Does it turn?
    pub(super) turns: bool,
    /// The numbers of waves buckling was looked for with.
    pub(super) waves: Vec<usize>,
    pub(super) answer: Answer,
    /// Against yielding, with the strength at the temperature of the place.
    pub(super) safety: Option<f64>,
    /// Materials that do not say when they yield.
    pub(super) without_strength: Vec<String>,
}

fn none() -> FormCell {
    "-".to_owned().into()
}

fn longest(v: &[DVec3]) -> f64 {
    v.iter().map(|d| d.length()).fold(0.0, kangal_field::larger)
}

fn text(t: &str) -> FormCell {
    t.to_owned().into()
}

impl Found {
    /// A row for each step of the pictures.
    fn rows(&self) -> Vec<Vec<FormCell>> {
        match &self.answer {
            Answer::Alike(state, buckles) => {
                let most = state.von_mises.iter().copied();
                let most = most.fold(0.0, kangal_field::larger);
                let moved = longest(&state.displacement);
                let first = vec![
                    text("under load"),
                    text("all"),
                    most.into(),
                    moved.into(),
                    none(),
                    none(),
                ];
                let way = |m: &WheelBuckled| {
                    vec![
                        text("buckles"),
                        text("all"),
                        none(),
                        none(),
                        (m.waves as f64).into(),
                        m.factor.into(),
                    ]
                };
                let ways = buckles.iter().flat_map(|b| &b.found).map(way);
                std::iter::once(first).chain(ways).collect()
            }
            Answer::Unlike(w) => {
                let row = |s: &kangal_analysis::structure::SectorAnswer| {
                    let [stress, moved] = w.largest[s.sector];
                    vec![
                        text("under load"),
                        ((s.sector + 1) as f64).into(),
                        stress.into(),
                        moved.into(),
                        none(),
                        none(),
                    ]
                };
                w.shown.iter().map(row).collect()
            }
        }
    }

    fn values(&self) -> FormValues {
        let mut out = FormValues::of(&WHEEL_STRENGTH).table("shown", self.rows());
        let mut left = 0.0f64;
        match &self.answer {
            Answer::Alike(state, buckles) => {
                let most = state.von_mises.iter().copied();
                let most = most.fold(0.0, kangal_field::larger);
                out = out
                    .number("max_von_mises", most)
                    .number("max_displacement", longest(&state.displacement));
                left = kangal_field::larger(left, state.remainder);
                if let Some(b) = buckles {
                    out = self.of_buckling(out, b, most);
                    let all = b.found.iter().map(|m| m.remainder);
                    left = all.fold(left, kangal_field::larger);
                }
            }
            Answer::Unlike(w) => {
                // Two sectors share the places on the cut between them: where the highest
                // stress is there, both have it but for rounding, and the first is named.
                let most = w.largest.iter().map(|l| l[0]);
                let most = most.fold(0.0, kangal_field::larger);
                let mut all = (0usize..).zip(&w.largest);
                let worst = all.find(|(_, l)| l[0] >= most * (1.0 - SAME));
                let [mut stress, mut moved] = [0.0f64; 2];
                for l in &w.largest {
                    stress = kangal_field::larger(stress, l[0]);
                    moved = kangal_field::larger(moved, l[1]);
                }
                let line = (1u32..).zip(&w.largest);
                let line = line.map(|(j, l)| [f64::from(j), l[0]]).collect();
                out = out
                    .number("max_von_mises", stress)
                    .number("max_displacement", moved)
                    .number("worst_sector", worst.map_or(f64::NAN, |w| (w.0 + 1) as f64))
                    .chart("around", vec![("Largest von Mises".to_owned(), line)])
                    .first_shown(worst.map_or(0, |worst| {
                        let own = w.shown.iter().position(|s| s.sector == worst.0);
                        own.unwrap_or(0)
                    }));
                left = kangal_field::larger(left, w.remainder);
                if w.shown.len() < w.largest.len() {
                    let said = format!(
                        "The pictures show the {} sectors with the highest stress of {}; the \
                         curve has them all.",
                        w.shown.len(),
                        w.largest.len()
                    );
                    out = out.say(Weight::Note, said);
                }
            }
        }
        if let Some(safety) = self.safety {
            out = out.number("safety", safety);
        }
        if !self.without_strength.is_empty() {
            let said = format!(
                "Whether it yields is not judged for {}: no yield strength.",
                self.without_strength.join(", ")
            );
            out = out.say(Weight::Warning, said);
        }
        if !(left <= GOOD) {
            let said =
                format!("The equations are met only to {left:.1e}: do not trust the numbers.");
            out = out.say(Weight::Warning, said);
        }
        out
    }

    /// `stress`: the largest von Mises stress under the loads.
    fn of_buckling(&self, mut out: FormValues, b: &WheelBuckles, stress: f64) -> FormValues {
        let lowest = |h: usize| {
            let own = b.found.iter().filter(|m| m.waves == h).map(|m| m.factor);
            own.reduce(f64::min).map(|f| [h as f64, f])
        };
        let line = self.waves.iter().filter_map(|h| lowest(*h)).collect();
        out = out.chart("factors", vec![("Lowest factor".to_owned(), line)]);
        let Some(first) = b.found.first() else {
            let said = "These loads do not make the wheel buckle, however large they are.";
            let out = out.say_good("the stress of the wheel", stress, said);
            return if b.keeps { kept(out, b) } else { out };
        };
        out = out
            .number("factor", first.factor)
            .number("factor_waves", first.waves as f64);
        // Factors are listed up to a strain of 100 %; a metal is long gone there.
        let yields = self.safety.filter(|s| *s < first.factor);
        let (weight, said) = match (first.factor < 1.0, yields) {
            (false, Some(yields)) => (
                Weight::Note,
                format!(
                    "It yields at {yields:.3} times the loads. As long as it is elastic it does \
                     not buckle: the factor of {:.3} is beyond that.",
                    first.factor
                ),
            ),
            (true, _) => (
                Weight::Critical,
                format!(
                    "It buckles at {:.3} times the loads, before they are reached.",
                    first.factor
                ),
            ),
            (false, None) => (
                Weight::Note,
                format!(
                    "It buckles at {:.3} times the loads with {} waves around it. Real thin walls \
                     give way at a part of that, because they are never quite true.",
                    first.factor, first.waves
                ),
            ),
        };
        out = out.say(weight, said);
        if self.waves.last() == Some(&first.waves) && 2 * (first.waves + 1) <= self.sectors {
            let said =
                "The lowest factor is that of the most waves looked at: ask for more waves, \
                        there may be a lower one.";
            out = out.say(Weight::Warning, said.to_owned());
        }
        if self.turns {
            let said =
                "The factor counts for all loads together, the pull of the turning too: twice \
                        the factor is 1.41 times the speed.";
            out = out.say(Weight::Note, said.to_owned());
        }
        if b.keeps {
            out = kept(out, b);
        } else if b.one_sided > OPEN {
            let said = format!(
                "A face under pressure has a free rim: {:.1} % of what its turning does has no \
                 balance and was left out.",
                100.0 * b.one_sided
            );
            out = out.say(Weight::Warning, said);
        }
        if !b.complete {
            let said = "Not all of the factors asked for were found.";
            out = out.say(Weight::Note, said.to_owned());
        }
        out
    }

    /// `bodies`: the one body, when the analysis lists its bodies.
    pub(super) fn computed(self, job: &Job, meshed: &Meshed, bodies: &[ItemId]) -> Computed {
        let values = Values::Form(self.values());
        let drawn = skin_of(&[meshed]);
        let steps: Vec<Step> = match self.answer {
            Answer::Alike(s, buckles) => {
                let state = Step {
                    displacement: s.displacement,
                    von_mises: s.von_mises,
                    stress: s.stress,
                    ..Step::default()
                };
                // Of the two moments of a wave the one that moves more.
                let shape = |m: WheelBuckled| {
                    let [now, later] = m.shape;
                    let more = match longest(&now) >= longest(&later) {
                        true => now,
                        false => later,
                    };
                    (m.factor, more)
                };
                let ways = buckles.map_or_else(Vec::new, |b| b.found);
                let ways = Fields::shapes(ways.into_iter().map(shape));
                std::iter::once(state).chain(ways).collect()
            }
            Answer::Unlike(w) => (w.shown.into_iter())
                .map(|s| Step {
                    at: (s.sector + 1) as f64,
                    displacement: s.displacement,
                    von_mises: s.von_mises,
                    stress: s.stress,
                    ..Step::default()
                })
                .collect(),
        };
        Computed {
            values,
            elements: meshed.elements(),
            meshes: Vec::new(),
            parts: Parts {
                bodies: solved_bodies(bodies, &drawn.bodies),
                joints: Vec::new(),
                notes: vec!["one sector is shown, where it was drawn".into()],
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
