// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the run means: the smallest gap and when, whether the sides rub, the
//! gap and the growth of both over time, and the picture of each moment.

use super::run::Moment;
use crate::analysis::{
    FieldValues, FormCell, FormValues, ItemId, Settings, Values, Weight, GAP, RUNNING_GAP,
};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{Computed, Job, Parts};
use kangal_analysis::gap::GapWatch;
use kangal_analysis::structure::StructureResult;
use std::sync::Arc;

/// An error of the stresses, %, from which it is said.
const ROUGH: f64 = 15.0;

/// The bodies at one moment.
pub(super) struct AtMoment {
    pub(super) moment: Moment,
    pub(super) state: StructureResult,
    /// At each place that looks at the other side, mm.
    pub(super) gaps: Vec<f64>,
}

impl AtMoment {
    /// The place where the gap is smallest, and it.
    fn tightest(&self) -> (usize, f64) {
        let all = self.gaps.iter().copied().enumerate();
        let least = all.min_by(|a, b| a.1.total_cmp(&b.1));
        least.unwrap_or((0, f64::NAN))
    }
}

pub(super) struct Found<'a> {
    pub(super) asked: &'a Settings,
    pub(super) watch: &'a GapWatch,
    /// By time; at least one.
    pub(super) all: Vec<AtMoment>,
    /// Do temperatures go in?
    pub(super) warmed: bool,
    pub(super) notes: Vec<String>,
}

/// The numbers of the run.
struct Summary {
    /// The moment with the smallest gap.
    step: usize,
    /// The place it is at.
    place: usize,
    smallest: f64,
    drawn: f64,
    last: f64,
}

fn most(all: impl Iterator<Item = f64>) -> f64 {
    all.fold(0.0, kangal_field::larger)
}

impl Found<'_> {
    fn summary(&self) -> Summary {
        let each = self.all.iter().map(AtMoment::tightest).enumerate();
        let least = each.min_by(|a, b| a.1 .1.total_cmp(&b.1 .1));
        let (step, (place, smallest)) = least.unwrap_or((0, (0, f64::NAN)));
        let drawn = self.watch.places().iter().map(|p| p.drawn);
        Summary {
            step,
            place,
            smallest,
            drawn: drawn.fold(f64::INFINITY, f64::min),
            last: self.all.last().map_or(f64::NAN, |a| a.tightest().1),
        }
    }

    /// How much the turning and the standing side close the gap at `place`, mm.
    fn closed_by(&self, a: &AtMoment, place: usize) -> [f64; 2] {
        let p = &self.watch.places()[place];
        let off = self.asked.get("off") * p.way.y.abs();
        let both = p.drawn - off - a.gaps[place];
        let own = self.watch.closes(place, &a.state.field.displacement);
        match p.turns {
            true => [own, both - own],
            false => [both - own, own],
        }
    }

    fn rows(&self, place: usize) -> Vec<Vec<FormCell>> {
        let row = |a: &AtMoment| {
            let [turning, standing] = self.closed_by(a, place);
            let all = [
                a.moment.time,
                a.moment.speed,
                a.tightest().1,
                turning,
                standing,
                a.state.field.max_von_mises.value,
            ];
            all.map(FormCell::from).to_vec()
        };
        self.all.iter().map(row).collect()
    }

    fn over_time(&self, of: impl Fn(&AtMoment) -> f64) -> Vec<[f64; 2]> {
        self.all.iter().map(|a| [a.moment.time, of(a)]).collect()
    }

    fn values(&self) -> FormValues {
        let s = self.summary();
        let growth = |side: usize| self.over_time(|a| self.closed_by(a, s.place)[side]);
        let fields = || self.all.iter().map(|a| &a.state.field);
        let mut out = FormValues::of(&RUNNING_GAP)
            .number("smallest", s.smallest)
            .number("smallest_at", self.all[s.step].moment.time)
            .number("drawn", s.drawn)
            .number("last", s.last)
            .number("closes", s.drawn - s.smallest)
            .number(
                "max_von_mises",
                most(fields().map(|f| f.max_von_mises.value)),
            )
            .number(
                "max_displacement",
                most(fields().map(|f| f.max_displacement.value)),
            )
            .table("moments", self.rows(s.place))
            .first_shown(s.step);
        if self.all.len() > 1 {
            // The first line is the gap: other studies can read it.
            let gap = self.over_time(|a| a.tightest().1);
            out = out
                .chart("gap", vec![("smallest gap".to_owned(), gap)])
                .chart(
                    "growth",
                    vec![
                        ("closed by the turning side".to_owned(), growth(0)),
                        ("closed by the standing side".to_owned(), growth(1)),
                    ],
                );
        }
        self.said(self.verdict(out, &s))
    }

    /// Do they rub?
    fn verdict(&self, out: FormValues, s: &Summary) -> FormValues {
        let time = self.all[s.step].moment.time;
        let node = self.watch.places()[s.place].node;
        let at = self.all[s.step].state.field.nodes[node];
        let place = format!("({:.1}, {:.1}, {:.1}) mm", at.x, at.y, at.z);
        let when = match self.all.len() {
            1 => String::new(),
            _ => format!(" at {time:.4} s"),
        };
        let wanted = self.asked.get("wanted");
        if s.smallest <= 0.0 {
            let rubs = self.all.iter().filter(|a| a.tightest().1 <= 0.0);
            let times: Vec<f64> = rubs.map(|a| a.moment.time).collect();
            let how_long = match times.as_slice() {
                [first, .., last] if first < last => {
                    format!(" They touch from {first:.4} s to {last:.4} s.")
                }
                _ => String::new(),
            };
            return out.say(
                Weight::Critical,
                format!(
                    "They rub: the sides would overlap by {:.4} mm{when}, at {place}.{how_long}",
                    -s.smallest
                ),
            );
        }
        let text = format!(
            "They do not rub. The smallest gap is {:.4} mm{when}, at {place}; {:.4} mm are drawn",
            s.smallest, s.drawn
        );
        match s.smallest < wanted {
            true => out.say(
                Weight::Warning,
                format!("{text}. That is less than the {wanted} mm wanted."),
            ),
            false => out.say(Weight::Good, format!("{text}.")),
        }
    }

    /// What is not in it.
    fn said(&self, mut out: FormValues) -> FormValues {
        if !self.warmed {
            out = out.say(
                Weight::Warning,
                "Nothing warms up in it: choose a study of heat of the same bodies, for warmth \
                 often closes a gap more than turning does.",
            );
        }
        let error = most(self.all.iter().filter_map(|a| a.state.field.error));
        if error > ROUGH {
            out = out.say(
                Weight::Note,
                format!(
                    "The stresses are up to {error:.0} % unsure; the gap, which follows from \
                     displacements, less so. A finer mesh tells."
                ),
            );
        }
        if self.asked.get("off") == 0.0 {
            out = out.say(
                Weight::Note,
                "The turning side is taken to run in the middle: play and bending of a shaft in \
                 its bearings come off the gap. Type them as how far it runs out.",
            );
        }
        out.say(
            Weight::Note,
            "Each moment is a state of its own with elastic bodies: vibrations, creep and what \
             happens once they rub are not in it.",
        )
    }

    pub(super) fn computed(self, job: &Job, bodies: &[ItemId]) -> Computed {
        let values = Values::Form(self.values());
        let places = self.watch.places();
        let mut skin = None;
        let mut ranges = Vec::new();
        let mut elements = 0;
        let mut steps = Vec::new();
        for a in self.all {
            let r = a.state.field;
            // Away from the gap there is none: those nodes show the widest.
            let widest = a.gaps.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let mut gap = vec![widest; r.nodes.len()];
            for (p, own) in places.iter().zip(&a.gaps) {
                gap[p.node] = *own;
            }
            steps.push(Step {
                at: a.moment.time,
                displacement: r.displacement,
                von_mises: r.von_mises,
                stress: r.stress,
                forms: vec![FieldValues::plain(&GAP, gap)],
                ..Step::default()
            });
            elements = r.elements;
            ranges = a.state.bodies;
            skin.get_or_insert((r.nodes, r.skin));
        }
        let (nodes, triangles) = skin.unwrap_or_default();
        Computed {
            values,
            elements,
            meshes: Vec::new(),
            parts: Parts {
                bodies: solved_bodies(bodies, &ranges),
                joints: Vec::new(),
                notes: self.notes,
            },
            fields: Fields {
                skin: Arc::new(Skin {
                    nodes,
                    triangles,
                    parabolic: job.parabolic(),
                    faces: Vec::new(),
                }),
                steps,
            },
        }
    }
}
