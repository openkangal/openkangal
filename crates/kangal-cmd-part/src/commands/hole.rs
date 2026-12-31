// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hole: a drilled hole on a planar face or a plane, at the clicked point, with
//! its own positioning sketch (docs/design/features.md §8). On a curved face
//! the sketch lies on the plane tangent to the face at the clicked point
//! (`Support::TangentAt`), so the hole runs normal to the face there. Straight
//! edges, lines or a point picked with the face place the point by constraints
//! in that sketch.

use super::feature::{self, Outcome};
use super::hole_places::HolePlaces;
use super::hole_thread::{self, ThreadRows};
use super::pad::LIMIT_TYPES;
use super::{hole_bottom, hole_more, hole_options, hole_tolerance};
use crate::body::{face_center, Failure};
use crate::build::support_plane;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
    ToolMemory,
};
use crate::doc::{
    FeatureId, FeatureKind, Hole, HoleRules, HoleType, LimitType, Reference, ThreadStandard,
};
use crate::grip::Grip;
use crate::hole::{grip_axis, place_of, point_of, tool_at};
use crate::i18n::Lang;
use crate::naming::{SubName, SubRef};
use crate::sketch::{
    ConstraintKind, ElementId, ElementRole, LinkKind, Part, Ref, Sketch, SketchEntity, Support,
};
use crate::thread;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::{Mesh, Plane};
use kangal_kernel::tess::preview_mesh;

/// The note row: why the values cannot make the hole.
const NOTE: &str = "f_hole_state";
/// Clicks place several holes.
const MANY: &str = "f_hole_many";

/// The Type list (i18n keys), in `HoleType::ALL` order.
pub const HOLE_TYPES: &[&str] = &[
    "ht_simple",
    "ht_tapered",
    "ht_counterbored",
    "ht_countersunk",
    "ht_counterdrilled",
];

/// The Extension list, in `LimitType::ALL` order: Pocket's limit types,
/// with Dimension called Blind.
pub const HOLE_EXTENSIONS: &[&str] = &[
    "lt_blind",
    LIMIT_TYPES[1],
    LIMIT_TYPES[2],
    LIMIT_TYPES[3],
    LIMIT_TYPES[4],
];

/// The Anchor Point list of a counterbore.
pub const HOLE_ANCHORS: &[&str] = &["ha_extreme", "ha_middle"];

/// The Standard list of the Threaded rows (i18n keys), in
/// `ThreadStandard::ALL` order.
/// Thread/Tap shows the same list.
pub const THREAD_STANDARDS: &[&str] = &[
    "ts_custom",
    "ts_metric_coarse",
    "ts_metric_fine",
    "ts_unified_coarse",
    "ts_unified_fine",
    "ts_pipe_parallel",
    "ts_pipe_taper",
];

/// The selection box that takes the next pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    /// The face or plane the hole starts on; a click also places it.
    Face,
    /// The position only, on the chosen face's plane.
    Position,
    /// The plane or face of an up-to extension.
    Limit,
    /// The circular edge the hole is concentric to.
    Edge,
    /// The line, straight edge or plane the hole runs along.
    Direction,
    /// The straight edges, lines or point the hole is placed by.
    Refs,
}

/// The Hole Definition dialog; also used to redefine a hole.
pub struct HoleCommand {
    editing: Option<FeatureId>,
    /// The values; `hole.sketch` is the positioning sketch when editing.
    hole: Hole,
    support: Option<Support>,
    /// The centre of the hole, in the coordinates of the support's plane.
    at: Option<DVec2>,
    /// The finished sketch of points or circles a new hole is made at, as
    /// long as no other place is picked.
    given: Option<FeatureId>,
    /// The position was set in this dialog (not taken from the sketch).
    moved: bool,
    active: Slot,
    /// The tool as of the last update: its mesh, or why it cannot be made.
    tool: Outcome<Mesh>,
    /// The plane of the support, as of the last update.
    plane: Option<Plane>,
    /// The circular edge (or arc) the hole is concentric to: the positioning
    /// sketch gets its projection and a coincidence of its centre with the
    /// hole's point, so the hole follows the edge.
    edge: Option<Reference>,
    /// What the Edge box shows for `edge`.
    edge_pick: Option<Pick>,
    /// What the Direction box shows for `hole.direction`.
    direction_pick: Option<Pick>,
    /// The edge the positioning sketch had when the dialog opened.
    sketch_edge: Option<Reference>,
    /// What the hole's point is placed by (preselected edges and
    /// points): up to two straight edges or lines, each given a distance from
    /// the point (its value as placed), or one point the hole point is made
    /// coincident with. The positioning sketch gets their projections, so the
    /// hole follows them on an update.
    refs: Vec<Reference>,
    /// `refs` holds one point (the hole is on it), not lines.
    on_point: bool,
    /// What the References box shows: the last one taken.
    refs_pick: Option<Pick>,
    /// The references the positioning sketch had when the dialog opened.
    sketch_refs: Vec<Reference>,
    /// Why a reference gives nothing on the support's plane (an i18n key).
    refs_error: Option<&'static str>,
    /// Why `edge` gives no centre on the support's plane (an i18n key).
    edge_error: Option<&'static str>,
    /// Why the last pick in the Limit box was not taken (an i18n key): the
    /// note row says it until the box takes something or the extension
    /// changes.
    limit_error: Option<&'static str>,
    /// How the thread goes with the hole.
    thread: ThreadRows,
    /// The holes beside the first one, by clicks.
    places: HolePlaces,
    /// What all holes of the part share, as the dialog has it.
    rules: HoleRules,
    /// The play this hole is cut with.
    play: f64,
}

impl Default for HoleCommand {
    fn default() -> Self {
        Self::new()
    }
}

fn choice(options: &'static [&'static str], selected: usize) -> FieldValue {
    FieldValue::Choice { options, selected }
}

fn support_pick(support: Support) -> Pick {
    support.pick()
}

impl HoleCommand {
    pub fn new() -> Self {
        let hole = Hole::new(FeatureId(0));
        HoleCommand {
            editing: None,
            thread: ThreadRows::new(&hole),
            hole,
            support: None,
            at: None,
            given: None,
            moved: false,
            active: Slot::Face,
            tool: Outcome::Missing("err_hole_no_face"),
            plane: None,
            edge: None,
            edge_pick: None,
            direction_pick: None,
            sketch_edge: None,
            refs: Vec::new(),
            on_point: false,
            refs_pick: None,
            sketch_refs: Vec::new(),
            refs_error: None,
            edge_error: None,
            limit_error: None,
            places: HolePlaces::default(),
            rules: HoleRules::default(),
            play: 0.0,
        }
    }

    /// A new hole in the part of `cx`, starting with the last confirmed values
    /// of this session (they are remembered), else the defaults.
    pub fn from_memory(cx: &Cx) -> Self {
        let memory: &ToolMemory = &cx.memory;
        let mut command = Self::new();
        command.rules = cx.doc.state.hole_rules.clone();
        if let Some(hole) = &memory.hole {
            command.hole = hole.clone();
        }
        if let Some(thread) = ThreadRows::from_memory(memory) {
            command.thread = thread;
        }
        command
    }

    /// The values kept for the next hole: not the sketch, the reverse flag
    /// (it belongs to the face) or an up-to target (it belongs to the part).
    fn remembered(&self) -> Hole {
        let mut hole = self.hole.clone();
        hole.sketch = FeatureId(0);
        hole.reversed = false;
        // So do the points of the sketch and a picked direction.
        hole.all_points = false;
        hole.direction = None;
        if hole.limit.target.take().is_some() {
            hole.limit.kind = LimitType::Dimension;
        }
        // A blind hole has no far end.
        if hole.limit.kind == LimitType::Dimension {
            hole.more.far = None;
        }
        hole
    }

    pub fn edit(cx: &Cx, id: FeatureId, hole: &Hole) -> Self {
        let sketch = cx.doc.sketch(hole.sketch);
        let edge = sketch.and_then(concentric_edge);
        let (refs, on_point) = sketch.map(positioning_refs).unwrap_or_default();
        HoleCommand {
            editing: Some(id),
            hole: hole.clone(),
            support: sketch.map(|s| s.support),
            at: sketch.and_then(place_of).map(|(_, p)| p),
            edge_pick: edge
                .as_ref()
                .and_then(crate::transformation::item_of)
                .and_then(|item| crate::measure::pick_of(cx, &item)),
            sketch_edge: edge.clone(),
            edge,
            refs_pick: refs
                .last()
                .and_then(crate::transformation::item_of)
                .and_then(|item| crate::measure::pick_of(cx, &item)),
            sketch_refs: refs.clone(),
            refs,
            on_point,
            thread: ThreadRows::stored(),
            places: HolePlaces::of(sketch, hole.all_points),
            rules: cx.doc.state.hole_rules.clone(),
            ..Self::new()
        }
    }

    /// The centre of the circular edge on the plane (sketch coordinates):
    /// what the hole's point is made coincident with.
    fn edge_curve(&self, cx: &Cx, plane: &Plane) -> Result<SketchEntity, &'static str> {
        let edge = self.edge.as_ref().ok_or("err_hole_edge")?;
        let input = cx.build.input(&cx.doc, self.editing);
        let bodies = move |_| input.clone();
        let curve = crate::projection::compute(
            &cx.doc,
            &cx.build,
            &bodies,
            plane,
            LinkKind::Projection,
            edge,
            None,
        )
        .map_err(|_| "err_hole_edge")?;
        match curve {
            SketchEntity::Circle { .. } | SketchEntity::Arc { .. } => Ok(curve),
            _ => Err("err_hole_edge"),
        }
    }

    /// The projection of positioning reference `r` on the support's plane:
    /// a line, or a point.
    fn ref_curve(
        &self,
        cx: &Cx,
        plane: &Plane,
        r: &Reference,
    ) -> Result<SketchEntity, &'static str> {
        let input = cx.build.input(&cx.doc, self.editing);
        let bodies = move |_| input.clone();
        let curve = crate::projection::compute(
            &cx.doc,
            &cx.build,
            &bodies,
            plane,
            LinkKind::Projection,
            r,
            None,
        )
        .map_err(|_| "err_hole_ref")?;
        match (&curve, self.on_point) {
            (SketchEntity::Line { .. }, false) | (SketchEntity::Point { .. }, true) => Ok(curve),
            _ => Err("err_hole_ref"),
        }
    }

    /// Every positioning reference with its projection.
    fn ref_curves(
        &self,
        cx: &Cx,
        plane: &Plane,
    ) -> Result<Vec<(Reference, SketchEntity)>, &'static str> {
        self.refs
            .iter()
            .map(|r| Ok((r.clone(), self.ref_curve(cx, plane, r)?)))
            .collect()
    }

    /// With a point held, the hole's centre is on it; with lines, it stays
    /// where it was placed (the distances are measured there).
    fn follow_refs(&mut self, cx: &Cx) {
        self.refs_error = None;
        if self.refs.is_empty() || (self.editing.is_some() && !self.moved) {
            return;
        }
        let Some(plane) = self.plane else {
            return;
        };
        match self.ref_curves(cx, &plane) {
            Ok(curves) => {
                if let Some((_, SketchEntity::Point { p })) = curves.first() {
                    self.at = Some(*p);
                }
            }
            Err(key) => self.refs_error = Some(key),
        }
    }

    /// A straight edge, a line or a point picked as a positioning reference;
    /// `false` if `item` is none of them. One picked again leaves the list; a
    /// point stands alone (the hole is on it); a third line takes the place of
    /// the first. The concentric edge goes: the hole is placed one way.
    fn take_ref(&mut self, cx: &Cx, item: &SelItem) -> bool {
        use crate::transformation::Geometry;
        let point = match crate::transformation::item_geometry(cx, item) {
            Some(Geometry::Line { .. }) => false,
            Some(Geometry::Point(_)) => true,
            _ => return false,
        };
        let Some(reference) = crate::transformation::reference_of(item) else {
            return false;
        };
        if let Some(i) = self.refs.iter().position(|r| *r == reference) {
            self.refs.remove(i);
        } else {
            if point || self.on_point {
                self.refs.clear();
            }
            if self.refs.len() == 2 {
                self.refs.remove(0);
            }
            self.refs.push(reference);
            self.on_point = point;
        }
        self.on_point &= !self.refs.is_empty();
        self.refs_pick = self
            .refs
            .last()
            .and_then(crate::transformation::item_of)
            .and_then(|item| crate::measure::pick_of(cx, &item));
        self.edge = None;
        self.edge_pick = None;
        self.edge_error = None;
        self.moved = true;
        true
    }

    /// Takes a finished sketch of points or circles: a hole at each, on the
    /// sketch's plane. `false`: `item` is none.
    fn take_sketch(&mut self, cx: &Cx, item: &SelItem) -> bool {
        let SelItem::Feature(id) = item else {
            return false;
        };
        let Some(sketch) = cx.doc.sketch(*id).filter(|_| self.editing.is_none()) else {
            return false;
        };
        let Some((_, at)) = place_of(sketch) else {
            return false;
        };
        self.clear_refs();
        self.edge = None;
        self.edge_pick = None;
        self.edge_error = None;
        self.places = HolePlaces::default();
        self.hole.sketch = *id;
        self.hole.all_points = true;
        self.support = Some(sketch.support);
        self.at = Some(at);
        self.given = Some(*id);
        self.moved = false;
        true
    }

    /// Another place was picked: the hole gets a sketch of its own again.
    fn leave_given(&mut self) {
        self.given = None;
        self.hole.sketch = FeatureId(0);
        self.hole.all_points = false;
    }

    /// Empties the References box.
    fn clear_refs(&mut self) {
        self.refs.clear();
        self.on_point = false;
        self.refs_pick = None;
        self.refs_error = None;
    }

    /// With an edge held, the hole's centre is the edge's centre.
    fn follow_edge(&mut self, cx: &Cx) {
        self.edge_error = None;
        if self.edge.is_none() || (self.editing.is_some() && !self.moved) {
            return;
        }
        let Some(plane) = self.plane else {
            return;
        };
        match self.edge_curve(cx, &plane) {
            Ok(SketchEntity::Circle { center, .. } | SketchEntity::Arc { center, .. }) => {
                self.at = Some(center)
            }
            Ok(_) => {}
            Err(key) => self.edge_error = Some(key),
        }
    }

    /// A circular edge was picked (a picked one again leaves the box).
    fn take_edge(&mut self, cx: &Cx, item: &SelItem) {
        let Some(reference) = crate::transformation::reference_of(item) else {
            return;
        };
        if self.edge.as_ref() == Some(&reference) {
            self.edge = None;
            self.edge_pick = None;
        } else {
            self.edge = Some(reference);
            self.edge_pick = crate::measure::pick_of(cx, item);
            self.clear_refs();
        }
        self.moved = true;
        self.active = Slot::Face;
    }

    /// The plane of the support as it stands now: the sketch's plane while
    /// redefining on the same support, else the face or plane picked.
    fn support_plane(&self, cx: &Cx) -> Option<Plane> {
        let support = self.support?;
        if (self.editing.or(self.given)).is_some()
            && cx.doc.sketch(self.hole.sketch).map(|s| s.support) == Some(support)
        {
            return cx.sketch_plane(self.hole.sketch);
        }
        support_plane(&cx.doc, &cx.build, &support).ok()
    }

    /// Where a pick without a point (from the tree, a trap, the agent
    /// interface) puts the hole: the face's centre of area, or the origin of
    /// the plane.
    fn default_position(cx: &Cx, support: &Support, plane: &Plane) -> DVec2 {
        let Support::Face(face) = support else {
            return DVec2::ZERO;
        };
        let Some(shape) = cx.build.shape(face.feature) else {
            return DVec2::ZERO;
        };
        match shape.resolve(&SubName::Face(*face)) {
            Ok(SubRef::Face(f)) => plane.project(face_middle(&shape.solid, f)),
            _ => DVec2::ZERO,
        }
    }

    /// The plane tangent to a curved face `support` at the clicked point (its
    /// centre of area for a pick without a point); `None` for anything else.
    fn tangent_support(cx: &Cx, support: &Support) -> Option<Support> {
        let Support::Face(face) = support else {
            return None;
        };
        let at = match cx.pick_at {
            Some(p) => p,
            None => {
                let shape = cx.build.shape(face.feature)?;
                match shape.resolve(&SubName::Face(*face)) {
                    Ok(SubRef::Face(f)) => face_middle(&shape.solid, f),
                    _ => return None,
                }
            }
        };
        Some(Support::TangentAt {
            face: *face,
            at: at.to_array(),
        })
    }

    /// When redefining, a face or limit made after the hole's sketch cannot
    /// be used (it would depend on the hole).
    fn input_is_downstream(&self, cx: &Cx) -> bool {
        let Some(me) = self.editing else {
            return false;
        };
        // Inputs must come before the hole's sketch (or the hole).
        let first = match cx.doc.feature(self.hole.sketch) {
            Some(_) => self.hole.sketch,
            None => me,
        };
        let mut inputs = self
            .support
            .map(|s| s.feature())
            .into_iter()
            .chain(self.hole.target());
        inputs.any(|f| cx.doc.feature(f).is_none() || cx.doc.is_downstream(f, first))
    }

    /// What the dialog's values make now: the tool (with `self.plane` as of
    /// the last update). Whether the body accepts it is the update's
    /// business (a failed feature in the tree).
    fn tool(&self, cx: &Cx) -> Outcome<Solid> {
        let (Some(_), Some(at)) = (self.support, self.at) else {
            return Outcome::Missing("err_hole_no_face");
        };
        if self.input_is_downstream(cx) {
            return Outcome::Failed("err_ref_later".into());
        }
        let Some(plane) = self.plane else {
            return Outcome::Failed("err_support_not_planar".into());
        };
        if let Some(key) = self.edge_error.or(self.refs_error).or(self.limit_error) {
            return Outcome::Failed(key.into());
        }
        let input = cx.build.input(&cx.doc, self.editing);
        let feature = self.editing.unwrap_or(FeatureId(0));
        // On a texture, which is no body, Up to Last runs past all of it.
        let hole = match input {
            Some(_) => std::borrow::Cow::Borrowed(&self.hole),
            None => {
                crate::texture_reach::hole(&cx.doc, &cx.build, &self.hole, &plane, self.editing)
            }
        };
        // The play as the dialog has it.
        let doc = match cx.doc.state.hole_rules == self.rules {
            true => std::borrow::Cow::Borrowed(&cx.doc),
            false => {
                let mut doc = cx.doc.clone();
                doc.state.hole_rules = self.rules.clone();
                std::borrow::Cow::Owned(doc)
            }
        };
        let others = self.places.on.then(|| self.places.numbered());
        let made = tool_at(
            &doc,
            &cx.build,
            &hole,
            &plane,
            at,
            others.as_deref(),
            matches!(self.support, Some(Support::TangentAt { .. })),
            feature,
            input.as_deref(),
        )
        .and_then(|tool| match hole_thread::fault(&self.hole) {
            Some(failure) => Err(failure),
            None => Ok(tool),
        });
        match made {
            Err(failure) => Outcome::Failed(failure),
            Ok(_) if hole_tolerance::refused(&self.hole).is_some() => {
                let why = hole_tolerance::refused(&self.hole).unwrap_or_default();
                Outcome::Failed(why.into())
            }
            // The body takes it as the update will.
            Ok(tool) => {
                match feature::body_takes(cx, self.editing, "Hole", false, "err_hole_empty", &tool)
                {
                    Ok(None) => Outcome::Made(tool.solid),
                    Ok(Some(note)) => Outcome::Noted(tool.solid, note),
                    Err(failure) => Outcome::Failed(failure),
                }
            }
        }
    }

    /// The 3D position, for the Position box.
    fn position(&self) -> Option<DVec3> {
        Some(self.plane?.point(self.at?, 0.0))
    }

    fn set_extension(&mut self, selected: usize) {
        let Some(&kind) = LimitType::ALL.get(selected) else {
            return;
        };
        self.hole.limit.kind = kind;
        self.limit_error = None;
        if kind.has_target() {
            // Like Pocket: the Limit box waits for the plane or face.
            self.active = Slot::Limit;
        } else if self.active == Slot::Limit {
            self.active = Slot::Face;
        }
    }

    /// A pick in the Limit box: Up to plane takes a plane or a planar face,
    /// Up to surface also a cylindrical, conical, spherical or toroidal face
    /// (docs/design/up-to-limits.md). Anything else is refused in words.
    fn take_limit(&mut self, cx: &Cx, item: &SelItem) {
        let surface = self.hole.limit.kind == LimitType::UpToSurface;
        let (filter, refused) = if surface {
            (SelFilter::RefSurface, "err_limit_surface_kind")
        } else {
            (SelFilter::Plane, "err_limit_plane_kind")
        };
        match Support::of_item(item).filter(|_| cx.accepts(filter, item)) {
            Some(support) => {
                self.hole.limit.target = Some(support);
                self.limit_error = None;
                self.active = Slot::Face;
            }
            None => self.limit_error = Some(refused),
        }
    }

    fn type_rows(&self) -> Vec<Field> {
        let h = &self.hole;
        let mut rows = hole_bottom::taper_rows(h);
        let mut row = |key, value| rows.push(Field { key, value });
        if h.kind.has_head_diameter() {
            row("f_hole_head_diameter", FieldValue::Length(h.head_diameter));
        }
        if h.kind.has_head_depth() {
            row("f_hole_head_depth", FieldValue::Length(h.head_depth));
        }
        if h.kind == HoleType::Counterbored {
            row(
                "f_hole_anchor",
                choice(HOLE_ANCHORS, usize::from(h.anchor_middle)),
            );
        }
        if h.kind.has_head_angle() {
            row("f_hole_head_angle", FieldValue::Angle(h.head_angle));
        }
        rows
    }

    /// The note row: why the values cannot make the hole, else what there is
    /// to say of its thread.
    fn note(&self) -> Option<&Failure> {
        self.tool.failure().or(self.thread.note())
    }
}

impl Command for HoleCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.tool.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        "hole"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            _ if self.support.is_none() => "prompt_hole_face",
            Slot::Position => "prompt_hole_position",
            Slot::Edge => "prompt_hole_edge",
            Slot::Refs => "prompt_hole_refs",
            Slot::Direction => "prompt_hole_direction",
            Slot::Limit if self.hole.limit.target.is_some() => "prompt_hole_define",
            Slot::Limit if self.hole.limit.kind == LimitType::UpToSurface => "prompt_limit_surface",
            Slot::Limit => "prompt_limit",
            _ => "prompt_hole_define",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn grips(&self, cx: &Cx) -> Vec<Grip> {
        let (Some(plane), Some(at)) = (self.plane, self.at) else {
            return Vec::new();
        };
        let axis = grip_axis(&cx.doc, &cx.build, &self.hole, &plane, at, self.editing);
        let Some((top, dir)) = axis else {
            return Vec::new();
        };
        // The diameter goes to both sides of the axis.
        vec![
            Grip::line("f_hole_depth", top, dir).range(0.0, f64::INFINITY),
            Grip::line("f_hole_diameter", top, dir.any_orthonormal_vector())
                .per(2.0)
                .range(0.0, f64::INFINITY),
        ]
    }

    fn request(&self) -> Request {
        // The Limit box sees every face, so a face it cannot take is
        // refused in words (`take_limit`), not ignored. The other boxes take
        // a plane, a face, a circular edge, a straight edge, a line or a
        // point.
        let pick = match self.active {
            Slot::Limit => SelFilter::Geometry,
            Slot::Direction => SelFilter::Direction,
            _ => SelFilter::PlaneOrCircle,
        };
        Request {
            pick: Some(pick),
            point: false,
            dialog: true,
        }
    }

    fn refined(&self) -> bool {
        hole_options::refined(&self.hole)
            || hole_more::refined(&self.hole, self.rules.play.unwrap_or(0.0))
    }

    fn fields(&self) -> Vec<Field> {
        let h = &self.hole;
        let kind = HoleType::ALL.iter().position(|k| *k == h.kind).unwrap_or(0);
        let extension = LimitType::ALL
            .iter()
            .position(|k| *k == h.limit.kind)
            .unwrap_or(0);
        let mut rows = vec![
            Field {
                key: "f_hole_type",
                value: choice(HOLE_TYPES, kind),
            },
            Field {
                key: "f_hole_extension",
                value: choice(HOLE_EXTENSIONS, extension),
            },
        ];
        match h.limit.kind {
            LimitType::Dimension => rows.push(Field {
                key: "f_hole_depth",
                value: FieldValue::Length(h.limit.length),
            }),
            kind => {
                if kind.has_target() {
                    rows.push(Field {
                        key: "f_limit",
                        value: FieldValue::Slot {
                            filled: h.limit.target.map(support_pick),
                            active: self.active == Slot::Limit,
                        },
                    });
                }
                rows.push(Field {
                    key: "f_offset",
                    value: FieldValue::Length(h.limit.offset),
                });
            }
        }
        rows.extend(hole_options::screw_rows(h));
        rows.push(Field {
            key: "f_hole_diameter",
            value: FieldValue::Length(h.diameter),
        });
        rows.extend(self.type_rows());
        rows.extend(hole_bottom::rows(h));
        rows.push(Field {
            key: "f_hole_face",
            value: FieldValue::Slot {
                filled: self.support.map(support_pick),
                active: self.active == Slot::Face,
            },
        });
        rows.push(Field {
            key: "f_hole_position",
            value: FieldValue::Slot {
                filled: self.position().map(Pick::Point),
                active: self.active == Slot::Position,
            },
        });
        // A sketch picked by the person has its points already.
        if self.given.is_none() {
            rows.push(Field {
                key: MANY,
                value: FieldValue::Bool(self.places.on),
            });
            if self.places.on {
                rows.push(Field {
                    key: "f_hole_count",
                    value: FieldValue::Count(self.places.count()),
                });
            }
        }
        rows.push(Field {
            key: "f_hole_edge",
            value: FieldValue::Slot {
                filled: self.edge_pick,
                active: self.active == Slot::Edge,
            },
        });
        rows.push(Field {
            key: "f_hole_refs",
            value: FieldValue::Slot {
                filled: self.refs_pick,
                active: self.active == Slot::Refs,
            },
        });
        rows.push(Field {
            key: "f_hole_direction",
            value: FieldValue::Slot {
                filled: self.direction_pick,
                active: self.active == Slot::Direction,
            },
        });
        rows.push(Field {
            key: "f_reversed",
            value: FieldValue::Bool(h.reversed),
        });
        rows.push(Field {
            key: "f_hole_threaded",
            value: FieldValue::Bool(h.thread.threaded),
        });
        if h.thread.threaded {
            let standard = ThreadStandard::ALL
                .iter()
                .position(|s| *s == h.thread.standard)
                .unwrap_or(0);
            rows.push(Field {
                key: "f_thread_standard",
                value: choice(THREAD_STANDARDS, standard),
            });
            if h.thread.standard != ThreadStandard::Custom {
                let row = thread::row_of(&h.thread)
                    .unwrap_or_else(|| thread::nearest_row(h.thread.standard, h.thread.diameter));
                rows.push(Field {
                    key: "f_thread_size",
                    value: choice(thread::names(h.thread.standard), row),
                });
            }
            for (key, v) in [
                ("f_thread_diameter", h.thread.diameter),
                ("f_thread_depth", h.thread.depth),
                ("f_thread_pitch", h.thread.pitch),
            ] {
                rows.push(Field {
                    key,
                    value: FieldValue::Length(v),
                });
            }
            rows.extend(hole_more::thread_rows(h, &self.rules));
        }
        rows.push(Field {
            key: "f_hole_sketch",
            value: FieldValue::Button {
                enabled: self.support.is_some(),
            },
        });
        rows.extend(feature::note_row(NOTE, self.note()));
        rows.push(more_heading());
        rows.extend(hole_options::more_rows(h));
        rows.extend(hole_more::more_rows(h, self.rules.play.unwrap_or(0.0)));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        hole_tolerance::text(&self.hole, key)
            .or_else(|| hole_more::text(&self.hole, self.play, key))
            .unwrap_or_else(|| feature::note_text(key, NOTE, self.note(), lang))
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        hole_tolerance::set_text(&mut self.hole, key, text);
        Ok(())
    }

    fn sync(&mut self, cx: &mut Cx) {
        // Redefining without a new place from this dialog: the hole is
        // where its sketch says (it may have been edited, Positioning
        // Sketch).
        if self.given.is_some() && self.moved {
            self.leave_given();
        }
        if (self.editing.or(self.given)).is_some() && !self.moved {
            if let Some(sketch) = cx.doc.sketch(self.hole.sketch) {
                self.support = Some(sketch.support);
                if let Some((_, p)) = place_of(sketch) {
                    self.at = Some(p);
                }
            }
        }
        self.plane = self.support_plane(cx);
        self.direction_pick = self
            .hole
            .direction
            .as_ref()
            .map(|r| crate::transformation::pick_of(cx, r));
        self.follow_edge(cx);
        self.follow_refs(cx);
        self.thread.sync(&mut self.hole);
        self.hole.all_points |= self.places.on;
        // The table of threads may have changed; the play is the dialog's.
        self.rules.threads = cx.doc.state.hole_rules.threads.clone();
        self.play = if crate::hole::has_play(&self.hole) {
            self.rules.play.unwrap_or(0.0)
        } else {
            0.0
        };
        self.tool = self.tool(cx).map(|solid| preview_mesh(&solid));
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let h = &mut self.hole;
        if hole_more::set(h, &mut self.rules, key, &value) {
            // The values of the own table are typed ones to the rest.
            if hole_more::is_own(key) {
                self.thread.typed(h);
            }
            return;
        }
        if hole_options::set(h, key, &value) || hole_bottom::set(h, key, &value) {
            // The two switches say the same of a sketch of the hole's own.
            self.places.on &= h.all_points;
            if hole_options::is_screw(key) {
                self.thread.for_a_screw();
            }
            return;
        }
        match (key, value) {
            ("f_hole_type", FieldValue::Choice { selected, .. }) => {
                if let Some(&k) = HoleType::ALL.get(selected) {
                    hole_options::set_kind(h, k);
                }
            }
            ("f_hole_extension", FieldValue::Choice { selected, .. }) => {
                self.set_extension(selected)
            }
            ("f_hole_depth", FieldValue::Length(v)) => h.limit.length = v,
            ("f_offset", FieldValue::Length(v)) => h.limit.offset = v,
            ("f_hole_diameter", FieldValue::Length(v)) => h.diameter = v,
            ("f_hole_head_diameter", FieldValue::Length(v)) => h.head_diameter = v,
            ("f_hole_head_depth", FieldValue::Length(v)) => h.head_depth = v,
            ("f_hole_anchor", FieldValue::Choice { selected, .. }) => {
                h.anchor_middle = selected == 1
            }
            ("f_hole_head_angle", FieldValue::Angle(v)) => h.head_angle = v,
            ("f_reversed", FieldValue::Bool(v)) => h.reversed = v,
            (MANY, FieldValue::Bool(v)) => {
                self.places.on = v;
                h.all_points = v;
            }
            ("f_hole_threaded", FieldValue::Bool(v)) => self.thread.switch(h, v),
            // Typed values leave the table: the thread is custom again.
            ("f_thread_diameter", FieldValue::Length(v)) => {
                h.thread.diameter = v;
                self.thread.typed(h);
            }
            ("f_thread_depth", FieldValue::Length(v)) => {
                h.thread.depth = v;
                self.thread.depth_typed();
            }
            ("f_thread_pitch", FieldValue::Length(v)) => {
                h.thread.pitch = v;
                self.thread.typed(h);
            }
            ("f_thread_standard", FieldValue::Choice { selected, .. }) => {
                if let Some(&standard) = ThreadStandard::ALL.get(selected) {
                    self.thread.set_standard(h, standard);
                }
            }
            ("f_thread_size", FieldValue::Choice { selected, .. }) => {
                self.thread.pick_size(h, selected);
            }
            ("f_hole_edge", FieldValue::Slot { filled, active }) => {
                if filled.is_none() && self.edge.take().is_some() {
                    self.edge_pick = None;
                    self.edge_error = None;
                    self.moved = true;
                }
                if active {
                    self.active = Slot::Edge;
                }
            }
            ("f_hole_refs", FieldValue::Slot { filled, active }) => {
                if filled.is_none() && !self.refs.is_empty() {
                    self.clear_refs();
                    self.moved = true;
                }
                if active {
                    self.active = Slot::Refs;
                }
            }
            ("f_hole_face", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.support = None;
                    self.at = None;
                    // Emptied by the user: no longer the sketch's place.
                    self.moved = true;
                }
                if active {
                    self.active = Slot::Face;
                }
            }
            ("f_hole_direction", FieldValue::Slot { filled, active }) => {
                // Emptied: Normal to surface again.
                if filled.is_none() {
                    h.direction = None;
                    self.direction_pick = None;
                }
                if active {
                    self.active = Slot::Direction;
                }
            }
            ("f_hole_position", FieldValue::Slot { active, .. }) => {
                if active {
                    self.active = Slot::Position;
                }
            }
            ("f_limit", FieldValue::Slot { filled, active }) => {
                h.limit.target = filled.and_then(Support::from_pick);
                self.limit_error = None;
                if active {
                    self.active = Slot::Limit;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        // The Direction box takes what gives a direction (a line, a
        // straight edge, a plane or planar face), before an edge is read
        // as a concentric one.
        if self.active == Slot::Direction {
            let suits = crate::transformation::item_geometry(cx, item)
                .is_some_and(|g| g.suits(SelFilter::Direction));
            if let (true, Some(r)) = (suits, crate::transformation::reference_of(item)) {
                self.direction_pick = Some(crate::transformation::pick_of(cx, &r));
                self.hole.direction = Some(r);
                self.active = Slot::Face;
            }
            return Flow::Continue;
        }
        if self.active != Slot::Limit && self.take_sketch(cx, item) {
            return Flow::Continue;
        }
        // A straight edge, a line or a point places the hole by constraints
        // (preselected edges and points).
        if self.active != Slot::Limit && self.take_ref(cx, item) {
            return Flow::Continue;
        }
        // A circular edge makes the hole concentric to it, whichever box is
        // active (as when edge and face are selected together).
        if matches!(
            item,
            SelItem::Sub {
                name: SubName::Edge(_),
                ..
            }
        ) {
            if self.active == Slot::Limit {
                self.take_limit(cx, item);
            } else {
                self.take_edge(cx, item);
            }
            return Flow::Continue;
        }
        if self.active == Slot::Limit {
            self.take_limit(cx, item);
            return Flow::Continue;
        }
        let Some(support) = Support::of_item(item) else {
            return Flow::Continue;
        };
        // Several holes: a click on the same face is one hole more, or one less.
        if self.places.on && self.at.is_some() && matches!(self.active, Slot::Face | Slot::Position)
        {
            self.click_place(cx, &support);
            return Flow::Continue;
        }
        match self.active {
            Slot::Limit | Slot::Edge | Slot::Direction | Slot::Refs => {}
            Slot::Face => {
                // A curved face: the plane tangent to it at the click.
                let support = match support_plane(&cx.doc, &cx.build, &support) {
                    Ok(_) => support,
                    Err(_) => match Self::tangent_support(cx, &support) {
                        Some(tangent) => tangent,
                        None => return Flow::Continue,
                    },
                };
                let Ok(plane) = support_plane(&cx.doc, &cx.build, &support) else {
                    return Flow::Continue;
                };
                // The clicked point, on the exact plane of the face.
                let at = match cx.pick_at {
                    Some(p) => plane.project(p),
                    None => Self::default_position(cx, &support, &plane),
                };
                self.support = Some(support);
                self.plane = Some(plane);
                self.at = Some(at);
                self.moved = true;
            }
            Slot::Position => {
                // Only where the click lands on the support's plane counts.
                if let (Some(plane), Some(p)) = (self.plane, cx.pick_at) {
                    self.at = Some(plane.project(p));
                    // A place of its own: no longer concentric, nor on a
                    // point (lines measure from the new place).
                    self.edge = None;
                    self.edge_pick = None;
                    if self.on_point {
                        self.clear_refs();
                    }
                    self.moved = true;
                    self.active = Slot::Face;
                }
            }
        }
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.tool.made().cloned()
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key != "f_hole_sketch" {
            return Ok(Flow::Continue);
        }
        // Positioning Sketch: the hole is written as it stands and its
        // sketch opens so the point can be moved and constrained; Finish
        // Sketch brings this dialog back, now redefining the hole.
        let id = self.write(cx)?;
        self.editing = Some(id);
        self.moved = false;
        Ok(Flow::EditSketch(self.hole.sketch))
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    /// Also on a Generative Texture result, in the set that holds it.
    fn acts_on_texture(&self) -> bool {
        true
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.write(cx)?;
        cx.memory.hole = Some(self.remembered());
        Ok(Flow::Finish)
    }
}

impl HoleCommand {
    /// A click on the face `support` while clicks place several holes.
    fn click_place(&mut self, cx: &Cx, support: &Support) {
        self.limit_error = None;
        let (Some(plane), Some(first), Some(p)) = (self.plane, self.at, cx.pick_at) else {
            return;
        };
        if self.support != Some(*support) {
            // One feature stands on one face.
            self.limit_error = Some("err_hole_other_face");
            return;
        }
        let r = self.hole.diameter.max(self.hole.head_diameter_shown()) / 2.0;
        if let Some(at) = self.places.click(first, plane.project(p), r) {
            self.at = Some(at);
            self.edge = None;
            self.edge_pick = None;
            self.clear_refs();
            self.moved = true;
        }
    }

    /// Writes the hole and its positioning sketch as the dialog has them,
    /// in one undo step; returns the hole.
    fn write(&mut self, cx: &mut Cx) -> Result<FeatureId, &'static str> {
        // The values must make a tool now; the dialog's note says why not
        // (features.md §11).
        self.plane = self.support_plane(cx);
        self.follow_edge(cx);
        self.follow_refs(cx);
        self.tool(cx).ready()?;
        let given = self.given.filter(|_| !self.moved);
        let (Some(support), Some(at)) = (self.support, self.at) else {
            return Err("err_hole_no_face");
        };
        let (editing, moved) = (self.editing, self.moved);
        let edge = match (&self.edge, self.plane) {
            (Some(edge), Some(plane)) => Some((edge.clone(), self.edge_curve(cx, &plane)?)),
            _ => None,
        };
        let refs = match self.plane {
            Some(plane) => self.ref_curves(cx, &plane)?,
            None => Vec::new(),
        };
        let old_refs = self.sketch_refs.clone();
        let old_edge = self.sketch_edge.clone();
        let (places, rules) = (self.places.clone(), self.rules.clone());
        let hole = &mut self.hole;
        let id = feature::commit_with(cx, editing, "Hole", |cx| {
            cx.doc.state.hole_rules = rules;
            // The positioning sketch changes in the same undo step.
            match editing {
                Some(_) => {
                    if let Some(sketch) = cx.doc.sketch_mut(hole.sketch) {
                        if sketch.support != support || moved {
                            sketch.support = support;
                            place_point(sketch, at);
                        }
                        if let Some(old) =
                            old_edge.filter(|o| Some(o) != edge.as_ref().map(|e| &e.0))
                        {
                            if let Some(circle) = sketch.linked_to(LinkKind::Projection, &old) {
                                sketch.remove(circle);
                            }
                        }
                        if let Some((reference, curve)) = edge {
                            concentric(sketch, reference, curve);
                        }
                        for old in old_refs
                            .iter()
                            .filter(|o| !refs.iter().any(|(r, _)| r == *o))
                        {
                            if let Some(e) = sketch.linked_to(LinkKind::Projection, old) {
                                sketch.remove(e);
                            }
                        }
                        position_by(sketch, &refs);
                        places.write(sketch);
                    }
                }
                // The sketch picked is used as it is.
                None if given.is_some() => {
                    if let Some(f) = given.and_then(|id| cx.doc.feature_mut(id)) {
                        f.hidden = true;
                    }
                }
                None => {
                    let mut sketch = Sketch::new(support);
                    sketch.add(SketchEntity::Point { p: at });
                    if let Some((reference, curve)) = edge {
                        concentric(&mut sketch, reference, curve);
                    }
                    position_by(&mut sketch, &refs);
                    places.write(&mut sketch);
                    let sketch = cx.doc.add("Sketch", FeatureKind::Sketch(sketch));
                    if let Some(f) = cx.doc.feature_mut(sketch) {
                        f.hidden = true;
                    }
                    hole.sketch = sketch;
                }
            }
            FeatureKind::Hole(hole.clone())
        });
        Ok(id)
    }
}

/// The middle of face `f`: its exact centre of area, which edges split into
/// several pieces do not move (a mean of loop points would lean towards the
/// side with more vertices). The loop-point mean only for a face that cannot
/// be measured.
fn face_middle(solid: &Solid, f: usize) -> DVec3 {
    match kangal_kernel::measure::face_properties(solid, f) {
        Some(p) if p.area > 0.0 && p.centroid.is_finite() => p.centroid,
        _ => face_center(solid, f),
    }
}

/// Puts the sketch's point at `at`; constraints on it would hold it where it
/// was, so they go (the user constrains it again in the sketch).
fn place_point(sketch: &mut Sketch, at: DVec2) {
    match point_of(sketch) {
        Some((id, _)) => {
            for c in sketch.constraints_of(id) {
                sketch.unconstrain(c);
            }
            if let Some(e) = sketch.elements.iter_mut().find(|e| e.id == id) {
                e.curve = SketchEntity::Point { p: at };
            }
        }
        None => {
            sketch.add(SketchEntity::Point { p: at });
        }
    }
}

/// The projected circle of `edge` in the positioning sketch, with the
/// hole's point coincident to its centre (made once; the sketch update keeps
/// the circle on the edge and the solver moves the point with it).
fn concentric(sketch: &mut Sketch, edge: Reference, curve: SketchEntity) {
    let Some((point, _)) = point_of(sketch) else {
        return;
    };
    let circle = sketch
        .linked_to(LinkKind::Projection, &edge)
        .unwrap_or_else(|| {
            sketch.add_linked(curve, ElementRole::Construction, LinkKind::Projection, edge)
        });
    let (a, b) = (Ref::center(circle), Ref::start(point));
    let made = sketch.constraints.iter().any(|c| {
        matches!(c.kind, ConstraintKind::Coincident { a: x, b: y } if (x, y) == (a, b) || (x, y) == (b, a))
    });
    if !made {
        sketch.constrain(ConstraintKind::Coincident { a, b });
    }
}

/// Places the hole's point by its references: each gets its projection in the
/// sketch (made once, kept on the reference by the sketch update), a line a
/// distance from the point with the value it has now, a point a coincidence
/// with it.
fn position_by(sketch: &mut Sketch, refs: &[(Reference, SketchEntity)]) {
    let Some((point, _)) = point_of(sketch) else {
        return;
    };
    let at = Ref::start(point);
    for (reference, curve) in refs {
        let e = sketch
            .linked_to(LinkKind::Projection, reference)
            .unwrap_or_else(|| {
                sketch.add_linked(
                    curve.clone(),
                    ElementRole::Construction,
                    LinkKind::Projection,
                    reference.clone(),
                )
            });
        let line = matches!(curve, SketchEntity::Line { .. });
        let other = if line { Ref::curve(e) } else { Ref::start(e) };
        let made = sketch.constraints.iter().any(|c| match c.kind {
            ConstraintKind::Coincident { a, b } | ConstraintKind::Distance { a, b, .. } => {
                (a, b) == (at, other) || (a, b) == (other, at)
            }
            _ => false,
        });
        if made {
            continue;
        }
        let kind = if line {
            let kind = ConstraintKind::Distance {
                a: at,
                b: other,
                value: 0.0,
                side: 1,
            };
            let value = crate::constrain::measure(sketch, &kind).unwrap_or(0.0);
            crate::constrain::on_current_branch(
                sketch,
                ConstraintKind::Distance {
                    a: at,
                    b: other,
                    value,
                    side: 1,
                },
            )
        } else {
            ConstraintKind::Coincident { a: at, b: other }
        };
        sketch.constrain(kind);
    }
}

/// The references the hole's point is placed by: projections a distance from
/// the point holds to (lines), or one the point is coincident with (`true`: a
/// point). The concentric edge is not one.
pub fn positioning_refs(sketch: &Sketch) -> (Vec<Reference>, bool) {
    let Some((point, _)) = point_of(sketch) else {
        return (Vec::new(), false);
    };
    let at = Ref::start(point);
    let mut lines = Vec::new();
    for c in &sketch.constraints {
        let (a, b, distance) = match c.kind {
            ConstraintKind::Coincident { a, b } => (a, b, false),
            ConstraintKind::Distance { a, b, .. } => (a, b, true),
            _ => continue,
        };
        let other = if a == at {
            b
        } else if b == at {
            a
        } else {
            continue;
        };
        let wanted = if distance { Part::Curve } else { Part::Start };
        if other.part != wanted {
            continue;
        }
        let Some(link) = other.element().and_then(|id| sketch.link(id)) else {
            continue;
        };
        if link.kind != LinkKind::Projection {
            continue;
        }
        if !distance {
            return (vec![link.source.clone()], true);
        }
        lines.push(link.source.clone());
    }
    (lines, false)
}

/// The circular edge the hole's point is made concentric to, if the sketch
/// has one (a linked projection whose centre is coincident to the point).
pub fn concentric_edge(sketch: &Sketch) -> Option<Reference> {
    let (point, _) = point_of(sketch)?;
    let at_point = Ref::start(point);
    sketch.constraints.iter().find_map(|c| {
        let ConstraintKind::Coincident { a, b } = &c.kind else {
            return None;
        };
        let other = if *a == at_point {
            b
        } else if *b == at_point {
            a
        } else {
            return None;
        };
        if other.part != Part::Center {
            return None;
        }
        let id: ElementId = other.element()?;
        let link = sketch.link(id)?;
        (link.kind == LinkKind::Projection).then(|| link.source.clone())
    })
}
