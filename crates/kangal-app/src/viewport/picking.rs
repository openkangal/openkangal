// SPDX-License-Identifier: AGPL-3.0-or-later
//! Picking: what lies under the cursor in the model, and where it was hit.

use super::*;

impl Pick {
    /// The feature the pick belongs to (none for an arrow of the part
    /// origin).
    pub(super) fn feature(&self) -> Option<FeatureId> {
        match *self {
            Pick::Feature(id) | Pick::Sub(id, _) | Pick::Element(id, _) => Some(id),
            Pick::Frame(f) => f.system,
        }
    }

    /// Clicks the pick in the session.
    pub(super) fn click(&self, session: &mut Session, additive: bool) {
        match *self {
            Pick::Sub(feature, sub) => session.click_sub(feature, sub, additive),
            Pick::Element(sketch, id) => session.click_sketch_element(sketch, id, additive),
            Pick::Frame(f) => session.click_frame(f, additive),
            Pick::Feature(id) => session.click(id, additive),
        }
    }
}

/// The selected faces, edges and vertices of `shape` that still exist.
pub(super) fn selected_refs(session: &Session, shape: &Built) -> Vec<SubRef> {
    session.cx.selected_on(shape)
}

/// Faces drawn highlighted: selected ones and those of selected features.
pub(super) fn selected_faces(session: &Session, shape: &Built) -> Vec<usize> {
    session.cx.highlighted_faces(shape)
}

/// Distance from `p` to the segment `a b`, and the parameter of the closest point.
pub(super) fn segment_distance(p: Pos2, a: Pos2, b: Pos2) -> (f32, f32) {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 {
        ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((p - (a + ab * t)).length(), t)
}

/// A vertex or edge under the cursor: its distance from the cursor on
/// screen (pixels), its depth along the ray, its solid and its index.
type Candidate = (f32, f64, FeatureId, usize);

/// Screen distances closer than this count as the same (a pixel).
const SAME_PIXEL: f32 = 1.0;

/// The candidate nearest the cursor; of those within a pixel of it, the
/// one nearest the eye.
pub(super) fn frontmost(candidates: &[Candidate]) -> Option<(FeatureId, usize)> {
    let nearest = candidates.iter().map(|c| c.0).fold(f32::INFINITY, f32::min);
    candidates
        .iter()
        .filter(|c| c.0 <= nearest + SAME_PIXEL)
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)))
        .map(|c| (c.2, c.3))
}

pub(super) fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 {
        ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - (a + ab * t)).length()
}

impl Viewport {
    /// What lies under the cursor: an inactive sketch or a plane (as features),
    /// or a vertex, edge or face of a solid, in that order of preference.
    /// What is shown is what can be picked (`Session::visible`), and also
    /// a body a preview stands for: its edges are what an Edge Fillet takes.
    /// What the running command's box would refuse (`Session::prefers`) is
    /// picked only where nothing it takes is: the refusal then says why.
    pub(super) fn pick(&self, session: &Session, center: Pos2, pos: Pos2) -> Option<Pick> {
        self.pick_among(session, center, pos, true).or_else(|| {
            session.active_id()?;
            self.pick_among(session, center, pos, false)
        })
    }

    /// [`Self::pick`] among what the session can pick, or with `preferred`
    /// among what the running command would not refuse.
    fn pick_among(
        &self,
        session: &Session,
        center: Pos2,
        pos: Pos2,
        preferred: bool,
    ) -> Option<Pick> {
        let shown = session.visible();
        // While a command waits for a selection, only what it can take is picked.
        let pickable = |feature: FeatureId, sub: Option<SubRef>| {
            let item = match sub {
                None => SelItem::Feature(feature),
                Some(sub) => match session.sub_item(feature, sub) {
                    Some(item) => item,
                    None => return false,
                },
            };
            session.pickable(&item) && (!preferred || session.prefers(&item))
        };
        // Reference points and lines first: the thinnest of all
        // (features.md §16).
        if let Some(id) = self.pick_reference(session, &shown, center, pos, false) {
            return Some(Pick::Feature(id));
        }
        // Wires first: they are thin, so they win over what lies behind them
        // (but not over a face in front of them: a sketch behind a solid or
        // a sheet is hidden there, as a reference element is).
        let seen = |plane: &Plane, [a, b]: [DVec2; 2]| {
            let (a, b) = (plane.point(a, 0.0), plane.point(b, 0.0));
            let (sa, sb) = (self.cam.project(center, a).0, self.cam.project(center, b).0);
            let (d, t) = segment_distance(pos, sa, sb);
            let at = a.lerp(b, f64::from(t));
            (d <= pick_radius(session) && !self.occluded(session, center, at)).then_some(d)
        };
        for shown_sketch in &shown.sketches {
            let (id, sketch, plane) = (shown_sketch.id, shown_sketch.sketch, shown_sketch.plane);
            let near = sketch
                .curves()
                .iter()
                .flat_map(|c| self.curve_near(center, &plane, c, pos, pick_radius(session)))
                .any(|s| seen(&plane, s).is_some());
            // Projecting takes the element under the cursor; its whole
            // sketch is picked in the tree.
            let whole = !session.request().pick.is_some_and(|f| f.picks_model());
            if whole && near && pickable(id, None) {
                return Some(Pick::Feature(id));
            }
            // A command waiting for a line of a sketch (Shaft's Axis, a
            // Translation's direction) takes the shown element under the
            // cursor (construction lines are not drawn in Part Design).
            if !session
                .request()
                .pick
                .is_some_and(|f| f.takes_sketch_elements())
            {
                continue;
            }
            let element = sketch
                .elements
                .iter()
                .filter(|e| e.role != ElementRole::Construction)
                .map(|e| {
                    let d = self
                        .curve_near(center, &plane, &e.curve, pos, pick_radius(session))
                        .into_iter()
                        .filter_map(|s| seen(&plane, s))
                        .fold(f32::INFINITY, f32::min);
                    (e.id, d)
                })
                .filter(|(element, d)| {
                    *d <= pick_radius(session)
                        && session.pickable(&SelItem::Element {
                            sketch: id,
                            id: *element,
                        })
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((element, _)) = element {
                return Some(Pick::Element(id, element));
            }
        }

        let ray = self.cam.ray(center, pos);
        let depth = |p: DVec3| (p - ray.origin).dot(ray.dir);
        let visible: Vec<&Built> = shown
            .solids
            .iter()
            .chain(&shown.replaced)
            .copied()
            .collect();

        // The nearest face under the cursor; vertices and edges behind it are hidden.
        // In wireframe there are no faces to see.
        let wireframe = !faces_hide(session);
        // Open bodies win a tie with what they lie on (a sheet of a face of
        // the solid, a wire of its edges or of the sheet's boundary, points
        // at their corners), the thinnest first: what is drawn of them lies
        // within a pixel of the other's, so each is counted that many
        // pixels nearer.
        let pixel = 1.0 / self.cam.scale;
        let tie = |shape: &Built| match shape.solid.kind() {
            Some(BodyKind::Point) => 3.0 * pixel,
            Some(BodyKind::Wire) => 2.0 * pixel,
            Some(BodyKind::Sheet) => pixel,
            Some(BodyKind::Solid) | None => 0.0,
        };
        // The filled cut of a section hides like a face; it is none to pick.
        let mut face: Option<(f64, FeatureId, Option<usize>)> = None;
        for shape in visible.iter().filter(|_| !wireframe) {
            if let Some((d, hit)) = cut::cast(session, &self.finers, shape, &ray) {
                let d = d - tie(shape);
                if face.is_none_or(|(best, _, _)| d < best) {
                    face = Some((d, shape.feature, hit));
                }
            }
        }
        // Points near the cursor on a steep face can be a little nearer than the
        // hit point; allow for that much.
        let front = face.map_or(f64::INFINITY, |(d, _, _)| d) + HIDDEN_SLACK / self.cam.scale;
        // A curve or point of a wire or point body has no face behind it:
        // where the filter refuses the element itself (Geometrical Element
        // Filter off), the click takes its feature, as a face's does.
        let lone =
            |shape: &Built| matches!(shape.solid.kind(), Some(BodyKind::Wire | BodyKind::Point));
        // A corner or edge in front of the face under the cursor (of another
        // solid, or of a nearer part of the same one) takes the click only
        // where it is drawn, not anywhere in the pick radius: the cursor on a
        // face shows that face, and an outline in front a few pixels off must
        // not take it (a click on a shaft beside the lifted cover's flange made
        // a Coincidence of the cover, and one on a bracket's base beside the
        // top corner of its wall an Offset of that corner). The edges and
        // corners of the face itself, at its depth, keep the whole radius; so
        // do wires and points, which lie on faces.
        let face_depth = face.map(|(d, _, _)| d);
        let reach = |shape: &Built, radius: f32, z: f64| -> f32 {
            let in_front = face_depth.is_some_and(|d| z < d - HIDDEN_SLACK / self.cam.scale);
            if in_front && !lone(shape) {
                radius.min(DRAWN_RADIUS)
            } else {
                radius
            }
        };
        let take = |shape: &Built, sub: SubRef| -> Option<Pick> {
            if pickable(shape.feature, Some(sub)) {
                return Some(Pick::Sub(shape.feature, sub));
            }
            (lone(shape) && pickable(shape.feature, None)).then_some(Pick::Feature(shape.feature))
        };

        // Vertices and edges: candidates from the BVH, then exact screen tests.
        // Of the candidates as near the cursor as the nearest (within a pixel),
        // the one nearest the eye: in a view along an axis, edges and vertices
        // behind one another fall on the same pixels, and the one in front is
        // the one the user sees.
        let section = &session.cx.view.section;
        let left = |p: DVec3| section.keeps(p, pixel);
        let mut vertices: Vec<Candidate> = Vec::new();
        for shape in &visible {
            let radius = self.cam.world_radius(vertex_radius(session));
            shape.index.near_vertices(&ray, radius, |v| {
                let p = shape.solid.vertices[v];
                let d = self.cam.project(center, p).0.distance(pos);
                if d <= reach(shape, vertex_radius(session), depth(p))
                    && depth(p) <= front
                    && left(p)
                    && take(shape, SubRef::Vertex(v)).is_some()
                {
                    vertices.push((d, depth(p) - tie(shape), shape.feature, v));
                }
            });
        }
        let shape_of = |feature: FeatureId| visible.iter().find(|s| s.feature == feature);
        if let Some((feature, v)) = frontmost(&vertices) {
            return shape_of(feature).and_then(|shape| take(shape, SubRef::Vertex(v)));
        }

        let mut edges: Vec<Candidate> = Vec::new();
        for shape in &visible {
            // A round edge is picked where it is, not where the pieces of
            // the mesh are: they only say which edges can be near.
            let bulge = curves::bulge(shape);
            let near = self.cam.world_radius(pick_radius(session));
            let mut looked_at: Vec<usize> = Vec::new();
            shape.index.near_edges(
                &ray,
                |t| near(t) + bulge,
                |i| {
                    let ([a, b], e) = shape.mesh.edge(i);
                    let (d, at) = if curves::bends(&shape.solid, e) {
                        if looked_at.contains(&e) {
                            return;
                        }
                        looked_at.push(e);
                        let edge = &shape.solid.edges[e];
                        match self.edge_under(center, pos, edge, pick_radius(session)) {
                            Some(found) => found,
                            None => return,
                        }
                    } else {
                        let (sa, sb) =
                            (self.cam.project(center, a).0, self.cam.project(center, b).0);
                        let (d, t) = segment_distance(pos, sa, sb);
                        (d, a.lerp(b, f64::from(t)))
                    };
                    let z = depth(at);
                    if d <= reach(shape, pick_radius(session), z)
                        && z <= front
                        && left(at)
                        && take(shape, SubRef::Edge(e)).is_some()
                    {
                        edges.push((d, z - tie(shape), shape.feature, e));
                    }
                },
            );
        }
        if let Some((feature, e)) = frontmost(&edges) {
            return shape_of(feature).and_then(|shape| take(shape, SubRef::Edge(e)));
        }

        // The arrows (and an axis system's origin point) of the part origin
        // and of the axis systems (features.md §18), where no face is under
        // the cursor: they are drawn behind faces, and a face wins.
        let no_face = face.is_none();
        if let Some(frame) = self.pick_frame(session, &shown, center, pos, false, &|_| no_face) {
            return Some(Pick::Frame(frame));
        }

        // The face under the cursor, or, if it cannot be picked (Surface filter
        // off), its whole solid. Either way it hides the planes behind it.
        let mut best: Option<(f64, Option<Pick>)> = face.map(|(d, feature, f)| {
            // An imported mesh is picked as a whole (it has no faces).
            let mesh = session.cx.build.shape(feature).is_some_and(|s| s.is_mesh());
            let Some(f) = f else {
                return (d, None);
            };
            let pick = if mesh {
                pickable(feature, None).then_some(Pick::Feature(feature))
            } else if pickable(feature, Some(SubRef::Face(f))) {
                Some(Pick::Sub(feature, SubRef::Face(f)))
            } else {
                // The feature that made the face (the tree shows it).
                let owner = match session.sub_item(feature, SubRef::Face(f)) {
                    Some(SelItem::Sub { feature, .. }) => feature,
                    _ => feature,
                };
                pickable(owner, None).then_some(Pick::Feature(owner))
            };
            (d, pick)
        });
        for (id, plane) in &shown.planes {
            if let Some(hit) = plane.intersect(&ray) {
                let d = depth(hit);
                let inside = self.plane_holds(plane.project(hit), shown.plane_squares);
                if inside && best.as_ref().is_none_or(|(b, _)| d < *b) && pickable(*id, None) {
                    best = Some((d, Some(Pick::Feature(*id))));
                }
            }
        }
        // Inside a reference plane's frame or an axis system's plane patch,
        // when nothing else is there.
        best.and_then(|(_, pick)| pick)
            .or_else(|| {
                self.pick_frame(session, &shown, center, pos, true, &|_| true)
                    .map(Pick::Frame)
            })
            .or_else(|| {
                self.pick_reference(session, &shown, center, pos, true)
                    .map(Pick::Feature)
            })
    }

    /// The model point where the cursor ray at `pos` meets a picked face or
    /// plane (from the display mesh; the core puts it on the exact surface).
    pub(super) fn hit_point(
        &self,
        session: &Session,
        center: Pos2,
        pos: Pos2,
        pick: &Pick,
    ) -> Option<DVec3> {
        let ray = self.cam.ray(center, pos);
        match *pick {
            Pick::Sub(feature, SubRef::Face(_)) => {
                let shape = session
                    .cx
                    .build
                    .shapes
                    .iter()
                    .find(|s| s.feature == feature)?;
                let (d, _) = cut::cast(session, &self.finers, shape, &ray)?;
                Some(ray.origin + ray.dir * d)
            }
            Pick::Feature(id) => session.cx.plane_of(&SelItem::Feature(id))?.intersect(&ray),
            Pick::Frame(f) => session.cx.plane_of(&SelItem::Frame(f))?.intersect(&ray),
            _ => None,
        }
    }
}
