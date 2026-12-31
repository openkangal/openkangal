// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dress-up dialogs (Chamfer, Edge Fillet): one command over a small
//! description of each feature ([`DressUp`]), and the Object(s) box they
//! share: edges, or faces standing for all their edges, picked in the view or
//! the tree, held by topological name (docs/design/features.md §7, §10, §11).

pub use super::own_body::{body, not_in_consumed_body, on_own_body};

use super::between_box::{self, BetweenBox};
use super::feature::{self, Outcome};
use super::left_out_box;
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{ChamferObject, Document, FeatureId, FeatureKind};
use crate::dress_up;
use crate::dress_up::corner::{corner, Corner};
use crate::grip::Grip;
use crate::i18n::Lang;
use crate::naming::{Role, SubName, SubRef};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

/// The offers beside a refusal.
const LARGEST: &str = "f_dress_largest";
const LEAVE_OUT: &str = "f_dress_leave_out";

/// What makes one dress-up feature: its data, its dialog rows around the
/// objects box, its kernel operation and its names. The command, the box,
/// the preview, the note and OK are [`DressUpCommand`]'s.
pub trait DressUp: Clone + PartialEq + Send + 'static {
    /// Registry id (also the dialog title's i18n key).
    const ID: &'static str;
    /// The base of new feature names (`Chamfer` → `Chamfer.1`).
    const BASE: &'static str;
    /// The role of the faces the feature makes along an edge: redefining,
    /// a click on one stands for the object it was made from.
    const OWN: Role;
    /// The key of the Object(s) box.
    const OBJECTS: &'static str;
    /// The key of the note row (why the values cannot make the feature).
    const NOTE: &'static str;
    /// The prompts while the box is empty, and once it holds objects.
    const PROMPT_OBJECTS: &'static str;
    const PROMPT_DEFINE: &'static str;
    /// What OK says while the box is empty.
    const NO_OBJECTS: &'static str;

    /// The defaults, with no objects.
    fn defaults() -> Self;
    /// With the values the user starts with (Options > Part).
    fn starting(self, _options: &kangal_core::options::Options) -> Self {
        self
    }
    fn objects(&self) -> &[ChamferObject];
    fn objects_mut(&mut self) -> &mut Vec<ChamferObject>;
    /// The rows above the objects box, and below it (before the note).
    fn rows_before(&self) -> Vec<Field>;
    fn rows_after(&self) -> Vec<Field>;
    /// The rows under More, after the boxes there.
    fn rows_more(&self) -> Vec<Field> {
        Vec::new()
    }
    /// Is a value under More in use? The section then opens by itself.
    fn refined(&self) -> bool {
        false
    }
    /// A row of the feature's own changed.
    fn set(&mut self, key: &str, value: FieldValue);
    /// Values that cannot make any feature (a length of zero): the i18n key.
    fn check(&self) -> Result<(), &'static str>;
    /// The body `input` with the feature `feature` applied (the update's
    /// operation, `crate::dress_up`).
    fn apply(
        &self,
        doc: &Document,
        built: &Build,
        feature: FeatureId,
        input: Option<&Body>,
    ) -> Result<Body, Failure>;
    fn into_kind(self) -> FeatureKind;
    /// Its grips across the middle of its first edge
    /// ([`Command::grips`]).
    fn grips(&self, _doc: &Document, _body: &Body, _corner: &Corner) -> Vec<Grip> {
        Vec::new()
    }

    /// Can edges be left out of it, and all edges be taken?
    const LEAVES: bool = false;
    /// The same without the edges that cannot be made with the others; `None`:
    /// all can, or none.
    fn without_failed(
        &self,
        _doc: &Document,
        _built: &Build,
        _feature: FeatureId,
        _input: Option<&Body>,
    ) -> Option<Self> {
        None
    }
    /// Is there a largest size to look for?
    fn has_largest(&self) -> bool {
        false
    }
    /// The same with the largest size up to the present one that fits.
    fn as_large_as_fits(
        &self,
        _doc: &Document,
        _built: &Build,
        _feature: FeatureId,
        _input: Option<&Body>,
    ) -> Option<Self> {
        None
    }

    /// The boxes after the objects box: the points of a Variable Radius
    /// Fillet, the edges a Chamfer reverses on their own, the edges an Edge
    /// Fillet keeps and the elements it stops at.
    const BOXES: &'static [PickBox] = &[];
    /// How many elements box `i` of [`Self::BOXES`] holds.
    fn box_len(&self, _i: usize) -> usize {
        0
    }
    /// Empties box `i`.
    fn clear_box(&mut self, _i: usize) {}
    /// An element picked while box `i` is active: added, or taken out when
    /// it is there. `Err`: the i18n key of why it is refused.
    fn toggle(&mut self, _i: usize, _pick: &BoxPick) -> Result<(), &'static str> {
        Ok(())
    }
}

/// A selection box of a dress-up beside its objects ([`DressUp::BOXES`]).
pub struct PickBox {
    /// Its row's key.
    pub key: &'static str,
    /// What it takes while it is active.
    pub filter: SelFilter,
    /// A refinement: its row stands under More.
    pub more: bool,
}

/// A pick into one of a dress-up's own boxes ([`DressUp::BOXES`]).
pub struct BoxPick<'a> {
    pub item: &'a SelItem,
    /// The element of the feature's own body that was picked; `None`: a
    /// plane or another element beside the body.
    pub name: Option<&'a SubName>,
    /// For an edge: the picked spot projected onto it (the edge's middle
    /// when the click carried no spot), and whether the edge is closed.
    pub on_edge: Option<(glam::DVec3, bool)>,
}

/// Where a click on edge `name` of the body lands on the edge: the spot
/// `at` (or the middle of the edge) projected onto its curve, and whether
/// the edge is closed.
pub(super) fn edge_spot(
    cx: &Cx,
    editing: Option<FeatureId>,
    name: &SubName,
    at: Option<glam::DVec3>,
) -> Option<(glam::DVec3, bool)> {
    let SubName::Edge(_) = name else {
        return None;
    };
    let shape = body(cx, editing).and_then(|b| cx.build.shape(b))?;
    let crate::naming::SubRef::Edge(e) = shape.resolve(name).ok()? else {
        return None;
    };
    let edge = shape.solid.edges.get(e)?;
    let (lo, hi) = (edge.t0.min(edge.t1), edge.t0.max(edge.t1));
    let t = match at {
        Some(p) => edge.curve.project(p).clamp(lo, hi),
        None => 0.5 * (lo + hi),
    };
    Some((edge.eval(t), edge.is_closed()))
}

/// The inputs a result was computed from: the data and the body before the
/// feature (the same `Arc` while that body is unchanged, features.md §14).
struct Computed<D> {
    data: D,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    /// The exact solid the mesh was made from (the one OK commits).
    solid: Option<kangal_kernel::brep::Solid>,
}

/// A dress-up Definition dialog; also used to redefine one.
pub struct DressUpCommand<D: DressUp> {
    editing: Option<FeatureId>,
    data: D,
    /// The result as of the last change of the inputs: the body's mesh for
    /// the preview, or why it cannot be made. Recomputed only when the data
    /// or the body before the feature changed, not on every refresh (a
    /// selection or a hover refreshes too).
    computed: Option<Computed<D>>,
    /// What the objects box shows, as of the last update.
    filled: Option<Pick>,
    /// The last pick was refused (a face of another body): the note says
    /// why until the next pick or change.
    refused: Option<Failure>,
    /// The box of [`DressUp::BOXES`] that takes the next pick; `None`: the
    /// objects box, unless `between` takes it.
    active: Option<usize>,
    between: BetweenBox,
}

impl<D: DressUp> Default for DressUpCommand<D> {
    fn default() -> Self {
        DressUpCommand {
            editing: None,
            data: D::defaults(),
            computed: None,
            filled: None,
            refused: None,
            active: None,
            between: BetweenBox::default(),
        }
    }
}

impl<D: DressUp> DressUpCommand<D> {
    /// Starts with the values the user set (Options > Part).
    pub fn with_options(mut self, o: &kangal_core::options::Options) -> Self {
        self.data = self.data.starting(o);
        self
    }

    /// The rows of the feature's own boxes, those under More or the others.
    fn box_rows(&self, more: bool) -> impl Iterator<Item = Field> + '_ {
        let boxes = D::BOXES.iter().enumerate();
        boxes.filter(move |(_, b)| b.more == more).map(|(i, own)| {
            let n = self.data.box_len(i);
            Field {
                key: own.key,
                value: FieldValue::Slot {
                    filled: (n > 0).then_some(Pick::Several(n)),
                    active: self.active == Some(i),
                },
            }
        })
    }

    pub fn edit(id: FeatureId, data: &D) -> Self {
        DressUpCommand {
            editing: Some(id),
            data: data.clone(),
            computed: None,
            filled: None,
            refused: None,
            active: None,
            between: BetweenBox::default(),
        }
    }

    /// The command with `data` as its starting values (a new feature).
    pub fn with(data: D) -> Self {
        DressUpCommand {
            data,
            ..Self::default()
        }
    }

    /// Selects the objects in the view (highlighted while the dialog is
    /// open), as far as they exist in the displayed solid.
    pub fn show_objects(&self, cx: &mut Cx) {
        show(cx, self.editing, self.data.objects());
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    /// What the note says: a refused pick, else why the values cannot make
    /// the feature.
    fn note(&self) -> Option<&Failure> {
        self.refused.as_ref().or(self.outcome().failure())
    }

    /// The offers beside a refusal: the largest size that fits, and to go on
    /// without the edges that cannot be made.
    fn offers(&self) -> Vec<Field> {
        let failed = matches!(self.outcome(), Outcome::Failed(_)) && self.data.check().is_ok();
        if self.refused.is_some() || !failed {
            return Vec::new();
        }
        let objects = self.data.objects();
        // A single edge has nothing to go on with.
        let one = matches!(objects, [ChamferObject::Edge(_)]);
        let button = |key| Field {
            key,
            value: FieldValue::Button { enabled: true },
        };
        let largest = self.data.has_largest().then(|| button(LARGEST));
        let leave = (D::LEAVES && !one).then(|| button(LEAVE_OUT));
        largest.into_iter().chain(leave).collect()
    }

    /// Brings the result up to date with the inputs; the kernel runs only
    /// when they changed.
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
        let outcome = if self.data.objects().is_empty() {
            Outcome::Missing(D::NO_OBJECTS)
        } else if let Err(key) = self.data.check() {
            Outcome::Failed(key.into())
        } else {
            let feature = self.editing.unwrap_or(FeatureId(0));
            let applied = self
                .data
                .apply(&cx.doc, &cx.build, feature, input.as_deref())
                .map_err(|f| super::feature::named_as_to_come(cx, self.editing, D::BASE, f));
            Outcome::of(applied).map(|body| {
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
}

impl<D: DressUp> Command for DressUpCommand<D> {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        // Not computed yet: OK computes it.
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        D::ID
    }

    fn prompt(&self) -> &'static str {
        if self.between.active {
            self.between.prompt()
        } else if self.data.objects().is_empty() {
            D::PROMPT_OBJECTS
        } else {
            D::PROMPT_DEFINE
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn grips(&self, cx: &Cx) -> Vec<Grip> {
        let Some(body) = cx.build.input(&cx.doc, self.editing) else {
            return Vec::new();
        };
        match corner(&cx.doc, &body, self.data.objects()) {
            Some(corner) => self.data.grips(&cx.doc, &body, &corner),
            None => Vec::new(),
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Some(i) => D::BOXES[i].filter,
                None if self.between.active => between_box::FILTER,
                None => SelFilter::EdgeOrFace,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = self.data.rows_before();
        rows.push(Field {
            key: D::OBJECTS,
            value: FieldValue::Slot {
                filled: self.filled,
                active: self.active.is_none() && !self.between.active,
            },
        });
        rows.extend(self.box_rows(false));
        rows.extend(self.data.rows_after());
        rows.extend(feature::note_row(D::NOTE, self.note()));
        rows.extend(self.offers());
        // Under More like the other refinements: the simple case, a click on
        // each edge, has one box and nothing to choose between.
        let mut more = vec![self.between.row(self.data.objects())];
        more.extend(self.box_rows(true));
        more.extend(self.data.rows_more());
        if D::LEAVES {
            more.extend(left_out_box::rows(self.data.objects()));
        }
        rows.push(more_heading());
        rows.extend(more);
        rows
    }

    fn refined(&self) -> bool {
        let objects = self.data.objects();
        self.data.refined()
            || between_box::is_used(objects)
            || left_out_box::picked(objects) < objects.len()
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let (doc, built) = (&cx.doc, &cx.build);
        let feature = self.editing.unwrap_or(FeatureId(0));
        let input = built.input(doc, self.editing);
        let input = input.as_deref();
        let (found, none) = match key {
            LARGEST => (
                self.data.as_large_as_fits(doc, built, feature, input),
                "err_dress_no_largest",
            ),
            LEAVE_OUT => (
                self.data.without_failed(doc, built, feature, input),
                "err_dress_none_goes",
            ),
            _ => return Ok(Flow::Continue),
        };
        self.data = found.ok_or(none)?;
        self.refused = None;
        show(cx, self.editing, self.data.objects());
        Ok(Flow::Continue)
    }

    fn at_fault(&self) -> Option<&Failure> {
        self.note()
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, D::NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.filled = filled(cx, self.editing, self.data.objects());
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        if key == between_box::KEY {
            if let FieldValue::Slot { filled, .. } = value {
                self.active = None;
                let empties = filled.is_none();
                self.between.press(self.data.objects_mut(), empties);
            }
            return;
        }
        if D::LEAVES && left_out_box::set(self.data.objects_mut(), key, &value) {
            return;
        }
        let other_box = self.between.active && matches!(value, FieldValue::Slot { .. });
        if other_box {
            self.between.leave();
        }
        match (key, value) {
            // A click on the box that holds objects empties it; on the
            // other box it makes it the one that takes picks.
            (k, FieldValue::Slot { filled: None, .. }) if k == D::OBJECTS => {
                if self.active.take().is_none() && !other_box {
                    self.data.objects_mut().clear();
                }
            }
            (k, FieldValue::Slot { filled: None, .. }) => {
                let own = D::BOXES.iter().position(|b| b.key == k);
                match own {
                    Some(i) if self.active == own => self.data.clear_box(i),
                    Some(_) => self.active = own,
                    None => {}
                }
            }
            (k, value) => self.data.set(k, value),
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.between.active {
            let objects = self.data.objects_mut();
            let taken = self.between.pick(cx, self.editing, objects, item);
            self.refused = taken.err().map(Failure::from);
            show(cx, self.editing, self.data.objects());
            cx.selection.extend(self.between.shown());
            return Flow::Continue;
        }
        if let Some(i) = self.active {
            let (name, on_edge) = match item {
                SelItem::Sub { name, feature } => {
                    if !on_own_body(cx, self.editing, *feature) {
                        self.refused = Some("err_other_body".into());
                        return Flow::Continue;
                    }
                    let spot = edge_spot(cx, self.editing, name, cx.pick_at);
                    (Some(name), spot)
                }
                _ => (None, None),
            };
            let pick = BoxPick {
                item,
                name,
                on_edge,
            };
            self.refused = self.data.toggle(i, &pick).err().map(Failure::from);
            return Flow::Continue;
        }
        self.refused = pick(cx, self.editing, self.data.objects_mut(), D::OWN, item).err();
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

    /// The objects box is shown as the selection: Cancel takes it back, so the
    /// next command's box does not fill with it.
    fn holds_pick(&self) -> bool {
        !self.data.objects().is_empty()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // The values must make the feature on the body as it is now; the
        // dialog's note says why not (features.md §11).
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(cx, self.editing, D::BASE, self.data.clone().into_kind());
        Ok(Flow::Finish)
    }
}

// ---- the Object(s) box ------------------------------------------------------------

/// Selects the objects in the view (highlighted while the dialog is open),
/// as far as they exist in the displayed solid.
fn show(cx: &mut Cx, editing: Option<FeatureId>, objects: &[ChamferObject]) {
    let shape = body(cx, editing).and_then(|b| cx.build.shape(b));
    cx.selection = match shape {
        Some(shape) => dress_up::sub_names(objects)
            .into_iter()
            .filter(|name| shape.resolve(name).is_ok())
            .map(|name| SelItem::Sub {
                feature: shape.owner(&name),
                name,
            })
            .collect(),
        None => Vec::new(),
    };
}

/// What the box shows: the object, or `N elements`.
fn filled(cx: &Cx, editing: Option<FeatureId>, objects: &[ChamferObject]) -> Option<Pick> {
    let first = objects.iter().find(|o| o.sub_name().is_some());
    match left_out_box::picked(objects) {
        0 => None,
        1 => {
            let Some(name) = first.and_then(ChamferObject::sub_name) else {
                return Some(Pick::Several(1));
            };
            body(cx, editing)
                .and_then(|b| cx.build.shape(b))
                .and_then(|shape| {
                    let sub = shape.resolve(&name).ok()?;
                    Some(Pick::Sub(shape.owner(&name), sub))
                })
                .or(Some(Pick::Several(1)))
        }
        n => Some(Pick::Several(n)),
    }
}

/// May an object named by these features be used? When redefining, only
/// faces of features before the one being redefined exist in its input.
fn upstream(cx: &Cx, editing: Option<FeatureId>, object: &ChamferObject) -> bool {
    let Some(me) = editing else {
        return true;
    };
    object.features().iter().all(|&f| cx.doc.precedes(f, me))
}

/// A pick in the view while the dialog is open. An edge or face is added,
/// or removed when it is already there (a second click takes it out:
/// a toggle). Redefining, a face of the feature itself with role `own` (its
/// chamfer or fillet face) stands for the object it was made from: a click
/// takes that object out.
fn pick(
    cx: &mut Cx,
    editing: Option<FeatureId>,
    objects: &mut Vec<ChamferObject>,
    own: Role,
    item: &SelItem,
) -> Result<(), Failure> {
    let SelItem::Sub { name, feature } = item else {
        return Ok(());
    };
    if !on_own_body(cx, editing, *feature) {
        return Err("err_other_body".into());
    }
    if let Some(failure) = not_in_consumed_body(cx, editing, name) {
        return Err(failure);
    }
    let shape = body(cx, editing).and_then(|b| cx.build.shape(b));
    if let Some((shape, Ok(SubRef::Edge(e)))) = shape.map(|s| (s, s.resolve(name))) {
        if shape.solid.edges[e].seam {
            // What was chosen stays; the seam is left out, and told.
            return Err("err_pick_is_seam".into());
        }
    }
    if let SubName::Face(face) = name {
        if Some(face.feature) == editing {
            if face.role == own && face.element.0 > 0 {
                let k = face.element.0 as usize - 1;
                if k < objects.len() {
                    objects.remove(k);
                }
            }
            show(cx, editing, objects);
            return Ok(());
        }
    }
    if let Some(object) = ChamferObject::from_sub(name) {
        if upstream(cx, editing, &object) {
            let of_all = match name {
                SubName::Edge(edge) => left_out_box::pick(objects, edge),
                _ => false,
            };
            match objects.iter().position(|o| *o == object) {
                _ if of_all => {}
                Some(i) => {
                    objects.remove(i);
                }
                None => objects.push(object),
            }
        }
    }
    show(cx, editing, objects);
    Ok(())
}
