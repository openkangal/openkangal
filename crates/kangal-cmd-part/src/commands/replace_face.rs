// SPDX-License-Identifier: AGPL-3.0-or-later
//! Replace Face (Part Design dress-up): the Replace Face Definition dialog
//! (docs/design/remove-face.md). The replacing surface (a plane, a planar face
//! or a whole surface), the faces to remove, and Reverse direction (the side
//! of the surface the material is kept on). A click in the view fills the
//! active box; a second click takes it out; a click on a box makes it active,
//! a click on the active box empties it. An empty box is never an error (OK
//! says what is missing).

use super::dress_up_command::{body, not_in_consumed_body, on_own_body};
use super::feature::{self, Outcome};
use super::tangent_faces;
use crate::body::{Body, Failure};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind, ReplaceFace};
use crate::i18n::Lang;
use crate::naming::{FaceName, SubName};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const SURFACE: &str = "f_replace_face_surface";
const FACES: &str = "f_replace_face_faces";
const REVERSE: &str = "f_replace_face_reverse";
const NOTE: &str = "f_replace_face_state";

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Surface,
    Faces,
}

/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {
    data: ReplaceFace,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    /// What the result is told with.
    told: Option<Failure>,
    solid: Option<kangal_kernel::brep::Solid>,
}

/// The Remove Face Definition dialog; also used to redefine one.
pub struct ReplaceFaceCommand {
    editing: Option<FeatureId>,
    data: ReplaceFace,
    active: Active,
    computed: Option<Computed>,
    /// What the two boxes show, as of the last update.
    filled: [Option<Pick>; 2],
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
}

impl Default for ReplaceFaceCommand {
    fn default() -> Self {
        ReplaceFaceCommand {
            editing: None,
            data: ReplaceFace::new(),
            active: Active::Surface,
            computed: None,
            filled: [None, None],
            refused: None,
        }
    }
}

impl ReplaceFaceCommand {
    pub fn edit(id: FeatureId, data: &ReplaceFace) -> Self {
        ReplaceFaceCommand {
            editing: Some(id),
            data: data.clone(),
            ..ReplaceFaceCommand::default()
        }
    }

    /// Selects the faces of both boxes in the view (highlighted while the
    /// dialog is open), as far as they exist in the displayed solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        let shape = body(cx, self.editing).and_then(|b| cx.build.shape(b));
        let mut items: Vec<SelItem> = match shape {
            Some(shape) => self
                .data
                .faces
                .iter()
                .map(|f| SubName::Face(*f))
                .filter(|name| shape.resolve(name).is_ok())
                .map(|name| SelItem::Sub {
                    feature: shape.owner(&name),
                    name,
                })
                .collect(),
            None => Vec::new(),
        };
        items.extend(
            self.data
                .surface
                .as_ref()
                .and_then(crate::transformation::item_of),
        );
        cx.selection = items;
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<&Failure> {
        let told = self.computed.as_ref().and_then(|c| c.told.as_ref());
        (self.refused.as_ref())
            .or(self.outcome().failure())
            .or(told)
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
        let mut note = None;
        let outcome = if self.data.surface.is_none() {
            Outcome::Missing("err_replace_face_no_surface")
        } else if self.data.faces.is_empty() {
            Outcome::Missing("err_replace_face_no_faces")
        } else {
            let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
            Outcome::of(crate::defeature::replace_face_noted(
                &cx.doc,
                &cx.build,
                &self.data,
                self.editing,
                input.as_deref(),
                &body_of,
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
            told: note,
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
        if self.active == Active::Surface {
            if let Some(r) = crate::cutting::whole(cx, item) {
                self.data.surface = if self.data.surface.as_ref() == Some(&r) {
                    None
                } else {
                    Some(r)
                };
                // On to the faces to remove.
                if self.data.surface.is_some() {
                    self.active = Active::Faces;
                }
            }
            return Ok(());
        }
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
        match self.data.faces.iter().position(|f| *f == face) {
            Some(i) => {
                self.data.faces.remove(i);
            }
            None => self.data.faces.push(face),
        }
        Ok(())
    }
}

impl Command for ReplaceFaceCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        "replace_face"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Surface => "prompt_replace_face_surface",
            Active::Faces => "prompt_replace_face_faces",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            // A wrong kind of surface is refused by the build, in words.
            pick: Some(match self.active {
                Active::Surface => SelFilter::Wireframe,
                Active::Faces => SelFilter::Face,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: SURFACE,
                value: FieldValue::Slot {
                    filled: self.filled[0],
                    active: self.active == Active::Surface,
                },
            },
            Field {
                key: FACES,
                value: FieldValue::Slot {
                    filled: self.filled[1],
                    active: self.active == Active::Faces,
                },
            },
            Field {
                key: REVERSE,
                value: FieldValue::Bool(self.data.reverse),
            },
        ];
        rows.extend(tangent_faces::row(self.data.faces.len()));
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.filled = [
            self.data
                .surface
                .as_ref()
                .map(|r| crate::transformation::pick_of(cx, r)),
            super::remove_face::filled(cx, self.editing, &self.data.faces),
        ];
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (SURFACE | FACES, FieldValue::Slot { filled, active }) => {
                let slot = if key == SURFACE {
                    Active::Surface
                } else {
                    Active::Faces
                };
                if filled.is_none() {
                    match slot {
                        Active::Surface => self.data.surface = None,
                        Active::Faces => self.data.faces.clear(),
                    }
                }
                if active {
                    self.active = slot;
                }
            }
            (REVERSE, FieldValue::Bool(v)) => self.data.reverse = v,
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == tangent_faces::KEY {
            let input = self.computed.as_ref().and_then(|c| c.input.as_deref());
            let more = tangent_faces::more(input, &self.data.faces, &[]);
            self.data.faces.extend(more);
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
        !self.data.faces.is_empty() || self.data.surface.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            "ReplaceFace",
            FeatureKind::ReplaceFace(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
