// SPDX-License-Identifier: AGPL-3.0-or-later
//! Move Face (Part Design): faces of the body moved, turned or given another
//! radius, without the features that made them (docs/design/move-face.md). A
//! click in the view fills the active box; a second click takes the face
//! out.

use super::dress_up_command::{body, not_in_consumed_body, on_own_body};
use super::feature::{self, Outcome};
use super::tangent_faces;
use crate::body::{Body, Failure};
use crate::command::{
    more_heading, number_text, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter,
    SelItem,
};
use crate::doc::{FeatureId, FeatureKind, MoveFace, MoveWay, Reference};
use crate::grip::{places, Grip};
use crate::i18n::Lang;
use crate::move_face::{alike, motion, radius_of};
use crate::naming::{FaceName, SubName, SubRef};
use kangal_kernel::geom::Mesh;
use kangal_kernel::move_faces::Motion;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const FACES: &str = "f_move_face_faces";
const ALIKE: &str = "f_move_face_alike";
/// How many there are.
const SAME: &str = "f_move_face_same";
const WAY: &str = "f_move_face_way";
const DISTANCE: &str = "f_move_face_distance";
const DIRECTION: &str = "f_move_face_direction";
const ANGLE: &str = "f_move_face_angle";
const AXIS: &str = "f_move_face_axis";
const RADIUS: &str = "f_move_face_radius";
const NOW: &str = "f_move_face_now";
const SMOOTH: &str = "f_move_face_with_smooth";
const NOTE: &str = "f_move_face_state";

const WAYS: &[&str] = &["mf_shift", "mf_turn", "mf_size"];

struct Computed {
    data: MoveFace,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
}

/// The Move Face dialog; also used to redefine one.
pub struct MoveFaceCommand {
    editing: Option<FeatureId>,
    data: MoveFace,
    /// The three ways with their values: a change of way and back keeps them.
    ways: [MoveWay; 3],
    /// The box of the direction or the axis takes the next pick.
    along: bool,
    /// The radius was typed: another face does not set it again.
    own_radius: bool,
    /// The radius of the last face now.
    now: Option<f64>,
    /// How many faces are like the picked ones.
    alike: usize,
    computed: Option<Computed>,
    filled: [Option<Pick>; 2],
    /// Where the arrow of the distance or the angle stands.
    grip: Option<Grip>,
    refused: Option<Failure>,
}

impl Default for MoveFaceCommand {
    fn default() -> Self {
        let data = MoveFace::new();
        MoveFaceCommand {
            editing: None,
            ways: [
                data.way.clone(),
                MoveWay::Turn {
                    angle: 5f64.to_radians(),
                    axis: None,
                },
                MoveWay::Size { radius: 5.0 },
            ],
            data,
            along: false,
            own_radius: false,
            now: None,
            alike: 0,
            computed: None,
            filled: [None; 2],
            grip: None,
            refused: None,
        }
    }
}

fn index(way: &MoveWay) -> usize {
    match way {
        MoveWay::Shift { .. } => 0,
        MoveWay::Turn { .. } => 1,
        MoveWay::Size { .. } => 2,
    }
}

impl MoveFaceCommand {
    pub fn edit(id: FeatureId, data: &MoveFace) -> Self {
        let mut cmd = MoveFaceCommand {
            editing: Some(id),
            data: data.clone(),
            own_radius: true,
            ..MoveFaceCommand::default()
        };
        cmd.ways[index(&data.way)] = data.way.clone();
        cmd
    }

    /// Selects the faces and the direction in the view while the dialog is
    /// open.
    pub fn show_selection(&self, cx: &mut Cx) {
        let shape = body(cx, self.editing).and_then(|b| cx.build.shape(b));
        let mut items: Vec<SelItem> = Vec::new();
        if let Some(shape) = shape {
            let names = self.data.faces.iter().map(|f| SubName::Face(*f));
            let found = names.filter(|name| shape.resolve(name).is_ok());
            items.extend(found.map(|name| SelItem::Sub {
                feature: shape.owner(&name),
                name,
            }));
        }
        items.extend(self.data.along().and_then(crate::transformation::item_of));
        cx.selection = items;
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<&Failure> {
        self.refused.as_ref().or(self.outcome().failure())
    }

    fn input(&self) -> Option<&Body> {
        self.computed.as_ref()?.input.as_deref()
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
        let outcome = if self.data.faces.is_empty() {
            Outcome::Missing("err_move_face_no_faces")
        } else {
            let mut note = None;
            Outcome::of(crate::move_face::move_face_noted(
                &cx.doc,
                &cx.build,
                &self.data,
                self.editing,
                input.as_deref(),
                &mut note,
            ))
            .map(|body| {
                let mesh = preview_mesh(&body.solid);
                solid = Some(body.solid);
                mesh
            })
        };
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data: self.data.clone(),
            input,
            outcome,
            solid,
        });
    }

    /// The arrow at the first face: along the way it moves, or about its axis.
    fn grip_at(&self, cx: &Cx) -> Option<Grip> {
        let input = cx.build.input(&cx.doc, self.editing)?;
        let name = self.data.faces.first()?;
        let first = input.resolve_face(name).ok()?;
        let (at, _) = places::face(&input, name)?;
        // The way of one unit, whatever the value is.
        let mut unit = self.data.clone();
        match &mut unit.way {
            MoveWay::Shift { distance, .. } => *distance = 1.0,
            MoveWay::Turn { angle, .. } => *angle = 1.0,
            MoveWay::Size { .. } => return None,
        }
        let way = motion(&cx.doc, &cx.build, &input, &unit, first, self.editing).ok()?;
        let grip = match way {
            Motion::Shift(dir) => Grip::line(DISTANCE, at, dir),
            Motion::Turn { origin, dir, .. } => {
                let dir = dir.try_normalize()?;
                let centre = origin + dir * (at - origin).dot(dir);
                // The arrow stands on the edge farthest from the axis.
                let solid = &input.solid;
                let corners = solid.faces[first].loops.iter().flatten();
                let out = corners
                    .map(|ce| solid.vertices[solid.edges[ce.edge].start] - centre)
                    .map(|v| v.reject_from_normalized(dir))
                    .max_by(|a, b| a.length().total_cmp(&b.length()))?;
                let half = std::f64::consts::PI;
                Grip::circle(ANGLE, centre, dir, out.try_normalize()?, out.length())
                    .range(-half, half)
            }
            Motion::Radius(_) => return None,
        };
        grip.is_sound().then_some(grip)
    }

    /// A face into the box, or out of it.
    fn pick_face(&mut self, cx: &mut Cx, item: &SelItem) -> Result<(), Failure> {
        let SelItem::Sub { name, feature } = item else {
            return Ok(());
        };
        let SubName::Face(face) = name else {
            return Ok(());
        };
        if !on_own_body(cx, self.editing, *feature) {
            return Err("err_other_body".into());
        }
        if let Some(failure) = not_in_consumed_body(cx, self.editing, name) {
            return Err(failure);
        }
        // A face of a later feature is not in the body this one starts from.
        if self
            .editing
            .is_some_and(|me| !cx.doc.precedes(face.feature, me))
        {
            return Ok(());
        }
        match self.data.faces.iter().position(|f| f == face) {
            Some(i) => {
                self.data.faces.remove(i);
            }
            None => self.data.faces.push(*face),
        }
        Ok(())
    }

    /// The faces like the picked ones, to be kept by name.
    fn others(&self) -> Vec<FaceName> {
        let Some(body) = self.input() else {
            return Vec::new();
        };
        let name = |f| match body.named().name_of(SubRef::Face(f)) {
            SubName::Face(name) => Some(name),
            _ => None,
        };
        let found = alike(body, &self.data.faces).into_iter();
        found.filter_map(name).collect()
    }

    fn set_along(&mut self, to: Option<Reference>) {
        match &mut self.data.way {
            MoveWay::Shift { direction, .. } => *direction = to,
            MoveWay::Turn { axis, .. } => *axis = to,
            MoveWay::Size { .. } => {}
        }
    }
}

impl Command for MoveFaceCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        "move_face"
    }

    fn prompt(&self) -> &'static str {
        match (self.along, &self.data.way) {
            (true, MoveWay::Shift { .. }) => "prompt_move_face_direction",
            (true, MoveWay::Turn { .. }) => "prompt_move_face_axis",
            _ => "prompt_move_face_faces",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn grips(&self, _cx: &Cx) -> Vec<Grip> {
        self.grip.into_iter().collect()
    }

    fn request(&self) -> Request {
        let pick = match (self.along, &self.data.way) {
            (true, MoveWay::Shift { .. }) => SelFilter::Direction,
            (true, MoveWay::Turn { .. }) => SelFilter::Axis,
            _ => SelFilter::Face,
        };
        Request {
            pick: Some(pick),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let slot = |k: usize, active| FieldValue::Slot {
            filled: self.filled[k],
            active,
        };
        let mut rows = vec![row(FACES, slot(0, !self.along))];
        rows.extend(tangent_faces::row(self.data.faces.len()));
        if self.alike > 0 {
            rows.push(row(SAME, FieldValue::Text));
            rows.push(row(ALIKE, FieldValue::Button { enabled: true }));
        }
        rows.push(row(
            WAY,
            FieldValue::Choice {
                options: WAYS,
                selected: index(&self.data.way),
            },
        ));
        match &self.data.way {
            MoveWay::Shift { distance, .. } => {
                rows.push(row(DISTANCE, FieldValue::Length(*distance)));
                rows.push(row(DIRECTION, slot(1, self.along)));
            }
            MoveWay::Turn { angle, .. } => {
                rows.push(row(ANGLE, FieldValue::Angle(*angle)));
                rows.push(row(AXIS, slot(1, self.along)));
            }
            MoveWay::Size { radius } => {
                rows.push(row(RADIUS, FieldValue::Length(*radius)));
                if self.now.is_some() {
                    rows.push(row(NOW, FieldValue::Text));
                }
            }
        }
        rows.extend(feature::note_row(NOTE, self.note()));
        if !matches!(self.data.way, MoveWay::Size { .. }) {
            rows.push(more_heading());
            rows.push(row(SMOOTH, FieldValue::Bool(self.data.smooth)));
        }
        rows
    }

    fn refined(&self) -> bool {
        !self.data.smooth
    }

    fn at_fault(&self) -> Option<&Failure> {
        self.note()
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match (key, self.now) {
            (NOW, Some(r)) => format!("{} mm", number_text(r, 3)),
            (SAME, _) => self.alike.to_string(),
            _ => feature::note_text(key, NOTE, self.note(), lang),
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        let input = cx.build.input(&cx.doc, self.editing);
        let last = self.data.faces.last();
        self.now = last.and_then(|f| radius_of(input.as_deref()?, f));
        if let (MoveWay::Size { radius }, Some(now), false) =
            (&mut self.data.way, self.now, self.own_radius)
        {
            *radius = now;
        }
        self.update(cx);
        self.alike = self
            .input()
            .map_or(0, |body| alike(body, &self.data.faces).len());
        let faces = match self.data.faces[..] {
            [] => None,
            [face] => {
                let name = SubName::Face(face);
                body(cx, self.editing)
                    .and_then(|b| cx.build.shape(b))
                    .and_then(|shape| {
                        let sub = shape.resolve(&name).ok()?;
                        Some(Pick::Sub(shape.owner(&name), sub))
                    })
                    .or(Some(Pick::Several(1)))
            }
            _ => Some(Pick::Several(self.data.faces.len())),
        };
        let along = self.data.along();
        let along = along.map(|r| crate::transformation::pick_of(cx, r));
        self.filled = [faces, along];
        self.grip = self.grip_at(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (FACES, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.faces.clear();
                }
                if active {
                    self.along = false;
                }
            }
            (DIRECTION | AXIS, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.set_along(None);
                }
                self.along = active;
            }
            (WAY, FieldValue::Choice { selected, .. }) => {
                self.ways[index(&self.data.way)] = self.data.way.clone();
                if let Some(way) = self.ways.get(selected) {
                    self.data.way = way.clone();
                }
                self.along = false;
            }
            (SMOOTH, FieldValue::Bool(on)) => self.data.smooth = on,
            (key, FieldValue::Length(v) | FieldValue::Angle(v)) => match &mut self.data.way {
                MoveWay::Shift { distance, .. } if key == DISTANCE => *distance = v,
                MoveWay::Turn { angle, .. } if key == ANGLE => *angle = v,
                MoveWay::Size { radius } if key == RADIUS => {
                    *radius = v;
                    self.own_radius = true;
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let more = match key {
            tangent_faces::KEY => tangent_faces::more(self.input(), &self.data.faces, &[]),
            ALIKE => self.others(),
            _ => return Ok(Flow::Continue),
        };
        self.data.faces.extend(more);
        self.show_selection(cx);
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.along {
            if let Some(r) = crate::transformation::reference_of(item) {
                let again = self.data.along() == Some(&r);
                self.set_along((!again).then_some(r));
                self.along = again;
            }
        } else {
            self.refused = self.pick_face(cx, item).err();
        }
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

    fn holds_pick(&self) -> bool {
        !self.data.faces.is_empty() || self.data.along().is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            "MoveFace",
            FeatureKind::MoveFace(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
