// SPDX-License-Identifier: AGPL-3.0-or-later
//! One frame of the view: allocates the rectangle, turns pointer and key
//! events into session events and paints the layers.

use super::*;

/// How near a dragged component must come to a face or an axis to catch on
/// it, in points of the screen.
const CATCH: f64 = 8.0;

impl Viewport {
    /// What the last frame saw double-clicked: the workspace opens it, for a
    /// component is a document of its own.
    pub fn take_opened(&mut self) -> Option<kangal_core::doc::FeatureId> {
        self.opened.take()
    }

    pub fn show(&mut self, ui: &mut egui::Ui, session: &mut Session) {
        let (whole, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.whole = whole;
        self.see_settings(session);
        let rect = self.choose_pane(ui, session);
        let center = rect.center();
        self.rect = rect;

        // The first frame can have no size yet (a browser canvas before layout);
        // fit once the view has one.
        if !self.fitted && rect.width() >= 1.0 && rect.height() >= 1.0 {
            self.cam = self.fit(session, rect);
            self.fitted = true;
        }
        self.apply_view_request(session, rect);
        if std::mem::take(&mut self.settle) {
            if let Some(goal) = self.goal.take() {
                self.cam = goal;
            }
        }
        self.see_settings(session);
        self.animate(ui.ctx());
        self.navigate(ui, resp.hovered(), rect, session);
        // A press outside the view (a ribbon menu row, a dialog button) that
        // closes what was over the view must not have its double-click's
        // second press picked in the view under it.
        let (pressed_now, now, at) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.time,
                i.pointer.press_origin(),
            )
        });
        let delay = ui.ctx().options(|o| o.input_options.max_double_click_delay);
        if let (true, Some(at)) = (pressed_now, at) {
            if resp.hovered() {
                // A double-click: soon after, and where the first press was.
                self.second_of_outside = self.press_elsewhere.is_some_and(|(t, first)| {
                    now - t <= delay && first.distance(at) <= DOUBLE_CLICK_SPOT
                });
            } else {
                self.press_elsewhere = Some((now, at));
                self.second_of_outside = false;
            }
        }
        let swallowed = self.second_of_outside;
        let resp_clicked = resp.clicked() && !swallowed;
        let resp_double = (resp.double_clicked() || resp.triple_clicked()) && !swallowed;
        // While a polygon trap is drawn, the clicks are its corners.
        let (resp_clicked, resp_double) =
            if self.polygon_trap(ui, session, resp_clicked, resp_double) {
                (false, false)
            } else {
                (resp_clicked, resp_double)
            };

        // Middle click: the point under the cursor becomes the centre of the
        // view and of rotation.
        if resp.middle_clicked() && self.rotation.is_none() {
            if let Some(p) = resp
                .interact_pointer_pos()
                .and_then(|pos| self.centre_point(session, center, pos))
            {
                self.goal = Some(Camera {
                    target: p,
                    ..self.goal.unwrap_or(self.cam)
                });
            }
        }
        self.cam.perspective = session.cx.display.perspective;
        self.history
            .see(self.goal.unwrap_or(self.cam), ui.input(|i| i.time));
        session.cx.camera = Some(self.camera_state(rect));

        let sketch_plane = session
            .cx
            .active_sketch
            .and_then(|s| session.cx.sketch_plane(s));
        let hover = resp.hover_pos();
        // A copy, so the closures below do not hold a borrow of `self`.
        let cam = self.cam;
        let on_plane = |pos: Pos2| {
            let plane = sketch_plane?;
            Some(plane.project(plane.intersect(&cam.ray(center, pos))?))
        };
        let tol = SNAP_RADIUS / self.cam.scale;
        // Shift turns SmartPick off while sketching.
        session.set_smartpick_off(sketch_plane.is_some() && ui.input(|i| i.modifiers.shift));
        // Ctrl holds the point on what it is on now.
        let ctrl = sketch_plane.is_some() && ui.input(|i| i.modifiers.command);
        session.hold_snap(ctrl, hover.and_then(on_plane), tol);

        // What is under the cursor in Part Design (pre-highlight and clicks).
        let alt = ui.input(|i| i.modifiers.alt);

        // The compass takes the primary button where it is drawn. Placed
        // on components, its arrows, arcs and plane move them (the session
        // decides how and whether); its base is dropped on a face.
        self.placed = session.compass().cloned();
        self.compass_base = session.is_product();
        let compass_hover = hover.and_then(|p| self.compass_hit(p));
        let (pressed, down, delta, shift) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.delta(),
                i.modifiers.shift,
            )
        });
        let latest = ui.input(|i| i.pointer.latest_pos());
        if pressed && !alt && !self.navigating {
            self.compass_drag = compass_hover;
            if let (Some(handle), Some(at)) = (compass_hover, latest) {
                let moves = !matches!(handle, CompassHandle::Knob(_) | CompassHandle::Base);
                if moves && self.compass_placed() {
                    // With Shift the drag respects the constraints.
                    self.compass_move =
                        session.move_start_with(Grab::Compass(handle), &cam.ray(center, at), shift);
                    if !self.compass_move {
                        // Refused (a fixed component): the notice says why.
                        self.compass_drag = None;
                    }
                }
            }
        }
        if !down {
            if self.compass_drag == Some(CompassHandle::Base) {
                // Dropped: on a face of a component, or back to the corner.
                let ray = latest
                    .filter(|p| rect.contains(*p))
                    .map(|p| self.cam.ray(center, p));
                session.drop_compass(ray.as_ref());
            }
            if self.compass_move {
                self.compass_move = false;
                session.move_end();
            }
            self.compass_drag = None;
        }
        if let (Some(handle), Some(pos)) = (self.compass_drag, latest) {
            if delta != egui::Vec2::ZERO {
                if self.compass_move {
                    session.move_reach(CATCH / self.cam.scale);
                    session.move_drag(&self.cam.ray(center, pos));
                } else if handle != CompassHandle::Base {
                    self.goal = None;
                    self.compass_drag(handle, pos, delta);
                }
                ui.ctx().request_repaint();
            }
        }
        // A double-click on the compass opens its dialog.
        if resp_double && compass_hover.is_some() && !self.navigating {
            session.edit_compass();
        }
        let on_compass = compass_hover.is_some() || self.compass_drag.is_some();
        // The arrows of the running command come before the model and the
        // points under them.
        let free = !on_compass && !alt;
        let on_compass = self.grip_input(ui, session, center, &resp, free) || on_compass;

        // In the Sketcher the model is picked only by a tool that asks for
        // it (Project / Intersect 3D Elements).
        let picks_model = session.request().pick.is_some_and(|f| f.picks_model());
        // The symbols of an analysis lie over the part: one under the cursor
        // is what a click means, unless a command waits for a face.
        let symbols = session.analysis_symbols();
        let symbol = hover
            .filter(|_| !self.navigating && !alt && !on_compass && session.active_id().is_none())
            .and_then(|pos| self.pick_symbol(session, center, &symbols, pos));
        // The value of an analysis under the cursor.
        if let Some(pos) = hover.filter(|_| !self.navigating && !on_compass) {
            if let Some(text) = session.read_at(&self.cam.ray(center, pos)) {
                resp.clone().on_hover_text_at_pointer(text);
            }
        }
        let hovered = match hover {
            _ if symbol.is_some() => None,
            Some(pos)
                if !self.navigating
                    && !alt
                    && !on_compass
                    && (sketch_plane.is_none() || picks_model) =>
            {
                self.pick(session, center, pos)
            }
            _ => None,
        };

        // ---- dragging sketch geometry: a primary drag that starts on a point or
        // curve of the sketch being edited moves it as the constraints allow ------
        let primary = egui::PointerButton::Primary;
        if resp.drag_started_by(primary)
            && !alt
            && !self.navigating
            && !on_compass
            && session.active_id().is_none()
            && sketch_plane.is_some()
            && !session
                .options()
                .flag(&kangal_core::selecting::settings::ABOVE_GEOMETRY)
        {
            let origin = ui.input(|i| i.pointer.press_origin());
            let grab = origin.and_then(on_plane);
            let picked = origin.and_then(|o| self.pick_sketch(session, center, o));
            if let (Some(grab), Some(picked)) = (grab, picked) {
                if let SketchPick::Constraint(id) = picked {
                    // A dimension's value moves to where it is dropped.
                    let is_dimension = session
                        .cx
                        .active_sketch
                        .and_then(|s| session.cx.doc.sketch(s))
                        .and_then(|s| s.constraint(id))
                        .is_some_and(|c| c.kind.value().is_some());
                    if is_dimension && session.drag_start() {
                        self.label_drag = Some(id);
                    }
                } else if let Some(grabs) = sketch_grabs(session, picked, grab) {
                    if session.drag_start() {
                        self.sketch_drag = Some(grabs);
                    }
                }
            }
        }
        if let Some(id) = self.label_drag {
            if let Some(p) = ui.input(|i| i.pointer.latest_pos()).and_then(on_plane) {
                session.drag_label(id, p);
            }
            if resp.drag_stopped() || self.navigating {
                self.label_drag = None;
                session.drag_end();
            }
        }
        if let Some(grabs) = &self.sketch_drag {
            if let Some(p) = ui.input(|i| i.pointer.latest_pos()).and_then(on_plane) {
                let targets: Vec<Drag> = grabs
                    .iter()
                    .map(|(point, offset)| Drag {
                        point: *point,
                        to: p + *offset,
                    })
                    .collect();
                session.drag(&targets);
            }
            if resp.drag_stopped() || self.navigating {
                self.sketch_drag = None;
                session.drag_end();
            }
        }

        // ---- a component dragged while Manipulation runs: the session
        // moves it as the dialog says -----------------------------------------------
        if resp.drag_started_by(primary)
            && !alt
            && !self.navigating
            && !on_compass
            && session.drags_components()
        {
            if let Some(origin) = ui.input(|i| i.pointer.press_origin()) {
                self.model_move = session.move_start(Grab::Model, &self.cam.ray(center, origin));
            }
        }
        if self.model_move {
            if let Some(p) = latest {
                session.move_reach(CATCH / self.cam.scale);
                session.move_drag(&self.cam.ray(center, p));
            }
            if resp.drag_stopped() || self.navigating {
                self.model_move = false;
                session.move_end();
            }
        }

        // ---- a drag while a command runs: the command decides what it means
        // (Profile: from the end of its chain, a tangent arc) ----------------------
        if resp.drag_started_by(primary)
            && !alt
            && !self.navigating
            && !on_compass
            && !self.model_move
            && session.active_id().is_some()
        {
            let press = ui.input(|i| i.pointer.press_origin());
            // A drag from a handle the command moves (a control point):
            // the handle follows, reported at the release.
            let grabbed = press
                .filter(|_| session.drags_handles())
                .and_then(|pos| Some((self.overlay_handle(session, center, pos)?, pos)));
            if let Some((index, pos)) = grabbed {
                let at = session.overlay().handles[index];
                self.handle_drag = Some((index, at, pos));
                self.handle_live = DVec3::ZERO;
                self.handle_base = DVec3::ZERO;
                self.handle_slow = false;
            } else if let Some(p) = press.and_then(on_plane) {
                self.command_drag = session.command_drag_start(p, tol);
            }
            self.untaken_press = press.filter(|_| !self.command_drag && self.handle_drag.is_none());
        }
        self.handle_pace(ui, center);
        if let Some((index, at, from)) = self.handle_drag {
            let to = ui.input(|i| i.pointer.latest_pos());
            let live = session.drags_live();
            if self.navigating {
                self.handle_drag = None;
            } else if resp.drag_stopped() {
                self.handle_drag = None;
                // What followed the cursor was not recorded: the whole
                // drag is, as one.
                if live {
                    session.drag_live(index, -std::mem::take(&mut self.handle_live));
                }
                if let Some(to) = to {
                    let by = self.handle_moved(center, at, from, to);
                    if by.length() > 0.0 {
                        session.drag_handle(index, by);
                    }
                }
            } else if let Some(to) = to {
                // The handle's new place, drawn while the button is held.
                let by = self.handle_moved(center, at, from, to);
                if live {
                    session.drag_live(index, by - self.handle_live);
                    self.handle_live = by;
                }
                let (a, _) = self.cam.project(center, at);
                let (b, _) = self.cam.project(center, at + by);
                // A handle that follows is drawn by its command.
                if !live {
                    let painter = ui.painter_at(rect);
                    let ink = ui.visuals().selection.bg_fill;
                    painter.line_segment([a, b], Stroke::new(1.5, ink));
                    painter.circle_filled(b, 4.0, ink);
                    painter.circle_stroke(b, HANDLE_RADIUS, Stroke::new(1.4, ink));
                }
            }
        }
        self.handle_steps(ui, session);
        // A press and release the command did not take as a drag, which moved
        // only a little past egui's click distance, is still a click (at the
        // release): a hand is not perfectly still. A longer drag means nothing.
        let mut shaky_click = false;
        if resp.drag_stopped_by(primary) {
            if let (Some(from), Some(to)) = (
                self.untaken_press.take(),
                ui.input(|i| i.pointer.latest_pos()),
            ) {
                shaky_click = from.distance(to) <= SHAKY_CLICK && session.active_id().is_some();
            }
        }
        let clicked = resp_clicked || shaky_click;
        if self.command_drag && (resp.drag_stopped() || self.navigating) {
            self.command_drag = false;
            let at = ui.input(|i| i.pointer.latest_pos()).and_then(on_plane);
            if let Some(p) = at {
                session.command_drag_end(p, tol);
            }
        }

        // ---- selection trap: a primary drag while no command runs, or while a
        // box of the running one waits for objects (trap_draw.rs) -------------------
        if resp.drag_started_by(primary)
            && !alt
            && !self.navigating
            && !on_compass
            && self.starts_trap(session)
            && self.sketch_drag.is_none()
            && self.label_drag.is_none()
        {
            self.carry_begins(ui, session, center);
            self.trap = ui
                .input(|i| i.pointer.press_origin())
                .map(|origin| (origin, origin));
        }
        if let Some((origin, _)) = self.trap {
            match ui.input(|i| i.pointer.latest_pos()) {
                Some(p) if !self.navigating => self.trap = Some((origin, p)),
                _ => self.trap = None,
            }
        }
        self.trace_trap(session);
        if resp.drag_stopped_by(primary) && self.trap.is_some() && self.carry_ends(ui) {
            self.trap = None;
        }
        if resp.drag_stopped_by(primary) {
            if let Some((a, b)) = self.trap.take() {
                let drag = Rect::from_two_pos(a, b);
                if session.wants_area() {
                    // Zoom Area: the rectangle, as fractions of the view.
                    let at = |p: Pos2| {
                        DVec2::new(
                            ((p.x - rect.min.x) / rect.width().max(1.0)) as f64,
                            ((p.y - rect.min.y) / rect.height().max(1.0)) as f64,
                        )
                    };
                    session.drag_area(at(a), at(b));
                } else if !shaky_click && (drag.width() > 2.0 || drag.height() > 2.0) {
                    self.catch(ui, session, drag);
                }
            }
        }
        // A click where Zoom Area waits for a rectangle ends the tool.
        if resp_clicked && session.wants_area() {
            session.drag_area(DVec2::ZERO, DVec2::ZERO);
        }

        // ---- events ---------------------------------------------------------------
        if !self.navigating && !alt && !on_compass {
            // A point the running command offers (a pattern's instance)
            // takes the click before what lies under it.
            let handle = hover
                .filter(|_| clicked && session.active_id().is_some())
                .and_then(|pos| self.overlay_handle(session, center, pos));
            if let Some(index) = handle {
                session.click_handle(index);
            } else if let (Some(pos), Some(p)) = (hover, hover.and_then(on_plane)) {
                session.hover(p, tol);
                // Double-click a dimension to change its value.
                if resp_double && session.active_id().is_none() {
                    match self.pick_sketch(session, center, pos) {
                        Some(SketchPick::Constraint(id)) => session.edit_constraint(id),
                        // The definition of an element (of the hole's
                        // positioning point: H and V).
                        Some(SketchPick::Element(id)) => {
                            session.edit_point(kangal_core::sketch::Ref::curve(id))
                        }
                        Some(SketchPick::Point(at)) => session.edit_point(at),
                        None => {}
                    }
                }
                // A command waiting for sketch geometry takes a curve or point
                // under the cursor; elsewhere its click is an indicated point.
                let geometry = (clicked
                    && session.request().pick.is_some_and(|f| f.picks_sketch()))
                .then(|| self.pick_sketch(session, center, pos))
                .flatten()
                // The sketch's axes run across the whole view: an edge of the
                // solid under the cursor wins over them (Offset of the edge
                // that lies on an axis).
                .filter(|g| {
                    let axis = matches!(g, SketchPick::Point(r)
                        if *r == kangal_core::sketch::Ref::H_AXIS || *r == kangal_core::sketch::Ref::V_AXIS);
                    !(axis && picks_model && hovered.is_some())
                });
                if let Some(SketchPick::Element(id)) = geometry {
                    session.click_element(id, false);
                } else if let Some(SketchPick::Point(at)) = geometry {
                    session.click_point(at, false);
                } else if let (true, true, Some(pick)) = (clicked, picks_model, &hovered) {
                    // An edge of the solid a sketch tool takes (Offset); a
                    // click elsewhere is still an indicated point.
                    pick.click(session, ui.input(adds_to_selection));
                } else if clicked && session.request().point {
                    session.point(p, tol);
                    // A double-click ends a command that takes any number of
                    // points (Profile); the core decides what it means.
                    if resp_double {
                        session.double_click();
                    }
                } else if clicked && picks_model {
                    // A face, edge or vertex itself, a reference element.
                    let additive = ui.input(adds_to_selection);
                    if let Some(pick) = &hovered {
                        pick.click(session, additive);
                    }
                } else if clicked && session.request().pick.is_some() {
                    if let Some(pick) = self.pick(session, center, pos) {
                        match pick {
                            Pick::Frame(f) => session.click_frame(f, false),
                            pick => {
                                if let Some(id) = pick.feature() {
                                    session.click(id, false);
                                }
                            }
                        }
                    }
                } else if resp_clicked && session.active_id().is_none() {
                    // No command running in the Sketcher: clicks select sketch elements.
                    let additive = ui.input(adds_to_selection);
                    match self.pick_sketch(session, center, pos) {
                        Some(SketchPick::Element(id)) => session.click_element(id, additive),
                        Some(SketchPick::Point(at)) => session.click_point(at, additive),
                        Some(SketchPick::Constraint(id)) => session.click_constraint(id, additive),
                        None => session.click_empty(),
                    }
                }
            } else if hover.is_some() {
                let additive = ui.input(adds_to_selection);
                if let Some(item) = symbol {
                    if resp_double {
                        // The two clicks may have left it out of the selection.
                        if !session.cx.is_selected(item) {
                            session.click(item, false);
                        }
                        session.run("ana_edit");
                    } else if clicked {
                        session.click(item, additive);
                    }
                } else if resp_double {
                    // A face, edge or vertex edits the feature that made it.
                    let feature = match &hovered {
                        Some(Pick::Sub(feature, sub)) => match session.sub_item(*feature, *sub) {
                            Some(SelItem::Sub { feature, .. }) => Some(feature),
                            _ => Some(*feature),
                        },
                        Some(pick) => pick.feature(),
                        None => None,
                    };
                    self.opened = feature;
                } else if clicked {
                    // Where the cursor ray meets what it picks: Hole places
                    // itself there.
                    let at = hover.and_then(|pos| {
                        let pick = hovered.as_ref()?;
                        self.hit_point(session, center, pos, pick)
                    });
                    match (&hovered, at) {
                        (Some(Pick::Feature(id)), Some(at)) => session.click_at(*id, at, additive),
                        (Some(Pick::Feature(id)), None) => session.click(*id, additive),
                        (Some(Pick::Sub(feature, sub)), Some(at)) => {
                            session.click_sub_at(*feature, *sub, at, additive)
                        }
                        (Some(Pick::Sub(feature, sub)), None) => {
                            session.click_sub(*feature, *sub, additive)
                        }
                        (Some(Pick::Element(sketch, id)), _) => {
                            session.click_sketch_element(*sketch, *id, additive)
                        }
                        (Some(Pick::Frame(f)), _) => session.click_frame(*f, additive),
                        (None, _) => session.click_empty(),
                    }
                }
            }
        }

        // ---- the Sketcher's contextual menu: Isolate of projected elements ---------
        if sketch_plane.is_some() && session.active_id().is_none() {
            let lang = session.lang;
            if resp.secondary_clicked() {
                self.menu_dimension =
                    hover.and_then(|pos| match self.pick_sketch(session, center, pos) {
                        Some(SketchPick::Constraint(id)) => Some(id),
                        _ => None,
                    });
            }
            let constraint = self.menu_dimension.and_then(|id| {
                session
                    .cx
                    .active_sketch
                    .and_then(|s| session.cx.doc.sketch(s))
                    .and_then(|s| s.constraint(id))
                    .map(|c| (id, c.kind.value().is_some(), c.deactivated))
            });
            let dimension = constraint.filter(|c| c.1).map(|c| c.0);
            resp.context_menu(|ui| {
                // Any constraint can be deactivated.
                if let Some((id, _, deactivated)) = constraint {
                    let key = if deactivated {
                        "ctx_activate"
                    } else {
                        "ctx_deactivate"
                    };
                    if ui.button(kangal_core::i18n::tr(lang, key)).clicked() {
                        session.set_constraint_deactivated(id, !deactivated);
                        ui.close();
                    }
                    if dimension.is_none() {
                        ui.separator();
                    }
                }
                if let Some(id) = dimension {
                    // The dimension's definition and its formula.
                    if ui
                        .button(kangal_core::i18n::tr(lang, "ctx_definition"))
                        .clicked()
                    {
                        session.edit_constraint(id);
                        ui.close();
                    }
                    if ui
                        .button(kangal_core::i18n::tr(lang, "ctx_edit_formula"))
                        .clicked()
                    {
                        session.edit_constraint_formula(id);
                        ui.close();
                    }
                    ui.separator();
                }
                let enabled = session.enabled("sketch_isolate");
                let text = kangal_core::i18n::tr(lang, "sketch_isolate");
                if ui.add_enabled(enabled, egui::Button::new(text)).clicked() {
                    session.run("sketch_isolate");
                    ui.close();
                }
            });
        }

        // While a tool waits for a point: the point it is to be.
        if sketch_plane.is_some() && session.request().point {
            if let Some(p) =
                (resp.secondary_clicked().then_some(hover).flatten()).and_then(on_plane)
            {
                session.menu_opened_at(p);
            }
            sketcher::snap_menu(&resp, session);
        }

        // ---- Part Design's contextual menu: the feature under the cursor ------------
        // A right click on a face, edge or vertex of the part
        // offers the menu of the feature that made it (the tree's menu).
        self.menu_response = None;
        if sketch_plane.is_none() && session.active_id().is_none() {
            if resp.secondary_clicked() {
                let under = hover.and_then(|pos| self.pick(session, center, pos));
                self.menu_outline = match &under {
                    Some(Pick::Sub(feature, sub)) => session.sub_item(*feature, *sub),
                    _ => None,
                }
                .filter(|item| session.has_outline(item));
                self.menu_feature = under.and_then(|pick| match pick {
                    Pick::Sub(feature, sub) => match session.sub_item(feature, sub) {
                        Some(SelItem::Sub { feature, .. }) => Some(feature),
                        _ => Some(feature),
                    },
                    Pick::Feature(id) => Some(id),
                    _ => None,
                });
            }
            if self
                .menu_feature
                .is_some_and(|id| session.cx.doc.feature(id).is_some())
            {
                self.menu_response = Some(resp.clone());
            }
        }

        // Select Other: a list of what lies under the cursor; its row is
        // shown in the model. With preselection off nothing else is.
        let alt_click = hover.filter(|_| alt && resp_clicked);
        let listed = self.chooser(ui, session, center, alt_click);
        let hot = listed.or(hovered.filter(|_| {
            session
                .options()
                .flag(&kangal_core::selecting::settings::PRESELECTION)
        }));

        // ---- the picture ------------------------------------------------------------
        let seen = paint::Seen {
            hover,
            hovered: hot.as_ref(),
            symbols: &symbols,
            symbol,
            compass: compass_hover,
            slot: self.pane_slot(),
            active: true,
        };
        self.paint_view(ui, session, &seen);
        self.grip_entry(ui, session);
        self.paint_other_panes(ui, session);
        if let (true, Some(at)) = (session.cx.view.magnifier, hover) {
            self.paint_magnifier(ui, session, at);
        }
        self.keep_within(ui, session);
    }
}
