// SPDX-License-Identifier: AGPL-3.0-or-later
//! The wires of the map: strong ones for results, thin ones for what studies
//! are computed on, from the source cards. Each output is one trunk with a branch
//! for each study; the ways are those of all canvases
//! (docs/design/canvas-wires.md).

use super::layout::{row_at, source_key};
use super::names::Names;
use super::source;
use super::{Chosen, Key};
use crate::app::node_canvas::{
    is_near_line, paint_arrow, paint_split, paint_way_back, paint_wire, BoxId, Camera, End, Net,
    WireShape, Wiring,
};
use eframe::egui::{pos2, Color32, Painter, Pos2, Rect, Stroke};
use kangal_core::analysis::{Base, ItemId, Shared};
use kangal_core::study_map::{MapEdit, Step, StudyMap};
use std::collections::BTreeMap;

const RESULT: Color32 = Color32::from_rgb(235, 140, 50);
const WAITING: Color32 = Color32::from_rgb(150, 150, 150);
/// A click this near a wire takes it, in pixels.
const REACH: f32 = 6.0;

/// Where wires begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Output {
    /// A row of a source card.
    Source(BoxId, Base),
    /// The results of a study.
    Result(ItemId),
}

/// What a wire carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Carried {
    Base(Shared),
    /// A result, by its name in files.
    Result(&'static str),
}

/// What the lines are drawn with.
pub(super) struct Ink {
    pub weak: Color32,
    /// Lines that carry a result, and those that will.
    pub result: Color32,
    pub waiting: Color32,
    /// Behind words, so that no line goes through them.
    pub ground: Color32,
}

impl Ink {
    pub fn of(visuals: &eframe::egui::Visuals) -> Ink {
        Ink {
            weak: visuals.weak_text_color(),
            // Their names are written in the colour of the lines.
            result: crate::ink::text(RESULT, visuals),
            waiting: crate::ink::text(WAITING, visuals),
            ground: visuals.extreme_bg_color,
        }
    }
}

/// The map as it stands, in its own units.
pub(super) struct Placed<'a> {
    pub map: &'a StudyMap,
    pub boxes: &'a BTreeMap<BoxId, Rect>,
}

impl Placed<'_> {
    /// The dot at `step` of study `id`.
    fn end(&self, id: ItemId, step: Step, right: bool) -> Option<End> {
        let card = self.map.cards.iter().find(|c| c.id == id)?;
        let rect = self.boxes.get(&id)?;
        let x = if right { rect.right() } else { rect.left() };
        let at = pos2(x, rect.top() + row_at(card, step)?);
        Some(End { on: id, at })
    }
}

/// One branch: what goes from an output to a study.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    pub output: Output,
    pub to: ItemId,
    pub what: Carried,
    pub name: &'static str,
    ready: bool,
    /// Which input of its net.
    number: usize,
}

impl Line {
    pub fn chosen(&self) -> Chosen {
        Chosen::Wire {
            from: self.output,
            to: self.to,
            what: self.what,
        }
    }

    /// Cutting it leaves the other branches.
    pub fn edit(&self) -> Option<MapEdit> {
        cut(self.output, self.to, self.what)
    }

    fn is_result(&self) -> bool {
        matches!(self.what, Carried::Result(_))
    }
}

/// The edit that cuts the wire from `output` to study `to`.
pub(super) fn cut(output: Output, to: ItemId, what: Carried) -> Option<MapEdit> {
    match (output, what) {
        (_, Carried::Base(what)) => Some(MapEdit::Disconnect(vec![(what, to)])),
        (Output::Result(from), Carried::Result(what)) => Some(MapEdit::Part { from, to, what }),
        (Output::Source(..), Carried::Result(_)) => None,
    }
}

/// All branches, and their ways.
#[derive(Default)]
pub(super) struct Wires {
    wiring: Wiring<Output>,
    lines: Vec<Line>,
    /// What they were read from, and where the boxes stood then.
    read: Option<(Key, BTreeMap<BoxId, Rect>)>,
}

/// The nets while they are gathered.
#[derive(Default)]
struct Nets(BTreeMap<Output, Net>);

impl Nets {
    /// Leads `output` to `to`; which input of its net that is. Two results
    /// of one study in another are one line.
    fn lead(&mut self, output: Output, from: End, to: End) -> usize {
        let new = || Net {
            from,
            to: Vec::new(),
        };
        let all = &mut self.0.entry(output).or_insert_with(new).to;
        let there = all.iter().position(|e| *e == to);
        there.unwrap_or_else(|| {
            all.push(to);
            all.len() - 1
        })
    }
}

impl Wires {
    /// Reads the wires of the map, which was read at `key`, and finds their
    /// ways; `false`: all is as it was, and nothing was done.
    pub fn update(&mut self, placed: &Placed, key: &Key) -> bool {
        let is_same =
            |read: &(Key, BTreeMap<BoxId, Rect>)| read.0 == *key && read.1 == *placed.boxes;
        if self.read.as_ref().is_some_and(is_same) && !self.is_rough() {
            return false;
        }
        let mut nets = Nets::default();
        self.lines.clear();
        self.sources(placed, &mut nets);
        self.results(placed, &mut nets);
        let boxes = placed.boxes.iter().map(|(id, r)| (*id, *r)).collect();
        self.wiring.update(boxes, nets.0.into_iter().collect());
        self.read = Some((key.clone(), placed.boxes.clone()));
        true
    }

    /// Is there a wire to be looked for again in the next frame?
    pub fn is_rough(&self) -> bool {
        self.wiring.is_rough()
    }

    fn sources(&mut self, placed: &Placed, nets: &mut Nets) {
        for card in &placed.map.sources {
            let on = source_key(card);
            let Some(rect) = placed.boxes.get(&on) else {
                continue;
            };
            for (n, row) in card.rows.iter().enumerate() {
                let at = pos2(rect.right(), rect.top() + source::row_at(n));
                let output = Output::Source(on, row.base);
                for &to in &row.studies {
                    let Some(end) = placed.end(to, row.step, false) else {
                        continue;
                    };
                    self.lines.push(Line {
                        output,
                        to,
                        what: Carried::Base(row.base.what()),
                        name: row.name,
                        ready: true,
                        number: nets.lead(output, End { on, at }, end),
                    });
                }
            }
        }
    }

    fn results(&mut self, placed: &Placed, nets: &mut Nets) {
        for wire in &placed.map.wires {
            let from = placed.end(wire.from, Step::Results, true);
            let to = placed.end(wire.to, Step::Inputs, false);
            let Some((from, to)) = from.zip(to) else {
                continue;
            };
            let output = Output::Result(wire.from);
            self.lines.push(Line {
                output,
                to: wire.to,
                what: Carried::Result(wire.what),
                name: wire.name,
                ready: wire.ready,
                number: nets.lead(output, from, to),
            });
        }
    }

    /// The way of `line` on screen.
    fn points(&self, line: &Line, cam: &Camera) -> Vec<Pos2> {
        let own = self.wiring.line(&line.output, line.number).iter();
        own.map(|p| cam.to_screen(*p)).collect()
    }

    /// The branches under `p`, results first; several on a trunk.
    pub fn at(&self, p: Pos2, cam: &Camera) -> Vec<&Line> {
        let is_near = |l: &&Line| is_near_line(&self.points(l, cam), p, REACH);
        let mut near: Vec<&Line> = self.lines.iter().filter(is_near).collect();
        near.sort_by_key(|l| !l.is_result());
        near
    }

    /// The line that leads to study `to`, on screen.
    #[cfg(test)]
    pub fn line_to(&self, to: ItemId, what: Carried, cam: &Camera) -> Option<Vec<Pos2>> {
        let line = self.lines.iter().find(|l| l.to == to && l.what == what)?;
        Some(self.points(line, cam))
    }

    pub fn paint(&self, painter: &Painter, cam: &Camera, chosen: Option<Chosen>, ink: &Ink) {
        let is_chosen = |l: &Line| chosen == Some(l.chosen());
        let mut order: Vec<&Line> = self.lines.iter().collect();
        // Results over the thin ones, the chosen one over all.
        order.sort_by_key(|l| (is_chosen(l), l.is_result()));
        let zoom = cam.zoom.max(0.6);
        for line in order {
            let points = self.points(line, cam);
            let about = chosen == Some(Chosen::Card(line.to));
            let (colour, width) = match (line.is_result(), is_chosen(line)) {
                (true, chosen) => {
                    let colour = if line.ready { ink.result } else { ink.waiting };
                    (colour, if chosen { 4.5 } else { 2.5 })
                }
                (false, true) => (ink.result, 2.5),
                (false, false) => (ink.weak, if about { 2.0 } else { 1.2 }),
            };
            let width = width * zoom;
            paint_wire(
                painter,
                &points,
                Stroke::new(width, colour),
                WireShape::Item,
            );
            let size = (5.0 + 1.5 * width) * zoom;
            paint_arrow(painter, &points, 0.0, size, colour);
            paint_way_back(painter, &points, size, colour);
        }
        for (output, at) in self.wiring.splits() {
            let is_result = matches!(output, Output::Result(_));
            let is_ready = (self.lines.iter()).any(|l| l.output == *output && l.ready);
            let (colour, width) = match (is_result, is_ready) {
                (true, true) => (ink.result, 2.5),
                (true, false) => (ink.waiting, 2.5),
                (false, _) => (ink.weak, 1.8),
            };
            paint_split(painter, cam.to_screen(at), width * zoom, colour);
        }
    }

    /// The names of results, painted over the `cards` on screen and where one is
    /// free, beside them.
    pub fn paint_names(&self, painter: &Painter, cam: &Camera, cards: &[Rect], ink: &Ink) {
        let mut names = Names::default();
        for line in self.lines.iter().filter(|l| l.is_result()) {
            let colour = if line.ready { ink.result } else { ink.waiting };
            names.add(&self.points(line, cam), line.name, colour);
        }
        names.paint(painter, cam.zoom, cards, ink.ground);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    #[test]
    fn a_map_that_stands_still_is_not_looked_through_again() {
        let map = StudyMap {
            cards: Vec::new(),
            sources: Vec::new(),
            wires: Vec::new(),
        };
        let key = |n| Key {
            document: "a".to_owned(),
            state: (n, 0),
            lang: kangal_core::i18n::Lang::En,
        };
        let boxes = |x| BTreeMap::from([(1, Rect::from_min_size(pos2(x, 0.0), vec2(9.0, 9.0)))]);
        let mut wires = Wires::default();
        let mut update = |x, n| {
            let (map, boxes) = (&map, &boxes(x));
            wires.update(&Placed { map, boxes }, &key(n))
        };
        assert!(update(0.0, 1));
        assert!(!update(0.0, 1), "nothing changed");
        assert!(update(3.0, 1), "a card is dragged");
        assert!(update(3.0, 2), "the analysis changed");
        assert!(!update(3.0, 2));
    }

    #[test]
    fn two_results_between_the_same_studies_are_one_line() {
        let end = |on, x| End {
            on,
            at: pos2(x, 0.0),
        };
        let mut nets = Nets::default();
        let output = Output::Result(1);
        assert_eq!(nets.lead(output, end(1, 0.0), end(2, 90.0)), 0);
        assert_eq!(nets.lead(output, end(1, 0.0), end(3, 90.0)), 1);
        assert_eq!(nets.lead(output, end(1, 0.0), end(2, 90.0)), 0);
    }
}
