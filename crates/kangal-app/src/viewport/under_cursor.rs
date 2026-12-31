// SPDX-License-Identifier: AGPL-3.0-or-later
//! Select Other: everything that lies under the cursor, also what another
//! object hides, in a small list beside it. The row under the mouse is shown
//! in the model; a click takes it as a click in the view would
//! (docs/design/selection.md).

use super::*;
use eframe::egui::Key;

/// The open list: where it was asked for, its rows, and the row shown.
pub(super) struct Chooser {
    at: Pos2,
    rows: Vec<(Pick, String)>,
    row: usize,
    /// The model changes under the list: it closes.
    generation: u64,
}

/// Where along `ray` triangle `p` is hit.
fn hit(ray: &Ray, p: &[DVec3; 3]) -> Option<f64> {
    let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
    let h = ray.dir.cross(e2);
    let det = e1.dot(h);
    if det.abs() < 1e-14 {
        return None;
    }
    let s = (ray.origin - p[0]) / det;
    let u = s.dot(h);
    let q = s.cross(e1);
    let v = ray.dir.dot(q);
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then(|| e2.dot(q))
}

impl Pick {
    fn item(&self, session: &Session) -> Option<SelItem> {
        Some(match *self {
            Pick::Feature(id) => SelItem::Feature(id),
            Pick::Sub(feature, sub) => return session.sub_item(feature, sub),
            Pick::Element(sketch, id) => SelItem::Element { sketch, id },
            Pick::Frame(f) => SelItem::Frame(f),
        })
    }
}

impl Viewport {
    /// Everything under the cursor at `pos` that can be picked now: corners,
    /// edges and faces from front to back, then the sketches, planes and the
    /// features those belong to, each once.
    pub(super) fn under_cursor(&self, session: &Session, center: Pos2, pos: Pos2) -> Vec<Pick> {
        let ray = self.cam.ray(center, pos);
        let depth = |p: DVec3| (p - ray.origin).dot(ray.dir);
        let near = |a: DVec3, b: DVec3, radius: f32| {
            let (sa, sb) = (self.cam.project(center, a).0, self.cam.project(center, b).0);
            let (d, t) = segment_distance(pos, sa, sb);
            (d <= radius).then(|| depth(a.lerp(b, f64::from(t))))
        };
        let shown = session.visible();
        // Depth, then the order of what lies at the same depth.
        let mut found: Vec<(f64, u8, Pick)> = Vec::new();
        let slack = HIDDEN_SLACK / self.cam.scale;
        for shape in shown.solids.iter().chain(&shown.replaced) {
            let id = shape.feature;
            if shape.is_mesh() {
                if let Some((d, _)) = shape.index.raycast(&shape.mesh, &ray) {
                    found.push((d, 2, Pick::Feature(id)));
                }
                continue;
            }
            for (v, p) in shape.solid.vertices.iter().enumerate() {
                if let Some(d) = near(*p, *p, vertex_radius(session)) {
                    found.push((d - slack, 0, Pick::Sub(id, SubRef::Vertex(v))));
                }
            }
            // Round edges where they are: the mesh only says which are near.
            let bulge = (curves::bulge(shape) * self.cam.scale) as f32;
            let mut round: Vec<usize> = Vec::new();
            for ([a, b], e) in shape.mesh.each_edge() {
                if curves::bends(&shape.solid, e) {
                    if !round.contains(&e) && near(a, b, pick_radius(session) + bulge).is_some() {
                        round.push(e);
                    }
                } else if let Some(d) = near(a, b, pick_radius(session)) {
                    found.push((d - slack, 1, Pick::Sub(id, SubRef::Edge(e))));
                }
            }
            for e in round {
                let edge = &shape.solid.edges[e];
                if let Some((_, at)) = self.edge_under(center, pos, edge, pick_radius(session)) {
                    found.push((depth(at) - slack, 1, Pick::Sub(id, SubRef::Edge(e))));
                }
            }
            for (i, p) in shape.mesh.each_corners().enumerate() {
                if let Some(d) = hit(&ray, &p) {
                    let face = shape.mesh.tri(i).face as usize;
                    found.push((d, 2, Pick::Sub(id, SubRef::Face(face))));
                }
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut out: Vec<Pick> = Vec::new();
        let mut add = |pick: Pick| {
            if !out.contains(&pick) {
                out.push(pick);
            }
        };
        let mut owners = Vec::new();
        for (_, _, pick) in found {
            if let Some(SelItem::Sub { feature, .. }) = pick.item(session) {
                owners.push(feature);
            }
            add(pick);
        }
        for s in &shown.sketches {
            let on = s
                .sketch
                .curves()
                .iter()
                .flat_map(|c| self.curve_near(center, &s.plane, c, pos, pick_radius(session)))
                .any(|[a, b]| {
                    near(
                        s.plane.point(a, 0.0),
                        s.plane.point(b, 0.0),
                        pick_radius(session),
                    )
                    .is_some()
                });
            if on {
                add(Pick::Feature(s.id));
            }
        }
        for e in &shown.elements {
            let on = element_segments(e)
                .into_iter()
                .any(|[a, b]| near(a, b, pick_radius(session)).is_some());
            if on {
                add(Pick::Feature(e.id));
            }
        }
        for (id, plane) in &shown.planes {
            let on = (plane.intersect(&ray))
                .is_some_and(|hit| self.plane_holds(plane.project(hit), shown.plane_squares));
            if on {
                add(Pick::Feature(*id));
            }
        }
        // The features the geometry belongs to, and their bodies.
        for owner in owners {
            add(Pick::Feature(owner));
            if let Some(body) = session.cx.doc.body_of(owner) {
                add(Pick::Feature(body));
            }
        }
        out.retain(|p| p.item(session).is_some_and(|i| session.pickable(&i)));
        out
    }

    /// Opens the list at `at`.
    pub(super) fn open_chooser(&mut self, session: &Session, center: Pos2, at: Pos2) {
        let rows: Vec<(Pick, String)> = self
            .under_cursor(session, center, at)
            .into_iter()
            .map(|pick| {
                let name = pick
                    .item(session)
                    .and_then(|i| kangal_core::measure::pick_of(&session.cx, &i))
                    .map(|p| session.pick_name(&p))
                    .unwrap_or_default();
                (pick, name)
            })
            .collect();
        self.chooser = Some(Chooser {
            at,
            rows,
            row: 0,
            generation: session.generation,
        });
    }

    /// Takes the request for the list (the command, or Alt + click at
    /// `alt_click`) and shows the open one. Returns the object of the row
    /// under the mouse, which the view shows as preselected.
    pub(super) fn chooser(
        &mut self,
        ui: &egui::Ui,
        session: &mut Session,
        center: Pos2,
        alt_click: Option<Pos2>,
    ) -> Option<Pick> {
        let hover = ui.input(|i| i.pointer.latest_pos());
        if let Some(p) = hover.filter(|p| self.rect.contains(*p)) {
            if ui.ctx().layer_id_at(p) == Some(ui.layer_id()) {
                self.last_cursor = Some(p);
            }
        }
        let asked = std::mem::take(&mut session.cx.selecting.chooser_asked)
            .then(|| self.last_cursor.unwrap_or(center));
        let opened = alt_click.or(asked);
        if let Some(at) = opened {
            self.open_chooser(session, center, at);
        }
        let mut open = self.chooser.take()?;
        if open.generation != session.generation {
            return None;
        }
        let lang = session.lang;
        let mut chosen = None;
        let area = egui::Area::new(egui::Id::unique("select_other_list"))
            .order(egui::Order::Foreground)
            .fixed_pos(open.at + egui::vec2(12.0, 12.0))
            .constrain_to(self.rect)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(kangal_core::i18n::tr(lang, "select_other_title"));
                    if open.rows.is_empty() {
                        ui.weak(kangal_core::i18n::tr(lang, "select_other_none"));
                    }
                    egui::ScrollArea::vertical()
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for (i, (_, name)) in open.rows.iter().enumerate() {
                                let row = ui.selectable_label(i == open.row, name);
                                if row.hovered() {
                                    open.row = i;
                                }
                                if row.clicked() {
                                    chosen = Some(i);
                                }
                            }
                        });
                });
            });
        let (up, down, enter, esc) = ui.input_mut(|i| {
            let mut key = |k| i.consume_key(egui::Modifiers::NONE, k);
            (
                key(Key::ArrowUp),
                key(Key::ArrowDown),
                key(Key::Enter),
                key(Key::Escape),
            )
        });
        let last = open.rows.len().saturating_sub(1);
        if up {
            open.row = open.row.saturating_sub(1);
        }
        if down {
            open.row = (open.row + 1).min(last);
        }
        if enter && !open.rows.is_empty() {
            chosen = Some(open.row);
        }
        if let Some((pick, _)) = chosen.and_then(|i| open.rows.get(i)) {
            let at = self.hit_point(session, center, open.at, pick);
            let additive = ui.input(adds_to_selection);
            match (pick.clone(), at) {
                (Pick::Sub(f, sub), Some(at)) => session.click_sub_at(f, sub, at, additive),
                (pick, _) => pick.click(session, additive),
            }
            return None;
        }
        // A click elsewhere closes the list and does nothing else to it.
        let outside = opened.is_none()
            && ui.input(|i| i.pointer.any_pressed())
            && hover.is_some_and(|p| !area.response.rect.contains(p));
        if esc || outside {
            return None;
        }
        let lit = open.rows.get(open.row).map(|r| r.0.clone());
        self.chooser = Some(open);
        lit
    }
}
