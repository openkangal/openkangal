// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shell (Part Design dress-up): the Shell Definition dialog (docs/design/shell.md). Two thicknesses and
//! three face boxes: the faces to remove (empty: a closed hollow body), the faces with a thickness of their
//! own and the faces to ignore (left out of the walls). A click in the view fills the active box; a second
//! click on a face takes it out; a click on a box makes it active, a click on the active box empties it. An
//! empty box is never an error.

use super::dress_up_command::{body, not_in_consumed_body, on_own_body};
use super::feature::{self, Outcome};
use super::tangent_faces;
use crate::body::{Body, Failure};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind, OtherThickness, Shell};
use crate::i18n::Lang;
use crate::naming::{FaceName, SubName};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const REMOVED: &str = "f_shell_removed";
const OTHERS: &str = "f_shell_others";
const OTHER_THICKNESS: &str = "f_shell_other_thickness";
const OTHER_OUTSIDE: &str = "f_shell_other_outside";
const IGNORED: &str = "f_shell_ignored";
const IGNORE_FAILING: &str = "f_shell_ignore_failing";
const NOTE: &str = "f_shell_state";

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Removed,
    Others,
    Ignored,
}

/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {
    data: Shell,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
}

/// The Shell Definition dialog; also used to redefine one.
pub struct ShellCommand {
    editing: Option<FeatureId>,
    data: Shell,
    active: Active,
    /// The thickness the next other-thickness face gets (the Other
    /// thickness row while that box is empty).
    other_value: Option<f64>,
    /// The outside thickness the next other-thickness face gets once typed;
    /// until then it takes the default outside thickness.
    other_outside: Option<f64>,
    computed: Option<Computed>,
    /// What the three boxes show, as of the last update.
    filled: [Option<Pick>; 3],
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
}

impl Default for ShellCommand {
    fn default() -> Self {
        ShellCommand {
            editing: None,
            data: Shell::new(),
            active: Active::Removed,
            other_value: None,
            other_outside: None,
            computed: None,
            filled: [None, None, None],
            refused: None,
        }
    }
}

impl ShellCommand {
    /// Starts with the value the user set (Options > Part).
    pub fn with_options(mut self, o: &kangal_core::options::Options) -> Self {
        self.data.inside = o.length(&crate::settings::SHELL_THICKNESS);
        self
    }

    pub fn edit(id: FeatureId, data: &Shell) -> Self {
        ShellCommand {
            editing: Some(id),
            data: data.clone(),
            ..ShellCommand::default()
        }
    }

    /// Selects the faces of the boxes in the view (highlighted while the
    /// dialog is open), as far as they exist in the displayed solid.
    pub fn show_faces(&self, cx: &mut Cx) {
        let shape = body(cx, self.editing).and_then(|b| cx.build.shape(b));
        cx.selection = match shape {
            Some(shape) => self
                .data
                .removed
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

    /// The faces the shell fails on that can be tried as faces to ignore
    /// (offered when a wall cannot be made): none when the
    /// failure is about something else, or about faces already ignored.
    fn failing(&self) -> Vec<FaceName> {
        const KEYS: [&str; 4] = [
            "err_shell_curvature",
            "err_shell_surface",
            "err_shell_unsupported",
            "err_shell_fit",
        ];
        let Some(failure) = self.outcome().failure().filter(|f| KEYS.contains(&f.key)) else {
            return Vec::new();
        };
        let mut faces = failure.faces();
        faces.retain(|f| !self.data.removed.contains(f) && !self.data.ignored.contains(f));
        faces
    }

    /// The faces that run smoothly on from those of the active box, into it.
    fn add_tangent(&mut self) {
        let input = self.computed.as_ref().and_then(|c| c.input.as_deref());
        let others: Vec<FaceName> = self.data.others.iter().map(|o| o.face).collect();
        let (removed, ignored) = (&self.data.removed, &self.data.ignored);
        match self.active {
            Active::Removed => {
                let taken = [&others[..], ignored].concat();
                let more = tangent_faces::more(input, removed, &taken);
                self.data.removed.extend(more);
            }
            Active::Ignored => {
                let taken = [&others[..], removed].concat();
                let more = tangent_faces::more(input, ignored, &taken);
                self.data.ignored.extend(more);
            }
            Active::Others => {
                let taken = [&removed[..], ignored].concat();
                let more = tangent_faces::more(input, &others, &taken);
                let thickness = self.other_value();
                let outside = self.data.others.last().and_then(|o| o.outside);
                let more = more.into_iter().map(|face| OtherThickness {
                    face,
                    thickness,
                    outside,
                });
                self.data.others.extend(more);
            }
        }
    }

    /// The value of the Other thickness row: the last other face's, else
    /// the one the next face gets (the inside thickness until typed).
    fn other_value(&self) -> f64 {
        match self.data.others.last() {
            Some(o) => o.thickness,
            None => self.other_value.unwrap_or(self.data.inside),
        }
    }

    /// The value of the Other outside row: the last other face's, else the
    /// one the next face gets (the default outside thickness until typed).
    fn other_outside_value(&self) -> f64 {
        match self.data.others.last() {
            Some(o) => o.outside.unwrap_or(self.data.outside),
            None => self.other_outside.unwrap_or(self.data.outside),
        }
    }

    /// Values that cannot make any shell: the i18n key.
    fn check(&self) -> Result<(), &'static str> {
        let value = |v: f64| v.is_finite() && v >= 0.0;
        let ok = value(self.data.inside)
            && value(self.data.outside)
            && self.data.inside + self.data.outside > 0.0
            && self
                .data
                .others
                .iter()
                .all(|o| value(o.thickness) && o.outside.is_none_or(value));
        if ok {
            Ok(())
        } else {
            Err("err_shell_value")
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
            Outcome::Failed(key.into())
        } else {
            let feature = self.editing.unwrap_or(FeatureId(0));
            Outcome::of(crate::shell::shell(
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

    /// The face of the body before the shell that a picked face stands
    /// for. Redefining, an inner wall of the shell itself stands for the
    /// input face it was made from; faces of later features are refused
    /// (they do not exist in the shell's input).
    fn input_face(&self, cx: &Cx, face: FaceName) -> Option<FaceName> {
        let Some(me) = self.editing else {
            return Some(face);
        };
        if face.feature == me {
            let input = cx.build.input(&cx.doc, Some(me))?;
            let base = FaceName { piece: 0, ..face };
            return input
                .faces
                .iter()
                .copied()
                .find(|&n| crate::shell::inner_name(n, me) == base);
        }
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
        let was_removed = self.data.removed.iter().position(|f| *f == face);
        let was_other = self.data.others.iter().position(|o| o.face == face);
        let was_ignored = self.data.ignored.iter().position(|f| *f == face);
        // A face is in one box only: taken into one, it leaves the others.
        let leave = |data: &mut Shell, keep: Active| {
            if keep != Active::Removed {
                data.removed.retain(|f| *f != face);
            }
            if keep != Active::Others {
                data.others.retain(|o| o.face != face);
            }
            if keep != Active::Ignored {
                data.ignored.retain(|f| *f != face);
            }
        };
        match self.active {
            Active::Removed => match was_removed {
                Some(i) => {
                    self.data.removed.remove(i);
                }
                None => {
                    leave(&mut self.data, Active::Removed);
                    self.data.removed.push(face);
                }
            },
            Active::Ignored => match was_ignored {
                Some(i) => {
                    self.data.ignored.remove(i);
                }
                None => {
                    leave(&mut self.data, Active::Ignored);
                    self.data.ignored.push(face);
                }
            },
            Active::Others => match was_other {
                Some(i) => {
                    self.data.others.remove(i);
                }
                None => {
                    leave(&mut self.data, Active::Others);
                    let thickness = self.other_value.unwrap_or(self.data.inside);
                    self.data.others.push(OtherThickness {
                        face,
                        thickness,
                        outside: self.other_outside,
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

impl Command for ShellCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        // Not computed yet: OK computes it.
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        "shell"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Removed => "prompt_shell_removed",
            Active::Others => "prompt_shell_others",
            Active::Ignored => "prompt_shell_ignored",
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
                key: "f_shell_inside",
                value: FieldValue::Length(self.data.inside),
            },
            Field {
                key: "f_shell_outside",
                value: FieldValue::Length(self.data.outside),
            },
            Field {
                key: REMOVED,
                value: FieldValue::Slot {
                    filled: self.filled[0],
                    active: self.active == Active::Removed,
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
            Field {
                key: OTHER_OUTSIDE,
                value: FieldValue::Length(self.other_outside_value()),
            },
            Field {
                key: IGNORED,
                value: FieldValue::Slot {
                    filled: self.filled[2],
                    active: self.active == Active::Ignored,
                },
            },
        ];
        rows.extend(tangent_faces::row(match self.active {
            Active::Removed => self.data.removed.len(),
            Active::Others => self.data.others.len(),
            Active::Ignored => self.data.ignored.len(),
        }));
        rows.extend(feature::note_row(NOTE, self.note()));
        if !self.failing().is_empty() {
            rows.push(Field {
                key: IGNORE_FAILING,
                value: FieldValue::Button { enabled: true },
            });
        }
        rows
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
            filled(cx, self.editing, &self.data.removed),
            filled(cx, self.editing, &others),
            filled(cx, self.editing, &self.data.ignored),
        ];
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (REMOVED | OTHERS | IGNORED, FieldValue::Slot { filled, active }) => {
                let slot = match key {
                    REMOVED => Active::Removed,
                    OTHERS => Active::Others,
                    _ => Active::Ignored,
                };
                if filled.is_none() {
                    match slot {
                        Active::Removed => self.data.removed.clear(),
                        Active::Others => self.data.others.clear(),
                        Active::Ignored => self.data.ignored.clear(),
                    }
                }
                if active {
                    self.active = slot;
                }
            }
            ("f_shell_inside", FieldValue::Length(v)) => self.data.inside = v,
            ("f_shell_outside", FieldValue::Length(v)) => self.data.outside = v,
            (OTHER_THICKNESS, FieldValue::Length(v)) => {
                self.other_value = Some(v);
                if let Some(last) = self.data.others.last_mut() {
                    last.thickness = v;
                }
            }
            (OTHER_OUTSIDE, FieldValue::Length(v)) => {
                self.other_outside = Some(v);
                if let Some(last) = self.data.others.last_mut() {
                    last.outside = Some(v);
                }
            }
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == tangent_faces::KEY {
            self.add_tangent();
            self.show_faces(cx);
        }
        if key == IGNORE_FAILING {
            let faces = self.failing();
            self.data.others.retain(|o| !faces.contains(&o.face));
            self.data.ignored.extend(faces);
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
        !self.data.removed.is_empty()
            || !self.data.others.is_empty()
            || !self.data.ignored.is_empty()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            "Shell",
            FeatureKind::Shell(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
