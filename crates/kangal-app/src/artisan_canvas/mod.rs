// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Artisan canvas (G2, docs/design/artisan-core.md §11): the graph of
//! an Artisan feature drawn as nodes and wires in a panel beside the 3D
//! view, with a node finder and an inspector.
//!
//! It opens when the session asks (`Session::take_graph_to_open`: a graph
//! made, double-clicked or chosen with Edit Graph) and brackets its edits
//! with `begin_artisan_edits` / `end_artisan_edits`, so one opening is one
//! Undo step. Every change is an `ArtisanEdit` reported to
//! `Session::artisan_edit`; the canvas holds only presentation: the view,
//! the selection, a drag in progress, the text being typed.
//!
//! Navigation: middle drag (or Space and drag) pans, the wheel zooms about
//! the cursor, Fit (or Home) shows every node. Editing: drag a node to move
//! it (the selection moves together); drag from an output to an input to
//! wire them (the new wire replaces the input's wires, Shift adds one,
//! Ctrl takes that wire away); drag a wired input's end off to unwire or
//! onto another input to rewire; drag off a wire for one more branch of it;
//! a click selects, Shift adds, a drag on
//! empty canvas selects by a box; Delete removes the selection; a
//! double-click on empty canvas (or Tab) opens the finder. Ctrl+C copies
//! the selected nodes with the wires among them (to the system clipboard
//! too, as text), Ctrl+V pastes them at the pointer in one Undo step,
//! into this graph or another.

mod arrange;
mod catalogue_ui;
mod choices;
mod design_way;
mod edits;
mod faces;
mod feedback;
mod finder;
mod fit;
mod fitted;
mod gestures;
mod header;
mod home;
mod inspector;
mod labels;
mod library_ui;
mod macro_ui;
mod menus;
mod outside_ui;
mod paint;
mod panel;
mod preview;
mod reuse;
mod save_ui;
mod setting_rows;
mod start;
mod view;
mod wiring;
mod within;

use super::node_canvas::{self, Camera};
use eframe::egui::{self, Color32, Key, PointerButton, Pos2, Rect, Sense, Stroke, Vec2};
use home::Home;
use kangal_core::artisan::engine::value::can_convert as can_convert_types;
use kangal_core::artisan::engine::{GraphDoc, NodeId, PortRef};
use kangal_core::artisan::{ArtisanEdit, Fragment, Results};
use kangal_core::artisan_report::{GraphReport, NodeReport};
use kangal_core::artisan_workbench::Source;
use kangal_core::doc::FeatureId;
use kangal_core::i18n::{tr, Lang};
use kangal_core::session::Session;
use std::collections::BTreeSet;
use std::sync::Arc;
use view::{Hit, NodeBox};

/// In a batch, the node the batch's AddNode made (its id is known only
/// once the session made it).
const NEW: NodeId = NodeId(u32::MAX);

/// `e` with the placeholder [`NEW`] replaced by `id`.
fn with_new(e: ArtisanEdit, id: NodeId) -> ArtisanEdit {
    let fix = |n: NodeId| if n == NEW { id } else { n };
    let fix_port = |p: PortRef| PortRef {
        node: fix(p.node),
        port: p.port,
    };
    match e {
        ArtisanEdit::SetConstant { node, port, values } => ArtisanEdit::SetConstant {
            node: fix(node),
            port,
            values,
        },
        ArtisanEdit::SetOption { node, name, value } => ArtisanEdit::SetOption {
            node: fix(node),
            name,
            value,
        },
        ArtisanEdit::Connect { from, to } => ArtisanEdit::Connect {
            from: fix_port(from),
            to: fix_port(to),
        },
        other => other,
    }
}

/// The edits that make the node of `recipe` at `at`.
fn recipe_edits(recipe: &finder::Recipe, at: Pos2) -> Vec<ArtisanEdit> {
    let mut batch = vec![ArtisanEdit::AddNode {
        ty: recipe.ty.to_owned(),
        at: Some([at.x.round(), at.y.round()]),
    }];
    batch.extend(
        recipe
            .options
            .iter()
            .map(|(name, value)| ArtisanEdit::SetOption {
                node: NEW,
                name: (*name).to_owned(),
                value: value.clone(),
            }),
    );
    batch.extend(
        recipe
            .constants
            .iter()
            .map(|(port, values)| ArtisanEdit::SetConstant {
                node: NEW,
                port: (*port).to_owned(),
                values: values.clone(),
            }),
    );
    batch
}

/// How long a refused edit's message stays, in seconds.
const MESSAGE_SECONDS: f64 = 6.0;

/// A drag in progress on the canvas.
#[derive(Clone, Debug, Default, PartialEq)]
enum Drag {
    #[default]
    None,
    Pan,
    /// The selected nodes, moved by this much (graph units).
    Nodes(Vec2),
    /// The handle of a slider block.
    Slide(NodeId),
    /// A note, moved by this much (graph units).
    Note(usize, Vec2),
    /// A wire from an output; `detached` is the input it was taken off,
    /// `start` the place on a wire it branches from (graph units).
    Wire {
        from: PortRef,
        detached: Option<PortRef>,
        start: Option<Pos2>,
    },
    /// A wire drawn back from an unwired input to an output.
    WireBack(PortRef),
    /// A selection box from this screen point.
    Box {
        start: Pos2,
        additive: bool,
    },
}

/// The room left round a graph that fills the canvas, in pixels.
const MARGIN: f32 = 24.0;

/// The node report of the graph as it is, kept until the graph or its
/// results change.
#[derive(Debug)]
struct Cached {
    graph: Arc<GraphDoc>,
    results: home::Seen,
    report: GraphReport,
    /// The state of the library its linked clusters were compared with.
    marked: Option<u64>,
}

#[derive(Debug)]
pub struct ArtisanCanvas {
    home: Option<Home>,
    /// The clusters whose inside is shown, each within the one before.
    inside: Vec<NodeId>,
    /// The user's own blocks beside the canvas.
    drawer: library_ui::Drawer,
    /// A block of the library on its way to a place in graph units.
    to_place: Option<(String, Pos2)>,
    /// A linked cluster to bring to what the library has.
    to_renew: Option<NodeId>,
    /// Blocks to be saved to the library, with a name for them.
    to_library: Option<(String, Fragment)>,
    saving: Option<save_ui::Saving>,
    /// The open ports and settings of a cluster.
    outside: Option<outside_ui::Outside>,
    /// The open list of a setting on the face of a cluster.
    settings: setting_rows::Settings,
    /// The feedback wires of a design graph, as they are this frame.
    feedback: Vec<kangal_core::design_loop::engine::Feedback>,
    /// A wire offered as a feedback wire.
    offer: Option<feedback::Offer>,
    /// The open table of a catalogue.
    catalogue: Option<catalogue_ui::Table>,
    /// The open macro of a block.
    script: Option<macro_ui::Script>,
    cam: Camera,
    fit_asked: bool,
    /// By a button or key, not by opening a graph.
    fit_by_hand: bool,
    /// The inspector opened over the selected block.
    uncover: bool,
    selected: BTreeSet<NodeId>,
    drag: Drag,
    finder: Option<finder::Finder>,
    report: Option<Cached>,
    /// The graph as the session last had it: the same `Arc` until it changes,
    /// so what is made of it is kept by looking at the pointer.
    shared: Arc<GraphDoc>,
    /// The last profiling run (Profile), until the graph changes.
    profile: Option<GraphReport>,
    bufs: inspector::Buffers,
    /// A refused edit's reason and when it came.
    message: Option<(String, f64)>,
    rect: Rect,
    hovered: bool,
    /// What the context menu was opened on.
    menu_at: Option<Hit>,
    /// The wires as drawn last frame, and those the context menu was opened
    /// on.
    wires: wiring::Wires,
    menu_wires: Vec<wiring::Branch>,
    /// The nodes as drawn last frame (tests find ports through them).
    boxes: Vec<NodeBox>,
    /// The last copied nodes; kept when another graph opens.
    clipboard: Option<Fragment>,
    /// Each block shows how long it took.
    pub(crate) times: bool,
    /// Blocks to be stored in a file, with a name for it.
    to_file: Option<(String, Fragment)>,
    /// Something of the part dropped here (graph units), or the selection
    /// (None), waiting to become blocks.
    dropped: Option<(Option<Source>, Pos2)>,
    /// How the canvas and the 3D view share the window.
    pub(crate) fill: panel::Fill,
    /// The canvas was opened within the Artisan workbench: leaving the
    /// workbench closes it.
    in_workbench: bool,
    /// The graph changed this frame: the window updates the part as a
    /// long operation (`take_update`), on a worker behind the progress
    /// dialog, never in the frame (docs/design/long-operations.md).
    update_asked: bool,
    /// A slider is dragged and the part does not keep up: its update waits
    /// until the slider is let go.
    update_held: bool,
    /// How long the last update of the part took, in seconds.
    last_update: f64,
    /// The open entries of a drop-down block.
    choice: Option<faces::Choice>,
    /// The name, title or note being typed.
    typing: Option<labels::Typing>,
    /// What the blocks show in the 3D view.
    preview: preview::Preview,
    /// The pixels a millimetre has in the 3D view.
    zoom_of_view: f64,
    /// The notes as drawn last frame.
    notes: Vec<Rect>,
    /// The group title or note the context menu was opened on.
    menu_label: Option<labels::Label>,
}

impl Default for ArtisanCanvas {
    fn default() -> Self {
        ArtisanCanvas {
            home: None,
            inside: Vec::new(),
            drawer: Default::default(),
            to_place: None,
            to_renew: None,
            to_library: None,
            saving: None,
            outside: None,
            settings: Default::default(),
            feedback: Vec::new(),
            offer: None,
            catalogue: None,
            script: None,
            cam: Camera {
                origin: Pos2::ZERO,
                pan: egui::vec2(40.0, 40.0),
                zoom: 1.0,
            },
            fit_asked: false,
            fit_by_hand: false,
            uncover: false,
            selected: BTreeSet::new(),
            drag: Drag::None,
            finder: None,
            report: None,
            shared: Default::default(),
            profile: None,
            bufs: Default::default(),
            message: None,
            rect: Rect::NOTHING,
            hovered: false,
            menu_at: None,
            wires: Default::default(),
            menu_wires: Vec::new(),
            boxes: Vec::new(),
            update_asked: false,
            update_held: false,
            last_update: 0.0,
            choice: None,
            typing: None,
            preview: Default::default(),
            zoom_of_view: 1.0,
            notes: Vec::new(),
            menu_label: None,
            clipboard: None,
            to_file: None,
            times: true,
            dropped: None,
            fill: Default::default(),
            in_workbench: false,
        }
    }
}

impl ArtisanCanvas {
    /// The graph shown, if the canvas is open.
    #[cfg(test)]
    pub fn feature(&self) -> Option<FeatureId> {
        self.home?.feature()
    }

    /// Whether a graph is open and its canvas is drawn.
    pub fn is_open(&self) -> bool {
        self.home.is_some() && self.fill != panel::Fill::Strip
    }

    /// Whether it shows a design graph.
    fn is_design(&self) -> bool {
        self.home.is_some_and(Home::is_design)
    }

    /// Opens the canvas on the graph of `id`: its edits from now on are one
    /// Undo step.
    pub fn open(&mut self, session: &mut Session, id: FeatureId) {
        if self.home == Some(Home::Part(id)) {
            return;
        }
        self.end_edits(session);
        session.begin_artisan_edits(id);
        *self = ArtisanCanvas {
            in_workbench: session.in_artisan(),
            // What its blocks hold is not known yet.
            update_asked: session.artisan(id).is_ok_and(|a| a.results.from_file),
            ..self.fresh(Home::Part(id))
        };
    }

    /// Shows the design graph in front; its edits are undone one by one.
    fn open_design(&mut self, session: &mut Session, home: Home) {
        if self.home != Some(home) {
            self.end_edits(session);
            *self = self.fresh(home);
        }
    }

    /// A canvas for `home` with what the user set on this one.
    fn fresh(&mut self, home: Home) -> ArtisanCanvas {
        ArtisanCanvas {
            home: Some(home),
            fit_asked: true,
            clipboard: self.clipboard.take(),
            times: self.times,
            fill: self.fill,
            drawer: std::mem::take(&mut self.drawer),
            ..ArtisanCanvas::default()
        }
    }

    /// The edits of a graph in a part end with it: one Undo step.
    fn end_edits(&mut self, session: &mut Session) {
        if self.home.take().is_some_and(|h| !h.is_design()) {
            session.set_graph_inside(&[]);
            session.end_artisan_edits();
        }
    }

    /// Closes the canvas: the next edit is an Undo step of its own again.
    pub fn close(&mut self, session: &mut Session) {
        self.end_edits(session);
        *self = ArtisanCanvas {
            clipboard: self.clipboard.take(),
            times: self.times,
            fill: self.fill,
            drawer: std::mem::take(&mut self.drawer),
            update_asked: self.update_asked,
            ..ArtisanCanvas::default()
        };
    }

    /// Whether the graph changed since the last call: the part waits for
    /// an update, which the window runs as a long operation.
    pub fn take_update(&mut self) -> bool {
        std::mem::take(&mut self.update_asked)
    }

    /// The keyboard belongs to the canvas (the pointer is over it or the
    /// finder is open): the window's shortcuts other than Undo and Redo
    /// leave it alone.
    pub fn takes_keys(&self) -> bool {
        self.home.is_some() && (self.hovered || self.finder.is_some())
    }

    /// The canvas area as drawn last frame.
    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// The last refused edit's reason, while it shows.
    #[cfg(test)]
    pub fn message(&self) -> Option<&str> {
        self.message.as_ref().map(|(t, _)| t.as_str())
    }

    /// Shows the whole graph in the next frame, as Fit does.
    #[cfg(all(test, feature = "snapshots"))]
    pub fn show_all(&mut self) {
        self.fit_asked = true;
    }

    /// The selected nodes.
    #[cfg(test)]
    pub fn selected(&self) -> &BTreeSet<NodeId> {
        &self.selected
    }

    /// The copied nodes.
    #[cfg(test)]
    pub fn clipboard(&self) -> Option<&Fragment> {
        self.clipboard.as_ref()
    }

    /// Copies the selected nodes (with the wires among them and where they
    /// are drawn). Returns the copy as text for the system clipboard.
    fn copy(&mut self, graph: &GraphDoc) -> Option<String> {
        let f = self.selection(graph)?;
        let text = serde_json::to_string(&f).ok();
        self.clipboard = Some(f);
        text
    }

    /// The selected nodes as they are drawn, with the wires among them.
    fn selection(&self, graph: &GraphDoc) -> Option<Fragment> {
        let ids: Vec<NodeId> = self.selected.iter().copied().collect();
        let mut f = Fragment::of(graph, &ids);
        if f.is_empty() {
            return None;
        }
        let at = view::positions(graph);
        for n in &f.nodes {
            if let Some(p) = at.get(&n.id) {
                f.positions.insert(n.id, [p.x, p.y]);
            }
        }
        Some(f)
    }

    /// The edit that pastes the copy (or a copy given as text) with its
    /// top left corner at `at` (graph units).
    fn paste(&self, text: Option<&str>, at: Pos2) -> Option<ArtisanEdit> {
        let parsed = text
            .and_then(|t| serde_json::from_str::<Fragment>(t).ok())
            .filter(|f| !f.is_empty());
        let fragment = parsed.or_else(|| self.clipboard.clone())?;
        let corner = fragment.corner();
        let offset = corner.map_or([0.0, 0.0], |[x, y]| {
            [(at.x - x).round(), (at.y - y).round()]
        });
        Some(ArtisanEdit::Paste { fragment, offset })
    }

    /// Where port `port` of `node` was drawn last frame (an output when
    /// `output`), on screen.
    #[cfg(test)]
    pub fn port_screen(&self, node: NodeId, port: &str, output: bool) -> Option<Pos2> {
        view::find_port(&self.boxes, &PortRef::new(node, port), output).map(|p| p.at)
    }

    /// Where node `node` was drawn last frame, on screen.
    #[cfg(test)]
    pub fn node_screen(&self, node: NodeId) -> Option<Rect> {
        self.boxes.iter().find(|b| b.id == node).map(|b| b.rect)
    }

    /// `now` shared: compared once a frame, copied only when it changed.
    fn share(&mut self, now: &GraphDoc) -> Arc<GraphDoc> {
        if *self.shared != *now {
            self.shared = Arc::new(now.clone());
        }
        self.shared.clone()
    }

    fn refresh_report(
        &mut self,
        session: &Session,
        home: Home,
        graph: &Arc<GraphDoc>,
        results: &home::Seen,
    ) {
        if self.update_asked {
            // The update about to run runs the blocks.
            return;
        }
        if let Some(c) = &mut self.report {
            // Blocks moved about leave the report as it is.
            let same = Arc::ptr_eq(&c.graph, graph) || c.graph.graph == graph.graph;
            if same {
                c.graph = graph.clone();
                if c.results == *results {
                    return;
                }
            } else {
                self.profile = None;
            }
        }
        self.report = Some(Cached {
            graph: graph.clone(),
            results: results.clone(),
            report: kangal_core::artisan::at_once(|| home.report(session, &self.inside)),
            marked: None,
        });
    }

    /// Moves the graph so that the selected block, covered as the inspector
    /// opened beside it, shows again.
    fn uncover_selected(&mut self, rect: Rect) {
        let mut of = self.boxes.iter().filter(|b| self.selected.contains(&b.id));
        let hidden = of
            .next()
            .map_or(0.0, |b| b.rect.right() + MARGIN - rect.right());
        self.cam.pan.x -= hidden.max(0.0);
    }

    /// The canvas area: navigation, picking, dragging, the finder, painting.
    fn canvas(
        &mut self,
        ui: &mut egui::Ui,
        session: &Session,
        graph: &GraphDoc,
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) {
        let lang = session.lang;
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        // An id of its own: the inspector folding between the two clicks of
        // a double click must not make it another widget.
        let id = egui::Id::unique("artisan_canvas_area");
        let resp = ui.interact(rect, id, Sense::click_and_drag());
        let narrower = rect.right() < self.rect.right() - 1.0;
        self.rect = rect;
        self.cam.origin = rect.min;
        self.uncover |= narrower && self.selected.len() == 1;
        if self.uncover && !ui.input(|i| i.pointer.any_down()) {
            self.uncover = false;
            self.uncover_selected(rect);
        }
        if self.fit_asked && rect.width() > 40.0 && rect.height() > 40.0 {
            self.fit(graph, rect);
            self.fit_asked = false;
        }
        self.hovered = ui.rect_contains_pointer(rect);
        let pointer = resp
            .hover_pos()
            .or_else(|| ui.input(|i| i.pointer.latest_pos()));
        let (space, modifiers) = ui.input(|i| (i.key_down(Key::Space), i.modifiers));

        self.cam.navigate(ui, &resp, self.drag == Drag::Pan);

        let moving = match self.drag {
            Drag::Nodes(_) => self.selected.clone(),
            _ => BTreeSet::new(),
        };
        let moved = self.moved(graph, modifiers);
        let boxes = view::boxes(graph, &self.cam, &moving, moved);

        // A drag starts: what is under the press decides what it does.
        if resp.drag_started_by(PointerButton::Primary) {
            let origin = ui
                .input(|i| i.pointer.press_origin())
                .or(pointer)
                .unwrap_or(rect.center());
            self.drag = if space {
                Drag::Pan
            } else if let Some(n) = self.slider_at(&boxes, graph, origin) {
                Drag::Slide(n)
            } else if let Some(drag) = self.drag_label(graph, &boxes, origin) {
                drag
            } else {
                match view::hit(&boxes, origin) {
                    Hit::Output(from) => Drag::Wire {
                        from,
                        detached: None,
                        start: None,
                    },
                    Hit::Input(to) => match self.wired_into(graph, &to).pop() {
                        Some(from) => Drag::Wire {
                            from,
                            detached: Some(to),
                            start: None,
                        },
                        None => Drag::WireBack(to),
                    },
                    Hit::Node(n) => {
                        if !self.selected.contains(&n) {
                            if !modifiers.shift {
                                self.selected.clear();
                            }
                            self.selected.insert(n);
                        }
                        Drag::Nodes(Vec2::ZERO)
                    }
                    Hit::Empty => {
                        let branch = self.branch_off(origin).filter(|_| !modifiers.shift);
                        branch.unwrap_or(Drag::Box {
                            start: origin,
                            additive: modifiers.shift,
                        })
                    }
                }
            };
        }
        if let Drag::Nodes(d) | Drag::Note(_, d) = &mut self.drag {
            if resp.dragged_by(PointerButton::Primary) {
                *d += resp.drag_delta() / self.cam.zoom;
            }
        }
        let target = pointer.map_or(Hit::Empty, |p| view::hit(&boxes, p));
        self.slide(ui, graph, &boxes, batches);
        if resp.drag_stopped() {
            let moved = self.moved(graph, modifiers);
            let drag = match std::mem::take(&mut self.drag) {
                // As it was drawn.
                Drag::Nodes(_) => Drag::Nodes(moved),
                other => other,
            };
            self.drop(drag, &target, graph, modifiers, pointer, &boxes, batches);
        }

        // Clicks.
        if resp.clicked() {
            let hit = pointer.map_or(Hit::Empty, |p| view::hit(&boxes, p));
            let node = match &hit {
                Hit::Node(n) => Some(*n),
                Hit::Input(p) | Hit::Output(p) => Some(p.node),
                Hit::Empty => None,
            };
            if let Some(p) = pointer {
                self.click_face(&boxes, graph, p, batches);
                self.click_setting(&boxes, graph, p, batches);
            }
            match node {
                Some(n) if modifiers.shift => {
                    if !self.selected.remove(&n) {
                        self.selected.insert(n);
                    }
                }
                Some(n) => self.selected = BTreeSet::from([n]),
                None if !modifiers.shift => self.selected.clear(),
                None => {}
            }
        }
        if resp.secondary_clicked() {
            self.menu_at = pointer.map(|p| view::hit(&boxes, p));
            let on_label = pointer.filter(|_| self.menu_at == Some(Hit::Empty));
            self.menu_label = on_label.and_then(|p| self.label_at(graph, &boxes, p));
            let near = on_label.map_or(Vec::new(), |p| self.wires.at(p, &self.cam));
            self.menu_wires = near.into_iter().cloned().collect();
        }
        let (menu_at, menu_label) = (self.menu_at.clone(), self.menu_label);
        resp.context_menu(|ui| {
            if let Some(label) = menu_label {
                self.label_menu(ui, lang, graph, label, batches);
            } else if let Some(hit) = &menu_at {
                self.context_menu(ui, lang, graph, hit, batches);
            }
        });
        if resp.double_clicked() {
            self.double_click(graph, &boxes, pointer.unwrap_or(rect.center()));
        }

        // Keys, while the pointer is over the canvas and nothing types.
        if self.hovered && self.finder.is_none() && !ui.ctx().egui_wants_keyboard_input() {
            let (tab, delete, esc, all, home) = ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, Key::Tab),
                    i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
                    i.key_pressed(Key::Escape),
                    i.consume_key(egui::Modifiers::COMMAND, Key::A),
                    i.key_pressed(Key::Home),
                )
            });
            // Ctrl+C and Ctrl+V come as clipboard events (the text of a
            // paste with them), or as keys where there is no clipboard.
            let (copy, paste) = ui.input_mut(|i| {
                let mut copy = i.consume_key(egui::Modifiers::COMMAND, Key::C);
                let mut paste: Option<Option<String>> = i
                    .consume_key(egui::Modifiers::COMMAND, Key::V)
                    .then_some(None);
                i.events.retain(|e| match e {
                    egui::Event::Copy => {
                        copy = true;
                        false
                    }
                    egui::Event::Paste(t) => {
                        paste = Some(Some(t.clone()));
                        false
                    }
                    _ => true,
                });
                (copy, paste)
            });
            if copy {
                if let Some(text) = self.copy(graph) {
                    ui.ctx().copy_text(text);
                }
            }
            if let Some(text) = paste {
                let p = pointer
                    .filter(|p| rect.contains(*p))
                    .unwrap_or(rect.center());
                if let Some(e) = self.paste(text.as_deref(), self.cam.to_graph(p)) {
                    batches.push(vec![e]);
                }
            }
            if tab {
                let p = pointer
                    .filter(|p| rect.contains(*p))
                    .unwrap_or(rect.center());
                self.finder = Some(finder::Finder::new(self.cam.to_graph(p), p));
            }
            if delete && !self.selected.is_empty() {
                batches.push(
                    self.selected
                        .iter()
                        .map(|n| ArtisanEdit::RemoveNode { node: *n })
                        .collect(),
                );
            }
            if esc {
                self.selected.clear();
            }
            if all {
                self.selected = graph.graph.nodes.iter().map(|n| n.id).collect();
            }
            if home {
                self.ask_fit();
            }
        }
        self.selected.retain(|n| graph.graph.node(*n).is_some());

        self.show_choice(ui, graph, batches);
        self.show_typing(ui, graph, batches);

        // The finder.
        if let (Some(f), Some(home)) = (&mut self.finder, self.home) {
            match finder::show(ui.ctx(), f, home, session.block_library(), lang) {
                finder::FinderOutcome::Open => {}
                finder::FinderOutcome::Closed => self.finder = None,
                finder::FinderOutcome::Own(id) => {
                    self.to_place = Some((id, f.at_graph));
                    self.finder = None;
                }
                finder::FinderOutcome::Make(r) => {
                    batches.push(recipe_edits(&r, f.at_graph));
                    self.finder = None;
                }
                finder::FinderOutcome::Add(ty) => {
                    let at = f.at_graph;
                    batches.push(vec![ArtisanEdit::AddNode {
                        ty: ty.to_owned(),
                        at: Some([at.x, at.y]),
                    }]);
                    self.finder = None;
                }
            }
        }

        // Boxes again when the drag moved this frame.
        let still = match self.drag {
            Drag::Nodes(_) => self.selected.clone(),
            _ => BTreeSet::new(),
        };
        let now = self.moved(graph, modifiers);
        let boxes = if still == moving && now == moved {
            boxes
        } else {
            view::boxes(graph, &self.cam, &still, now)
        };
        self.route_wires(graph, &boxes);
        if self.wires.is_rough() {
            ui.ctx().request_repaint();
        }
        self.paint(ui, lang, graph, &boxes, pointer, &target);
        self.paint_notes(ui, graph);
        if self.drag == Drag::None {
            self.tooltip(resp, lang, graph, &boxes, &target);
        }
        self.boxes = boxes;
    }
}
