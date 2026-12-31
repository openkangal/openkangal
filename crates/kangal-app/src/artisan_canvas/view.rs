// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the nodes, ports and wires of a graph are on the canvas, what is
//! under the cursor, and how they are painted. Presentation only: the
//! graph and its results come from the session.

use super::fitted::{self, paint_far_name};
use crate::app::node_canvas::Camera;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use kangal_core::artisan::engine::angle::AngleUnit;
use kangal_core::artisan::engine::columns::depths;
use kangal_core::artisan::engine::node::{Access, Group, NodeDef};
use kangal_core::artisan::engine::{GraphDoc, NodeId, NodeState, PortRef, ValueType};
use kangal_core::artisan_report::{GraphReport, NodeReport};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

/// Node width, header height, row height and bottom margin, in graph
/// units (pixels at zoom 1).
pub(super) const NODE_W: f32 = 170.0;
pub(super) const HEADER: f32 = 24.0;
pub(super) const ROW: f32 = 20.0;
pub(super) const FOOT: f32 = 6.0;
/// The height of the row a slider, toggle or drop-down is used in.
pub(super) const FACE: f32 = 22.0;
/// Port circle radius and how close a press must come to it, in pixels.
pub(super) const PORT_R: f32 = 5.0;
pub(super) const PORT_HIT: f32 = 10.0;
/// Spacing of the automatic placement of nodes without a stored position.
const AUTO_DX: f32 = 240.0;
const AUTO_DY: f32 = 30.0;
/// Under this zoom a block shows its name alone, at a size that stays
/// readable; its ports and its own controls need more room.
pub(super) const NEAR: f32 = 0.6;
/// The size of names seen from far, in pixels.
pub(super) const FAR_TEXT: f32 = 10.0;

pub(super) const SELECTED: Color32 = Color32::from_rgb(255, 150, 40);
pub(super) const WARNING: Color32 = Color32::from_rgb(235, 170, 50);
pub(super) const ERROR: Color32 = Color32::from_rgb(230, 70, 70);
pub(super) const REFUSED: Color32 = Color32::from_rgb(230, 70, 70);

/// The colour of a port and of the wires that leave it, by value type.
pub(super) fn type_colour(t: ValueType) -> Color32 {
    match t {
        ValueType::Number => Color32::from_rgb(80, 160, 240),
        ValueType::Integer => Color32::from_rgb(70, 195, 190),
        ValueType::Bool => Color32::from_rgb(190, 115, 225),
        ValueType::Text => Color32::from_rgb(170, 170, 170),
        ValueType::Point => Color32::from_rgb(110, 205, 110),
        ValueType::Vector => Color32::from_rgb(215, 205, 90),
        ValueType::Plane => Color32::from_rgb(235, 150, 70),
        ValueType::Domain => Color32::from_rgb(235, 110, 165),
        ValueType::Curve => Color32::from_rgb(95, 215, 235),
        ValueType::Surface => Color32::from_rgb(150, 140, 245),
        ValueType::Body => Color32::from_rgb(245, 125, 95),
        ValueType::Geometry => Color32::from_rgb(200, 200, 140),
        ValueType::Field => Color32::from_rgb(120, 235, 170),
        ValueType::Mesh => Color32::from_rgb(180, 155, 120),
        ValueType::Handle => Color32::from_rgb(240, 190, 70),
        ValueType::Any => Color32::from_rgb(225, 225, 225),
    }
}

/// The header colour of a node by its palette group.
pub(super) fn group_colour(g: Option<Group>) -> Color32 {
    match g {
        Some(Group::Input) => Color32::from_rgb(60, 95, 140),
        Some(Group::Maths) => Color32::from_rgb(85, 75, 135),
        Some(Group::Sequences) => Color32::from_rgb(55, 115, 105),
        Some(Group::Lists) => Color32::from_rgb(110, 90, 60),
        Some(Group::Trees) => Color32::from_rgb(70, 110, 60),
        Some(Group::Vectors) => Color32::from_rgb(120, 70, 95),
        Some(Group::Output) => Color32::from_rgb(140, 85, 40),
        Some(Group::Curves) => Color32::from_rgb(45, 110, 130),
        Some(Group::Solids) => Color32::from_rgb(130, 70, 55),
        Some(Group::Analysis) => Color32::from_rgb(95, 105, 55),
        Some(Group::Transform) => Color32::from_rgb(75, 80, 125),
        Some(Group::Surfaces) => Color32::from_rgb(40, 120, 95),
        Some(Group::Topology) => Color32::from_rgb(115, 95, 120),
        Some(Group::Fields) => Color32::from_rgb(50, 125, 75),
        Some(Group::Items) => Color32::from_rgb(125, 95, 35),
        Some(Group::Control) => Color32::from_rgb(60, 105, 130),
        Some(Group::Machines) => Color32::from_rgb(90, 95, 105),
        Some(Group::Heat) => Color32::from_rgb(150, 70, 45),
        None => Color32::from_rgb(120, 40, 40),
    }
}

/// The name of a palette group as the finder shows it.
pub(super) fn group_name(g: Group) -> &'static str {
    match g {
        Group::Input => "Input",
        Group::Maths => "Maths",
        Group::Sequences => "Sequences",
        Group::Lists => "Lists",
        Group::Trees => "Trees",
        Group::Vectors => "Vectors",
        Group::Output => "Output",
        Group::Curves => "Curves",
        Group::Solids => "Solids",
        Group::Analysis => "Analysis",
        Group::Transform => "Transform",
        Group::Surfaces => "Surfaces",
        Group::Topology => "Topology",
        Group::Fields => "Fields and meshes",
        Group::Items => "Items to buy",
        Group::Control => "Control",
        Group::Machines => "Machines",
        Group::Heat => "Heat",
    }
}

pub(super) fn access_name(a: Access) -> &'static str {
    match a {
        Access::Item => "item",
        Access::List => "list",
        Access::Tree => "tree",
    }
}

/// A port as drawn.
#[derive(Clone, Debug)]
pub(super) struct PortBox {
    pub name: String,
    pub ty: ValueType,
    pub access: Access,
    pub summary: &'static str,
    /// The circle's centre on screen.
    pub at: Pos2,
    /// The input's flags as letters (G, F, S, R), empty for none.
    pub marks: String,
}

impl PortBox {
    /// Its name, with the unit of an angle: `angle, rad`.
    pub(super) fn named(&self) -> String {
        match AngleUnit::said(self.ty, self.summary) {
            Some(unit) => format!("{}, {}", self.name, unit.short()),
            None => self.name.clone(),
        }
    }
}

/// A node as drawn this frame.
#[derive(Clone, Debug)]
pub(super) struct NodeBox {
    pub id: NodeId,
    pub rect: Rect,
    pub title: String,
    pub def: Option<Cow<'static, NodeDef>>,
    pub inputs: Vec<PortBox>,
    pub outputs: Vec<PortBox>,
}

/// What is under a point of the canvas.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Hit {
    Input(PortRef),
    Output(PortRef),
    Node(NodeId),
    Empty,
}

/// The height of a node with `rows` port rows, in graph units.
pub(super) fn node_height(rows: usize) -> f32 {
    HEADER + ROW * rows.max(1) as f32 + FOOT
}

/// How many lines of its data a value viewer shows inside its node.
pub(super) const VIEWER_SHOWN: usize = 8;
/// The height of one of those lines.
pub(super) const LINE: f32 = 14.0;
/// The characters of a viewer line that fit the node.
const LINE_CHARS: usize = 30;

/// The height of the node `n` with `rows` port rows: a value viewer has room
/// for its data under its ports, a cluster for its settings.
fn height(n: &kangal_core::artisan::engine::Node, rows: usize) -> f32 {
    let viewer = if n.ty == kangal_core::artisan::engine::nodes::VIEWER {
        LINE * VIEWER_SHOWN as f32 + FOOT
    } else {
        super::faces::height(&n.ty) + super::setting_rows::height(n)
    };
    node_height(rows) + viewer
}

/// Where each node is, in graph units: its stored position, or for a
/// node without one a place by its depth in the wiring (sources left).
pub(super) fn positions(doc: &GraphDoc) -> BTreeMap<NodeId, Pos2> {
    let g = &doc.graph;
    let ids: Vec<NodeId> = g.nodes.iter().map(|n| n.id).collect();
    let links: Vec<_> = g.wires.iter().map(|w| (w.from.node, w.to.node)).collect();
    let depth = depths(&ids, &links);
    let mut next_y: BTreeMap<usize, f32> = BTreeMap::new();
    let mut out = BTreeMap::new();
    for n in &g.nodes {
        let at = match doc.layout.positions.get(&n.id) {
            Some(p) => egui::pos2(p[0], p[1]),
            None => {
                let d = depth.get(&n.id).copied().unwrap_or(0);
                let y = next_y.entry(d).or_insert(0.0);
                let at = egui::pos2(d as f32 * AUTO_DX, *y);
                *y += node_rect(n, at).height() + AUTO_DY;
                at
            }
        };
        out.insert(n.id, at);
    }
    out
}

/// A port by name, type, access and what it is.
type Port = (String, ValueType, Access, &'static str);

/// The inputs and outputs of `node` that wires lead to but the block no
/// longer has: a column that is gone, a name taken out of a need.
fn lost_ports(doc: &GraphDoc, node: NodeId, ins: &[Port], outs: &[Port]) -> [Vec<Port>; 2] {
    let mut lost = [Vec::new(), Vec::new()];
    let mut note = |side: usize, port: &PortRef, own: &[Port]| {
        let has = |list: &[Port]| list.iter().any(|p| p.0 == port.port);
        if port.node == node && !has(own) && !has(&lost[side]) {
            let why = "The block no longer has it: take the wire off.";
            lost[side].push((port.port.clone(), ValueType::Any, Access::Tree, why));
        }
    };
    for w in &doc.graph.wires {
        note(0, &w.to, ins);
        note(1, &w.from, outs);
    }
    lost
}

/// The boxes of every node on screen. `moved` shifts the nodes in
/// `moving` (a drag in progress, in graph units).
pub(super) fn boxes(
    doc: &GraphDoc,
    cam: &Camera,
    moving: &BTreeSet<NodeId>,
    moved: Vec2,
) -> Vec<NodeBox> {
    let at = positions(doc);
    doc.graph
        .nodes
        .iter()
        .map(|n| {
            let def = super::home::block(n);
            let mut p = at.get(&n.id).copied().unwrap_or(Pos2::ZERO);
            if moving.contains(&n.id) {
                p += moved;
            }
            let (mut ins, mut outs): (Vec<_>, Vec<_>) = match &def {
                Some(d) => (
                    d.inputs
                        .iter()
                        .map(|s| (s.name.to_owned(), s.ty, s.access, s.summary))
                        .collect(),
                    d.outputs
                        .iter()
                        .map(|s| (s.name.to_owned(), s.ty, s.access, s.summary))
                        .collect(),
                ),
                None => (Vec::new(), Vec::new()),
            };
            // Wires stay where a port was, until they are taken off.
            let [lost_in, lost_out] = lost_ports(doc, n.id, &ins, &outs);
            ins.extend(lost_in);
            outs.extend(lost_out);
            let rows = ins.len().max(outs.len());
            let size = egui::vec2(node_rect(n, p).width(), height(n, rows));
            let rect = Rect::from_min_size(cam.to_screen(p), size * cam.zoom);
            let port = |i: usize, x: f32| {
                egui::pos2(x, rect.top() + (HEADER + ROW * (i as f32 + 0.5)) * cam.zoom)
            };
            let ports = |list: Vec<Port>, side: usize| {
                let x = [rect.left(), rect.right()][side];
                list.into_iter()
                    .enumerate()
                    .map(|(i, (name, ty, access, summary))| {
                        let f = n.flags.get(&name).copied().unwrap_or_default();
                        let marks = [
                            (f.graft, 'G'),
                            (f.flatten, 'F'),
                            (f.simplify, 'S'),
                            (f.reverse, 'R'),
                        ]
                        .iter()
                        .filter(|(on, _)| *on)
                        .map(|(_, c)| *c)
                        .collect();
                        PortBox {
                            name,
                            ty,
                            access,
                            summary,
                            at: port(i, x),
                            marks,
                        }
                    })
                    .collect()
            };
            NodeBox {
                id: n.id,
                rect,
                title: def
                    .as_ref()
                    .map_or_else(|| n.ty.clone(), |d| d.title.to_owned()),
                def,
                inputs: ports(ins, 0),
                outputs: ports(outs, 1),
            }
        })
        .collect()
}

/// What is under `p` (screen): a port first (the nearest within reach),
/// then the topmost node, else empty canvas.
pub(super) fn hit(boxes: &[NodeBox], p: Pos2) -> Hit {
    let mut best: Option<(f32, Hit)> = None;
    for b in boxes {
        for (list, output) in [(&b.inputs, false), (&b.outputs, true)] {
            for port in list {
                let d = port.at.distance(p);
                if d <= PORT_HIT && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                    let r = PortRef::new(b.id, &port.name);
                    best = Some((
                        d,
                        if output {
                            Hit::Output(r)
                        } else {
                            Hit::Input(r)
                        },
                    ));
                }
            }
        }
    }
    if let Some((_, h)) = best {
        return h;
    }
    // The last drawn is on top.
    boxes
        .iter()
        .rev()
        .find(|b| b.rect.contains(p))
        .map_or(Hit::Empty, |b| Hit::Node(b.id))
}

pub(super) fn find_port<'a>(
    boxes: &'a [NodeBox],
    r: &PortRef,
    output: bool,
) -> Option<&'a PortBox> {
    let b = boxes.iter().find(|b| b.id == r.node)?;
    let list = if output { &b.outputs } else { &b.inputs };
    list.iter().find(|p| p.name == r.port)
}

/// The state colour of a node, if it has one worth showing.
pub(super) fn state_colour(r: Option<&NodeReport>) -> Option<Color32> {
    match r.map(|r| &r.state) {
        Some(NodeState::Warning(_)) => Some(WARNING),
        Some(NodeState::Error(_)) => Some(ERROR),
        Some(NodeState::Stale) => Some(Color32::GRAY),
        _ => None,
    }
}

/// Paints one node: body, header with title and state badge, port
/// circles and names, the value count under each output.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_node(
    painter: &egui::Painter,
    b: &NodeBox,
    cam: &Camera,
    selected: bool,
    report: Option<&NodeReport>,
    millis: Option<String>,
    subtitle: Option<String>,
    visuals: &egui::Visuals,
) {
    let z = cam.zoom;
    let round = 5.0 * z;
    let fill = visuals.window_fill;
    let text = visuals.text_color();
    let weak = visuals.weak_text_color();
    painter.rect_filled(
        b.rect.translate(egui::vec2(3.0, 3.0) * z),
        round,
        Color32::from_black_alpha(60),
    );
    painter.rect_filled(b.rect, round, fill);
    let header = Rect::from_min_size(b.rect.min, egui::vec2(b.rect.width(), HEADER * z));
    // Seen from far the white name goes over the whole block, which is
    // light in the light theme.
    let all = z < NEAR && !visuals.dark_mode;
    let low = if all { round as u8 } else { 0 };
    painter.rect_filled(
        if all { b.rect } else { header },
        egui::CornerRadius {
            nw: round as u8,
            ne: round as u8,
            sw: low,
            se: low,
        },
        group_colour(b.def.as_ref().map(|d| d.group)),
    );
    let border = if selected {
        Stroke::new(2.5, crate::ink::line(SELECTED, visuals))
    } else if let Some(c) = state_colour(report) {
        Stroke::new(2.0, crate::ink::line(c, visuals))
    } else {
        Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color)
    };
    painter.rect_stroke(b.rect, round, border, egui::StrokeKind::Outside);
    let name = report.and_then(|r| r.label.as_ref()).unwrap_or(&b.title);
    if z < NEAR {
        match &subtitle {
            Some(s) => paint_far_name(painter, b.rect, &format!("{name} {s}")),
            None => paint_far_name(painter, b.rect, name),
        }
        return;
    }
    let font = egui::FontId::proportional(13.0 * z);
    let small = egui::FontId::proportional(11.0 * z);
    // The name gives way to the value beside it and to the badge.
    let beside = subtitle.map_or_else(String::new, |s| format!("  {s}"));
    let badge = if state_colour(report).is_some() {
        14.0
    } else {
        0.0
    };
    let room = header.width() - (16.0 + badge) * z;
    let beside = fitted::one_line(painter, &font, &beside, 0.6 * room);
    let room = room - fitted::width(painter, &font, &beside);
    let name = fitted::one_line(painter, &font, name, room);
    painter.text(
        header.left_center() + egui::vec2(8.0 * z, 0.0),
        egui::Align2::LEFT_CENTER,
        format!("{name}{beside}"),
        font.clone(),
        Color32::WHITE,
    );
    // The state badge at the right of the header.
    if let Some(c) = state_colour(report) {
        let at = header.right_center() - egui::vec2(12.0 * z, 0.0);
        painter.circle_filled(at, 7.0 * z, c);
        painter.text(
            at,
            egui::Align2::CENTER_CENTER,
            "!",
            small.clone(),
            Color32::BLACK,
        );
    }
    if let Some(caption) = report.and_then(|r| r.caption.as_ref()) {
        let at = b.rect.left_top() - egui::vec2(-2.0, 3.0) * z;
        // Over its block, not over what stands beside it.
        let caption = fitted::one_line(painter, &small, caption, b.rect.width());
        painter.text(at, egui::Align2::LEFT_BOTTOM, caption, small.clone(), weak);
    }
    if let Some(ms) = millis {
        painter.text(
            egui::pos2(b.rect.right(), b.rect.bottom() + 3.0 * z),
            egui::Align2::RIGHT_TOP,
            ms,
            small.clone(),
            weak,
        );
    }
    // Names at both ends of a row do not run into each other.
    let ends = |i: usize| {
        let left = b.inputs.get(i).map(|p| input_text(p, report));
        let right = b.outputs.get(i).map(|p| output_text(p, report));
        let both = [left, right].map(Option::unwrap_or_default);
        let needs = [0, 1].map(|n| fitted::width(painter, &small, &both[n]));
        let room = fitted::shared(b.rect.width() - 24.0 * z, needs);
        [0, 1].map(|n| fitted::one_line(painter, &small, &both[n], room[n]))
    };
    let rows = b.inputs.len().max(b.outputs.len());
    let rows: Vec<[String; 2]> = (0..rows).map(ends).collect();
    for (p, [text_of, _]) in b.inputs.iter().zip(&rows) {
        painter.circle(
            p.at,
            PORT_R * z.max(0.6),
            type_colour(p.ty),
            Stroke::new(1.0, Color32::BLACK),
        );
        if !p.marks.is_empty() {
            painter.text(
                p.at - egui::vec2(8.0 * z, 0.0),
                egui::Align2::RIGHT_CENTER,
                &p.marks,
                small.clone(),
                crate::ink::text(SELECTED, visuals),
            );
        }
        painter.text(
            p.at + egui::vec2(9.0 * z, 0.0),
            egui::Align2::LEFT_CENTER,
            text_of,
            small.clone(),
            text,
        );
    }
    for (p, [_, text_of]) in b.outputs.iter().zip(&rows) {
        painter.circle(
            p.at,
            PORT_R * z.max(0.6),
            type_colour(p.ty),
            Stroke::new(1.0, Color32::BLACK),
        );
        painter.text(
            p.at - egui::vec2(9.0 * z, 0.0),
            egui::Align2::RIGHT_CENTER,
            text_of,
            small.clone(),
            text,
        );
    }
    if b.def
        .as_ref()
        .is_some_and(|d| d.id == kangal_core::artisan::engine::nodes::VIEWER)
    {
        let rows = b.inputs.len().max(b.outputs.len()).max(1);
        let top = b.rect.top() + (HEADER + ROW * rows as f32) * z;
        let mono = egui::FontId::monospace(10.5 * z);
        for (k, line) in viewer_lines(report.map_or(&[][..], |r| &r.listing))
            .into_iter()
            .enumerate()
        {
            painter.text(
                egui::pos2(b.rect.left() + 8.0 * z, top + LINE * k as f32 * z),
                egui::Align2::LEFT_TOP,
                line,
                mono.clone(),
                weak,
            );
        }
    }
}

/// What stands beside an input: its name, and the value typed into it.
fn input_text(p: &PortBox, report: Option<&NodeReport>) -> String {
    let typed = report.and_then(|r| r.typed.iter().find(|t| t.0 == p.name));
    typed.map_or_else(|| p.named(), |(_, value)| format!("{} {value}", p.name))
}

/// What stands beside an output: its value, or how many it has and its name.
fn output_text(p: &PortBox, report: Option<&NodeReport>) -> String {
    match report.and_then(|r| r.outputs.iter().find(|o| o.port == p.name)) {
        Some(o) => match &o.shown {
            Some(value) => value.clone(),
            None => format!("({}) {}", o.count, p.named()),
        },
        None => p.named(),
    }
}

/// The lines a value viewer draws inside its node: the first lines of its
/// listing, cut to the node's width; the last line counts the rest.
pub(super) fn viewer_lines(listing: &[String]) -> Vec<String> {
    if listing.is_empty() {
        return vec!["-".into()];
    }
    let cut = |l: &String| {
        if l.chars().count() > LINE_CHARS {
            format!("{}...", l.chars().take(LINE_CHARS - 3).collect::<String>())
        } else {
            l.clone()
        }
    };
    if listing.len() <= VIEWER_SHOWN {
        return listing.iter().map(cut).collect();
    }
    let mut out: Vec<String> = listing[..VIEWER_SHOWN - 1].iter().map(cut).collect();
    out.push(format!(
        "... {} more lines",
        listing.len() - (VIEWER_SHOWN - 1)
    ));
    out
}

/// A short text of a node's state for its tooltip.
pub(super) fn state_text(r: &NodeReport) -> Option<String> {
    match &r.state {
        NodeState::Ok => None,
        NodeState::Warning(w) => Some(w.join("\n")),
        NodeState::Error(e) => Some(e.clone()),
        NodeState::Stale => Some("stale".into()),
    }
}

/// The rectangle of block `n` at `at`, in graph units.
pub(super) fn node_rect(n: &kangal_core::artisan::engine::Node, at: Pos2) -> Rect {
    let rows = super::home::block(n).map_or(1, |d| d.inputs.len().max(d.outputs.len()));
    Rect::from_min_size(at, egui::vec2(NODE_W, height(n, rows)))
}

/// Where every node is, in graph units.
pub(super) fn places(doc: &GraphDoc) -> BTreeMap<NodeId, Rect> {
    let at = positions(doc);
    let nodes = doc.graph.nodes.iter();
    nodes
        .filter_map(|n| Some((n.id, node_rect(n, *at.get(&n.id)?))))
        .collect()
}

/// The profiling time of a node, written for its badge.
pub(super) fn millis_text(r: &GraphReport, id: NodeId, cached: &str) -> Option<String> {
    let n = r.node(id)?;
    Some(match n.millis {
        Some(ms) => format!("{ms:.2} ms"),
        None if n.cached => cached.to_owned(),
        None => return None,
    })
}

/// The time a slow block took, shown without profiling.
pub(super) fn took_text(r: &NodeReport) -> Option<String> {
    const SLOW: f64 = 1.0;
    let ms = r.took.filter(|ms| *ms >= SLOW)?;
    Some(format!("{ms:.0} ms"))
}
