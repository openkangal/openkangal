// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wall On Edge (Generative Sheetmetal Design): the Wall On Edge
//! Definition dialog (docs/design/sheetmetal-core.md). Walls of the part's
//! thickness bent up from straight edges of walls, one on each edge of the
//! Edges box: Height and its type (from the outer or inner mould line, or
//! the straight part only), Angle (between the two walls
//! themselves), Clearance (the wall moves back from the edge), Reverse Position
//! (the bend turns to the other side), Invert Material Side (the wall's
//! thickness on the other side of its mould line), and the bend radius of
//! the part or a radius of its own.
//!
//! A click in the view fills the active box; a second click on the same
//! object takes it out; a click on a box makes it active, a click on the
//! active box empties it. An empty box is never an error: OK says what is
//! missing.

use super::dress_up_command::{body, not_in_consumed_body, on_own_body};
use super::feature::{self, Outcome};
use super::sm_options;
use super::sm_shape::{self, ANGLE_BY, ANGLE_FACE, UP_TO, UP_TO_FACE};
use crate::body::{Body, Failure};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, SmHeightType, SmWallOnEdge};
use crate::grip::places::{self, WallPlace};
use crate::grip::Grip;
use crate::i18n::Lang;
use crate::naming::SubName;
use crate::sheet_metal::SmBendPlace;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::f64::consts::PI;
use std::sync::Arc;

const HEIGHT: &str = "f_sm_wall_on_edge_height";
const HEIGHT_TYPE: &str = "f_sm_wall_on_edge_height_type";
const HEIGHT_TYPES: &[&str] = &["sm_height_outer", "sm_height_inner", "sm_height_straight"];
const CLEARANCE: &str = "f_sm_wall_on_edge_clearance";
const ANGLE: &str = "f_sm_wall_on_edge_angle";
const EDGES: &str = "f_sm_wall_on_edge_edges";
const PLACE: &str = "f_sm_wall_on_edge_place";
const PLACES: &[&str] = &[
    "sm_place_inside",
    "sm_place_outside",
    "sm_place_bend",
    "sm_place_outermost",
];
const REVERSE: &str = "f_sm_wall_on_edge_reverse";
const INVERT: &str = "f_sm_wall_on_edge_invert";
const OWN_RADIUS: &str = "f_sm_wall_on_edge_own_radius";
const RADIUS: &str = "f_sm_wall_on_edge_radius";
const NOTE: &str = "f_sm_wall_on_edge_state";

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Edges,
    UpTo,
    Angle,
}

/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {
    data: SmWallOnEdge,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
    /// Where the first wall stands, for its grips.
    place: Option<WallPlace>,
}

/// The Wall On Edge Definition dialog; also used to redefine one.
pub struct SmWallOnEdgeCommand {
    editing: Option<FeatureId>,
    data: SmWallOnEdge,
    active: Active,
    /// What the boxes show, as of the last update.
    filled: [Option<Pick>; 3],
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
    computed: Option<Computed>,
    /// The part's bend radius, shown while the wall has none of its own.
    part_radius: f64,
    /// The depth and the width of the part's relief.
    part_relief: [f64; 2],
    /// The K factor its bends get, and who decided it.
    decided: sm_options::Decided,
}

impl Default for SmWallOnEdgeCommand {
    fn default() -> Self {
        SmWallOnEdgeCommand {
            editing: None,
            data: SmWallOnEdge::new(),
            active: Active::Edges,
            filled: [None; 3],
            refused: None,
            computed: None,
            part_radius: 0.0,
            part_relief: [0.0; 2],
            decided: sm_options::Decided::default(),
        }
    }
}

impl SmWallOnEdgeCommand {
    pub fn edit(id: FeatureId, data: &SmWallOnEdge) -> Self {
        SmWallOnEdgeCommand {
            editing: Some(id),
            data: data.clone(),
            ..SmWallOnEdgeCommand::default()
        }
    }

    /// Selects what the boxes hold in the view (highlighted while the
    /// dialog is open), as far as it exists in the displayed solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        let mut items = Vec::new();
        if let Some(shape) = body(cx, self.editing).and_then(|b| cx.build.shape(b)) {
            for name in self.subs() {
                if shape.resolve(&name).is_ok() {
                    items.push(SelItem::Sub {
                        feature: shape.owner(&name),
                        name,
                    });
                }
            }
        }
        let up_to = self.data.up_to.as_ref().and_then(|u| u.face.as_ref());
        let by = self.data.angle_by.as_ref().and_then(|b| b.face.as_ref());
        let faces = up_to.into_iter().chain(by);
        items.extend(faces.filter_map(crate::transformation::item_of));
        cx.selection = items;
    }

    /// The faces and edges the boxes hold, as names.
    fn subs(&self) -> Vec<SubName> {
        let mut names = Vec::new();
        names.extend(self.data.edges.iter().map(|m| SubName::Edge(m.clone())));
        names
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<&Failure> {
        self.refused.as_ref().or(self.outcome().failure())
    }

    /// What is missing before the kernel can run: the i18n key. An empty
    /// box is only "missing"; values that cannot make a wall are said by
    /// the replay (`sheet_metal::preview`).
    fn check(&self) -> Result<(), &'static str> {
        if self.data.edges.is_empty() {
            return Err("err_sm_wall_on_edge_no_edges");
        }
        let no_face = self.data.up_to.as_ref().is_some_and(|u| u.face.is_none())
            || self
                .data
                .angle_by
                .as_ref()
                .is_some_and(|b| b.face.is_none());
        if no_face {
            return Err("err_sm_no_face");
        }
        Ok(())
    }

    /// Brings the result up to date; the kernel runs only when the data or
    /// the body before the feature changed.
    fn update(&mut self, cx: &Cx) {
        let input = cx.build.input(&cx.doc, self.editing);
        let same = self.computed.as_ref().is_some_and(|c| {
            c.data == self.data
                && match (&c.input, &input) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                }
        });
        if same || kangal_kernel::interrupt::stopped() {
            return;
        }
        let mut solid = None;
        let mut place = None;
        let outcome = match self.check() {
            Err(key) => Outcome::Missing(key),
            Ok(()) => Outcome::noted(
                crate::sheet_metal::preview_sheet(
                    &cx.doc,
                    &cx.build,
                    self.editing,
                    FeatureKind::SmWallOnEdge(self.data.clone()),
                )
                .map(|sheet| {
                    let note = sheet.note.clone();
                    (sheet, note)
                }),
            )
            .map(|sheet| {
                place = places::wall_on_edge(&sheet, &self.data);
                let mesh = preview_mesh(&sheet.body.solid);
                solid = Some(sheet.body.solid);
                mesh
            }),
        };
        // Stopped: no result, the last one stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data: self.data.clone(),
            input,
            outcome,
            solid,
            place,
        });
    }

    /// An object picked while the dialog is open: into the active box, out
    /// of it when it is there already.
    fn pick_item(&mut self, cx: &mut Cx, item: &SelItem) -> Result<(), Failure> {
        match self.active {
            Active::Edges => {
                if let Some(SubName::Edge(edge)) = input_sub(self.editing, cx, item)? {
                    toggle(&mut self.data.edges, edge);
                }
            }
            Active::UpTo => {
                if let Some(x) = &mut self.data.up_to {
                    sm_shape::take(&mut x.face, item);
                }
            }
            Active::Angle => {
                if let Some(x) = &mut self.data.angle_by {
                    sm_shape::take(&mut x.face, item);
                }
            }
        }
        Ok(())
    }
}

/// The edge of the body before the feature that a picked one stands
/// for; `None` for other picks and for objects of later features.
pub(super) fn input_sub(
    editing: Option<FeatureId>,
    cx: &Cx,
    item: &SelItem,
) -> Result<Option<SubName>, Failure> {
    let SelItem::Sub { name, feature } = item else {
        return Ok(None);
    };
    // A pick in the flat view (Fold/Unfold) names the flat solid's edge: the
    // folded edge it stands for is the input.
    let mapped;
    let name = match body(cx, editing) {
        Some(b) if cx.build.unfolded.contains(&b) && matches!(name, SubName::Edge(_)) => {
            mapped = crate::sheet_metal::folded_edge(&cx.doc, &cx.build, b, name)?;
            &mapped
        }
        _ => name,
    };
    if !on_own_body(cx, editing, *feature) {
        return Err("err_other_body".into());
    }
    if let Some(failure) = not_in_consumed_body(cx, editing, name) {
        return Err(failure);
    }
    let earlier = |f: FeatureId| editing.is_none_or(|me| cx.doc.precedes(f, me));
    let ok = match name {
        SubName::Face(face) => earlier(face.feature),
        SubName::Edge(m) | SubName::Vertex(m) => m.faces.iter().all(|f| earlier(f.feature)),
    };
    Ok(ok.then(|| name.clone()))
}

/// Adds `x` to the list, or takes it out when it is there.
pub(super) fn toggle<T: PartialEq>(list: &mut Vec<T>, x: T) {
    match list.iter().position(|y| *y == x) {
        Some(i) => {
            list.remove(i);
        }
        None => list.push(x),
    }
}

/// What a box of faces or edges shows: the object, or `N elements`.
pub(super) fn filled(cx: &Cx, editing: Option<FeatureId>, names: &[SubName]) -> Option<Pick> {
    match names {
        [] => None,
        [name] => body(cx, editing)
            .and_then(|b| cx.build.shape(b))
            .and_then(|shape| {
                let sub = shape.resolve(name).ok()?;
                Some(Pick::Sub(shape.owner(name), sub))
            })
            .or(Some(Pick::Several(1))),
        names => Some(Pick::Several(names.len())),
    }
}

impl Command for SmWallOnEdgeCommand {
    fn id(&self) -> &'static str {
        "sm_wall_on_edge"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Edges => "prompt_sm_wall_on_edge_edges",
            Active::UpTo => "prompt_sm_up_to_face",
            Active::Angle => "prompt_sm_angle_face",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn grips(&self, _cx: &Cx) -> Vec<Grip> {
        let Some(p) = self.computed.as_ref().and_then(|c| c.place) else {
            return Vec::new();
        };
        // The arc stands a little inside the end of the wall, whose arrow
        // then has its place.
        let radius = 0.7 * (p.foot - p.corner).dot(p.up) + 0.7 * self.data.height;
        let mut grips = Vec::new();
        // A value that a face gives has no arrow.
        if self.data.up_to.is_none() {
            grips.push(Grip::line(HEIGHT, p.foot, p.up).range(0.0, f64::INFINITY));
        }
        if self.data.angle_by.is_none() {
            grips.push(Grip::circle(ANGLE, p.corner, p.axis, p.back, radius).range(0.0, PI));
        }
        grips.push(Grip::flip(REVERSE, p.corner, p.axis.cross(p.back)));
        grips
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Edges => SelFilter::Edge,
                Active::UpTo | Active::Angle => SelFilter::Plane,
            }),
            point: false,
            dialog: true,
        }
    }

    fn refined(&self) -> bool {
        self.data.limits.is_some()
            || self.data.k_factor.is_some()
            || self.data.ends.is_some()
            || self.data.angle_by.is_some()
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: HEIGHT,
                value: FieldValue::Length(self.data.height),
            },
            Field {
                key: HEIGHT_TYPE,
                value: FieldValue::Choice {
                    options: HEIGHT_TYPES,
                    selected: match self.data.height_type {
                        SmHeightType::OuterMould => 0,
                        SmHeightType::InnerMould => 1,
                        SmHeightType::Straight => 2,
                    },
                },
            },
            Field {
                key: CLEARANCE,
                value: FieldValue::Length(self.data.clearance),
            },
            Field {
                key: PLACE,
                value: FieldValue::Choice {
                    options: PLACES,
                    selected: match (self.data.place, self.data.invert) {
                        (SmBendPlace::Mould, false) => 0,
                        (SmBendPlace::Mould, true) => 1,
                        (SmBendPlace::Bend, _) => 2,
                        (SmBendPlace::Outermost, _) => 3,
                    },
                },
            },
            Field {
                key: ANGLE,
                value: FieldValue::Angle(self.data.angle),
            },
            Field {
                key: EDGES,
                value: FieldValue::Slot {
                    filled: self.filled[0],
                    active: self.active == Active::Edges,
                },
            },
            Field {
                key: REVERSE,
                value: FieldValue::Bool(self.data.reverse),
            },
            Field {
                key: INVERT,
                value: FieldValue::Bool(self.data.invert),
            },
            Field {
                key: OWN_RADIUS,
                value: FieldValue::Bool(self.data.radius.is_some()),
            },
            Field {
                key: RADIUS,
                value: FieldValue::Length(self.data.radius.unwrap_or(self.part_radius)),
            },
        ];
        let on = |a: Active| self.active == a;
        let up_to = sm_shape::up_to_rows(&self.data.up_to, self.filled[1], on(Active::UpTo));
        rows.extend(up_to);
        rows.extend(feature::note_row(NOTE, self.note()));
        rows.push(more_heading());
        let by = sm_shape::angle_rows(&self.data.angle_by, self.filled[2], on(Active::Angle));
        rows.extend(by);
        rows.extend(sm_shape::end_rows(&self.data.ends));
        rows.extend(sm_options::limit_rows(&self.data.limits, self.part_relief));
        rows.extend(sm_options::k_rows(&self.data.k_factor, self.decided.k()));
        rows
    }

    /// The radius row is the part's until the wall has a radius of its own.
    fn field_enabled(&self, key: &str) -> bool {
        (key != RADIUS || self.data.radius.is_some())
            && (!matches!(key, HEIGHT | HEIGHT_TYPE) || self.data.up_to.is_none())
            && (key != ANGLE || self.data.angle_by.is_none())
            && sm_options::enabled(&self.data.limits, &self.data.k_factor, key)
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        let decided = self.decided.text(key, lang);
        decided.unwrap_or_else(|| feature::note_text(key, NOTE, self.note(), lang))
    }

    fn sync(&mut self, cx: &mut Cx) {
        if let Some((_, p)) = cx.doc.sheet_parameters() {
            self.part_radius = p.bend_radius;
            self.part_relief = [p.relief_l1, p.relief_l2];
            self.decided = sm_options::Decided::of(crate::sheet_metal::wall_k(p, &self.data));
        }
        let up_to = self.data.up_to.as_ref().and_then(|u| u.face.as_ref());
        let by = self.data.angle_by.as_ref().and_then(|b| b.face.as_ref());
        self.filled = [
            filled(cx, self.editing, &self.subs()),
            sm_shape::shown(cx, up_to),
            sm_shape::shown(cx, by),
        ];
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (HEIGHT, FieldValue::Length(v)) => self.data.height = v,
            (HEIGHT_TYPE, FieldValue::Choice { selected, .. }) => {
                self.data.height_type = match selected {
                    1 => SmHeightType::InnerMould,
                    2 => SmHeightType::Straight,
                    _ => SmHeightType::OuterMould,
                }
            }
            (CLEARANCE, FieldValue::Length(v)) => self.data.clearance = v,
            (ANGLE, FieldValue::Angle(v)) => self.data.angle = v,
            (REVERSE, FieldValue::Bool(b)) => self.data.reverse = b,
            (INVERT, FieldValue::Bool(b)) => self.data.invert = b,
            (PLACE, FieldValue::Choice { selected, .. }) => {
                let (place, invert) = match selected {
                    1 => (SmBendPlace::Mould, true),
                    2 => (SmBendPlace::Bend, false),
                    3 => (SmBendPlace::Outermost, false),
                    _ => (SmBendPlace::Mould, false),
                };
                (self.data.place, self.data.invert) = (place, invert);
            }
            (UP_TO_FACE, FieldValue::Slot { filled, active }) => {
                if let (None, Some(x)) = (filled, &mut self.data.up_to) {
                    x.face = None;
                }
                if active {
                    self.active = Active::UpTo;
                }
            }
            (ANGLE_FACE, FieldValue::Slot { filled, active }) => {
                if let (None, Some(x)) = (filled, &mut self.data.angle_by) {
                    x.face = None;
                }
                if active {
                    self.active = Active::Angle;
                }
            }
            (OWN_RADIUS, FieldValue::Bool(b)) => {
                self.data.radius = b.then_some(self.data.radius.unwrap_or(self.part_radius))
            }
            (RADIUS, FieldValue::Length(v)) if self.data.radius.is_some() => {
                self.data.radius = Some(v)
            }
            (EDGES, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.edges.clear();
                }
                if active {
                    self.active = Active::Edges;
                }
            }
            _ => {
                sm_shape::set_up_to(&mut self.data.up_to, key, &value);
                sm_shape::set_angle_by(&mut self.data.angle_by, key, &value);
                sm_shape::set_ends(&mut self.data.ends, key, &value);
                // The box of a face just asked for waits for it.
                self.active = match (key, &value) {
                    (UP_TO, FieldValue::Bool(true)) => Active::UpTo,
                    (ANGLE_BY, FieldValue::Bool(true)) => Active::Angle,
                    (UP_TO | ANGLE_BY, _) => Active::Edges,
                    _ => self.active,
                };
                sm_options::set_limits(&mut self.data.limits, self.part_relief, key, value);
                sm_options::set_k(&mut self.data.k_factor, self.decided.k(), key, value);
            }
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.pick_item(cx, item).err();
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome().made().cloned()
    }

    /// The preview is the whole changed body: it is drawn instead of it.
    fn preview_replaces(&self, cx: &Cx) -> Option<FeatureId> {
        body(cx, self.editing)
    }

    fn preview_solid(&self) -> Option<&kangal_kernel::brep::Solid> {
        self.computed.as_ref()?.solid.as_ref()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    /// The boxes are shown as the selection: Cancel takes them back.
    fn holds_pick(&self) -> bool {
        !self.data.edges.is_empty()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            "Wall On Edge",
            FeatureKind::SmWallOnEdge(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
