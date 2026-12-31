// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which features, solids and sketches a session shows, and in what way.

use super::{Session, ShownElement, ShownSketch, Visible};
use crate::command::BodiesInSketch;
use crate::doc::{FeatureId, FeatureKind};
use crate::workbench::WorkbenchId;

impl Session {
    /// The body the current preview is drawn instead of (a dress-up
    /// feature previews the whole changed body); `None` when the preview is
    /// drawn over the model, or there is none.
    pub fn preview_replaces(&self) -> Option<FeatureId> {
        self.preview.as_ref()?;
        self.active.as_ref()?.preview_replaces(&self.cx)
    }

    /// The coloured surface of a preview drawn instead of a body (a result
    /// of an analysis): a front end draws it as the faces of that body, in
    /// place of those of the preview. `None`: it has no colours.
    pub fn preview_colours(&self) -> Option<std::sync::Arc<Vec<crate::command::Shaded>>> {
        self.preview_replaces()?;
        Some(self.command_overlay().shaded).filter(|s| !s.is_empty())
    }

    /// The exact solid the shown preview was made from, when the command keeps
    /// it (a dress-up: the body OK commits); `None` when there is no preview
    /// or it is a mesh only. Its exact volume is the committed one, where the
    /// preview mesh is a 64-segment approximation.
    pub fn preview_solid(&self) -> Option<&kangal_kernel::brep::Solid> {
        self.preview.as_ref()?;
        self.active.as_ref()?.preview_solid()
    }

    /// Whether the shown preview is drawn instead of the stored body
    /// `feature`: a dress-up previews the whole changed body, and a feature
    /// being redefined is drawn as its preview. The edges picked on the
    /// stored body are then not drawn on it (they stay in the dialog's box).
    pub fn preview_shows_instead(&self, feature: FeatureId) -> bool {
        self.preview.is_some()
            && (self.editing() == Some(feature) || self.preview_replaces() == Some(feature))
    }

    /// Is the no-show space what the 3D view shows (Swap Visible Space)? Only
    /// in Part Design: the Sketcher always shows the shown space.
    pub fn space_swapped(&self) -> bool {
        self.cx.display.swapped && self.cx.workbench == WorkbenchId::PartDesign
    }

    /// Does the visible space contain an element whose hidden flag is
    /// `hidden`? The shown space holds the shown elements; swapped, the
    /// hidden ones. The one place this is decided.
    pub fn space_shows(&self, hidden: bool) -> bool {
        hidden == self.space_swapped()
    }

    /// Is feature `id` in the visible space (drawn, and pickable in the 3D
    /// view)?
    pub fn is_shown(&self, id: FeatureId) -> bool {
        self.cx
            .doc
            .feature(id)
            .is_some_and(|f| self.space_shows(f.hidden))
            && !self.isolated_away(id)
    }

    /// How the bodies are drawn now: as the sketcher's setting says while a
    /// sketch is edited, else in full.
    fn bodies_in_sketch(&self) -> BodiesInSketch {
        match self.cx.active_sketch {
            Some(_) => self.cx.grid.bodies,
            None => BodiesInSketch::Full,
        }
    }

    /// Is the solid of the view made by `id` drawn? The rule `visible`
    /// draws by, for what else looks at the drawn solids (what hides a
    /// point, where a middle click centres). A solid that is not of a
    /// feature of the document (a product's component, the other
    /// components of a part edited in context) is drawn.
    pub fn shows_solid(&self, id: FeatureId) -> bool {
        if self.isolated_away(id)
            || self.is_left_out(id)
            || self.bodies_in_sketch() == BodiesInSketch::Hidden
        {
            return false;
        }
        let doc = &self.cx.doc;
        // An instance hidden in a product (Hide/Show).
        if self.assembly.hidden.contains(&crate::product::part_of(id))
            && doc.is_product()
            && !crate::product::is_context_item(id)
        {
            return false;
        }
        let hidden = |id: FeatureId| doc.feature(id).is_some_and(|f| !self.space_shows(f.hidden));
        // A sheet, wire or points of a hidden geometrical set is hidden
        // with it (features.md §16).
        let in_hidden_set = doc
            .container_of(id)
            .filter(|&c| c != id && doc.is_set(c))
            .is_some_and(hidden);
        !hidden(id) && !in_hidden_set
    }

    /// The shapes the running command draws instead of the document's
    /// (`Command::scene`). They are looked at, not picked.
    pub fn scene(&self) -> Option<&crate::command::Scene> {
        self.active.as_ref()?.scene()
    }

    /// What the 3D view shows: the one rule every front end draws by
    /// (the GPU and painter paths of the GUI, the MCP picture). In Shading
    /// with Material a face without a colour of its own is drawn in its
    /// material's (docs/design/materials.md).
    pub fn visible(&self) -> Visible<'_> {
        if let Some(scene) = self.scene() {
            return Visible {
                solids: scene.shapes.iter().collect(),
                solid_looks: scene.looks.clone(),
                solid_lines: scene.lines.clone(),
                replaced: Vec::new(),
                planes: Vec::new(),
                origin_axes: false,
                plane_squares: false,
                sketches: Vec::new(),
                preview: None,
                preview_through: false,
                elements: Vec::new(),
            };
        }
        let mut v = self.visible_unresolved();
        let style = self.cx.render_style();
        let pale = self.bodies_in_sketch() == BodiesInSketch::Pale;
        if style.material || style.transparency > 0 || pale {
            let mut left = u32::from(100 - style.transparency.min(100));
            if pale {
                left = left * u32::from(BodiesInSketch::PALE) / 100;
            }
            for look in v.solid_looks.iter_mut().flatten() {
                if style.material {
                    *look = look.with_material();
                }
                look.opacity = (u32::from(look.opacity) * left / 100) as u8;
            }
        }
        v
    }

    /// [`Self::visible`] before the view mode chooses the colours: what a
    /// product or a part edited in context takes from a part, so that the
    /// mode of the view showing it decides.
    pub(crate) fn visible_unresolved(&self) -> Visible<'_> {
        let doc = &self.cx.doc;
        let preview = self.preview.as_ref();
        // The feature being redefined, and the body a dress-up previews as a
        // whole, are drawn as the preview instead.
        let edited = preview.and(self.editing());
        let replaced_body = self.preview_replaces();
        let replaces_all = replaced_body.is_some()
            && (self.active.as_ref()).is_some_and(|c| c.preview_replaces_all());
        // A running Properties dialog shows its draft instead of the stored table.
        let graphics = self
            .active
            .as_ref()
            .and_then(|c| c.graphics_preview())
            .unwrap_or(&doc.state.graphics);
        let mut solids = Vec::new();
        let mut solid_looks = Vec::new();
        let mut solid_lines = Vec::new();
        let mut replaced = Vec::new();
        let product = doc.is_product();
        let sides = self.shown_sides();
        for (k, shape) in self.cx.build.shapes.iter().enumerate() {
            if !self.shows_solid(shape.feature) {
                continue;
            }
            let own = Some(shape.feature);
            if replaces_all || edited == own || replaced_body == own {
                replaced.push(shape);
            } else {
                solids.push(shape);
                solid_lines.push(graphics.line_look(shape.feature));
                // A product's solids look as in their parts; the other
                // components of a part edited in context are dimmed.
                let context = self
                    .context
                    .as_ref()
                    .and_then(|c| c.looks_of(shape.feature));
                match self.assembly.looks.get(k).filter(|_| product).or(context) {
                    Some(looks) => solid_looks.push(looks.clone()),
                    None => {
                        let of_body = doc.state.materials.of_body(shape.feature);
                        let material = of_body.map(|m| m.color);
                        let mut looks = graphics.looks(shape.feature, &shape.named());
                        looks.iter_mut().for_each(|l| l.material = material);
                        solid_looks.push(looks);
                    }
                }
                if let (Some(sides), Some(looks)) = (&sides, solid_looks.last_mut()) {
                    self.look_of_sides(shape, sides, looks);
                }
            }
        }
        let mut planes = Vec::new();
        let mut sketches = Vec::new();
        let mut elements = Vec::new();
        let extent = crate::reference::part_extent(&self.cx);
        // No document open: the stand-in's part is not shown.
        let features = if self.blank {
            &[][..]
        } else {
            &doc.state.features[..]
        };
        for f in features {
            match &f.kind {
                FeatureKind::Plane(plane) if self.is_shown(f.id) => planes.push((f.id, *plane)),
                // Hiding a geometrical set hides its members (features.md §16).
                kind if kind.is_reference_element()
                    && self.space_shows(doc.hidden_in_set(f.id))
                    && !self.isolated_away(f.id)
                    && edited != Some(f.id) =>
                {
                    if let Some(geometry) = self.cx.build.resolved(f.id) {
                        let corners = match geometry {
                            crate::reference::Resolved::Plane(p) => {
                                let (centre, half) = extent;
                                let n = p.normal();
                                let c = centre - n * n.dot(centre - p.origin);
                                Some(
                                    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                                        .map(|(u, v)| c + p.x * (u * half) + p.y * (v * half)),
                                )
                            }
                            _ => None,
                        };
                        elements.push(ShownElement {
                            id: f.id,
                            geometry,
                            corners,
                            look: graphics.line_look(f.id),
                        });
                    }
                }
                FeatureKind::Sketch(sketch) if self.sketch_shown(f.id, doc.hidden_in_set(f.id)) => {
                    if let Some(plane) = self.cx.sketch_plane(f.id) {
                        sketches.push(ShownSketch {
                            id: f.id,
                            sketch,
                            plane,
                            look: graphics.line_look(f.id),
                            active: self.cx.active_sketch == Some(f.id),
                        });
                    }
                }
                _ => {}
            }
        }
        // What the other components of the product show, while the part is
        // edited in context.
        if let Some(scene) = &self.context {
            let shown = scene.elements.iter().filter(|e| !self.isolated_away(e.id));
            elements.extend(shown.map(|e| ShownElement {
                id: e.id,
                geometry: e.geometry,
                corners: e.corners,
                look: e.look,
            }));
            let shown = scene.sketches.iter().filter(|k| !self.isolated_away(k.id));
            sketches.extend(shown.map(|k| ShownSketch {
                id: k.id,
                sketch: &k.sketch,
                plane: k.plane,
                look: k.look,
                active: false,
            }));
        }
        Visible {
            solids,
            solid_looks,
            solid_lines,
            replaced,
            planes,
            origin_axes: !self.blank
                && !product
                && self.space_shows(doc.state.origin_axes_hidden)
                && self.cx.options.origin_display.has_axes(),
            plane_squares: self.cx.options.origin_display.has_squares(),
            sketches,
            preview,
            preview_through: preview.is_some() && replaced_body.is_none(),
            elements,
        }
    }
}
