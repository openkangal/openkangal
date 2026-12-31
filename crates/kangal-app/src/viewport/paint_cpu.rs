// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawing the scene with the egui painter, and the sketch being edited.

use super::*;

/// The colour of a sketch element by how far it is defined (the
/// diagnostic colours): white while free, green when fully defined, purple
/// when a redundant constraint touches it, red when a conflicting one does;
/// the user may choose others (`options/sketcher.rs`).
fn status_colour(session: &Session, status: Option<ElementStatus>, free: Color32) -> Color32 {
    kangal_core::options::sketcher::status_colour(session.options(), status)
        .map_or(free, |[r, g, b]| Color32::from_rgb(r, g, b))
}

/// Draws a sketch curve (a screen polyline) in the line style of its role:
/// solid standard, dashed construction, dash-dot axis.
fn paint_styled(painter: &egui::Painter, path: Vec<Pos2>, role: ElementRole, stroke: Stroke) {
    match role {
        ElementRole::Standard => {
            painter.add(Shape::line(path, stroke));
        }
        ElementRole::Construction => {
            painter.extend(crate::dashes::shapes(&path, &[5.0, 4.0], stroke));
        }
        ElementRole::Axis => {
            let pattern = [12.0, 3.0, 2.0, 3.0];
            painter.extend(crate::dashes::shapes(&path, &pattern, stroke));
        }
    }
}

/// The colour a triangle is painted with: a selected face is always in
/// `selected`, the selection colour; otherwise the face's graphic properties (docs/design/
/// graphic-properties.md) over the shape's base colour. A selected body has
/// the selection colour as its `base` and keeps it. The alpha is the base
/// alpha scaled by the opacity.
pub(super) fn face_paint(base: Color32, selected: Option<Color32>, look: FaceLook) -> Color32 {
    // Color32 keeps premultiplied channels: work on the straight ones.
    let [r, g, b, a] = base.to_srgba_unmultiplied();
    let [r, g, b] = if let Some(ink) = selected {
        [ink.r(), ink.g(), ink.b()]
    } else if base == SOLID {
        look.color.unwrap_or([r, g, b])
    } else {
        [r, g, b]
    };
    let alpha = (u32::from(a) * u32::from(look.opacity.min(100)) / 100) as u8;
    Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

/// The colour of the segments of each B-rep edge of a shown body: a
/// selected body is all in the selection colour; otherwise a wire's curves
/// in their own colour, a sheet's free edges in theirs, the other edges in
/// the view mode's edge colour. A curve whose thickness or type follows the
/// zoom is left out: it is drawn anew in every frame.
pub(super) fn edge_paint(
    session: &Session,
    shape: &Built,
    line: &kangal_core::graphics::LineLook,
    selected: bool,
) -> impl Fn(usize) -> Color32 {
    let kind = shape.solid.kind();
    let mut free = vec![false; shape.solid.edges.len()];
    if kind == Some(BodyKind::Sheet) {
        for e in shape.solid.free_edges() {
            free[e] = true;
        }
    }
    let edge = edge_color(session);
    let ink = selected_ink(session);
    let wire = match line_styles::follows_zoom(line) {
        true => Color32::TRANSPARENT,
        false if selected => ink,
        false => line_styles::color(line, WIRE),
    };
    // The style may show the sharp edges only, or the smooth ones only.
    let style = session.cx.render_style();
    let smooth = if style.edges == style.smooth_edges || kind == Some(BodyKind::Wire) {
        Vec::new()
    } else {
        kangal_core::kernel::shading::smooth_edges(&shape.solid)
    };
    move |e: usize| {
        let left_out = match smooth.get(e) {
            Some(true) => !style.smooth_edges,
            Some(false) => !style.edges,
            // No style asks: none is left out (but where curves on round
            // faces bring the layer of edges with them).
            None => style.isos > 0 && !style.any_edges() && kind != Some(BodyKind::Wire),
        };
        if left_out {
            Color32::TRANSPARENT
        } else if kind == Some(BodyKind::Wire) {
            wire
        } else if selected {
            ink
        } else if free.get(e) == Some(&true) {
            FREE_EDGE
        } else {
            edge
        }
    }
}

pub(super) fn entity_segments(e: &SketchEntity) -> Vec<[DVec2; 2]> {
    match *e {
        // A point is a segment of no length: picked and trapped as a point.
        SketchEntity::Point { p } => vec![[p, p]],
        _ => e.polyline().windows(2).map(|w| [w[0], w[1]]).collect(),
    }
}

pub(super) fn shade(base: Color32, light: f64, alpha: u8) -> Color32 {
    let f = 0.35 + 0.65 * light.clamp(0.0, 1.0);
    let c = |v: u8| (v as f64 * f) as u8;
    Color32::from_rgba_unmultiplied(c(base.r()), c(base.g()), c(base.b()), alpha)
}

impl Viewport {
    #[allow(clippy::too_many_arguments)] // the painter fallback; kept flat on purpose
    pub(super) fn push_mesh(
        &self,
        items: &mut Vec<(f64, Item)>,
        session: &Session,
        center: Pos2,
        mesh: &Mesh,
        kind: Option<BodyKind>,
        base: Color32,
        alpha: u8,
        edge: &dyn Fn(usize) -> Color32,
        outline: Color32,
        selected_faces: &[usize],
        looks: &[FaceLook],
        layer: u8,
    ) {
        let layers = layers(session, false);
        let section = &session.cx.view.section;
        let ink = selected_ink(session);
        let light = DVec3::new(0.35, 0.5, 0.8).normalize();
        let sheet = kind == Some(BodyKind::Sheet);
        for t in mesh.tris.iter().filter(|_| layers.faces) {
            // The painter cuts by whole triangles.
            if !section.keeps((t.p[0] + t.p[1] + t.p[2]) / 3.0, 0.0) {
                continue;
            }
            // A sheet shows both sides, the back one lit as seen; so does
            // a body cut open.
            let sheet = sheet || layers.cut;
            let normal = match (self.cam.facing(t.p[0], t.normal), sheet) {
                (true, _) => t.normal,
                (false, true) => -t.normal,
                (false, false) => continue,
            };
            let n = self.cam.rot * normal;
            let p = t.p.map(|p| self.cam.project(center, p));
            // Of faces that coincide the one made later is seen.
            let falls = n.x.hypot(n.y) / n.z.abs().max(1e-6);
            let back = kangal_core::face_layers::pixels_back(layer, falls) / self.cam.scale;
            let depth = (p[0].1 + p[1].1 + p[2].1) / 3.0 - back;
            let look = looks
                .get(t.face as usize)
                .copied()
                .unwrap_or(FaceLook::DEFAULT);
            let picked = selected_faces.contains(&(t.face as usize));
            let paint = face_paint(base, picked.then_some(ink), look);
            let alpha = (u32::from(alpha) * u32::from(look.opacity.min(100)) / 100) as u8;
            // A face that only hides has the colour of the background.
            let color = match layers.hiding && !picked {
                true => background(session)[1],
                false => shade(paint, n.dot(light), alpha),
            };
            items.push((depth, Item::Tri(p.map(|p| p.0), color)));
        }
        let bias = 2.0 / self.cam.scale;
        if outlines_round_faces(session) && kind.is_some() {
            let stroke = Stroke::new(1.3 * f32::from(session.cx.view.edge_width.max(1)), outline);
            for [a, b] in self.cam.outlines(&contour::bends(mesh)) {
                if section.keeps((a + b) / 2.0, bias) {
                    let (a, b) = (self.cam.project(center, a), self.cam.project(center, b));
                    items.push(((a.1 + b.1) / 2.0 + bias, Item::Line([a.0, b.0], stroke)));
                }
            }
        }
        // A wire's curves are drawn in every mode.
        let shown = layers.edges || kind == Some(BodyKind::Wire);
        for ([a, b], e) in mesh.edges.iter().zip(&mesh.edge_of).filter(|_| shown) {
            let color = edge(*e as usize);
            if color.a() == 0 || !section.keeps((*a + *b) / 2.0, bias) {
                continue;
            }
            let (a, b) = (self.cam.project(center, *a), self.cam.project(center, *b));
            let width = 1.3 * f32::from(session.cx.view.edge_width.max(1));
            items.push((
                (a.1 + b.1) / 2.0 + bias,
                Item::Line([a.0, b.0], Stroke::new(width, color)),
            ));
        }
    }

    /// Fallback without a GPU: depth-sorted triangles and lines on the egui
    /// painter. True: there was too much, and some bodies are boxes (plain.rs).
    pub(super) fn paint_scene_cpu(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
    ) -> bool {
        let shown = session.visible();
        let paint_selection = session.paints_selection();
        let selected = |id: FeatureId| session.cx.is_selected(id);
        let mut items: Vec<(f64, Item)> = Vec::new();
        let layers = kangal_core::face_layers::layers(&session.cx.doc, &shown.solids);
        let looks = shown.solid_looks.iter().zip(&shown.solid_lines);
        // The views beside each other are one picture of the window.
        let most = self.painted / session.cx.view.layout.count().max(1);
        let twice = session.cx.render_style().hidden_edges;
        let how = plain::painted(&shown.solids, most, twice);
        let mut plainer = how.iter().any(|h| *h != plain::How::Whole);
        let boxed = |bounds: Option<(DVec3, DVec3)>, ink: Color32, items: &mut Vec<(f64, Item)>| {
            for [a, b] in plain::box_of(bounds) {
                let (a, b) = (self.cam.project(center, a), self.cam.project(center, b));
                let line = Item::Line([a.0, b.0], Stroke::new(1.3, ink));
                items.push(((a.1 + b.1) / 2.0, line));
            }
        };
        let bodies = shown.solids.iter().zip(layers).zip(&how);
        for (((shape, layer), how), (looks, line)) in bodies.zip(looks) {
            let whole = paint_selection && selected(shape.feature);
            if *how != plain::How::Whole {
                if *how == plain::How::Box {
                    let ink = match whole {
                        true => selected_ink(session),
                        false => edge_color(session),
                    };
                    boxed(shape.mesh.bounds(), ink, &mut items);
                }
                continue;
            }
            let base = if whole { selected_ink(session) } else { SOLID };
            let faces = if paint_selection {
                selected_faces(session, shape)
            } else {
                Vec::new()
            };
            self.push_mesh(
                &mut items,
                session,
                center,
                &shape.mesh,
                shape.solid.kind(),
                base,
                255,
                &edge_paint(session, shape, line, whole),
                if whole { base } else { edge_color(session) },
                &faces,
                looks,
                layer,
            );
            // A curve with a thickness or a type of its own.
            if shape.solid.kind() == Some(BodyKind::Wire) && line_styles::follows_zoom(line) {
                let color = if whole {
                    selected_ink(session)
                } else {
                    line_styles::color(line, WIRE)
                };
                let stroke = Stroke::new(line_styles::stroke_width(line.width), color);
                let px = 1.0 / self.cam.scale;
                for [a, b] in line_styles::pieces(
                    shape.mesh.each_edge().map(|e| e.0).collect(),
                    line.line_type,
                    px,
                ) {
                    let (a, b) = (self.cam.project(center, a), self.cam.project(center, b));
                    let depth = (a.1 + b.1) / 2.0 + 2.0 * px;
                    items.push((depth, Item::Line([a.0, b.0], stroke)));
                }
            }
        }
        // A tool preview is drawn through the model, after everything else
        // (`Visible::preview_through`); a body preview is sorted with it.
        let mut through: Vec<(f64, Item)> = Vec::new();
        let heavy =
            |mesh: &Mesh| plain::painted_cost(mesh.tris.len(), mesh.edges.len(), false) > most / 4;
        if let Some(preview) = shown.preview.filter(|p| heavy(p)) {
            boxed(preview.bounds(), palette(session).preview, &mut through);
            plainer = true;
        } else if let Some(preview) = shown.preview {
            self.push_mesh(
                if shown.preview_through {
                    &mut through
                } else {
                    &mut items
                },
                session,
                center,
                preview,
                None,
                Color32::from_rgb(120, 200, 255),
                110,
                &|_| palette(session).preview,
                palette(session).preview,
                &[],
                &[],
                0,
            );
        }
        let bias = 2.0 / self.cam.scale;
        // In shaded modes a sketch line sorts behind faces at its depth; the
        // painter has no depth test, so a line inside a solid is only
        // approximately hidden (by the face centroids' order).
        let bias = if faces_hide(session) { -bias } else { bias };
        // The sketch being edited is drawn on top, with its line styles, by
        // paint_active_sketch.
        for sketch in shown.sketches.iter().filter(|s| !s.active) {
            let picked = session.cx.selected_elements(sketch.id);
            for element in &sketch.sketch.elements {
                if element.role == ElementRole::Construction {
                    continue;
                }
                let highlight = selected(sketch.id) || picked.contains(&element.id);
                let look = sketch.look;
                let color = if highlight {
                    selected_ink(session)
                } else {
                    line_styles::color(&look, palette(session).sketch)
                };
                let stroke = Stroke::new(line_styles::stroke_width(look.width), color);
                let px = 1.0 / self.cam.scale;
                let segments: Vec<[DVec3; 2]> = self
                    .curve_segments(session, center, &sketch.plane, &element.curve)
                    .into_iter()
                    .map(|[a, b]| [sketch.plane.point(a, 0.0), sketch.plane.point(b, 0.0)])
                    .collect();
                let pieces = line_styles::pieces(segments, look.line_type, px);
                for [a, b] in pieces {
                    let (a, b) = (self.cam.project(center, a), self.cam.project(center, b));
                    items.push(((a.1 + b.1) / 2.0 + bias, Item::Line([a.0, b.0], stroke)));
                }
            }
        }
        if session.cx.display.curvature_comb {
            let sag = session.cx.view.curve_sag(self.pixels_per_millimetre());
            for l in self
                .comb
                .lines(session, session.options().comb_scale as f64, sag)
                .iter()
            {
                let color = if l.envelope {
                    palette(session).comb
                } else {
                    COMB_TOOTH
                };
                let (a, b) = (
                    self.cam.project(center, l.from),
                    self.cam.project(center, l.to),
                );
                items.push((
                    (a.1 + b.1) / 2.0 + bias,
                    Item::Line([a.0, b.0], Stroke::new(1.0, color)),
                ));
            }
        }
        items.sort_by(|a, b| a.0.total_cmp(&b.0));
        through.sort_by(|a, b| a.0.total_cmp(&b.0));
        items.extend(through);

        let mut shapes: Vec<Shape> = Vec::new();
        let mut batch = egui::Mesh::default();
        for (_, item) in items {
            match item {
                Item::Tri(p, color) => {
                    let i = batch.vertices.len() as u32;
                    p.iter().for_each(|&p| batch.colored_vertex(p, color));
                    batch.add_triangle(i, i + 1, i + 2);
                }
                Item::Line(p, stroke) => {
                    if !batch.is_empty() {
                        shapes.push(Shape::mesh(std::mem::take(&mut batch)));
                    }
                    shapes.push(Shape::line_segment(p, stroke));
                }
            }
        }
        if !batch.is_empty() {
            shapes.push(Shape::mesh(batch));
        }
        painter.extend(shapes);

        // The origin's plane symbols and arrows over the scene, cut where a
        // solid hides them (the painter has no depth test).
        let symbol = |a: DVec3, b: DVec3, stroke: Stroke, slack: f64| {
            for [p, q] in self.pieces_before(session, center, [a, b], slack) {
                painter.line_segment(
                    [self.cam.project(center, p).0, self.cam.project(center, q).0],
                    stroke,
                );
            }
        };
        for (id, plane) in &shown.planes {
            let color = if selected(*id) {
                selected_ink(session)
            } else {
                palette(session).plane_edge
            };
            for [a, b] in self.plane_lines(plane, shown.plane_squares) {
                symbol(a, b, Stroke::new(1.2, color), plane_slack(session, *id));
            }
        }
        if shown.origin_axes {
            for (a, b, axis) in self.arrow_segments() {
                let stroke = Stroke::new(1.6, origin::AXIS_COLORS[axis]);
                symbol(a, b, stroke, SYMBOL_SLACK);
            }
        }

        // Hidden edges: the painter cannot tell hidden parts, so all edges are
        // drawn faintly on top; the visible ones are drawn again underneath.
        if session.cx.render_style().hidden_edges {
            let faint = Stroke::new(1.0, Color32::from_rgba_unmultiplied(215, 225, 240, 70));
            let whole = shown.solids.iter().zip(&how);
            for (shape, _) in whole.filter(|(_, h)| **h == plain::How::Whole) {
                for ([a, b], _) in shape.mesh.each_edge() {
                    if let Some(seg) = self.cam.segment(center, a, b) {
                        painter.line_segment(seg, faint);
                    }
                }
            }
        }
        plainer
    }

    /// Lines of the sketch being edited, drawn on top of everything (GPU mode).
    pub(super) fn paint_active_sketch(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
    ) {
        let Some(id) = session.cx.active_sketch else {
            return;
        };
        let doc = &session.cx.doc;
        let (Some(sketch), Some(plane)) = (doc.sketch(id), session.cx.sketch_plane(id)) else {
            return;
        };
        let picked = session.cx.selected_elements(id);
        let solved = session.sketch_solved.as_ref();
        for element in &sketch.elements {
            let color = if picked.contains(&element.id) {
                selected_ink(session)
            } else if let Some(link) = session.link_state(id, element.id) {
                if link.broken.is_some() {
                    sketcher::BROKEN
                } else {
                    sketcher::PROJECTED
                }
            } else {
                status_colour(
                    session,
                    solved.and_then(|s| s.element(element.id)),
                    palette(session).sketch,
                )
            };
            let segments = self.curve_segments(session, center, &plane, &element.curve);
            let mut path: Vec<Pos2> = Vec::with_capacity(segments.len() + 1);
            for (k, [a, b]) in segments.iter().enumerate() {
                if k == 0 {
                    path.push(self.cam.project(center, plane.point(*a, 0.0)).0);
                }
                path.push(self.cam.project(center, plane.point(*b, 0.0)).0);
            }
            paint_styled(painter, path, element.role, Stroke::new(2.0, color));
        }
    }
}
