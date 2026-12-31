// SPDX-License-Identifier: AGPL-3.0-or-later
//! Face-Face Fillet (Part Design dress-up): the Face-Face Fillet Definition
//! dialog (docs/design/fillet-options.md §6). One box for the two faces, what
//! gives the size of the ball that rolls between them (one radius, one at
//! each end, or the edges it reaches up to, in a box of their own), and the
//! section's shape. A third face takes the place of the second, a second
//! click on an element takes it out, a click on the active box empties it. An
//! empty box is never an error (OK says what is missing).

use super::dress_up_command::{body, not_in_consumed_body, on_own_body};
use super::feature::{self, Outcome};
use super::fillet_options;
use super::remove_face::filled;
use super::variable_fillet::VARIATIONS;
use crate::body::{Body, Failure};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FaceFillet, FaceFilletSize, FeatureId, FeatureKind, Variation};
use crate::i18n::Lang;
use crate::naming::{FaceName, Meet, SubName};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const FACES: &str = "f_face_fillet_faces";
const HOLD: &str = "f_face_fillet_hold";
const SIZE: &str = "f_face_fillet_size";
const RADIUS: &str = "f_fillet_radius";
const END_RADIUS: &str = "f_face_fillet_end_radius";
const VARIATION: &str = "f_fillet_variation";
const NOTE: &str = "f_face_fillet_state";
/// The Size list, in the order of [`FaceFilletSize::ALL`].
const SIZES: &[&str] = &["w_size_radius", "w_size_two_radii", "w_size_hold_curve"];

/// The box the next pick goes into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Active {
    #[default]
    Faces,
    Hold,
}

/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {
    data: FaceFillet,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
}

/// The Face-Face Fillet Definition dialog; also used to redefine one.
#[derive(Default)]
pub struct FaceFilletCommand {
    editing: Option<FeatureId>,
    data: FaceFillet,
    active: Active,
    computed: Option<Computed>,
    /// What the boxes show, as of the last update: the faces, the edges.
    filled: [Option<Pick>; 2],
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
}

impl FaceFilletCommand {
    pub fn edit(id: FeatureId, data: &FaceFillet) -> Self {
        FaceFilletCommand {
            editing: Some(id),
            data: data.clone(),
            ..FaceFilletCommand::default()
        }
    }

    /// Selects the faces in the view (highlighted while the dialog is open),
    /// as far as they exist in the displayed solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        let shape = body(cx, self.editing).and_then(|b| cx.build.shape(b));
        cx.selection = match shape {
            Some(shape) => self
                .data
                .faces
                .iter()
                .map(|f| SubName::Face(*f))
                .chain(self.held().map(|e| SubName::Edge(e.clone())))
                .filter(|name| shape.resolve(name).is_ok())
                .map(|name| SelItem::Sub {
                    feature: shape.owner(&name),
                    name,
                })
                .collect(),
            None => Vec::new(),
        };
    }

    /// The edges the round reaches up to, while they are in use.
    fn held(&self) -> impl Iterator<Item = &Meet> {
        let used = self.data.size == FaceFilletSize::HoldCurve;
        self.data.hold.iter().filter(move |_| used)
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
        let outcome = if self.data.faces.len() < 2 {
            Outcome::Missing("err_face_fillet_faces")
        } else if self.data.size == FaceFilletSize::HoldCurve && self.data.hold.is_empty() {
            Outcome::Missing("err_face_fillet_hold")
        } else {
            let feature = self.editing.unwrap_or(FeatureId(0));
            Outcome::of(crate::dress_up::face_fillet(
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

    /// Whether the element of these faces is in the body before the feature:
    /// redefining, one of this or a later feature is not.
    fn is_input(&self, cx: &Cx, faces: &[FaceName]) -> bool {
        let Some(me) = self.editing else { return true };
        faces.iter().all(|f| cx.doc.precedes(f.feature, me))
    }

    /// A pick while the dialog is open: into the active box, or out of it.
    fn take(&mut self, cx: &Cx, item: &SelItem) -> Result<(), Failure> {
        let SelItem::Sub { name, feature } = item else {
            return Ok(());
        };
        if !on_own_body(cx, self.editing, *feature) {
            return Err("err_other_body".into());
        }
        if let Some(failure) = not_in_consumed_body(cx, self.editing, name) {
            return Err(failure);
        }
        match (self.active, name) {
            (Active::Faces, SubName::Face(face)) if self.is_input(cx, &[*face]) => {
                toggle(&mut self.data.faces, face, 2);
            }
            (Active::Hold, SubName::Edge(edge)) if self.is_input(cx, &edge.faces) => {
                toggle(&mut self.data.hold, edge, usize::MAX);
            }
            _ => {}
        }
        Ok(())
    }

    /// The rows of the size: what gives it, and its values or its box.
    fn size_rows(&self) -> Vec<Field> {
        let d = &self.data;
        let row = |key, value| Field { key, value };
        let selected = FaceFilletSize::ALL.iter().position(|x| *x == d.size);
        let mut rows = vec![row(
            SIZE,
            FieldValue::Choice {
                options: SIZES,
                selected: selected.unwrap_or(0),
            },
        )];
        match d.size {
            FaceFilletSize::Radius => rows.push(row(RADIUS, FieldValue::Length(d.radius))),
            FaceFilletSize::TwoRadii => rows.extend([
                row(RADIUS, FieldValue::Length(d.radius)),
                row(END_RADIUS, FieldValue::Length(d.end_radius)),
                row(
                    VARIATION,
                    FieldValue::Choice {
                        options: VARIATIONS,
                        selected: usize::from(!d.variation.is_cubic()),
                    },
                ),
            ]),
            FaceFilletSize::HoldCurve => rows.push(row(
                HOLD,
                FieldValue::Slot {
                    filled: self.filled[1],
                    active: self.active == Active::Hold,
                },
            )),
        }
        rows
    }

    /// Another size: its box takes the next picks when it has one.
    fn set_size(&mut self, size: FaceFilletSize) {
        self.data.size = size;
        self.active = if size == FaceFilletSize::HoldCurve {
            Active::Hold
        } else {
            Active::Faces
        };
    }

    /// A click on a box: it takes the next picks, and empties when it says
    /// so.
    fn click_box(&mut self, which: Active, filled: Option<Pick>, active: bool) {
        if filled.is_none() {
            match which {
                Active::Faces => self.data.faces.clear(),
                Active::Hold => self.data.hold.clear(),
            }
        }
        if active {
            self.active = which;
        }
    }
}

/// Puts `x` into a box that holds `most`, in place of the last when it is
/// full, or takes it out when it is there.
fn toggle<T: Clone + PartialEq>(list: &mut Vec<T>, x: &T, most: usize) {
    match list.iter().position(|y| y == x) {
        Some(i) => {
            list.remove(i);
        }
        None => {
            list.truncate(most - 1);
            list.push(x.clone());
        }
    }
}

/// What the box of held edges shows: the edge, or how many.
fn filled_edges(cx: &Cx, editing: Option<FeatureId>, edges: &[Meet]) -> Option<Pick> {
    let [edge] = edges else {
        return (!edges.is_empty()).then_some(Pick::Several(edges.len()));
    };
    let name = SubName::Edge(edge.clone());
    let shape = body(cx, editing).and_then(|b| cx.build.shape(b));
    let here = shape.and_then(|s| Some(Pick::Sub(s.owner(&name), s.resolve(&name).ok()?)));
    here.or(Some(Pick::Several(1)))
}

impl Command for FaceFilletCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        "face_fillet"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Faces => "prompt_face_fillet",
            Active::Hold => "prompt_face_fillet_hold",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Faces => SelFilter::Face,
                Active::Hold => SelFilter::Edge,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![Field {
            key: FACES,
            value: FieldValue::Slot {
                filled: self.filled[0],
                active: self.active == Active::Faces,
            },
        }];
        rows.extend(self.size_rows());
        let d = &self.data;
        rows.extend(fillet_options::section_rows(d.section, d.conic, d.tension));
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn at_fault(&self) -> Option<&Failure> {
        self.note()
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.filled = [
            filled(cx, self.editing, &self.data.faces),
            filled_edges(cx, self.editing, &self.data.hold),
        ];
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (FACES, FieldValue::Slot { filled, active }) => {
                self.click_box(Active::Faces, filled, active)
            }
            (HOLD, FieldValue::Slot { filled, active }) => {
                self.click_box(Active::Hold, filled, active)
            }
            (SIZE, FieldValue::Choice { selected, .. }) => {
                let size = FaceFilletSize::ALL.get(selected).copied();
                self.set_size(size.unwrap_or_default());
            }
            (RADIUS, FieldValue::Length(v)) => self.data.radius = v,
            (END_RADIUS, FieldValue::Length(v)) => self.data.end_radius = v,
            (VARIATION, FieldValue::Choice { selected, .. }) => {
                self.data.variation = match selected {
                    1 => Variation::Linear,
                    _ => Variation::Cubic,
                };
            }
            (key, value) => {
                let d = &mut self.data;
                fillet_options::set_section(
                    (&mut d.section, &mut d.conic, &mut d.tension),
                    key,
                    &value,
                );
            }
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.take(cx, item).err();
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
        !self.data.faces.is_empty() || self.held().next().is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            "FaceFillet",
            FeatureKind::FaceFillet(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
