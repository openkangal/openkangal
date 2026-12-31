// SPDX-License-Identifier: AGPL-3.0-or-later
//! Remove Face (Part Design dress-up): the Remove Face Definition dialog
//! (docs/design/remove-face.md). Two face boxes: the faces to remove and the
//! faces to keep. A click in the view fills the active box; a second click on
//! a face takes it out; a click on a box makes it active, a click on the
//! active box empties it. An empty box is never an error (OK says the faces
//! are missing).

use super::dress_up_command::{body, not_in_consumed_body, on_own_body};
use super::feature::{self, Outcome};
use super::tangent_faces;
use crate::body::{Body, Failure};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind, RemoveFace};
use crate::i18n::Lang;
use crate::naming::{FaceName, SubName};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const FACES: &str = "f_remove_face_faces";
const KEEP: &str = "f_remove_face_keep";
const UP_TO: &str = "f_remove_face_up_to_keep";
const NOTE: &str = "f_remove_face_state";

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Faces,
    Keep,
}

/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {
    data: RemoveFace,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
}

/// The Remove Face Definition dialog; also used to redefine one.
pub struct RemoveFaceCommand {
    editing: Option<FeatureId>,
    data: RemoveFace,
    active: Active,
    computed: Option<Computed>,
    /// What the two boxes show, as of the last update.
    filled: [Option<Pick>; 2],
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
}

impl Default for RemoveFaceCommand {
    fn default() -> Self {
        RemoveFaceCommand {
            editing: None,
            data: RemoveFace::new(),
            active: Active::Faces,
            computed: None,
            filled: [None, None],
            refused: None,
        }
    }
}

impl RemoveFaceCommand {
    pub fn edit(id: FeatureId, data: &RemoveFace) -> Self {
        RemoveFaceCommand {
            editing: Some(id),
            data: data.clone(),
            ..RemoveFaceCommand::default()
        }
    }

    /// Selects the faces of both boxes in the view (highlighted while the
    /// dialog is open), as far as they exist in the displayed solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        let shape = body(cx, self.editing).and_then(|b| cx.build.shape(b));
        cx.selection = match shape {
            Some(shape) => self
                .data
                .faces
                .iter()
                .chain(&self.data.keep)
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
            Outcome::Missing("err_remove_face_no_faces")
        } else {
            let feature = self.editing.unwrap_or(FeatureId(0));
            let mut note = None;
            Outcome::of(crate::defeature::remove_face_noted(
                &cx.doc,
                &self.data,
                feature,
                input.as_deref(),
                &mut note,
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

    /// The face of the body before the feature that a picked face stands
    /// for: faces of later features are refused (they do not exist in the
    /// feature's input).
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
        let (into, other) = match self.active {
            Active::Faces => (&mut self.data.faces, &mut self.data.keep),
            Active::Keep => (&mut self.data.keep, &mut self.data.faces),
        };
        match into.iter().position(|f| *f == face) {
            Some(i) => {
                into.remove(i);
            }
            None => {
                other.retain(|f| *f != face);
                into.push(face);
            }
        }
        Ok(())
    }
}

/// What a box shows: the face, or `N elements`.
pub(crate) fn filled(cx: &Cx, editing: Option<FeatureId>, faces: &[FaceName]) -> Option<Pick> {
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

impl Command for RemoveFaceCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        "remove_face"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Faces => "prompt_remove_face_faces",
            Active::Keep => "prompt_remove_face_keep",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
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
                key: FACES,
                value: FieldValue::Slot {
                    filled: self.filled[0],
                    active: self.active == Active::Faces,
                },
            },
            Field {
                key: KEEP,
                value: FieldValue::Slot {
                    filled: self.filled[1],
                    active: self.active == Active::Keep,
                },
            },
        ];
        if !self.data.faces.is_empty() && !self.data.keep.is_empty() {
            rows.push(Field {
                key: UP_TO,
                value: FieldValue::Button { enabled: true },
            });
        }
        rows.extend(tangent_faces::row(match self.active {
            Active::Faces => self.data.faces.len(),
            Active::Keep => self.data.keep.len(),
        }));
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.filled = [
            filled(cx, self.editing, &self.data.faces),
            filled(cx, self.editing, &self.data.keep),
        ];
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        if let (FACES | KEEP, FieldValue::Slot { filled, active }) = (key, value) {
            let slot = if key == FACES {
                Active::Faces
            } else {
                Active::Keep
            };
            if filled.is_none() {
                match slot {
                    Active::Faces => self.data.faces.clear(),
                    Active::Keep => self.data.keep.clear(),
                }
            }
            if active {
                self.active = slot;
            }
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        self.refused = None;
        if key == UP_TO {
            let input = self.computed.as_ref().and_then(|c| c.input.as_deref());
            if let Some(body) = input {
                let more = tangent_faces::up_to(body, &self.data.faces, &self.data.keep);
                self.data.faces.extend(more.ok_or("err_remove_face_open")?);
            }
            self.show_selection(cx);
        }
        if key == tangent_faces::KEY {
            let input = self.computed.as_ref().and_then(|c| c.input.as_deref());
            let (into, other) = match self.active {
                Active::Faces => (&mut self.data.faces, &self.data.keep),
                Active::Keep => (&mut self.data.keep, &self.data.faces),
            };
            let more = tangent_faces::more(input, into, other);
            into.extend(more);
            self.show_selection(cx);
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.pick_face(cx, item).err();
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
        !self.data.faces.is_empty() || !self.data.keep.is_empty()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            "RemoveFace",
            FeatureKind::RemoveFace(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
