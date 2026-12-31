// SPDX-License-Identifier: AGPL-3.0-or-later
//! Putting blocks in order on the Artisan canvas
//! (docs/design/artisan-core.md §16): aligning and spacing the selected
//! ones, and the pull of a dragged block to the edges of the others.

use super::*;
use kangal_core::artisan::engine::columns::columns;

/// How close a dragged block must come to a line to be pulled (pixels).
const PULL: f32 = 6.0;
/// The gap between blocks spaced under one another (graph units).
const GAP: f32 = 24.0;
/// Between columns and within one, with room for wires.
const APART: Vec2 = egui::vec2(80.0, 40.0);

/// A way to put the selected blocks in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Order {
    Left,
    Top,
    /// One under the other with even gaps, in the order they stand.
    Column,
    /// Side by side with even gaps.
    Row,
}

impl Order {
    pub(super) const ALL: [(Order, &'static str); 4] = [
        (Order::Left, "aw_align_left"),
        (Order::Top, "aw_align_top"),
        (Order::Column, "aw_stack"),
        (Order::Row, "aw_line_up"),
    ];
}

/// Where a block is, in graph units.
type Placed = (NodeId, Rect);

fn placed(graph: &GraphDoc, ids: &BTreeSet<NodeId>) -> Vec<Placed> {
    let at = view::positions(graph);
    let nodes = graph.graph.nodes.iter().filter(|n| ids.contains(&n.id));
    nodes
        .filter_map(|n| Some((n.id, view::node_rect(n, *at.get(&n.id)?))))
        .collect()
}

fn put(node: NodeId, to: Pos2) -> ArtisanEdit {
    ArtisanEdit::Move {
        node,
        at: [to.x.round(), to.y.round()],
    }
}

/// The moves that put `blocks` in columns by `wires`, with room for `others`
/// that stand among them but are no blocks. A wire that carries the value of
/// the round before is none of them: it has to run back.
fn by_wires(
    blocks: &[Placed],
    others: &[(NodeId, Vec2)],
    wires: &[(NodeId, NodeId)],
) -> Vec<ArtisanEdit> {
    let Some(all) = blocks.iter().map(|b| b.1).reduce(|a, b| a.union(b)) else {
        return Vec::new();
    };
    let sizes = blocks.iter().map(|b| (b.0, b.1.size()));
    let sizes = sizes.chain(others.iter().copied());
    let sizes: Vec<(NodeId, [f32; 2])> = sizes.map(|(id, size)| (id, size.into())).collect();
    let at = columns(&sizes, wires, APART.into());
    let to = blocks.iter().map(|b| (b, all.min + Vec2::from(at[&b.0])));
    to.filter(|(b, to)| *to != b.1.min)
        .map(|(b, to)| put(b.0, to))
        .collect()
}

/// The moves that put `blocks` in `order`.
fn moves(mut blocks: Vec<Placed>, order: Order) -> Vec<ArtisanEdit> {
    let Some(all) = blocks.iter().map(|b| b.1).reduce(|a, b| a.union(b)) else {
        return Vec::new();
    };
    match order {
        Order::Column => blocks.sort_by(|a, b| a.1.top().total_cmp(&b.1.top())),
        Order::Row => blocks.sort_by(|a, b| a.1.left().total_cmp(&b.1.left())),
        _ => {}
    }
    let mut next = all.min;
    let mut out = Vec::new();
    for (node, r) in blocks {
        let to = match order {
            Order::Left => egui::pos2(all.left(), r.top()),
            Order::Top => egui::pos2(r.left(), all.top()),
            Order::Column => egui::pos2(all.left(), next.y),
            Order::Row => egui::pos2(next.x, all.top()),
        };
        next += r.size() + Vec2::splat(GAP);
        if to != r.min {
            out.push(put(node, to));
        }
    }
    out
}

/// The step from `from` to the nearest of `lines` within `reach`.
fn pull(from: &[f32], lines: &[f32], reach: f32) -> f32 {
    let steps = from.iter().flat_map(|f| lines.iter().map(move |l| l - f));
    steps
        .filter(|d| d.abs() <= reach)
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
        .unwrap_or(0.0)
}

impl ArtisanCanvas {
    pub(super) fn arrange(&self, graph: &GraphDoc, order: Order) -> Vec<ArtisanEdit> {
        moves(placed(graph, &self.selected), order)
    }

    /// Puts `ids`, or all blocks when they are none, in columns by their
    /// wires.
    pub(super) fn arrange_by_wires(
        &self,
        graph: &GraphDoc,
        ids: &BTreeSet<NodeId>,
    ) -> Vec<ArtisanEdit> {
        let all = graph.graph.nodes.iter().map(|n| n.id);
        let ids: BTreeSet<NodeId> = all.filter(|n| ids.is_empty() || ids.contains(n)).collect();
        let wires = graph.graph.wires.iter();
        let mut wires: Vec<_> = wires.map(|w| (w.from.node, w.to.node)).collect();
        let way = self.way_round();
        let (mut designs, links) = way.map_or_else(Default::default, design_way::links);
        // Only one that stands between blocks to be put in order needs room.
        let is_between = |own: NodeId| {
            links.iter().any(|l| l.1 == own && ids.contains(&l.0))
                && links.iter().any(|l| l.0 == own && ids.contains(&l.1))
        };
        designs.retain(|d| is_between(d.0));
        wires.extend(links);
        by_wires(&placed(graph, &ids), &designs, &wires)
    }

    /// How far the drag in progress moves the selected blocks: pulled to
    /// the others, with Alt freely.
    pub(super) fn moved(&self, graph: &GraphDoc, modifiers: egui::Modifiers) -> Vec2 {
        match self.drag {
            Drag::Nodes(d) if modifiers.alt || d == Vec2::ZERO => d,
            Drag::Nodes(d) => self.pulled(graph, d),
            _ => Vec2::ZERO,
        }
    }

    /// The move `d` of the selected blocks, pulled so that they stand
    /// under or beside another block (graph units).
    fn pulled(&self, graph: &GraphDoc, d: Vec2) -> Vec2 {
        let moving = placed(graph, &self.selected);
        let Some(r) = moving.iter().map(|b| b.1).reduce(|a, b| a.union(b)) else {
            return d;
        };
        let r = r.translate(d);
        let resting = graph.graph.nodes.iter().map(|n| n.id);
        let resting = resting.filter(|n| !self.selected.contains(n)).collect();
        let resting = placed(graph, &resting);
        let reach = PULL / self.cam.zoom;
        let lines = |of: fn(&Rect) -> f32| resting.iter().map(|b| of(&b.1)).collect::<Vec<_>>();
        d + egui::vec2(
            pull(&[r.left()], &lines(Rect::left), reach),
            pull(&[r.top()], &lines(Rect::top), reach),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(id: u32, x: f32, y: f32, h: f32) -> Placed {
        let size = egui::vec2(170.0, h);
        (NodeId(id), Rect::from_min_size(egui::pos2(x, y), size))
    }

    fn targets(order: Order) -> Vec<(u32, [f32; 2])> {
        let blocks = vec![block(1, 40.0, 100.0, 50.0), block(2, 10.0, 0.0, 70.0)];
        moves(blocks, order)
            .into_iter()
            .map(|e| match e {
                ArtisanEdit::Move { node, at } => (node.0, at),
                e => panic!("{e:?}"),
            })
            .collect()
    }

    #[test]
    fn blocks_are_aligned_and_spaced() {
        assert_eq!(targets(Order::Left), [(1, [10.0, 100.0])]);
        assert_eq!(targets(Order::Top), [(1, [40.0, 0.0])]);
        assert_eq!(targets(Order::Column), [(1, [10.0, 94.0])]);
        assert_eq!(targets(Order::Row), [(1, [204.0, 0.0])]);
    }

    #[test]
    fn columns_by_wires_begin_where_the_blocks_stood() {
        let blocks = [block(1, 40.0, 100.0, 50.0), block(2, 10.0, 0.0, 70.0)];
        let edits = by_wires(&blocks, &[], &[(NodeId(1), NodeId(2))]);
        let places: Vec<_> = (edits.into_iter())
            .map(|e| match e {
                ArtisanEdit::Move { node, at } => (node.0, at),
                e => panic!("{e:?}"),
            })
            .collect();
        assert_eq!(places, [(1, [10.0, 0.0]), (2, [260.0, 0.0])]);
    }

    #[test]
    fn a_line_pulls_only_from_near() {
        assert_eq!(pull(&[10.0], &[14.0, 7.0], 6.0), -3.0);
        assert_eq!(pull(&[10.0], &[30.0], 6.0), 0.0);
    }
}
