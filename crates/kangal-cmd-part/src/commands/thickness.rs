// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thickness (Part Design dress-up): the Thickness Definition dialog
//! (docs/design/thickness.md). A default thickness and three face boxes: the
//! faces that take the default thickness, the faces with a thickness of
//! their own and, under More, the faces to ignore. A click in the view fills the active box; a second click on
//! a face takes it out; a click on a box makes it active, a click on the
//! active box empties it. An empty box is never an error (OK says the
//! faces are missing).

use super::dress_up_command::{body, not_in_consumed_body, on_own_body};
use super::feature::{self, Outcome};
use super::tangent_faces;
use crate::body::{Body, Failure};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, OtherThickness, Thickness};
use crate::grip::{places, Grip};
use crate::i18n::Lang;
use crate::naming::{FaceName, SubName};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const VALUE: &str = "f_thickness_value";
const FACES: &str = "f_thickness_faces";
const OTHERS: &str = "f_thickness_others";
const OTHER_THICKNESS: &str = "f_thickness_other_value";
const IGNORED: &str = "f_thickness_ignored";
const NOTE: &str = "f_thickness_state";

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Faces,
    Others,
    Ignored,
}

/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {
    data: Thickness,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
}

/// The Thickness Definition dialog; also used to redefine one.
pub struct ThicknessCommand {
    editing: Option<FeatureId>,
    data: Thickness,
    active: Active,
    /// The thickness the next other-thickness face gets (the Other
    /// thickness row while that box is empty).
    other_value: Option<f64>,
    computed: Option<Computed>,
    /// What the boxes show, as of the last update.
    filled: [Option<Pick>; 3],
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
}

impl Default for ThicknessCommand {
    fn default() -> Self {
        ThicknessCommand {
            editing: None,
            data: Thickness::new(),
            active: Active::Faces,
            other_value: None,
            computed: None,
            filled: [None; 3],
            refused: None,
        }
    }
}

impl ThicknessCommand {
    /// Starts with the value the user set (Options > Part).
    pub fn with_options(mut self, o: &kangal_core::options::Options) -> Self {
        self.data.thickness = o.length(&crate::settings::ADDED_THICKNESS);
        self
    }

    pub fn edit(id: FeatureId, data: &Thickness) -> Self {
        ThicknessCommand {
            editing: Some(id),
            data: data.clone(),
            ..ThicknessCommand::default()
        }
    }

    /// Selects the faces of the boxes in the view (highlighted while the
    /// dialog is open), as far as they exist in the displayed solid.
    pub fn show_faces(&self, cx: &mut Cx) {
        let shape = body(cx, self.editing).and_then(|b| cx.build.shape(b));
        cx.selection = match shape {
            Some(shape) => self
                .data
                .faces
                .iter()
                .chain(self.data.others.iter().map(|o| &o.face))
                .chain(&self.data.ignored)
                .map(|f| SubName::Face(*f))
                .filter(|name| shape.resolve(name).is_ok())
                .map(|name| SelItem::Sub {
                    feature: shape.owner(&name),
                    name,
                })
                .collect(),
            None => Vec::new(),
        };
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<&Failure> {
        self.refused.as_ref().or(self.outcome().failure())
    }

    /// The value of the Other thickness row: the last other face's, else
    /// the one the next face gets (the default thickness until typed).
    fn other_value(&self) -> f64 {
        match self.data.others.last() {
            Some(o) => o.thickness,
            None => self.other_value.unwrap_or(self.data.thickness),
        }
    }

    /// Values that cannot make any thickness: the i18n key. A zero
    /// thickness moves nothing; an empty selection is only "missing".
    fn check(&self) -> Result<(), &'static str> {
        if self.data.faces.is_empty() && self.data.others.is_empty() {
            return Err("err_thickness_no_faces");
        }
        let value = |v: f64| v.is_finite() && v != 0.0;
        let ok = (self.data.faces.is_empty() || value(self.data.thickness))
            && self.data.others.iter().all(|o| value(o.thickness));
        if ok {
            Ok(())
        } else {
            Err("err_thickness_value")
        }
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
        let outcome = if let Err(key) = self.check() {
            if key == "err_thickness_value" {
                Outcome::Failed(key.into())
            } else {
                Outcome::Missing(key)
            }
        } else {
            let feature = self.editing.unwrap_or(FeatureId(0));
            Outcome::of(crate::thickness::thickness(
                &cx.doc,
                &self.data,
                feature,
                input.as_deref(),
            ))
            .map(|body| {
                let mesh = preview_mesh(&body.solid);
                solid = Some(body.solid);
                mesh
            })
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
        });
    }

    /// The face of the body before the thickness that a picked face
    /// stands for: the thickness keeps every face's name, so the face
    /// itself; faces of later features are refused (they do not exist in
    /// the thickness's input).
    fn input_face(&self, cx: &Cx, face: FaceName) -> Option<FaceName> {
        let Some(me) = self.editing else {
            return Some(face);
        };
        cx.doc.precedes(face.feature, me).then_some(face)
    }

    /// A face picked while the dialog is open: into the active box, out of
    /// it when it is already there; a face is in one box only.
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
        let Some(face) = self.input_face(cx, *face) else {
            return Ok(());
        };
        let was_ignored = self.data.ignored.iter().position(|f| *f == face);
        if let Some(i) = was_ignored {
            self.data.ignored.remove(i);
        }
        let was_default = self.data.faces.iter().position(|f| *f == face);
        let was_other = self.data.others.iter().position(|o| o.face == face);
        match self.active {
            Active::Ignored => {
                self.data.faces.retain(|f| *f != face);
                self.data.others.retain(|o| o.face != face);
                if was_ignored.is_none() {
                    self.data.ignored.push(face);
                }
            }
            Active::Faces => match was_default {
                Some(i) => {
                    self.data.faces.remove(i);
                }
                None => {
                    if let Some(i) = was_other {
                        self.data.others.remove(i);
                    }
                    self.data.faces.push(face);
                }
            },
            Active::Others => match was_other {
                Some(i) => {
                    self.data.others.remove(i);
                }
                None => {
                    if let Some(i) = was_default {
                        self.data.faces.remove(i);
                    }
                    let thickness = self.other_value.unwrap_or(self.data.thickness);
                    self.data.others.push(OtherThickness {
                        face,
                        thickness,
                        outside: None,
                    });
                }
            },
        }
        Ok(())
    }
}

/// What a box shows: the face, or `N elements`.
fn filled(cx: &Cx, editing: Option<FeatureId>, faces: &[FaceName]) -> Option<Pick> {
    match faces {
        [] => None,
        [face] => {
            let name = SubName::Face(*face);
            body(cx, editing)
                .and_then(|b| cx.build.shape(b))
                .and_then(|shape| {
                    let sub = shape.resolve(&name).ok()?;
                    Some(Pick::Sub(shape.owner(&name), sub))
                })
                .or(Some(Pick::Several(1)))
        }
        faces => Some(Pick::Several(faces.len())),
    }
}

impl Command for ThicknessCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        // Not computed yet: OK computes it.
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        "thickness"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Faces => "prompt_thickness_faces",
            Active::Others => "prompt_thickness_others",
            Active::Ignored => "prompt_thickness_ignored",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn grips(&self, cx: &Cx) -> Vec<Grip> {
        let Some(body) = cx.build.input(&cx.doc, self.editing) else {
            return Vec::new();
        };
        let last = self.data.others.last().map(|o| &o.face);
        [(VALUE, self.data.faces.first()), (OTHER_THICKNESS, last)]
            .into_iter()
            .filter_map(|(key, face)| {
                let (at, normal) = places::face(&body, face?)?;
                Some(Grip::line(key, at, normal))
            })
            .collect()
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Face),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: VALUE,
                value: FieldValue::Length(self.data.thickness),
            },
            Field {
                key: FACES,
                value: FieldValue::Slot {
                    filled: self.filled[0],
                    active: self.active == Active::Faces,
                },
            },
            Field {
                key: OTHERS,
                value: FieldValue::Slot {
                    filled: self.filled[1],
                    active: self.active == Active::Others,
                },
            },
            Field {
                key: OTHER_THICKNESS,
                value: FieldValue::Length(self.other_value()),
            },
        ];
        rows.extend(tangent_faces::row(match self.active {
            Active::Faces => self.data.faces.len(),
            Active::Others => self.data.others.len(),
            Active::Ignored => self.data.ignored.len(),
        }));
        rows.extend(feature::note_row(NOTE, self.note()));
        rows.push(more_heading());
        rows.push(Field {
            key: IGNORED,
            value: FieldValue::Slot {
                filled: self.filled[2],
                active: self.active == Active::Ignored,
            },
        });
        rows
    }

    fn refined(&self) -> bool {
        !self.data.ignored.is_empty()
    }

    fn at_fault(&self) -> Option<&Failure> {
        self.note()
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        let others: Vec<FaceName> = self.data.others.iter().map(|o| o.face).collect();
        self.filled = [
            filled(cx, self.editing, &self.data.faces),
            filled(cx, self.editing, &others),
            filled(cx, self.editing, &self.data.ignored),
        ];
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (FACES | OTHERS | IGNORED, FieldValue::Slot { filled, active }) => {
                let slot = match key {
                    FACES => Active::Faces,
                    OTHERS => Active::Others,
                    _ => Active::Ignored,
                };
                if filled.is_none() {
                    match slot {
                        Active::Faces => self.data.faces.clear(),
                        Active::Others => self.data.others.clear(),
                        Active::Ignored => self.data.ignored.clear(),
                    }
                }
                if active {
                    self.active = slot;
                }
            }
            (VALUE, FieldValue::Length(v)) => self.data.thickness = v,
            (OTHER_THICKNESS, FieldValue::Length(v)) => {
                self.other_value = Some(v);
                if let Some(last) = self.data.others.last_mut() {
                    last.thickness = v;
                }
            }
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == tangent_faces::KEY {
            let input = self.computed.as_ref().and_then(|c| c.input.as_deref());
            let others: Vec<FaceName> = self.data.others.iter().map(|o| o.face).collect();
            match self.active {
                Active::Ignored => {
                    let taken = [&self.data.faces[..], &others].concat();
                    let more = tangent_faces::more(input, &self.data.ignored, &taken);
                    self.data.ignored.extend(more);
                }
                Active::Faces => {
                    let more = tangent_faces::more(input, &self.data.faces, &others);
                    self.data.faces.extend(more);
                }
                Active::Others => {
                    let thickness = self.other_value();
                    let more = tangent_faces::more(input, &others, &self.data.faces);
                    let more = more.into_iter().map(|face| OtherThickness {
                        face,
                        thickness,
                        outside: None,
                    });
                    self.data.others.extend(more);
                }
            }
            self.show_faces(cx);
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.pick_face(cx, item).err();
        self.show_faces(cx);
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
        !self.data.faces.is_empty() || !self.data.others.is_empty()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            "Thickness",
            FeatureKind::Thickness(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
