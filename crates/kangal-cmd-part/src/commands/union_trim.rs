// SPDX-License-Identifier: AGPL-3.0-or-later
//! Union Trim: the dialog that unites two bodies and leaves pieces of them
//! out (docs/design/union-trim.md).
//!
//! Four boxes: the operated body, the target body, faces of the pieces to
//! remove and faces of the pieces to keep. The first click takes the body;
//! the next ones faces to remove, of either body. A second click on a face
//! takes it out, a click on the active face box empties it. The preview
//! shows the pieces that go. An empty box is never an error; OK says what is
//! missing.

use super::boolean::{default_target, refusal};
use super::feature::{self, Outcome};
use super::remove_lump::filled;
use crate::body::{Body, Failure};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind, UnionTrim};
use crate::i18n::Lang;
use crate::naming::{FaceName, SubName};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const BODY: &str = "f_union_trim_body";
const TARGET: &str = "f_union_trim_with";
const REMOVE: &str = "f_union_trim_remove";
const KEEP: &str = "f_union_trim_keep";
const MIDDLE: &str = "f_union_trim_middle";
const NOTE: &str = "f_union_trim_state";

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Body,
    Target,
    Remove,
    Keep,
}

/// What the pieces were computed from, and the pieces.
struct Computed {
    data: UnionTrim,
    bodies: [Option<Arc<Body>>; 2],
    gone: Outcome<Mesh>,
}

/// The Union Trim dialog; also used to redefine one.
pub struct UnionTrimCommand {
    editing: Option<FeatureId>,
    body: Option<FeatureId>,
    /// The target as chosen; `None` takes the default.
    target: Option<FeatureId>,
    remove: Vec<FaceName>,
    keep: Vec<FaceName>,
    without_middle: bool,
    active: Active,
    computed: Option<Computed>,
    /// Why the bodies themselves cannot be used.
    outcome: Outcome<()>,
    /// What the two face boxes show, as of the last update.
    filled: [Option<Pick>; 2],
    /// The last pick was refused; the note says why until the next change.
    refused: Option<Failure>,
}

impl Default for UnionTrimCommand {
    fn default() -> Self {
        UnionTrimCommand {
            editing: None,
            body: None,
            target: None,
            remove: Vec::new(),
            keep: Vec::new(),
            without_middle: false,
            active: Active::Body,
            computed: None,
            outcome: Outcome::Missing("err_bool_no_body"),
            filled: [None, None],
            refused: None,
        }
    }
}

impl UnionTrimCommand {
    pub fn edit(cx: &Cx, id: FeatureId, data: &UnionTrim) -> Self {
        UnionTrimCommand {
            editing: Some(id),
            body: Some(data.body),
            target: cx.doc.body_of(id),
            remove: data.remove.clone(),
            keep: data.keep.clone(),
            without_middle: data.without_middle,
            active: Active::Remove,
            ..Self::default()
        }
    }

    fn target(&self, cx: &Cx) -> Option<FeatureId> {
        self.target.or_else(|| default_target(cx, self.body))
    }

    /// The data as OK writes it.
    fn data(&self, body: FeatureId) -> UnionTrim {
        UnionTrim {
            body,
            remove: self.remove.clone(),
            keep: self.keep.clone(),
            without_middle: self.without_middle,
        }
    }

    /// The solids of the target and of the operated body before the feature.
    fn bodies(&self, cx: &Cx) -> [Option<Arc<Body>>; 2] {
        let target = match self.editing {
            Some(id) if cx.doc.body_of(id) == self.target(cx) => cx.build.input(&cx.doc, Some(id)),
            _ => self.target(cx).and_then(|b| cx.build.body(b)),
        };
        [target, self.body.and_then(|b| cx.build.body(b))]
    }

    fn is_missing(&self) -> Option<&'static str> {
        if self.body.is_none() {
            Some("err_bool_no_body")
        } else if self.target.is_none() {
            Some("err_bool_no_target")
        } else if self.remove.is_empty() && self.keep.is_empty() && !self.without_middle {
            Some("err_union_trim_no_faces")
        } else {
            None
        }
    }

    /// Checks the bodies and brings the pieces up to date; the kernel runs
    /// only when the data or one of the solids changed.
    fn update(&mut self, cx: &Cx) {
        let (Some(body), Some(target)) = (self.body, self.target) else {
            self.outcome = Outcome::Missing(self.is_missing().unwrap_or("err_bool_no_body"));
            return;
        };
        let kind = |body| FeatureKind::UnionTrim(self.data(body));
        if let Some(key) = refusal(&cx.doc, self.editing, &[body], target, kind) {
            self.outcome = Outcome::Failed(key.into());
            return;
        }
        if let Some(key) = self.is_missing() {
            self.outcome = Outcome::Missing(key);
            return;
        }
        self.outcome = Outcome::Made(());
        let (data, bodies) = (self.data(body), self.bodies(cx));
        let same = self.computed.as_ref().is_some_and(|c| {
            let solid = |i: usize| match (&c.bodies[i], &bodies[i]) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (a, b) => a.is_none() && b.is_none(),
            };
            c.data == data && solid(0) && solid(1)
        });
        if same || kangal_kernel::interrupt::stopped() {
            return;
        }
        let gone = if crate::build::body_sign(&cx.doc, body, None) == Some(false) {
            Outcome::Failed("err_union_trim_negative".into())
        } else {
            let [target, operated] = [&bodies[0], &bodies[1]].map(|b| b.as_deref());
            Outcome::of(crate::union_trim::trim(
                &cx.doc, &data, target, operated, &mut None,
            ))
            .map(|made| merged_mesh(&made.gone))
        };
        // Stopped: no result, the last one stays until it is made again.
        if !kangal_kernel::interrupt::stopped() {
            self.computed = Some(Computed { data, bodies, gone });
        }
    }

    /// The mesh of the pieces that go, or why there is none.
    fn gone(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.gone)
    }

    fn note(&self) -> Option<&Failure> {
        let gone = || self.outcome.made().and(self.gone().failure());
        self.refused
            .as_ref()
            .or(self.outcome.failure())
            .or_else(gone)
    }

    fn ready(&self) -> Result<(), &'static str> {
        self.outcome.ready()?;
        self.gone().ready().map(|_| ())
    }

    /// Highlights the faces of both boxes, as far as they are shown.
    pub fn show_selection(&self, cx: &mut Cx) {
        let shown = |face: &FaceName| {
            let name = SubName::Face(*face);
            let bodies = [self.target(cx), self.body].into_iter().flatten();
            bodies
                .filter_map(|b| cx.build.shape(b))
                .find(|shape| shape.resolve(&name).is_ok())
                .map(|shape| SelItem::Sub {
                    feature: shape.owner(&name),
                    name,
                })
        };
        cx.selection = self
            .remove
            .iter()
            .chain(&self.keep)
            .filter_map(shown)
            .collect();
    }

    /// A face picked into the active face box, out of it when it is there
    /// already; a face is in one box only.
    fn pick_face(&mut self, cx: &Cx, item: &SelItem) -> Result<(), Failure> {
        let SelItem::Sub {
            name: SubName::Face(face),
            ..
        } = item
        else {
            return Ok(());
        };
        let has = |b: &Option<Arc<Body>>| b.as_ref().is_some_and(|b| b.resolve_face(face).is_ok());
        if !self.bodies(cx).iter().any(has) {
            return Err("err_union_trim_other".into());
        }
        let (into, other) = match self.active {
            Active::Keep => (&mut self.keep, &mut self.remove),
            _ => (&mut self.remove, &mut self.keep),
        };
        match into.iter().position(|f| f == face) {
            Some(at) => {
                into.remove(at);
            }
            None => {
                other.retain(|f| f != face);
                into.push(*face);
            }
        }
        Ok(())
    }

    fn pick_body(&mut self, body: FeatureId) {
        if self.active == Active::Target {
            self.target = Some(body);
        } else {
            self.body = Some(body);
            // The default target follows the operated body.
            if self.target == Some(body) {
                self.target = None;
            }
        }
        self.active = Active::Remove;
    }

    fn slot(&self, filled: Option<Pick>, at: Active) -> FieldValue {
        FieldValue::Slot {
            filled,
            active: self.active == at,
        }
    }
}

/// One mesh of all `solids`.
fn merged_mesh(solids: &[kangal_kernel::brep::Solid]) -> Mesh {
    let mut mesh = Mesh::default();
    for m in solids.iter().map(preview_mesh) {
        mesh.tris.extend(m.tris);
        mesh.edges.extend(m.edges);
        mesh.edge_of.extend(m.edge_of);
    }
    mesh
}

impl Command for UnionTrimCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.ready())
    }

    fn id(&self) -> &'static str {
        "union_trim"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Body => "prompt_bool_body",
            Active::Target => "prompt_bool_target",
            Active::Remove => "prompt_union_trim_remove",
            Active::Keep => "prompt_union_trim_keep",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        let filter = match self.active {
            Active::Body | Active::Target => SelFilter::BodyNode,
            Active::Remove | Active::Keep => SelFilter::Face,
        };
        Request {
            pick: Some(filter),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut rows = vec![
            row(BODY, self.slot(self.body.map(Pick::Feature), Active::Body)),
            row(
                TARGET,
                self.slot(self.target.map(Pick::Feature), Active::Target),
            ),
            row(REMOVE, self.slot(self.filled[0], Active::Remove)),
            row(KEEP, self.slot(self.filled[1], Active::Keep)),
            row(MIDDLE, FieldValue::Bool(self.without_middle)),
        ];
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        // Boxes whose body is gone (undo, delete) are emptied.
        for b in [&mut self.body, &mut self.target] {
            if b.is_some_and(|id| !cx.doc.is_body(id)) {
                *b = None;
            }
        }
        if self.target.is_none() {
            self.target = self.target(cx);
        }
        self.filled = [&self.remove, &self.keep].map(|faces| filled(cx, self.editing, faces));
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        if let (MIDDLE, FieldValue::Bool(on)) = (key, &value) {
            self.without_middle = *on;
        }
        let FieldValue::Slot { filled, active } = value else {
            return;
        };
        let body = match filled {
            Some(Pick::Feature(id)) => Some(id),
            _ => None,
        };
        let slot = match key {
            BODY => {
                self.body = body;
                Active::Body
            }
            TARGET => {
                self.target = body;
                Active::Target
            }
            REMOVE => Active::Remove,
            KEEP => Active::Keep,
            _ => return,
        };
        if filled.is_none() {
            match slot {
                Active::Remove => self.remove.clear(),
                Active::Keep => self.keep.clear(),
                Active::Body | Active::Target => {}
            }
        }
        if active {
            self.active = slot;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        match self.active {
            Active::Body | Active::Target => {
                if let Some(body) = cx.body_of_item(item) {
                    self.pick_body(body);
                }
            }
            Active::Remove | Active::Keep => self.refused = self.pick_face(cx, item).err(),
        }
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome.made().and(self.gone().made()).cloned()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    /// The faces are shown as the selection: Cancel takes them back.
    fn holds_pick(&self) -> bool {
        !self.remove.is_empty() || !self.keep.is_empty()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.ready()?;
        let (Some(body), Some(target)) = (self.body, self.target) else {
            return Err("err_bool_no_body");
        };
        let kind = FeatureKind::UnionTrim(self.data(body));
        super::boolean::commit(cx, self.editing, target, &[("UnionTrim", kind)], body);
        Ok(Flow::Finish)
    }
}
