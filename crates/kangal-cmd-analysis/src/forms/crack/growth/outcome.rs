// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a crack without a mesh gave, as the numbers, tables and charts of
//! the study.

use super::super::words::{cycles, is_nothing, sentence, spread, wanted, NOTHING_PULLS};
use super::super::ROOT_OF_METRE;
use super::loads::Repeat;
use crate::analysis::{FormCell, FormValues, Line, Weight, CRACK_GROWTH};
use kangal_crack::growth::{End, History, Moment};
use kangal_crack::start::Start;
use kangal_crack::{Answer, Case, Crack, Critical, Doubt, Place, Shape};

/// Rows of the table and points of a line of the growth at most.
const ROWS: usize = 24;
const POINTS: usize = 96;
/// Points of the line of the diagram.
const DRAWN: usize = 60;
/// Repeats may let it grow by large steps only after this part of its life.
const COARSE: f64 = 0.9;
/// Less than this factor on the load is said with a warning.
const CLOSE: f64 = 1.5;

pub(super) struct Found<'a> {
    pub(super) case: &'a Case,
    pub(super) place: Option<&'a Place>,
    pub(super) answer: Answer,
    pub(super) history: Option<History>,
    /// What repeats in it.
    pub(super) repeat: Option<&'a Repeat>,
    /// Cycles; 0: none are wanted.
    pub(super) wanted: f64,
    /// Whether a crack starts there by itself, when that was asked.
    pub(super) start: Option<Start>,
}

fn shape(s: Shape) -> &'static str {
    match s {
        Shape::Surface => "at the face",
        Shape::Corner => "at the edge",
        Shape::Embedded => "inside",
        Shape::HoleCorner => "at the edge of the hole",
        Shape::HoleSurface => "in the hole",
        Shape::Through => "through the wall",
        Shape::Edge => "through, from the side",
        Shape::HoleThrough => "through, from the hole",
    }
}

fn size(c: &Crack) -> String {
    match c.shape.is_curved() {
        true => format!("{:.3} mm deep and {:.3} mm long", c.depth, c.length),
        false => format!("{:.3} mm long", c.length),
    }
}

/// Says at which load a crack starts where there is none.
fn say_a_start(out: FormValues, s: &Start) -> FormValues {
    let out = out.number("start_length", s.length);
    let load = s.load();
    if !load.is_finite() {
        return out.say(
            Weight::Good,
            "No crack starts here by itself: this load presses the place together.",
        );
    }
    let why = match s.by_energy > s.by_stress {
        true => "the stress is high enough before that, but there is too little energy for a crack",
        false => {
            "the mean stress over twice the length of the material is as large as the strength"
        }
    };
    let weight = match load {
        l if l <= 1.0 => Weight::Critical,
        l if l < CLOSE => Weight::Warning,
        _ => Weight::Good,
    };
    out.number("starts_at", load).say(
        weight,
        format!(
            "Without a crack, one starts here at {load:.2} times the load: {why} (over {:.3} mm).",
            2.0 * s.length
        ),
    )
}

impl Found<'_> {
    fn front(&self) -> Vec<Vec<FormCell>> {
        let row = |[angle, k]: &[f64; 2]| {
            [*angle, k / ROOT_OF_METRE, k / self.case.limit.toughness]
                .map(FormCell::from)
                .to_vec()
        };
        self.answer.front.iter().map(row).collect()
    }

    fn growth(history: &History) -> Vec<Vec<FormCell>> {
        let row = |m: &Moment| {
            let depth = match m.crack.shape.is_curved() {
                true => FormCell::from(m.crack.depth),
                false => FormCell::from("-".to_owned()),
            };
            vec![
                FormCell::from(m.repeats),
                FormCell::from(shape(m.crack.shape).to_owned()),
                depth,
                FormCell::from(m.crack.length),
                FormCell::from(m.deep / ROOT_OF_METRE),
                FormCell::from(m.face / ROOT_OF_METRE),
                FormCell::from(m.judged.safety),
            ]
        };
        spread(&history.moments, ROWS).map(row).collect()
    }

    fn sizes(history: &History) -> Vec<Line> {
        let curved = |m: &&Moment| m.crack.shape.is_curved();
        let all: Vec<&Moment> = spread(&history.moments, POINTS).collect();
        let deep = all.iter().copied().filter(curved);
        let deep: Vec<[f64; 2]> = deep.map(|m| [m.repeats, m.crack.depth]).collect();
        let long = all.iter().map(|m| [m.repeats, m.crack.length]).collect();
        let mut out = vec![("Length".to_owned(), long)];
        if !deep.is_empty() {
            out.push(("Depth".to_owned(), deep));
        }
        out
    }

    /// The line between safe and not, the crack as found and its way there.
    fn diagram(&self) -> Option<Vec<Line>> {
        let strength = self.case.limit.strength?;
        let end = strength.most_used();
        let at = |i: usize| {
            let l = end * i as f64 / (DRAWN - 1) as f64;
            [l, strength.line(l)]
        };
        let mut line: Vec<[f64; 2]> = (0..DRAWN).map(at).collect();
        line.push([end, 0.0]);
        let j = &self.answer.judged;
        let mut out = vec![
            ("Limit".to_owned(), line),
            (
                "Crack".to_owned(),
                vec![[j.strength_used, j.toughness_used]],
            ),
        ];
        if let Some(h) = self.history.as_ref().filter(|h| h.moments.len() > 1) {
            let way = spread(&h.moments, POINTS).map(|m| m.judged);
            let way = way.map(|j| [j.strength_used, j.toughness_used]);
            out.push(("While it grows".to_owned(), way.collect()));
        }
        Some(out)
    }

    pub(super) fn values(&self) -> FormValues {
        let a = &self.answer;
        let mut out = FormValues::of(&CRACK_GROWTH)
            .number("safety", a.judged.safety)
            .number("largest_k", a.most / ROOT_OF_METRE)
            .number("toughness_used", a.judged.toughness_used)
            .number("thickness", self.case.wall.thickness)
            .number("width", self.case.wall.width);
        if self.case.limit.strength.is_some() {
            out = out.number("strength_used", a.judged.strength_used);
        }
        if let Critical::Breaks(c) | Critical::Through(c) = &a.critical {
            out = out.number("critical_length", c.length);
            if c.shape.is_curved() {
                out = out.number("critical_depth", c.depth);
            }
        }
        out = self.say_whether_it_holds(out);
        if let Some(h) = &self.history {
            out = self.say_how_long(out, h);
            out = self.say_what_repeats(out, h);
            out = out
                .table("growth", Self::growth(h))
                .chart("size", Self::sizes(h));
            if let Some(n) = h.life() {
                out = out.number("life", n);
            }
            if let Some(n) = h.through {
                out = out.number("through", n);
            }
        }
        if let Some(lines) = self.diagram() {
            out = out.chart("diagram", lines);
        }
        if a.front.len() > 1 {
            let line = a.front.iter().map(|[angle, k]| [*angle, k / ROOT_OF_METRE]);
            let line = ("Stress intensity".to_owned(), line.collect());
            out = out.table("front", self.front()).chart("front", vec![line]);
        }
        if let Some(s) = &self.start {
            out = say_a_start(out, s);
        }
        self.say_how_sure(out)
    }

    fn say_whether_it_holds(&self, out: FormValues) -> FormValues {
        let a = &self.answer;
        let s = a.judged.safety;
        if a.most <= 0.0 && is_nothing(&self.case.stress) {
            return out.say(Weight::Warning, NOTHING_PULLS);
        }
        if a.most <= 0.0 {
            return out.say(
                Weight::Good,
                "The load presses this crack shut: nothing pulls at its front.",
            );
        }
        let how = match a.judged.collapses(&self.case.limit) {
            true => "what is left of the wall yields through",
            false => "the front breaks",
        };
        let out = if s <= 1.0 {
            out.say(
                Weight::Critical,
                format!("The part does not hold with this crack: at {s:.2} of the load {how}."),
            )
        } else {
            let weight = if s < CLOSE {
                Weight::Warning
            } else {
                Weight::Good
            };
            let text = format!("The part holds with this crack; at {s:.2} times the load {how}.");
            out.say(weight, text)
        };
        match &a.critical {
            Critical::Breaks(c) => out.say(
                Weight::Note,
                format!(
                    "A crack of the same proportions breaks it once it is {}.",
                    size(c)
                ),
            ),
            Critical::Through(_) => out.say(
                Weight::Note,
                "A crack of the same proportions goes through the wall before it breaks the part: \
                 what is inside would leak out first.",
            ),
            Critical::Never => out.say(
                Weight::Note,
                "No crack of these proportions that fits into the wall breaks it.",
            ),
            Critical::Passed => out,
        }
    }

    fn mixed(&self) -> Option<[f64; 2]> {
        self.repeat.and_then(|r| r.mixed)
    }

    /// What the numbers of the life count.
    fn counts(&self) -> String {
        match self.mixed() {
            None => "cycles".to_owned(),
            Some([whole, _]) => format!("repeats of {} cycles each", cycles(whole)),
        }
    }

    /// What has to be known of unlike loads.
    fn say_what_repeats(&self, mut out: FormValues, h: &History) -> FormValues {
        let (Some(repeat), Some([_, shut])) = (self.repeat, self.mixed()) else {
            return out;
        };
        let most = repeat.growing.blocks.iter().map(|b| b.most);
        let most = most.fold(0.0, kangal_field::larger);
        let safety = h.moments[0].judged.safety;
        let text = format!(
            "The largest load of a repeat is {most:.3} times that of the case; with it the safety \
             of the crack as found is {safety:.2}."
        );
        let weight = match safety <= 1.0 {
            true => Weight::Critical,
            false => Weight::Note,
        };
        out = out.say(weight, text);
        if let Some(slow) = &repeat.growing.slowing {
            let text = format!(
                "Large loads slow down the cycles after them here (exponent {}): that makes the \
                 life longer than without it, and holds only for an exponent tested with a like \
                 mix of loads. The zone that yields is that of a thin part: in a thick one it is \
                 smaller, and a rare large load slows for a shorter way than told here.",
                slow.exponent
            );
            out = out.say(Weight::Warning, text);
        }
        if shut > 0.0 {
            let text = format!(
                "{} cycles of each repeat press the crack shut all the time and are left out; \
                 beside a weld they may count.",
                cycles(shut)
            );
            out = out.say(Weight::Note, text);
        }
        let end = h.last().map_or(0.0, |m| m.repeats);
        if h.coarse.is_some_and(|n| n < COARSE * end) || end < 1.0 {
            let text = "A single repeat lets the crack grow by more than a hundredth of its size: \
                        in what order the loads come inside it is not seen, so take shorter repeats.";
            out = out.say(Weight::Warning, text);
        }
        out
    }

    fn say_how_long(&self, out: FormValues, h: &History) -> FormValues {
        match h.end {
            // What it is not pulled by has been said.
            End::Rests if is_nothing(&self.case.stress) => out,
            End::Rests => out.say(
                Weight::Good,
                "The cycles are too small to make this crack grow.",
            ),
            End::Breaks => {
                let life = h.life().unwrap_or(0.0);
                let mut text = format!("It breaks after {} {}", cycles(life), self.counts());
                if let Some(n) = h.through.filter(|n| *n < life) {
                    text += &format!(", and is through the wall after {}", cycles(n));
                }
                let weight = wanted(&mut text, life, self.wanted);
                out.say(weight, text + ".")
            }
            // Formulas know no turning.
            End::Lasts | End::TooLong | End::Turns => out.say(
                Weight::Note,
                format!(
                    "After {} {} it still grows slowly; it was not followed further.",
                    cycles(h.last().map_or(0.0, |m| m.repeats)),
                    self.counts()
                ),
            ),
        }
    }

    fn say_how_sure(&self, mut out: FormValues) -> FormValues {
        for d in &self.answer.doubts {
            let weight = match d {
                Doubt::BendingOnSafeSide | Doubt::NoStrength => Weight::Note,
                _ => Weight::Warning,
            };
            out = out.say(weight, sentence(&d.to_string()));
        }
        if let Some(p) = self.place {
            let at = p.spot.point;
            let text = format!(
                "Read at X {:.2}, Y {:.2}, Z {:.2} mm: the wall is {:.2} mm thick and {:.2} mm \
                 wide there, and the crack opens along ({:.2}, {:.2}, {:.2}).",
                at.x, at.y, at.z, p.thickness, p.width, p.opens.x, p.opens.y, p.opens.z
            );
            out = out.say(Weight::Note, text);
            if self.case.crack.shape == Shape::Edge {
                out = out.say(
                    Weight::Note,
                    "The largest stress along the way of the crack counts everywhere, on the safe side.",
                );
            }
        }
        out
    }
}
