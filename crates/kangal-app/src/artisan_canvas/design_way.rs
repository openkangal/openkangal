// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of a design graph's circle that has no wire (docs/design/
//! design-loop.md, "On the canvas"): a box for each design with its studies,
//! dotted lines from the variables into it and from it to the results, and
//! back from Goal Search to what it changes. The boxes follow from the blocks
//! and are in no file.

use super::*;
use kangal_core::artisan_report::{DesignBlock, WayRound};
use node_canvas::{BoxId, End};
use std::collections::BTreeMap;

/// The size of a box, in graph units, but for its lines.
const WIDTH: f32 = 160.0;
/// Its lines, at most.
const LINES: usize = 5;
/// Between a box and the blocks round it.
const ROOM: f32 = 30.0;
/// A step in looking for a free place, and how many are made.
const STEP: f32 = 20.0;
const STEPS: i32 = 40;
/// Boxes are told apart from blocks by numbers no block has.
const FIRST: BoxId = 1 << 40;

/// A design between the blocks.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Hub {
    /// In graph units.
    pub rect: Rect,
    pub lines: Vec<String>,
}

/// What a way without a wire leaves from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Start {
    Wire(PortRef),
    /// A variable, into its design.
    Variable(NodeId),
    /// The design of this number, to its results.
    Design(usize),
    /// A search, back to what it changes.
    Search(NodeId),
}

/// The blocks by their places, in graph units.
pub(super) type Places = BTreeMap<NodeId, Rect>;

/// The lines a box has room for; the last one counts the others.
fn cut(lines: &[String]) -> Vec<String> {
    if lines.len() <= LINES {
        return lines.to_vec();
    }
    let mut out = lines[..LINES - 1].to_vec();
    out.push(format!("+ {}", lines.len() - out.len()));
    out
}

fn size(lines: usize) -> Vec2 {
    egui::vec2(WIDTH, view::node_height(lines))
}

/// A free place for a box: between the blocks that lead into it and those it
/// leads to, else under all.
fn free(size: Vec2, from: &[Rect], to: &[Rect], all: &[Rect]) -> Option<Rect> {
    let own = || from.iter().chain(to);
    let count = own().count().max(1) as f32;
    let y = own().map(|r| r.center().y).sum::<f32>() / count;
    let right = from.iter().map(|r| r.right()).reduce(f32::max);
    let left = to.iter().map(|r| r.left()).reduce(f32::min);
    let between = right
        .zip(left)
        .filter(|(a, b)| b - a >= size.x + 2.0 * ROOM);
    let is_free = |r: &Rect| !all.iter().any(|b| b.expand(0.7 * ROOM).intersects(*r));
    if let Some((a, b)) = between {
        let at =
            |k: i32| Rect::from_center_size(egui::pos2(0.5 * (a + b), y + k as f32 * STEP), size);
        // Up and down by turns, the nearest place first.
        let mut near = (0..STEPS).map(|k| at(if k % 2 == 0 { k / 2 } else { -(k + 1) / 2 }));
        if let Some(found) = near.find(is_free) {
            return Some(found);
        }
    }
    let x = own().map(|r| r.center().x).sum::<f32>() / count;
    let under = all.iter().map(|r| r.bottom()).reduce(f32::max)?;
    let middle = egui::pos2(x, under + 2.0 * ROOM + 0.5 * size.y);
    Some(Rect::from_center_size(middle, size))
}

/// The boxes of `way` among the blocks.
pub(super) fn hubs(way: &WayRound, places: &Places) -> Vec<Hub> {
    let mut all: Vec<Rect> = places.values().copied().collect();
    let of = |ids: &[NodeId]| -> Vec<Rect> {
        let own = ids.iter().filter_map(|id| places.get(id));
        own.copied().collect()
    };
    let mut hub = |design: &DesignBlock| {
        let lines = cut(&design.lines);
        let (from, to) = (of(&design.variables), of(&design.results));
        let rect = free(size(lines.len()), &from, &to, &all)?;
        all.push(rect);
        Some(Hub { rect, lines })
    };
    // Each is told by its number: none may be missing.
    let made: Option<Vec<Hub>> = way.designs.iter().map(&mut hub).collect();
    made.unwrap_or_default()
}

pub(super) fn box_of(hub: usize) -> BoxId {
    FIRST + hub as BoxId
}

/// The end of a way at the head of a box, on its right or left edge.
pub(super) fn at_head(on: BoxId, rect: Rect, is_right: bool) -> End {
    let x = if is_right { rect.right() } else { rect.left() };
    let at = egui::pos2(x, rect.top() + 0.5 * view::HEADER);
    End { on, at }
}

/// The ways of `way`: where each leaves and where it goes.
pub(super) fn ways(way: &WayRound, hubs: &[Hub], places: &Places) -> Vec<(Start, [End; 2])> {
    let block = |id: &NodeId, is_right: bool| {
        let rect = places.get(id)?;
        Some(at_head(BoxId::from(id.0), *rect, is_right))
    };
    let mut out = Vec::new();
    for (n, (design, hub)) in way.designs.iter().zip(hubs).enumerate() {
        let edge = |is_right| at_head(box_of(n), hub.rect, is_right);
        for id in &design.variables {
            let from = block(id, true);
            out.extend(from.map(|from| (Start::Variable(*id), [from, edge(false)])));
        }
        for id in &design.results {
            let to = block(id, false);
            out.extend(to.map(|to| (Start::Design(n), [edge(true), to])));
        }
    }
    for (search, id) in &way.tried {
        let ends = block(search, true).zip(block(id, false));
        out.extend(ends.map(|(from, to)| (Start::Search(*search), [from, to])));
    }
    out
}

/// The links between blocks that stand for the ways through the designs, with
/// a number of its own for each design; those back to the variables run back.
pub(super) fn links(way: &WayRound) -> (Vec<(NodeId, Vec2)>, Vec<(NodeId, NodeId)>) {
    let (mut boxes, mut links) = (Vec::new(), Vec::new());
    for (n, design) in way.designs.iter().enumerate() {
        let own = NodeId(NEW.0 - 1 - n as u32);
        boxes.push((own, size(design.lines.len().min(LINES))));
        links.extend(design.variables.iter().map(|id| (*id, own)));
        links.extend(design.results.iter().map(|id| (own, *id)));
    }
    (boxes, links)
}

impl ArtisanCanvas {
    /// What the graph goes through without a wire.
    pub(super) fn way_round(&self) -> Option<&WayRound> {
        self.report.as_ref().map(|c| &c.report.way_round)
    }

    /// Paints the designs between the blocks.
    pub(super) fn paint_hubs(&self, painter: &egui::Painter, lang: Lang, visuals: &egui::Visuals) {
        let z = self.cam.zoom;
        let head = view::group_colour(Some(kangal_core::artisan::engine::node::Group::Analysis));
        for hub in self.wires.hubs() {
            let rect = Rect::from_min_max(
                self.cam.to_screen(hub.rect.min),
                self.cam.to_screen(hub.rect.max),
            );
            let is_far = z < view::NEAR;
            painter.rect_filled(rect, 0.0, visuals.window_fill);
            let top = egui::vec2(
                rect.width(),
                if is_far {
                    rect.height()
                } else {
                    view::HEADER * z
                },
            );
            painter.rect_filled(Rect::from_min_size(rect.min, top), 0.0, head);
            let edge = Stroke::new(1.0, crate::ink::line(head, visuals));
            painter.rect_stroke(rect, 0.0, edge, egui::StrokeKind::Outside);
            let title = tr(lang, "graph_design_head");
            if is_far {
                let name = hub.lines.first().map_or(title, String::as_str);
                fitted::paint_far_name(painter, rect, name);
                continue;
            }
            let within = painter.with_clip_rect(painter.clip_rect().intersect(rect));
            let row = |n: usize, text: &str, size: f32, colour: Color32| {
                let y = match n {
                    0 => 0.5 * view::HEADER,
                    n => view::HEADER + view::ROW * (n as f32 - 0.5),
                };
                let font = egui::FontId::proportional(size * z);
                let text = fitted::one_line(painter, &font, text, rect.width() - 16.0 * z);
                within.text(
                    rect.min + egui::vec2(8.0, y) * z,
                    egui::Align2::LEFT_CENTER,
                    text,
                    font,
                    colour,
                );
            };
            row(0, title, 13.0, Color32::WHITE);
            for (n, line) in hub.lines.iter().enumerate() {
                row(n + 1, line, 11.0, visuals.text_color());
            }
        }
    }

    /// All that the box of a design under `p`, a point on screen, stands for,
    /// also what it has no line for.
    pub(super) fn design_at(&self, p: Pos2) -> Option<&[String]> {
        let p = self.cam.to_graph(p);
        let own = self.wires.hubs().iter().position(|h| h.rect.contains(p))?;
        let design = self.way_round()?.designs.get(own)?;
        Some(&design.lines)
    }

    /// The ways without a wire as drawn last, on screen.
    #[cfg(test)]
    pub fn ways_screen(&self) -> Vec<Vec<Pos2>> {
        self.wires.ways_screen(&self.cam)
    }
}

#[cfg(test)]
#[path = "design_way_tests.rs"]
mod tests;
