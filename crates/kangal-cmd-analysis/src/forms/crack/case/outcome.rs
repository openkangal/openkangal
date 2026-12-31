// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a crack in the mesh gave, as the numbers, tables and charts of the
//! study.

use super::super::words::{cycles, is_nothing, sentence, spread, wanted, NOTHING_PULLS};
use super::super::ROOT_OF_METRE;
use super::tough::{Rising, Slowly};
use crate::analysis::{FormCell, FormValues, Line, Settings, Weight, CRACK_CASE};
use kangal_analysis::structure::crack::FrontLine;
use kangal_crack::front::{FrontPoint, APART};
use kangal_crack::growth::{End, Grown, GrownHistory};
use kangal_crack::{Doubt, Judged, Limit, Place};

/// Outlines drawn at most.
const DRAWN: usize = 7;
/// Less than this factor on the load is said with a warning.
const CLOSE: f64 = 1.5;
/// Radians: a crack that turns more than this does not stay in its plane.
const TURNS: f64 = 0.1;
/// With more than this part of K1 as K3 the front goes on in steps, for which
/// there is no rule.
const TEARS: f64 = 0.3;

pub(super) struct Found<'a> {
    pub(super) s: &'a Settings,
    pub(super) limit: Limit,
    pub(super) place: &'a Place,
    pub(super) poisson: f64,
    /// Of the crack as it was found, line by line.
    pub(super) front: &'a [FrontLine],
    pub(super) area: f64,
    /// At least the crack as it was found.
    pub(super) history: &'a GrownHistory,
    /// In metal that yields while the load rises.
    pub(super) rising: Option<&'a Rising>,
    /// In one that tears slowly.
    pub(super) slowly: Option<&'a Slowly>,
    /// The step of a crack that turns, mm, where a shorter one was asked for.
    pub(super) stretched: Option<f64>,
}

fn held(k: f64) -> f64 {
    k / ROOT_OF_METRE
}

impl Found<'_> {
    fn points(&self) -> impl Iterator<Item = &FrontPoint> {
        self.front.iter().flat_map(|l| &l.points)
    }

    /// The place that is pulled hardest.
    fn hardest(&self) -> Option<&FrontPoint> {
        let k = |p: &FrontPoint| p.as_one(self.poisson);
        self.points().max_by(|a, b| k(a).total_cmp(&k(b)))
    }

    fn judged(&self, k: f64) -> Judged {
        self.limit.judge(k, self.s.get("reference"))
    }

    fn largest(&self) -> f64 {
        self.history.steps[0].largest
    }

    pub(super) fn values(&self) -> FormValues {
        let judged = self.judged(self.largest());
        let mut out = FormValues::of(&CRACK_CASE)
            .number("largest_k", held(self.largest()))
            .number("area", self.area)
            .number("spread", self.apart());
        if self.is_strength_judged() {
            out = out.number("strength_used", judged.strength_used);
        }
        if self.rising.is_none() {
            out = out.number("toughness_used", judged.toughness_used);
        }
        if let Some(p) = self.hardest() {
            out = out
                .number("k1", held(p.k[0]))
                .number("k2", held(p.k[1]))
                .number("k3", held(p.k[2]))
                .number("energy", p.j)
                .number("turns", p.turns());
        }
        out = match (self.rising, self.slowly) {
            (Some(own), _) => own.tell(out, self.limit.toughness),
            (_, Some(own)) => own.tell(out, self.collapses_at(&judged)),
            _ => self.say_whether_it_holds(out.number("safety", judged.safety), &judged),
        };
        if self.s.is_on("repeats") {
            out = self.say_how_long(out);
            out = out
                .number("moved", self.last().moved)
                .table("growth", self.growth())
                .chart("size", self.moved());
            if let Some(n) = self.history.life() {
                out = out.number("life", n);
            }
        }
        out = out
            .table("front", self.front_rows())
            .chart("front", self.along_front());
        // A crack through the wall has two upright lines, which say nothing.
        if self.s.chosen("shape") != "through" {
            out = out.chart("shape", self.outlines());
        }
        self.say_how_sure(out)
    }

    fn last(&self) -> &Grown {
        let steps = &self.history.steps;
        &steps[steps.len() - 1]
    }

    fn is_strength_judged(&self) -> bool {
        let asked = self.rising.is_none() && self.s.get("reference") > 0.0;
        self.limit.strength.is_some() && asked
    }

    /// Times the load at which what is left of the wall yields through.
    fn collapses_at(&self, judged: &Judged) -> Option<f64> {
        let strength = self.limit.strength.filter(|_| self.is_strength_judged())?;
        Some(strength.most_used() / judged.strength_used)
    }

    /// The largest spread of the rings.
    fn apart(&self) -> f64 {
        self.points()
            .map(|p| p.spread)
            .fold(0.0, kangal_field::larger)
    }

    fn front_rows(&self) -> Vec<Vec<FormCell>> {
        let row = |p: &FrontPoint| {
            let [k1, k2, k3] = p.k.map(held);
            [p.way, k1, k2, k3, p.j, p.spread]
                .map(FormCell::from)
                .to_vec()
        };
        self.points().map(row).collect()
    }

    /// The three K over the way along the longest line of the front.
    fn along_front(&self) -> Vec<Line> {
        let points = self.front.first().map_or(&[][..], |l| &l.points[..]);
        let line = |(i, name): (usize, &str)| {
            let at = points.iter().map(|p| [p.way, held(p.k[i])]);
            (name.to_owned(), at.collect())
        };
        ["K1", "K2", "K3"]
            .into_iter()
            .enumerate()
            .map(line)
            .collect()
    }

    fn growth(&self) -> Vec<Vec<FormCell>> {
        let row = |g: &Grown| {
            let safety = self.judged(g.largest).safety;
            [g.repeats, g.moved, held(g.largest), safety]
                .map(FormCell::from)
                .to_vec()
        };
        self.history.steps.iter().map(row).collect()
    }

    fn moved(&self) -> Vec<Line> {
        let steps = self.history.steps.iter();
        let line = steps.map(|g| [g.repeats, g.moved]).collect();
        vec![("Growth".to_owned(), line)]
    }

    /// The front in the plane of the crack, as found and as it grows.
    fn outlines(&self) -> Vec<Line> {
        let mut out = Vec::new();
        for g in spread(&self.history.steps, DRAWN) {
            let name = match g.moved > 0.0 {
                true => format!("After {} cycles", cycles(g.repeats)),
                false => "As found".to_owned(),
            };
            // In the plane of the first outline; one that leaves it is seen
            // from there.
            let plane = &self.history.steps[0].contour;
            let at = |p: &FrontPoint| {
                let p = plane.flat(p.place);
                [p.x, p.y]
            };
            for piece in rising(&g.points.iter().map(at).collect::<Vec<_>>()) {
                out.push((name.clone(), piece));
            }
        }
        out
    }

    fn say_whether_it_holds(&self, out: FormValues, judged: &Judged) -> FormValues {
        if self.largest() <= 0.0 && is_nothing(&self.place.stress) {
            return out.say(Weight::Warning, NOTHING_PULLS);
        }
        if self.largest() <= 0.0 {
            return out.say(
                Weight::Good,
                "The load presses this crack shut: nothing pulls at its front.",
            );
        }
        let how = match self.is_strength_judged() && judged.collapses(&self.limit) {
            true => "what is left of the wall yields through",
            false => "the front breaks",
        };
        let s = judged.safety;
        if s <= 1.0 {
            return out.say(
                Weight::Critical,
                format!("The part does not hold with this crack: at {s:.2} of the load {how}."),
            );
        }
        let weight = match s < CLOSE {
            true => Weight::Warning,
            false => Weight::Good,
        };
        out.say(
            weight,
            format!("The part holds with this crack; at {s:.2} times the load {how}."),
        )
    }

    fn say_how_long(&self, out: FormValues) -> FormValues {
        let last = self.last();
        match self.history.end {
            End::Rests if self.largest() <= 0.0 && is_nothing(&self.place.stress) => out,
            End::Rests if self.history.steps.len() == 1 => out.say(
                Weight::Good,
                "The cycles are too small to make this crack grow.",
            ),
            End::Rests => out.say(
                Weight::Good,
                format!(
                    "It grows by {:.3} mm in {} cycles and then rests.",
                    last.moved,
                    cycles(last.repeats)
                ),
            ),
            // The first crack does not hold, which has been said.
            End::Breaks if self.history.steps.len() == 1 => out,
            End::Breaks => {
                let mut text = format!(
                    "It breaks after {} cycles, once it has grown by {:.3} mm",
                    cycles(last.repeats),
                    last.moved
                );
                let weight = wanted(&mut text, last.repeats, self.s.get("wanted"));
                out.say(weight, text + ".")
            }
            End::Turns => {
                let why = match self.s.is_on("turning") {
                    true => {
                        "it turns too sharply there for its front to be read well: take more \
                             elements"
                    }
                    false => {
                        "it does not stay in its plane from there on: let it turn in the \
                              settings of this case"
                    }
                };
                out.say(
                    Weight::Warning,
                    format!(
                        "It holds for at least {} cycles, in which it grows by {:.3} mm; it was \
                         not followed further, for {why}.",
                        cycles(last.repeats),
                        last.moved
                    ),
                )
            }
            End::Lasts | End::TooLong => {
                let enough = self.s.get("wanted");
                let weight = match enough > 0.0 && last.repeats >= enough {
                    true => Weight::Good,
                    false => Weight::Note,
                };
                out.say(
                    weight,
                    format!(
                        "It holds for at least {} cycles, in which it grows by {:.3} mm; it was \
                         not followed further: ask for more steps to see the end.",
                        cycles(last.repeats),
                        last.moved
                    ),
                )
            }
        }
    }

    fn say_how_sure(&self, mut out: FormValues) -> FormValues {
        if self.points().any(|p| p.k[0] < 0.0) {
            out = out.say(
                Weight::Warning,
                "Along a part of the front the faces of the crack are pressed together, and are \
                 taken to pass through each other there: what is pulled may carry less in truth.",
            );
        }
        if self.apart() > APART {
            out = out.say(Weight::Warning, sentence(&Doubt::RingsDiffer.to_string()));
        }
        // Yielding has one number for all modes, and no direction.
        let modes = self.hardest().filter(|_| self.rising.is_none());
        let follows = self.s.is_on("repeats") && self.s.is_on("turning");
        if let Some(p) = modes.filter(|p| p.turns().abs() > TURNS) {
            let turn = p.turns().abs().to_degrees();
            out = match follows {
                true => out.say(
                    Weight::Note,
                    format!(
                        "The crack turns by {turn:.0} degrees out of its plane at first; it goes \
                         on where the stress around its front pulls most."
                    ),
                ),
                false => out.say(
                    Weight::Warning,
                    format!(
                        "The crack wants to turn by {turn:.0} degrees out of its plane; here it \
                         stays in it."
                    ),
                ),
            };
        }
        if follows && modes.is_some_and(|p| p.k[2].abs() > TEARS * p.k[0].max(0.0)) {
            out = out.say(
                Weight::Warning,
                "The front is also sheared along itself (K3): it goes on in small steps then, for \
                 which there is no rule, so the shape told here is a guess.",
            );
        }
        if let Some(far) = self.stretched {
            out = out.say(
                Weight::Note,
                format!(
                    "Each step is {far:.3} mm, longer than asked for: the rings around the front \
                     have to lie beside the last step. More elements let it be shorter."
                ),
            );
        }
        if self.rising.is_none() && !self.is_strength_judged() {
            let text = match self.limit.strength {
                None => sentence(&Doubt::NoStrength.to_string()),
                Some(_) => "Yielding of the wall is not judged: give the reference stress of what \
                            is left of it, or look at the Crack Growth study."
                    .to_owned(),
            };
            out = out.say(Weight::Note, text);
        }
        let at = self.place.spot.point;
        out.say(
            Weight::Note,
            format!(
                "The crack is at X {:.2}, Y {:.2}, Z {:.2} mm. The stress at its front grows with \
                 every smaller element and says nothing by itself: go by the stress intensity.",
                at.x, at.y, at.z
            ),
        )
    }
}

/// The line through `points` in pieces that each run one way along x, by
/// rising x.
fn rising(points: &[[f64; 2]]) -> Vec<Vec<[f64; 2]>> {
    let mut out: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut up = None;
    for pair in points.windows(2) {
        let now = pair[1][0] >= pair[0][0];
        match (up == Some(now), out.last_mut()) {
            (true, Some(piece)) => piece.push(pair[1]),
            _ => out.push(pair.to_vec()),
        }
        up = Some(now);
    }
    for piece in &mut out {
        if piece[0][0] > piece[piece.len() - 1][0] {
            piece.reverse();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::rising;

    #[test]
    fn a_closed_outline_is_drawn_as_its_two_halves() {
        let round = [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0], [1.0, 0.0]];
        let halves = rising(&round);
        assert_eq!(halves.len(), 2);
        assert_eq!(halves[0], [[-1.0, 0.0], [0.0, 1.0], [1.0, 0.0]]);
        assert_eq!(halves[1], [[-1.0, 0.0], [0.0, -1.0], [1.0, 0.0]]);
    }
}
