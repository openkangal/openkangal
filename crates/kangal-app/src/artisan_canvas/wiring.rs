// SPDX-License-Identifier: AGPL-3.0-or-later
//! The wires of the canvas (docs/design/canvas-wires.md): each output is a
//! trunk with a branch for each input it goes to, feedback wires of a design
//! graph among them. A branch is drawn off a wire as well as from the dot,
//! and cut without touching the others.

use super::design_way::{self, Hub, Start};
use super::*;
use kangal_core::artisan_report::WayRound;
use node_canvas::{BoxId, End, Net, WireShape, Wiring};
use std::collections::BTreeMap;

/// A press this near a wire takes it, in pixels.
const REACH: f32 = 5.0;

/// A wire from an output to an input.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Branch {
    pub from: PortRef,
    pub to: PortRef,
    /// It carries the value of the round before.
    pub back: bool,
    /// Which input of its net.
    number: usize,
}

/// A way without a wire, which nobody can take hold of.
#[derive(Debug)]
struct Way {
    from: Start,
    number: usize,
}

/// All wires as they are drawn, but for one that is being pulled off.
#[derive(Debug, Default)]
pub(super) struct Wires {
    wiring: Wiring<Start>,
    branches: Vec<Branch>,
    ways: Vec<Way>,
    /// The designs between the blocks.
    hubs: Vec<Hub>,
}

/// The blocks by their numbers, in graph units.
struct Blocks<'a> {
    by_id: BTreeMap<NodeId, &'a NodeBox>,
    cam: &'a Camera,
    report: Option<&'a GraphReport>,
}

impl<'a> Blocks<'a> {
    fn of(boxes: &'a [NodeBox], cam: &'a Camera, report: Option<&'a GraphReport>) -> Blocks<'a> {
        Blocks {
            by_id: boxes.iter().map(|b| (b.id, b)).collect(),
            cam,
            report,
        }
    }

    fn end(&self, port: &PortRef, output: bool) -> Option<End> {
        let block = *self.by_id.get(&port.node)?;
        let port_box = view::find_port(std::slice::from_ref(block), port, output)?;
        Some(End {
            on: BoxId::from(port.node.0),
            at: self.cam.to_graph(port_box.at),
        })
    }

    fn places(&self) -> design_way::Places {
        let of = |r: &Rect| Rect::from_min_max(self.cam.to_graph(r.min), self.cam.to_graph(r.max));
        let all = self.by_id.iter();
        all.map(|(id, b)| (*id, of(&b.rect))).collect()
    }

    /// What wires go round: each block with the words over and under it, and
    /// the designs.
    fn rects(&self, hubs: &[Hub]) -> BTreeMap<BoxId, Rect> {
        let report = |id: NodeId| self.report.and_then(|r| r.node(id));
        let blocks = self.places().into_iter();
        let blocks = blocks.map(|(id, r)| (BoxId::from(id.0), fit::with_words(r, report(id))));
        let hubs = hubs.iter().enumerate();
        blocks
            .chain(hubs.map(|(n, h)| (design_way::box_of(n), h.rect)))
            .collect()
    }
}

impl Wires {
    /// Reads the wires, `pulled` left out, and finds their ways.
    fn update(
        &mut self,
        graph: &GraphDoc,
        feedback: &[kangal_core::design_loop::engine::Feedback],
        blocks: &Blocks,
        pulled: Option<(&PortRef, &PortRef)>,
        way: Option<&WayRound>,
    ) {
        let own = graph.graph.wires.iter().map(|w| (&w.from, &w.to, false));
        let all = own.chain(feedback.iter().map(|f| (&f.from, &f.to, true)));
        let mut nets: BTreeMap<Start, Net> = BTreeMap::new();
        self.branches.clear();
        for (from, to, back) in all.filter(|w| pulled != Some((w.0, w.1))) {
            let ends = blocks.end(from, true).zip(blocks.end(to, false));
            let Some((start, end)) = ends else {
                continue;
            };
            let new = || Net {
                from: start,
                to: Vec::new(),
            };
            let net = nets.entry(Start::Wire(from.clone())).or_insert_with(new);
            net.to.push(end);
            self.branches.push(Branch {
                from: from.clone(),
                to: to.clone(),
                back,
                number: net.to.len() - 1,
            });
        }
        self.lead_round(blocks, way, &mut nets);
        let rects = blocks.rects(&self.hubs);
        self.wiring.update(rects, nets.into_iter().collect());
    }

    /// Adds the ways without a wire to `nets`.
    fn lead_round(
        &mut self,
        blocks: &Blocks,
        way: Option<&WayRound>,
        nets: &mut BTreeMap<Start, Net>,
    ) {
        self.ways.clear();
        self.hubs.clear();
        let Some(way) = way else { return };
        let places = blocks.places();
        self.hubs = design_way::hubs(way, &places);
        for (key, [from, to]) in design_way::ways(way, &self.hubs, &places) {
            let new = || Net {
                from,
                to: Vec::new(),
            };
            let net = nets.entry(key.clone()).or_insert_with(new);
            net.to.push(to);
            self.ways.push(Way {
                from: key,
                number: net.to.len() - 1,
            });
        }
    }

    /// Is there a wire to be looked for again in the next frame?
    pub fn is_rough(&self) -> bool {
        self.wiring.is_rough()
    }

    pub fn hubs(&self) -> &[Hub] {
        &self.hubs
    }

    /// The way from `start` to its end of this number, on screen.
    fn line(&self, start: &Start, number: usize, cam: &Camera) -> Vec<Pos2> {
        let own = self.wiring.line(start, number).iter();
        own.map(|p| cam.to_screen(*p)).collect()
    }

    #[cfg(test)]
    pub fn ways_screen(&self, cam: &Camera) -> Vec<Vec<Pos2>> {
        let all = self.ways.iter();
        all.map(|w| self.line(&w.from, w.number, cam)).collect()
    }

    /// The way of `branch` on screen.
    fn points(&self, branch: &Branch, cam: &Camera) -> Vec<Pos2> {
        self.line(&Start::Wire(branch.from.clone()), branch.number, cam)
    }

    /// The branches under `p`; several on a trunk.
    pub fn at(&self, p: Pos2, cam: &Camera) -> Vec<&Branch> {
        let is_near = |b: &&Branch| node_canvas::is_near_line(&self.points(b, cam), p, REACH);
        self.branches.iter().filter(is_near).collect()
    }
}

/// What the wires are painted by.
struct Look<'a> {
    boxes: BTreeMap<NodeId, &'a NodeBox>,
    report: Option<&'a GraphReport>,
    visuals: &'a egui::Visuals,
}

impl Look<'_> {
    /// By the type a wire carries.
    fn colour(&self, from: &PortRef) -> Color32 {
        let block = self.boxes.get(&from.node);
        let port = block.and_then(|b| view::find_port(std::slice::from_ref(*b), from, true));
        let own = port.map_or(Color32::GRAY, |p| view::type_colour(p.ty));
        crate::ink::line(own, self.visuals)
    }

    /// By how much it carries.
    fn shape(&self, from: &PortRef) -> WireShape {
        let out = self.report.and_then(|r| r.output(from));
        out.map_or(WireShape::Item, |p| WireShape::of(p.count, p.branches))
    }
}

impl ArtisanCanvas {
    /// The ways of the wires between the blocks as they stand now.
    pub(super) fn route_wires(&mut self, graph: &GraphDoc, boxes: &[NodeBox]) {
        let pulled = match &self.drag {
            Drag::Wire {
                from,
                detached: Some(to),
                ..
            } => Some((from, to)),
            _ => None,
        };
        let report = self.report.as_ref().map(|c| &c.report);
        let blocks = Blocks::of(boxes, &self.cam, report);
        let way = report.map(|r| &r.way_round);
        self.wires
            .update(graph, &self.feedback, &blocks, pulled, way);
    }

    /// The ways without a wire, dotted: through the designs in the colour of
    /// quiet text, back from a search as feedback is.
    fn paint_ways(&self, painter: &egui::Painter, visuals: &egui::Visuals) {
        let z = self.cam.zoom;
        let width = (2.0 * z).clamp(1.0, 4.0);
        for way in &self.wires.ways {
            let points = self.wires.line(&way.from, way.number, &self.cam);
            let colour = match way.from {
                Start::Search(_) => crate::ink::line(view::SELECTED, visuals),
                _ => visuals.weak_text_color(),
            };
            let size = 4.0 * z + 2.0 * width;
            node_canvas::paint_dots(painter, &points, width, colour);
            node_canvas::paint_way_back(painter, &points, size, colour);
            node_canvas::paint_arrow(painter, &points, 0.0, size, colour);
        }
    }

    /// The wires under the blocks: feedback dashed, those of the selected
    /// blocks thicker and on top.
    pub(super) fn paint_wires(
        &self,
        painter: &egui::Painter,
        boxes: &[NodeBox],
        visuals: &egui::Visuals,
    ) {
        let look = Look {
            boxes: boxes.iter().map(|b| (b.id, b)).collect(),
            report: self.report.as_ref().map(|c| &c.report),
            visuals,
        };
        self.paint_ways(painter, visuals);
        let z = self.cam.zoom;
        let thin = (2.0 * z).clamp(1.0, 4.0);
        let is_of = |b: &Branch| {
            [b.from.node, b.to.node]
                .iter()
                .any(|n| self.selected.contains(n))
        };
        let mut order: Vec<&Branch> = self.wires.branches.iter().collect();
        order.sort_by_key(|b| is_of(b));
        for branch in order {
            let points = self.wires.points(branch, &self.cam);
            let width = if is_of(branch) { 1.6 * thin } else { thin };
            let (colour, shape) = match branch.back {
                true => (crate::ink::line(view::SELECTED, visuals), WireShape::Tree),
                false => (look.colour(&branch.from), look.shape(&branch.from)),
            };
            node_canvas::paint_wire(painter, &points, Stroke::new(width, colour), shape);
            let size = 4.0 * z + 2.0 * width;
            node_canvas::paint_way_back(painter, &points, size, colour);
            if branch.back {
                node_canvas::paint_arrow(painter, &points, view::PORT_R * z, size, colour);
            }
        }
        for (start, at) in self.wires.wiring.splits() {
            let Start::Wire(from) = start else { continue };
            let at = self.cam.to_screen(at);
            node_canvas::paint_split(painter, at, thin, look.colour(from));
        }
    }

    /// A drag that starts at `p` on a wire leads its value to one more
    /// input.
    pub(super) fn branch_off(&self, p: Pos2) -> Option<Drag> {
        let near = self.wires.at(p, &self.cam);
        let from = near.first()?.from.clone();
        Some(Drag::Wire {
            from,
            detached: None,
            start: Some(self.cam.to_graph(p)),
        })
    }

    /// The entries that cut a wire; on a trunk, one for each branch.
    pub(super) fn wire_menu(
        &self,
        ui: &mut egui::Ui,
        lang: Lang,
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) {
        for wire in &self.menu_wires {
            let text = match self.menu_wires.len() {
                1 => tr(lang, "ac_disconnect").to_owned(),
                _ => tr(lang, "ac_disconnect_from").replacen("{}", &self.input_name(&wire.to), 1),
            };
            if ui.button(text).clicked() {
                batches.push(vec![ArtisanEdit::Disconnect {
                    from: wire.from.clone(),
                    to: wire.to.clone(),
                }]);
                ui.close();
            }
        }
        if !self.menu_wires.is_empty() {
            ui.separator();
        }
    }

    /// `Series #4, count`.
    fn input_name(&self, to: &PortRef) -> String {
        let block = self.boxes.iter().find(|b| b.id == to.node);
        let title = block.map_or("", |b| b.title.as_str());
        format!("{title} #{}, {}", to.node, to.port)
    }

    /// The way of the wire from `from` to `to` as drawn last, on screen.
    #[cfg(test)]
    pub fn wire_screen(&self, from: &PortRef, to: &PortRef) -> Option<Vec<Pos2>> {
        let mut all = self.wires.branches.iter();
        let own = all.find(|b| b.from == *from && b.to == *to)?;
        Some(self.wires.points(own, &self.cam))
    }
}
