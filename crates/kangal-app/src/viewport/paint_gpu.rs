// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawing the scene with wgpu: the cached layers, zebra stripes and uniforms.

use super::*;

/// The zebra settings of the frame as the shader reads them: on or off, the
/// number of stripes, their direction (radians), and in one number their dark
/// share and whether their lamps stand in space (1 more).
pub(super) fn zebra_uniform(session: &Session) -> [f32; 4] {
    let o = session.options();
    let view = &session.cx.view;
    let in_space = view.stripe_lamps == kangal_core::view_settings::StripeLamps::Space;
    [
        f32::from(u8::from(session.cx.display.zebra)),
        o.zebra_stripes as f32,
        (o.zebra_angle as f32).to_radians(),
        f32::from(view.stripe_dark) / 100.0 + f32::from(u8::from(in_space)),
    ]
}

/// The colour of the faces of a preview.
fn preview_face() -> Color32 {
    Color32::from_rgba_unmultiplied(120, 200, 255, 110)
}

pub(super) fn rgba(c: Color32) -> [f32; 4] {
    c.to_srgba_unmultiplied().map(|v| v as f32 / 255.0)
}

pub(super) fn push_line(lines: &mut Vec<gpu::LineVertex>, a: DVec3, b: DVec3, color: Color32) {
    let color = rgba(color);
    for p in [a, b] {
        lines.push(gpu::LineVertex {
            position: p.as_vec3().to_array(),
            color,
        });
    }
}

impl SceneBuffers {
    /// Pushes `mesh` of a body of `kind` (`None`: a preview, drawn as a
    /// solid). `looks` has one entry per face of the body; a mesh with none
    /// is drawn as it is. `edge` gives the colour of each B-rep edge.
    pub(super) fn push(
        &mut self,
        mesh: &Mesh,
        kind: Option<BodyKind>,
        face: Color32,
        edge: &dyn Fn(usize) -> Color32,
        selected_faces: &[usize],
        looks: &[FaceLook],
        lit: Option<&[[DVec3; 3]]>,
    ) {
        let sheet = kind == Some(BodyKind::Sheet);
        let ink = self.ink.unwrap_or(SELECTED);
        for (i, t) in mesh.tris.iter().enumerate() {
            let look = looks
                .get(t.face as usize)
                .copied()
                .unwrap_or(FaceLook::DEFAULT);
            let picked = selected_faces.contains(&(t.face as usize));
            let mut color = rgba(face_paint(face, picked.then_some(ink), look));
            // Where faces only hide, a selected one is a tint over them.
            let tint = self.hiding && picked;
            if tint {
                color[3] = 0.35;
            }
            // The normal of the bent face at each corner.
            let normals = lit.map_or([t.normal; 3], |n| n[i]);
            let vertex = |k: usize, flip: bool| {
                let n = if flip { -normals[k] } else { normals[k] };
                gpu::MeshVertex {
                    position: t.p[k].as_vec3().to_array(),
                    normal: n.as_vec3().to_array(),
                    color,
                    layer: f32::from(self.layer),
                }
            };
            let front = [0, 1, 2].map(|k| vertex(k, false));
            if tint || (look.opacity < 100 && !self.hiding) {
                self.clear.extend(front);
                if sheet {
                    self.clear
                        .extend([vertex(0, true), vertex(2, true), vertex(1, true)]);
                }
            }
            if !self.hiding && look.opacity < 100 {
                continue;
            }
            if sheet {
                self.sheets.extend(front);
            } else {
                self.faces.extend(front);
            }
        }
        let lines = if kind == Some(BodyKind::Wire) {
            &mut self.curves
        } else {
            &mut self.edges
        };
        for ([a, b], e) in mesh.edges.iter().zip(&mesh.edge_of) {
            // An edge the style leaves out has no colour.
            let color = edge(*e as usize);
            if color.a() > 0 {
                push_line(lines, *a, *b, color);
            }
        }
    }
}

impl Viewport {
    /// The model as it was drawn last.
    pub fn last_frame(&self) -> Option<Arc<gpu::Frame>> {
        self.last_frame.clone()
    }

    /// The colours behind it, top and bottom.
    pub fn ground(&self, session: &Session) -> [[u8; 3]; 2] {
        background(session).map(|c| [c.r(), c.g(), c.b()])
    }

    /// Solids, edges, preview, planes and inactive sketches through wgpu.
    pub(super) fn paint_scene_gpu(
        &mut self,
        painter: &egui::Painter,
        session: &Session,
        rect: Rect,
        pixels_per_point: f32,
        slot: usize,
    ) {
        let style = session.cx.render_style();
        let view = &session.cx.view;
        let ink = selected_ink(session);
        let shown = session.visible();
        let moving = self.navigating || self.goal.is_some() || self.compass_drag.is_some();
        self.finers.follow(
            session,
            &shown,
            &finer::Eye {
                cam: &self.cam,
                rect,
                pixels_per_point: f64::from(pixels_per_point),
                slot,
                views: view.layout.count(),
                moving,
                now: painter.ctx().input(|i| i.time),
                ctx: painter.ctx(),
            },
        );
        // Everything `visible` and the colours depend on: the model, the
        // preview and the hidden flags change only with `generation`.
        let paint_selection = session.paints_selection();
        let key = (
            session.generation,
            session.cx.selection.clone(),
            session.cx.held.clone(),
            session.editing(),
            (style, view.selected, self.finers.stamp()),
            palette_is_light(session),
            session.cx.display.zebra,
        );
        let cache = self.gpu.get_or_insert_with(GpuCache::default);
        if cache.key.as_ref() != Some(&key) {
            let mut scene = SceneBuffers {
                ink: Some(ink),
                hiding: style.faces == kangal_core::view_settings::Faces::Hiding,
                ..Default::default()
            };
            let mut points = Vec::new();
            let mut preview = SceneBuffers::default();
            let mut bounds: Option<(DVec3, DVec3)> = None;
            let mut grow = |own: Option<(DVec3, DVec3)>| {
                if let Some((lo, hi)) = own {
                    bounds = Some(bounds.map_or((lo, hi), |(l, h)| (l.min(lo), h.max(hi))));
                }
            };
            // Kept across selection changes and for the bodies a change
            // left alone.
            let kept = std::mem::take(&mut cache.normals);
            let most = (!self.finers.at_once).then_some(lit::AT_ONCE);
            let (normals, done) = vertex_normals(session, &shown.solids, &kept, &self.finers, most);
            drop(kept);
            let settings = (
                style,
                view.selected,
                palette_is_light(session),
                session.cx.display.zebra,
            );
            let mut again = again::Again::new(settings);
            let how = plain::on_card(&normals, self.most_on_card);
            let mut pieces = Vec::with_capacity(shown.solids.len());
            let mut closed = Vec::new();
            // Room at once: a buffer that grows by doubling is there three
            // times in the moment it grows.
            let whole = normals
                .iter()
                .zip(&how)
                .filter(|(_, h)| **h == plain::How::Whole);
            let corners: usize = whole.map(|(lit, _)| 3 * lit.mesh().tris.len()).sum();
            scene.faces.reserve_exact(corners);
            let layers = kangal_core::face_layers::layers(&session.cx.doc, &shown.solids);
            for (i, (shape, looks)) in shown.solids.iter().zip(&shown.solid_looks).enumerate() {
                scene.layer = layers[i];
                let from = small::lengths(&scene, points.len());
                let whole = paint_selection && session.cx.is_selected(shape.feature);
                let own = shape.mesh.bounds();
                grow(own);
                // A block has only faces: where the style shows none, the box.
                let boxed = normals[i].boxed;
                let faceless = boxed && style.faces != kangal_core::view_settings::Faces::Shaded;
                if faceless || how[i] != plain::How::Whole {
                    // Among the curves, which every style shows.
                    if faceless || how[i] == plain::How::Box {
                        let line = if whole { ink } else { edge_color(session) };
                        for [a, b] in plain::box_of(own) {
                            push_line(&mut scene.curves, a, b, line);
                        }
                    }
                    continue;
                }
                let base = match (whole, boxed) {
                    (true, _) => selected_ink(session),
                    (false, true) => block::GREY,
                    (false, false) => SOLID,
                };
                let selected = if paint_selection {
                    selected_faces(session, shape)
                } else {
                    Vec::new()
                };
                let now = again::Looks {
                    lit: normals[i].clone(),
                    whole,
                    selected,
                    faces: looks.clone(),
                    line: shown.solid_lines[i],
                    layer: scene.layer,
                };
                let line = if whole { ink } else { edge_color(session) };
                let copied = (cache.again).copy(&settings, &now, cache, &mut scene, &mut points);
                if !copied && boxed {
                    // As clear as most of its faces will be.
                    let look = [filled::usual(looks)];
                    let lit = Some(&normals[i].normals[..]);
                    let mesh = normals[i].mesh();
                    scene.push(mesh, None, base, &|_| line, &[], &look, lit);
                } else if !copied {
                    let paint = edge_paint(session, shape, &now.line, whole);
                    scene.push(
                        normals[i].mesh(),
                        shape.solid.kind(),
                        base,
                        &paint,
                        &now.selected,
                        looks,
                        Some(&normals[i].normals),
                    );
                    for [a, b] in normals[i].isos.1.iter() {
                        push_line(&mut scene.edges, *a, *b, line.gamma_multiply(0.6));
                    }
                    if style.points {
                        points.extend(shape.solid.vertices.iter().map(|p| gpu::LineVertex {
                            position: p.as_vec3().to_array(),
                            color: rgba(line),
                        }));
                    }
                }
                let to = small::lengths(&scene, points.len());
                // A body seen through is cut and not filled.
                let walls = from[0]..scene.faces.len();
                if let Some((lo, hi)) =
                    own.filter(|_| walls.len() == 3 * normals[i].mesh().tris.len())
                {
                    closed.push(filled::Closed {
                        preview: false,
                        walls,
                        bounds: [lo, hi],
                        color: face_paint(base, None, filled::usual(looks)),
                    });
                }
                // What is selected stays in sight.
                if let (false, true, Some(bounds)) = (whole, now.selected.is_empty(), own) {
                    pieces.push(small::Piece::new(bounds, from, to));
                }
                again.put(now, from, to);
            }
            if let Some(mesh) = shown.preview {
                let edge = palette(session).preview;
                if let Some(shaded) = session.preview_colours() {
                    coloured::faces(&shaded, &mut scene.sheets);
                    for [a, b] in &mesh.edges {
                        push_line(&mut scene.edges, *a, *b, edge);
                    }
                } else {
                    let color = preview_face();
                    let mut push = |mesh: &Mesh, lit: &[[DVec3; 3]]| {
                        preview.push(mesh, None, color, &|_| edge, &[], &[], Some(lit));
                    };
                    if !self.finers.of_preview(mesh, &mut push) {
                        // As bent as the result will be.
                        push(mesh, &kangal_core::kernel::shading::mean_normals(mesh));
                    }
                }
                grow(mesh.bounds());
                // A body preview stands for the body; a tool does not.
                if let (false, false, Some((lo, hi))) = (
                    shown.preview_through,
                    preview.faces.is_empty(),
                    mesh.bounds(),
                ) {
                    closed.push(filled::Closed {
                        preview: true,
                        walls: 0..preview.faces.len(),
                        bounds: [lo, hi],
                        color: preview_face(),
                    });
                }
            }
            if !done {
                // The other bodies are lit in the next pictures.
                painter.ctx().request_repaint();
            }
            *cache = GpuCache {
                key: done.then_some(key),
                again,
                faces: Arc::new(scene.faces),
                sheets: Arc::new(scene.sheets),
                clear: Arc::new(scene.clear),
                edges: Arc::new(scene.edges),
                curves: Arc::new(scene.curves),
                preview: Arc::new(preview.faces),
                preview_edges: Arc::new(preview.edges),
                preview_through: shown.preview_through,
                points: Arc::new(points),
                outline: Arc::default(),
                outlined: None,
                closed,
                fills: gpu::Fills::default(),
                contours: Arc::default(),
                seen_from: None,
                bounds,
                pieces,
                normals,
            };
        }
        // The outline of the cut follows the section alone.
        let section = view.section;
        if section.cuts() && cache.outlined != Some(section) {
            let mut lines = Vec::new();
            if section.outline {
                for lit in &cache.normals {
                    if filled::meets(&section, lit.shape.mesh.bounds()) {
                        kangal_core::view_settings::outline(lit.mesh(), &section, &mut lines);
                    }
                }
                // A body preview stands for the body; a tool does not.
                if let Some(mesh) = shown.preview.filter(|_| !shown.preview_through) {
                    let mut cut = |mesh: &Mesh| {
                        kangal_core::view_settings::outline(mesh, &section, &mut lines);
                    };
                    if !self.finers.of_preview(mesh, &mut |m, _| cut(m)) {
                        cut(mesh);
                    }
                }
            }
            let mut out = Vec::with_capacity(2 * lines.len());
            for [a, b] in lines {
                push_line(&mut out, a, b, EDGE);
            }
            cache.outline = Arc::new(out);
            cache.fills = filled::fills(&cache.closed, &section);
            cache.outlined = Some(section);
        }

        // The outlines of round faces follow the camera.
        if outlines_round_faces(session) && cache.seen_from != Some(self.cam) {
            let mut lines = Vec::new();
            for lit in &cache.normals {
                let whole = paint_selection && session.cx.is_selected(lit.shape.feature);
                let color = if whole { ink } else { edge_color(session) };
                let bends = lit.bends.as_deref().map_or(&[][..], Vec::as_slice);
                for [a, b] in self.cam.outlines(bends) {
                    push_line(&mut lines, a, b, color);
                }
            }
            cache.contours = Arc::new(lines);
            cache.seen_from = Some(self.cam);
        }

        // Lines that depend on the zoom or are cheap: plane symbols, inactive sketches.
        let mut lines = Vec::new();
        // Depth-tested like the model's edges: what lies behind a face is
        // hidden, what lies in a face or on an edge stays visible (pulled a
        // little toward the viewer, so that it wins over an edge it lies on).
        let toward = if style.hides() {
            self.cam.rot.inverse() * DVec3::new(0.0, 0.0, SYMBOL_SLACK / self.cam.scale)
        } else {
            DVec3::ZERO
        };
        let turn = self.cam.rot.inverse();
        for (id, plane) in &shown.planes {
            let color = if session.cx.is_selected(*id) {
                selected_ink(session)
            } else {
                palette(session).plane_edge
            };
            let toward = if style.hides() {
                turn * DVec3::new(0.0, 0.0, plane_slack(session, *id) / self.cam.scale)
            } else {
                DVec3::ZERO
            };
            for [a, b] in self.plane_lines(plane, shown.plane_squares) {
                push_line(&mut lines, a + toward, b + toward, color);
            }
        }
        if shown.origin_axes {
            for (a, b, axis) in self.arrow_segments() {
                push_line(
                    &mut lines,
                    a + toward,
                    b + toward,
                    origin::AXIS_COLORS[axis],
                );
            }
        }
        // The sketch being edited is drawn on top by paint_active_sketch.
        for sketch in shown.sketches.iter().filter(|s| !s.active) {
            let look = sketch.look;
            let color = if session.cx.is_selected(sketch.id) {
                selected_ink(session)
            } else {
                line_styles::color(&look, palette(session).sketch)
            };
            let px = 1.0 / self.cam.scale;
            for element in &sketch.sketch.elements {
                // Helper geometry only shows in the Sketcher.
                if element.role == ElementRole::Construction {
                    continue;
                }
                let segments: Vec<[DVec3; 2]> = self
                    .curve_segments(session, rect.center(), &sketch.plane, &element.curve)
                    .into_iter()
                    .map(|[a, b]| [sketch.plane.point(a, 0.0), sketch.plane.point(b, 0.0)])
                    .collect();
                let pieces = if element.role == ElementRole::Axis {
                    // A straight line with a pattern of its own.
                    let pattern = axis_pattern(self.cam.scale);
                    (segments.iter())
                        .flat_map(|[a, b]| dashed(*a, *b, &pattern))
                        .collect()
                } else {
                    line_styles::pieces(segments, look.line_type, px)
                };
                self.push_weighted(&mut lines, &pieces, look.width, color);
            }
        }
        // Curves with a thickness or a type of their own.
        let drawn = &self.gpu.as_ref().expect("cache was just filled").normals;
        let looks = shown.solid_lines.iter().zip(drawn);
        for (shape, (look, lit)) in shown.solids.iter().zip(looks) {
            if shape.solid.kind() != Some(BodyKind::Wire) || !line_styles::follows_zoom(look) {
                continue;
            }
            let whole = paint_selection && session.cx.is_selected(shape.feature);
            let color = if whole {
                ink
            } else {
                line_styles::color(look, WIRE)
            };
            let px = 1.0 / self.cam.scale;
            let pieces = line_styles::pieces(lit.mesh().edges.clone(), look.line_type, px);
            self.push_weighted(&mut lines, &pieces, look.width, color);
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
                push_line(&mut lines, l.from + toward, l.to + toward, color);
            }
        }
        let cache = self.gpu.as_ref().expect("cache was just filled");
        if let (true, Some(bounds)) = (view.ground, cache.bounds) {
            let [r, g, b] = palette(session).grid;
            let color = Color32::from_rgba_unmultiplied(r, g, b, 60);
            for [a, b] in panes::ground(bounds) {
                push_line(&mut lines, a, b, color);
            }
        }
        let depth = self.depth_range(cache.bounds, &lines);

        let size = rect.size() * pixels_per_point;
        let mut uniforms = self.uniforms(rect, depth, zebra_uniform(session));
        // What the model itself reaches: fading runs over it.
        let reach = cache.bounds.map_or(100.0, |(lo, hi)| {
            (hi - lo).length() / 2.0 + ((lo + hi) / 2.0 - self.cam.target).length()
        });
        ink::set_uniforms(
            &mut uniforms,
            session,
            [size.x, size.y],
            pixels_per_point,
            reach,
        );
        let layers = layers(session, moving);
        let asked = moving && view.moving == kangal_core::view_settings::Moving::NoSmall;
        let runs = (asked.then(|| cache.without_small(&self.cam, pixels_per_point))).flatten();
        if runs.is_some() {
            // Whatever ends the motion, a whole picture follows.
            let soon = std::time::Duration::from_millis(100);
            painter.ctx().request_repaint_after(soon);
        }
        let frame = gpu::Frame {
            slot,
            rough: !view.smooth_lines,
            uniforms,
            layers,
            size: [size.x.round() as u32, size.y.round() as u32],
            faces: cache.faces.clone(),
            sheets: cache.sheets.clone(),
            clear: cache.clear.clone(),
            edges: cache.edges.clone(),
            curves: cache.curves.clone(),
            preview: cache.preview.clone(),
            preview_edges: cache.preview_edges.clone(),
            preview_through: cache.preview_through,
            points: cache.points.clone(),
            outline: cache.outline.clone(),
            fills: cache.fills.clone(),
            contours: cache.contours.clone(),
            lines,
            runs,
        };
        let frame = Arc::new(frame);
        if slot == self.pane_slot() {
            self.last_frame = Some(frame.clone());
        }
        painter.add(egui_wgpu::Callback::new_paint_callback(
            rect,
            gpu::ViewCallback(frame),
        ));
    }

    /// How far (millimetres) from the camera target the depth range must
    /// reach to hold everything drawn: solids and preview (`bounds`), plane
    /// symbols, and the lines of inactive sketches. Anything outside is
    /// clipped by the GPU, so nothing may be left out.
    pub(super) fn depth_range(
        &self,
        bounds: Option<(DVec3, DVec3)>,
        lines: &[gpu::LineVertex],
    ) -> f64 {
        let target = self.cam.target;
        let planes = 2.0 * PLANE_SIZE.max(origin::ARROW) / self.cam.scale + target.length();
        let solids = bounds.map_or(0.0, |(lo, hi)| {
            (lo - target).length().max((hi - target).length()) + (hi - lo).length()
        });
        let wires = lines
            .iter()
            .map(|v| (DVec3::from(v.position.map(f64::from)) - target).length())
            .fold(0.0, f64::max);
        solids.max(planes).max(wires).max(1.0) * 2.0
    }

    /// The eye in world space and whether the view has one (perspective),
    /// as the zebra shader reads it.
    pub(super) fn eye_uniform(&self) -> [f32; 4] {
        if !self.cam.perspective {
            return [0.0; 4];
        }
        let eye = self.cam.target
            + self.cam.rot.inverse() * DVec3::new(0.0, 0.0, self.cam.eye_distance());
        let e = eye.as_vec3();
        [e.x, e.y, e.z, 1.0]
    }

    /// The camera as GPU matrices; the scene lies within `depth` millimetres
    /// of the target.
    fn uniforms(&self, rect: Rect, depth: f64, zebra: [f32; 4]) -> gpu::Uniforms {
        let rot = self.cam.rot.as_quat();
        let view = Mat4::from_quat(rot) * Mat4::from_translation(-self.cam.target.as_vec3());
        let sx = self.cam.scale / (rect.width() as f64 / 2.0);
        let sy = self.cam.scale / (rect.height() as f64 / 2.0);
        let proj = if self.cam.perspective {
            // View space z towards the viewer; the eye at z = d. Clip w is the
            // distance in front of the eye, so x and y shrink with it.
            let d = self.cam.eye_distance();
            let far = d + depth;
            let near = (d - depth).max(d * 0.01);
            let a = far / (far - near);
            let b = far * near / (far - near);
            Mat4::from_cols(
                Vec4::new((sx * d) as f32, 0.0, 0.0, 0.0),
                Vec4::new(0.0, (sy * d) as f32, 0.0, 0.0),
                Vec4::new(0.0, 0.0, -a as f32, -1.0),
                Vec4::new(0.0, 0.0, (a * d - b) as f32, d as f32),
            )
        } else {
            let dz = (-0.5 / depth) as f32;
            Mat4::from_cols(
                Vec4::new(sx as f32, 0.0, 0.0, 0.0),
                Vec4::new(0.0, sy as f32, 0.0, 0.0),
                Vec4::new(0.0, 0.0, dz, 0.0),
                Vec4::new(0.0, 0.0, 0.5, 1.0),
            )
        };
        let light = Vec3::new(0.35, 0.5, 0.8).normalize();
        let pull = (self.cam.rot.inverse() * DVec3::new(0.0, 0.0, PREVIEW_SLACK / self.cam.scale))
            .as_vec3();
        gpu::Uniforms {
            view_proj: (proj * view).to_cols_array_2d(),
            view_rot: Mat4::from_quat(rot).to_cols_array_2d(),
            light: [light.x, light.y, light.z, 0.0],
            zebra,
            pull: [pull.x, pull.y, pull.z, 0.0],
            eye: self.eye_uniform(),
            aim: self.cam.target.as_vec3().extend(0.0).to_array(),
            ..Default::default()
        }
    }
}
