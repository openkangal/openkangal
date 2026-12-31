// SPDX-License-Identifier: AGPL-3.0-or-later
//! A picture that keeps within bounds, however much the model holds.
//!
//! Decision: a body is drawn whole, as its box, or, among very many, not at
//! all. Leaving out single triangles would show holes that are not there, and
//! a box says honestly that something stands there. The lightest are drawn
//! whole first: that way most of the bodies are.

use super::*;
use egui::layers::ShapeIdx;
use kangal_core::unloaded::{corners, CardBox};

/// How many vertices of a scene the painter is given at the most.
///
/// Decision: egui draws a whole window from one buffer, which many cards take
/// up to 256 MB only (13 million vertices). It ends the program beyond. This is
/// a third of it, and more than a painter turns fluently.
pub(super) const PAINTED: usize = 4_000_000;
/// The same for the scene and everything over it.
const WINDOW: usize = 6_000_000;
/// The vertices egui makes of a line of two points, with its soft rims.
const LINE: usize = 8;
/// With room for fewer vertices than this the card is not worth its trouble.
const LEAST: usize = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum How {
    Whole,
    Box,
    Not,
}

/// How each body is drawn, whose vertices are `costs`, so that all of them
/// together have about `most`; `line` are those of a line of a box.
pub(super) fn choose(costs: &[usize], most: usize, line: usize) -> Vec<How> {
    let total = costs.iter().fold(0, |sum: usize, c| sum.saturating_add(*c));
    if total <= most {
        return vec![How::Whole; costs.len()];
    }
    let one = 12 * line;
    // Room for the boxes first, or nothing would be left for the heavy ones.
    let boxes = costs.len().min(most / 2 / one);
    let mut room = most - boxes * one;
    let mut order: Vec<usize> = (0..costs.len()).collect();
    order.sort_by_key(|&k| costs[k]);
    let mut out = vec![How::Not; costs.len()];
    let mut boxed = 0;
    for k in order {
        if costs[k] <= room {
            room -= costs[k];
            out[k] = How::Whole;
        } else if boxed < boxes {
            boxed += 1;
            out[k] = How::Box;
        }
    }
    out
}

/// What the painter makes of a mesh of so many triangles and pieces of edges;
/// `twice`: its edges are drawn again.
pub(super) fn painted_cost(triangles: usize, edges: usize, twice: bool) -> usize {
    3 * triangles + LINE * edges * (1 + usize::from(twice))
}

/// How the painter draws the `shapes` with `most` vertices.
pub(super) fn painted(shapes: &[&Built], most: usize, twice: bool) -> Vec<How> {
    let costs: Vec<usize> = (shapes.iter())
        .map(|s| painted_cost(s.mesh.count(), s.mesh.edge_count(), twice))
        .collect();
    choose(&costs, most, LINE)
}

/// How the card draws the `shapes`, whose meshes to draw are `lit`.
pub(super) fn on_card(lit: &[LitShape], most: Option<usize>) -> Vec<How> {
    let Some(most) = most else {
        return vec![How::Whole; lit.len()];
    };
    let costs: Vec<usize> = (lit.iter())
        .map(|l| 3 * l.mesh().tris.len() + 2 * l.mesh().edges.len())
        .collect();
    choose(&costs, most, 2)
}

/// The edges of the box with these `bounds`.
pub(super) fn box_of(bounds: Option<(DVec3, DVec3)>) -> Vec<[DVec3; 2]> {
    let Some((lo, hi)) = bounds else {
        return Vec::new();
    };
    let at = kangal_core::kernel::transform::Transform::identity();
    let corners = corners(&[lo.to_array(), hi.to_array()], &at);
    let component = Default::default();
    CardBox { component, corners }.edges().to_vec()
}

/// About how many vertices egui makes of `shape`.
fn vertices(shape: &Shape) -> usize {
    match shape {
        Shape::Noop | Shape::Callback(_) => 0,
        Shape::Vec(all) => all.iter().map(vertices).sum(),
        Shape::Mesh(mesh) => mesh.vertices.len(),
        Shape::LineSegment { .. } => LINE,
        Shape::Path(path) => 4 * path.points.len(),
        _ => 32,
    }
}

/// Takes away what was painted last where a layer holds more than a window can
/// draw, whoever painted it: marks and lines of commands are not counted
/// beforehand. True: something was taken away.
pub(super) fn within_window(painter: &egui::Painter) -> bool {
    let (mut sum, mut at) = (0, 0);
    let mut past = Vec::new();
    painter.for_each_shape(|clipped| {
        let own = vertices(&clipped.shape);
        if sum + own > WINDOW {
            past.push(ShapeIdx(at));
        } else {
            sum += own;
        }
        at += 1;
    });
    for &index in &past {
        painter.set(index, Shape::Noop);
    }
    !past.is_empty()
}

impl Viewport {
    /// The card had no memory for the last picture: the next one asks for
    /// less. First without the finer meshes made for the zoom, then with half
    /// the vertices each time. False: there is nothing left to save.
    ///
    /// Decision: the card goes on drawing. The painter was the answer to every
    /// failure; it takes the same triangles through a narrower way, and a model
    /// too large for the card ended the program there.
    pub fn draw_less(&mut self) -> bool {
        let Some(cache) = &mut self.gpu else {
            return false;
        };
        let drawn = cache.faces.len()
            + cache.sheets.len()
            + cache.clear.len()
            + cache.edges.len()
            + cache.curves.len();
        let next = match self.most_on_card {
            None => usize::MAX,
            Some(most) => most.min(drawn) / 2,
        };
        if next < LEAST {
            return false;
        }
        *cache = GpuCache::default();
        self.last_frame = None;
        self.most_on_card = Some(next);
        self.finers.own_only = true;
        self.finers.let_go(true);
        true
    }

    /// The bound of [`within_window`] for all that is painted so far.
    pub(super) fn keep_within(&self, ui: &egui::Ui, session: &mut Session) {
        if within_window(ui.painter()) {
            session.display_failed("note_view_plainer");
        }
    }

    /// Another scene: the card may have room for it.
    pub(super) fn draw_all_again(&mut self) {
        self.most_on_card = None;
        self.finers.own_only = false;
    }
}

#[cfg(test)]
#[path = "plain_tests.rs"]
mod tests;
