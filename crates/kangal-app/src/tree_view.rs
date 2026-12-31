// SPDX-License-Identifier: AGPL-3.0-or-later
//! The specification tree as the user wants it (docs/design/
//! interface-customize.md, "Tree"): which rows it lists and in what order,
//! the commands that open and close its branches, following the selection,
//! and lines along the branches. Where it stands and how wide it is says
//! tree_room.rs. The rows themselves are built and drawn by app/tree.rs,
//! product_tree.rs, drawing_tree.rs and analysis_tree.rs.

use super::tree_params::ParamNode;
use super::App;
use eframe::egui;
use kangal_core::doc::{FeatureId, FeatureKind};
use kangal_core::interface::tree::{RowClass, TreeRow};
use kangal_core::interface::TreeAction;
use kangal_core::sketch_tree::SketchNode;

/// The text size the tree is laid out for (row `tree_text`).
const TEXT_SIZE: f32 = 14.0;
/// How much of the text's colour lies over the view behind the row under the
/// mouse.
const VEIL: f32 = 0.15;
/// How much of the text's colour weak text has over a colour of the user's.
const WEAK: f32 = 0.7;

/// What app/tree.rs knows of a row beyond its feature and depth.
pub(super) struct RowParts<'a> {
    pub frame: bool,
    pub param: Option<ParamNode>,
    pub sketch: Option<&'a (SketchNode, String)>,
    pub material: bool,
}

fn param_class(node: ParamNode) -> RowClass {
    match node {
        ParamNode::Parameters | ParamNode::Folder(_) | ParamNode::User(_) => RowClass::Parameters,
        _ => RowClass::Relations,
    }
}

fn sketch_class(node: SketchNode) -> RowClass {
    match node {
        SketchNode::Constraints | SketchNode::Constraint(_) => RowClass::SketchConstraint,
        _ => RowClass::SketchGeometry,
    }
}

impl App {
    /// How much larger than its layout the tree is drawn: the text size of
    /// the user and the zoom with Ctrl + wheel.
    pub(super) fn tree_scale(&self) -> f32 {
        let size = self.session.interface().number("tree_text") as f32;
        self.tree_zoom * size / TEXT_SIZE
    }

    /// The rows of a part's tree to draw, as indices, for the user's choice
    /// of rows and order.
    pub(super) fn arranged_rows<'a>(
        &self,
        rows: &[(Option<FeatureId>, usize)],
        parts: impl Fn(usize) -> RowParts<'a>,
    ) -> Vec<usize> {
        let interface = self.session.interface();
        if interface.standard_tree() {
            return (0..rows.len()).collect();
        }
        let doc = &self.session.cx.doc;
        let all: Vec<TreeRow> = rows
            .iter()
            .enumerate()
            .map(|(i, &(id, depth))| {
                let p = parts(i);
                let feature = id.and_then(|id| doc.feature(id));
                let class = if let Some(node) = p.param {
                    param_class(node)
                } else if let Some((node, _)) = p.sketch {
                    sketch_class(*node)
                } else if p.material {
                    RowClass::Material
                } else if p.frame {
                    RowClass::AxisPart
                } else {
                    match feature.map(|f| &f.kind) {
                        None => RowClass::Fixed,
                        Some(FeatureKind::Plane(_)) if depth == 1 => RowClass::Plane,
                        Some(_) => RowClass::Feature,
                    }
                };
                TreeRow {
                    depth,
                    class,
                    name: feature.map(|f| f.name.clone()).unwrap_or_default(),
                    kind: feature.map_or("", |f| crate::tree_icons::icon_id(&f.kind)),
                }
            })
            .collect();
        interface.tree_rows(&all)
    }

    /// Opens and closes branches as the last tree command said. A branch is
    /// the row before a deeper one; a sketch's rows open only with Expand All
    /// or a level that reaches them.
    pub(super) fn follow_tree_action(&mut self, rows: &[(Option<FeatureId>, usize)]) {
        let Some(action) = self.session.take_tree_action() else {
            return;
        };
        self.collapsed.clear();
        self.expanded_sketches.clear();
        let mut seen = Vec::new();
        for (i, &(id, depth)) in rows.iter().enumerate() {
            let branch = rows.get(i + 1).is_some_and(|next| next.1 > depth);
            // The rows under a sketch or an axis system carry its id again.
            if !branch || seen.contains(&id) {
                continue;
            }
            seen.push(id);
            let open = action.opens(depth);
            match id.filter(|f| self.session.cx.doc.sketch(*f).is_some()) {
                Some(sketch) if open => {
                    self.expanded_sketches.insert(sketch);
                }
                Some(_) => {}
                None if !open => {
                    self.collapsed.insert(id);
                }
                None => {}
            }
        }
    }

    /// The branches a new document starts with.
    pub(super) fn first_branches(&mut self) {
        let word = self.session.interface().choice("tree_depth");
        if let Some(TreeAction::Expand(levels)) = TreeAction::of_depth(word) {
            self.first_levels = Some(levels);
        }
    }

    /// With the row `tree_follow`, a feature selected since the last frame is
    /// shown in the tree: its branch opens and the tree scrolls to it.
    pub(super) fn follow_selection(&mut self) {
        if let Some(levels) = self.first_levels.take() {
            let action = Some(TreeAction::Expand(levels));
            self.session.interface_mut().ask_tree(action);
        }
        if !self.session.interface().flag("tree_follow") {
            return;
        }
        let selected = self.session.cx.selected_features().next();
        if selected != self.tree_followed {
            self.tree_followed = selected;
            if self.session.cx.tree_focus.is_none() {
                self.session.cx.tree_focus = selected;
            }
        }
    }

    /// A line along each branch above a row at `depth`, at the left of the
    /// cursor.
    pub(super) fn branch_lines(&self, ui: &egui::Ui, depth: usize, indent: f32, box_size: f32) {
        if self.session.interface().choice("tree_lines") != "branches" {
            return;
        }
        let color = ui.visuals().text_color().gamma_multiply(0.35);
        let stroke = egui::Stroke::new(1.0, color);
        let area = ui.max_rect();
        let left = ui.cursor().left();
        let height = ui.spacing().interact_size.y;
        for level in 0..depth {
            let x = left + level as f32 * indent + box_size / 2.0;
            let y = egui::Rangef::new(area.top(), area.top() + height);
            ui.painter().vline(x, y, stroke);
        }
    }

    /// Is there a tree to show? The study map stands in the place of the
    /// view and of the tree.
    pub(super) fn has_tree(&self) -> bool {
        let session = &self.session;
        self.picture.is_none()
            && session.cx.display.tree
            && session.has_document()
            && !session.shows_study_map()
    }

    /// The colour of the tree's text where the view is behind it; `None`: the
    /// window's own.
    pub(super) fn tree_text_color(&self) -> Option<egui::Color32> {
        if self.tree_on_panel {
            return None;
        }
        let palette = crate::viewport::palette(&self.session);
        // The window's text is dark with light colours, the view may not be.
        let light = self.session.theme() == kangal_core::interface::theme::Theme::Light;
        palette
            .text
            .or(light.then_some(egui::Color32::from_gray(210)))
    }

    /// Is the ground under the tree dark?
    pub(super) fn tree_is_dark(&self, ui: &egui::Ui) -> bool {
        if self.tree_on_panel {
            ui.visuals().dark_mode
        } else {
            !crate::viewport::palette_is_light(&self.session)
        }
    }

    /// Makes what `ui` writes straight on the view readable there. A
    /// selected row keeps the colours of the selection, which belong
    /// together, and the row under the mouse gets a veil over the view.
    pub(super) fn write_on_view(&self, ui: &mut egui::Ui) {
        let own = self.tree_text_color();
        let visuals = ui.visuals_mut();
        let own_colours = self.session.options().background.is_own();
        // The light theme has a grey of its own for the window.
        let fixed = visuals.weak_text_color.is_some() && own.is_some();
        if (own_colours || fixed) && !self.tree_on_panel {
            // Weak text is mixed with the colour of the window otherwise.
            let text = own.unwrap_or(visuals.widgets.inactive.text_color());
            visuals.weak_text_color = Some(text.gamma_multiply(WEAK));
        }
        let Some(text) = own else {
            return;
        };
        visuals.override_text_color = None;
        let w = &mut visuals.widgets;
        for state in [&mut w.noninteractive, &mut w.inactive] {
            state.fg_stroke.color = text;
        }
        for state in [&mut w.hovered, &mut w.active, &mut w.open] {
            state.fg_stroke.color = text;
            state.weak_bg_fill = text.gamma_multiply(VEIL);
        }
    }

    /// The name at the top of a tree, bold.
    pub(super) fn root_name(
        &self,
        ui: &egui::Ui,
        name: egui::RichText,
        selected: bool,
    ) -> egui::RichText {
        match self.tree_text_color() {
            Some(_) if selected => name.strong().color(ui.visuals().selection.stroke.color),
            Some(text) => name.strong().color(text),
            None => name.strong(),
        }
    }

    /// Behind the name at the top: the revision, the state and who has the
    /// document checked out, when it is in the open vault.
    pub(super) fn vault_label(&self, ui: &mut egui::Ui, text_size: f32) {
        let cx = &self.session.cx;
        let Some(status) = cx.vault.status.as_ref().filter(|_| cx.vault.open) else {
            return;
        };
        let line = status.line(cx.doc.state.properties.part_number.as_deref());
        let text = egui::RichText::new(line).size(text_size * 0.9).weak();
        ui.label(text);
    }

    /// Does the open product pin an older iteration of `document` than the
    /// vault's newest? The newest one's label.
    pub(super) fn newer_in_vault(&self, document: &str) -> Option<&str> {
        let vault = &self.session.cx.vault;
        let status = vault.status.as_ref().filter(|_| vault.open)?;
        let i = status.newer_ids.iter().position(|id| id == document)?;
        status.newer.get(i).map(|(_, _, newest)| newest.as_str())
    }

    /// Ctrl + wheel over the tree zooms the tree, not the model.
    pub(super) fn zoom_tree(&mut self, ctx: &egui::Context, tree: &egui::Response) {
        let zoom = ctx.input(|i| i.zoom_delta());
        if zoom != 1.0 && tree.contains_pointer() {
            self.tree_zoom = (self.tree_zoom * zoom).clamp(0.6, 2.5);
        }
    }
}
