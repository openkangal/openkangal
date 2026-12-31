// SPDX-License-Identifier: AGPL-3.0-or-later
//! Standard Part (Part Design): the Standard Part Definition dialog
//! (docs/design/standard-parts.md section 5). Which part it is comes from the
//! shared chooser; here it is placed: on a plane, its axis through a point, a
//! line or a round face. Picking a hole or a shaft also takes the size that
//! belongs to it.

use super::feature::{self, Outcome};
use super::standard_chooser::{remember_use, StandardChooser};
use crate::body::{Body, Failure};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Picture, Request, SelFilter,
    SelItem,
};
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::Lang;
use crate::material::{self, Target};
use crate::naming::SubRef;
use crate::standard_part::library::{self, Choice};
use crate::standard_part::{describe, failure, tool, whole_part, StandardPart};
use crate::transformation::{item_of, pick_of, reference_of};
use kangal_kernel::geom::Mesh;
use kangal_kernel::surface::Surface;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const BASE: &str = "Standard Part";
const AXIS: &str = "f_std_axis";
const PLANE: &str = "f_std_plane";
const REVERSED: &str = "f_std_reversed";
const TURN: &str = "f_std_turn";
const NOTE: &str = "f_std_state";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Axis,
    Plane,
}

struct Computed {
    data: StandardPart,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
}

/// The Standard Part Definition dialog; also used to redefine one.
pub struct StandardPartCommand {
    editing: Option<FeatureId>,
    chooser: StandardChooser,
    /// The place; its choice is the chooser's.
    data: StandardPart,
    active: Active,
    /// What the boxes show, as of the last update: axis and plane.
    boxes: [Option<Pick>; 2],
    computed: Option<Computed>,
}

impl StandardPartCommand {
    pub fn new(cx: &Cx) -> Self {
        let first = Choice::new("hexagon_screw", "M8");
        Self::of(cx, None, StandardPart::new(first))
    }

    pub fn edit(cx: &Cx, id: FeatureId, data: &StandardPart) -> Self {
        Self::of(cx, Some(id), data.clone())
    }

    fn of(cx: &Cx, editing: Option<FeatureId>, data: StandardPart) -> Self {
        let chooser = StandardChooser::new(&data.choice, cx.options.reading_format());
        StandardPartCommand {
            editing,
            chooser,
            data,
            active: Active::Axis,
            boxes: [None, None],
            computed: None,
        }
    }

    /// Selects what the boxes hold in the view.
    pub fn show_selection(&self, cx: &mut Cx) {
        let picked = [&self.data.axis, &self.data.plane];
        cx.selection = picked.into_iter().flatten().filter_map(item_of).collect();
    }

    fn failure(&self) -> Option<&Failure> {
        self.computed.as_ref()?.outcome.failure()
    }

    fn update(&mut self, cx: &Cx) {
        self.data.choice = self.chooser.choice().clone();
        let input = cx.build.input(&cx.doc, self.editing);
        let same = self.computed.as_ref().is_some_and(|c| {
            let body = match (&c.input, &input) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            body && c.data == self.data
        });
        if same || kangal_kernel::interrupt::stopped() {
            return;
        }
        let made = self.make(cx, input.as_deref());
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data: self.data.clone(),
            input,
            outcome: Outcome::noted(made),
        });
    }

    fn make(&self, cx: &Cx, input: Option<&Body>) -> Result<(Mesh, Option<Failure>), Failure> {
        if let Some(refusal) = self.chooser.refusal() {
            return Err(failure(refusal));
        }
        let made = tool(&cx.doc, &cx.build, &self.data, self.editing, input)?;
        let note = feature::body_takes(cx, self.editing, BASE, true, "", &made)?;
        Ok((preview_mesh(&made.solid), note))
    }

    fn read_boxes(&mut self, cx: &Cx) {
        let picked = [&self.data.axis, &self.data.plane];
        self.boxes = picked.map(|r| r.as_ref().map(|r| pick_of(cx, r)));
    }

    fn placing(&self) -> [Field; 4] {
        let slot = |key, filled, box_: Active| Field {
            key,
            value: FieldValue::Slot {
                filled,
                active: self.active == box_,
            },
        };
        let [axis, plane] = self.boxes.clone();
        [
            slot(AXIS, axis, Active::Axis),
            slot(PLANE, plane, Active::Plane),
            Field {
                key: REVERSED,
                value: FieldValue::Bool(self.data.reversed),
            },
            Field {
                key: TURN,
                value: FieldValue::Angle(self.data.turn),
            },
        ]
    }
}

/// The diameter of the round face `item` is, mm.
fn diameter(cx: &Cx, item: &SelItem) -> Option<f64> {
    let SelItem::Sub { feature, name } = item else {
        return None;
    };
    // The face belongs to the feature that made it, its solid to the body.
    let shape = cx.build.shape(*feature)?;
    let SubRef::Face(face) = shape.resolve(name).ok()? else {
        return None;
    };
    match &shape.solid.faces[face].surface {
        Surface::Cylinder(c) => Some(2.0 * c.radius),
        _ => None,
    }
}

/// The first solid of a body brings its material, as far as none was given.
fn bring_material(cx: &mut Cx, choice: &Choice) {
    let Some(body) = cx.doc.in_work_body() else {
        return;
    };
    let has_solid = cx.build.input(&cx.doc, None).is_some();
    if has_solid || cx.doc.state.materials.of_body(body).is_some() {
        return;
    }
    let data = library::data(choice).ok();
    let own = data.and_then(|d| material::builtin(d.material.name));
    cx.doc.state.materials.set(Target::Body(body), own);
}

/// The part document of a standard part is called by its new size.
fn follow(cx: &mut Cx, id: FeatureId, choice: &Choice) {
    let whole = whole_part(&cx.doc).filter(|(f, _)| *f == id);
    let Some(before) = whole.map(|(_, p)| p.choice.clone()) else {
        return;
    };
    let named = cx.doc.state.properties.part_number.is_some();
    if named {
        describe(&mut cx.doc.state, Some(&before), choice);
    }
}

impl Command for StandardPartCommand {
    fn id(&self) -> &'static str {
        "standard_part"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Axis => "prompt_standard_part",
            Active::Plane => "prompt_standard_part_plane",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Axis => SelFilter::RefAxis,
                Active::Plane => SelFilter::Plane,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = self.chooser.rows();
        rows.extend(self.placing());
        rows.extend(feature::note_row(NOTE, self.failure()));
        rows.push(more_heading());
        rows.extend(self.chooser.more());
        rows
    }

    fn refined(&self) -> bool {
        self.chooser.modelled()
    }

    fn live_text(&self, key: &str) -> bool {
        key == super::standard_chooser::SEARCH
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        let own = self.chooser.text(key, lang);
        own.unwrap_or_else(|| feature::note_text(key, NOTE, self.failure(), lang))
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == super::standard_chooser::SEARCH {
            self.chooser.search(text);
        }
        Ok(())
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        self.chooser.list(key).unwrap_or_default()
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        self.chooser.columns(key)
    }

    fn pictures(&self, key: &str) -> Vec<Arc<Picture>> {
        self.chooser.pictures(key)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.chooser.format = cx.options.reading_format();
        self.chooser.offer_used(&cx.options);
        self.read_boxes(cx);
        self.update(cx);
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        let made = self.computed.as_ref()?;
        Some(made.outcome.ready().map(|_| ()))
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, &value) {
            (AXIS, FieldValue::Slot { filled, .. }) => {
                self.active = Active::Axis;
                if filled.is_none() {
                    self.data.axis = None;
                }
            }
            (PLANE, FieldValue::Slot { filled, .. }) => {
                self.active = Active::Plane;
                if filled.is_none() {
                    self.data.plane = None;
                }
            }
            (REVERSED, FieldValue::Bool(b)) => self.data.reversed = *b,
            (TURN, FieldValue::Angle(a)) if a.is_finite() => self.data.turn = *a,
            _ => {
                self.chooser.set(key, &value);
            }
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let picked = reference_of(item);
        match self.active {
            Active::Axis if self.data.axis == picked => self.data.axis = None,
            Active::Axis => {
                self.data.axis = picked;
                if self.editing.is_none() {
                    diameter(cx, item).map(|d| self.chooser.fit(d));
                }
                if self.data.plane.is_none() {
                    self.active = Active::Plane;
                }
            }
            Active::Plane if self.data.plane == picked => self.data.plane = None,
            Active::Plane => self.data.plane = picked,
        }
        self.read_boxes(cx);
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.computed.as_ref()?.outcome.made().cloned()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    fn holds_pick(&self) -> bool {
        self.data.plane.is_some() || self.data.axis.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        match &self.computed {
            Some(c) => c.outcome.ready()?,
            None => return Err("err_std_shape"),
        };
        let data = self.data.clone();
        let editing = self.editing;
        remember_use(cx, &data.choice);
        feature::commit_with(cx, editing, BASE, |cx| {
            match editing {
                None => bring_material(cx, &data.choice),
                Some(id) => follow(cx, id, &data.choice),
            }
            FeatureKind::StandardPart(Box::new(data))
        });
        Ok(Flow::Finish)
    }
}
