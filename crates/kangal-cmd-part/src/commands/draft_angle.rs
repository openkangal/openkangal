// SPDX-License-Identifier: AGPL-3.0-or-later
//! Draft Angle (Part Design dress-up): the Draft Definition dialog
//! (docs/design/draft_angle.md). The draft type: one angle, angles at places
//! of the neutral line, or from the reflect line of a round. An angle, the
//! faces to draft (or Selection by neutral face), the neutral element with
//! its propagation, the pulling direction with Reverse, and in the parting
//! section Parting = Neutral, Draft both sides or a parting element of its
//! own.
//!
//! A click in the view fills the active box; a second click on the same
//! object takes it out; a click on a box makes it active, a click on the
//! active box empties it. An empty box is never an error: OK says what is
//! missing.

use super::draft_points;
use super::dress_up_command::{body, edge_spot, not_in_consumed_body, on_own_body};
use super::feature::{self, Outcome};
use crate::body::{Body, Failure};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{DraftAngle, DraftKind, FeatureId, FeatureKind, Reference};
use crate::i18n::Lang;
use crate::naming::SubName;
use glam::DVec3;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const TYPE: &str = "f_draft_angle_type";
const ANGLE: &str = "f_draft_angle_angle";
const FACES: &str = "f_draft_angle_faces";
const ROUNDS: &str = "f_draft_angle_rounds";
const POINTS: &str = "f_draft_angle_points";
const BY_NEUTRAL: &str = "f_draft_angle_by_neutral";
const ALL_WALLS: &str = "f_draft_angle_all_walls";
const NEUTRAL: &str = "f_draft_angle_neutral";
const PROPAGATION: &str = "f_draft_angle_propagation";
const PULLING: &str = "f_draft_angle_pulling";
const REVERSE: &str = "f_draft_angle_reverse";
const CONTROLLED: &str = "f_draft_angle_controlled";
const PARTING_NEUTRAL: &str = "f_draft_angle_parting_neutral";
const BOTH_SIDES: &str = "f_draft_angle_both_sides";
const DEFINE_PARTING: &str = "f_draft_angle_define_parting";
const PARTING: &str = "f_draft_angle_parting";
const LIMIT: &str = "f_draft_angle_limit";
const LIMIT_REVERSE: &str = "f_draft_angle_limit_reverse";
const SECOND_LIMIT: &str = "f_draft_angle_second_limit";
const SECOND_REVERSE: &str = "f_draft_angle_second_limit_reverse";
const OTHER_ANGLE: &str = "f_draft_angle_other_angle";
const NOTE: &str = "f_draft_angle_state";

/// The Draft type list, in the order of [`DraftKind::ALL`].
const TYPES: &[&str] = &[
    "draft_type_constant",
    "draft_type_variable",
    "draft_type_round",
];
const PROPAGATIONS: &[&str] = &["draft_propagation_none", "draft_propagation_smooth"];

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Faces,
    Neutral,
    Pulling,
    Parting,
    Limit,
    SecondLimit,
    Points,
}

/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {
    data: DraftAngle,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
    /// The pulling direction drawn in the view: from a point of the
    /// neutral element along the direction.
    arrow: Option<[DVec3; 2]>,
    /// How many faces Selection by neutral face finds.
    found: usize,
}

/// The Draft Definition dialog; also used to redefine one.
pub struct DraftAngleCommand {
    editing: Option<FeatureId>,
    data: DraftAngle,
    active: Active,
    /// The Draft type chosen: a variable one is known before a place is
    /// picked.
    kind: DraftKind,
    /// Define parting element is checked (its box is shown).
    define_parting: bool,
    /// What the boxes show, as of the last update.
    filled: [Option<Pick>; 7],
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
    computed: Option<Computed>,
}

impl Default for DraftAngleCommand {
    fn default() -> Self {
        DraftAngleCommand {
            editing: None,
            data: DraftAngle::new(),
            active: Active::Faces,
            kind: DraftKind::Constant,
            define_parting: false,
            filled: [None; 7],
            refused: None,
            computed: None,
        }
    }
}

impl DraftAngleCommand {
    /// Starts with the value the user set (Options > Part).
    pub fn with_options(mut self, o: &kangal_core::options::Options) -> Self {
        self.data.angle = o.number(&crate::settings::DRAFT_ANGLE).to_radians();
        self
    }

    pub fn edit(id: FeatureId, data: &DraftAngle) -> Self {
        DraftAngleCommand {
            editing: Some(id),
            data: data.clone(),
            kind: data.kind(),
            define_parting: data.parting.is_some() && !data.parting_is_neutral,
            ..DraftAngleCommand::default()
        }
    }

    /// Selects what the boxes hold in the view (highlighted while the
    /// dialog is open), as far as it exists in the displayed solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        let mut items = Vec::new();
        if let Some(shape) = body(cx, self.editing).and_then(|b| cx.build.shape(b)) {
            for name in self.data.faces.iter().map(|f| SubName::Face(*f)) {
                if shape.resolve(&name).is_ok() {
                    items.push(SelItem::Sub {
                        feature: shape.owner(&name),
                        name,
                    });
                }
            }
        }
        for r in [
            &self.data.neutral,
            &self.data.pulling,
            &self.data.parting,
            &self.data.limit,
            &self.data.second_limit,
        ]
        .into_iter()
        .flatten()
        {
            items.extend(crate::transformation::item_of(r));
        }
        cx.selection = items;
    }

    /// Are the faces found by a rule, not picked?
    fn finds(&self) -> bool {
        self.data.by_neutral || self.data.all_walls
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<&Failure> {
        self.refused.as_ref().or(self.outcome().failure())
    }

    /// What is missing before the kernel can run (`Missing`), or a value
    /// that cannot make any draft (`Err(Failed)`).
    fn check(&self) -> Result<(), Outcome<Mesh>> {
        let bad = |a: f64| !a.is_finite() || a == 0.0 || a.abs() >= 90f64.to_radians();
        if bad(self.data.angle) {
            return Err(Outcome::Failed("err_draft_angle_value".into()));
        }
        let both = self.data.both_sides;
        if both && self.data.other_angle.is_some_and(bad) {
            return Err(Outcome::Failed("err_draft_angle_value".into()));
        }
        let steep = |a: f64| !a.is_finite() || a.abs() >= 90f64.to_radians();
        if self.data.points.iter().any(|p| steep(p.angle)) {
            return Err(Outcome::Failed("err_draft_angle_value".into()));
        }
        let round = self.data.from_round;
        if self.data.faces.is_empty() && !self.finds() {
            return Err(Outcome::Missing(if round {
                "err_draft_angle_no_rounds"
            } else {
                "err_draft_angle_no_faces"
            }));
        }
        if round && self.data.pulling.is_none() {
            return Err(Outcome::Missing("err_draft_angle_no_pulling"));
        }
        if !round && self.data.neutral.is_none() {
            return Err(Outcome::Missing("err_draft_angle_no_neutral"));
        }
        if self.define_parting && self.data.parting.is_none() {
            return Err(Outcome::Missing("err_draft_angle_no_parting"));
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
        let arrow = input.as_deref().and_then(|b| self.arrow(cx, b));
        let found = match (self.finds(), input.as_deref()) {
            (true, Some(b)) => {
                crate::draft_angle::faces_to_draft(&cx.doc, &cx.build, b, self.editing, &self.data)
                    .map_or(0, |f| f.len())
            }
            _ => 0,
        };
        let outcome = match self.check() {
            Err(outcome) => outcome,
            Ok(()) => Outcome::of(crate::draft_angle::draft_angle(
                &cx.doc,
                &cx.build,
                &self.data,
                self.editing,
                input.as_deref(),
            ))
            .map(|body| {
                let mesh = preview_mesh(&body.solid);
                solid = Some(body.solid);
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
            arrow,
            found,
        });
    }

    /// The pulling direction as an arrow from the neutral element, over the
    /// middle of the body.
    fn arrow(&self, cx: &Cx, input: &Body) -> Option<[DVec3; 2]> {
        let (neutral, pull, _) =
            crate::draft_angle::frame_of(&cx.doc, &cx.build, input, self.editing, &self.data)
                .ok()?;
        let pts = &input.solid.vertices;
        if pts.is_empty() {
            return None;
        }
        let lo = pts
            .iter()
            .fold(DVec3::splat(f64::INFINITY), |a, p| a.min(*p));
        let hi = pts
            .iter()
            .fold(DVec3::splat(f64::NEG_INFINITY), |a, p| a.max(*p));
        let mid = 0.5 * (lo + hi);
        let n = neutral.normal();
        let foot = mid - n * (mid - neutral.origin).dot(n);
        let len = 0.4 * (hi - lo).length().max(1.0);
        Some([foot, foot + pull.normalize() * len])
    }

    /// The neutral element and what follows from it.
    fn neutral_rows(&self) -> [Field; 4] {
        let row = |key, value| Field { key, value };
        [
            row(ALL_WALLS, FieldValue::Bool(self.data.all_walls)),
            row(BY_NEUTRAL, FieldValue::Bool(self.data.by_neutral)),
            row(
                NEUTRAL,
                slot(self.filled[1], self.active == Active::Neutral),
            ),
            row(
                PROPAGATION,
                FieldValue::Choice {
                    options: PROPAGATIONS,
                    selected: usize::from(self.data.propagation),
                },
            ),
        ]
    }

    /// The Draft type chosen: the first box it still needs is filled next.
    fn set_kind(&mut self, kind: DraftKind) {
        self.kind = kind;
        self.data.become_kind(kind);
        self.active = match kind {
            _ if self.data.faces.is_empty() && !self.finds() => Active::Faces,
            DraftKind::Round if self.data.pulling.is_none() => Active::Pulling,
            DraftKind::Variable if self.data.neutral.is_some() => Active::Points,
            DraftKind::Variable | DraftKind::Constant if self.data.neutral.is_none() => {
                Active::Neutral
            }
            _ => Active::Faces,
        };
    }

    /// An object picked while the dialog is open: into the active box, out
    /// of it when it is there already.
    fn pick_item(&mut self, cx: &mut Cx, item: &SelItem) -> Result<(), Failure> {
        match self.active {
            Active::Faces if self.finds() => {
                // The picked face is the neutral face; the faces around it
                // are drafted.
                if let Some(name @ SubName::Face(_)) = self.input_sub(cx, item)? {
                    let r = Reference::Sub(name);
                    self.data.neutral = if self.data.neutral.as_ref() == Some(&r) {
                        None
                    } else {
                        Some(r)
                    };
                }
            }
            Active::Faces => {
                if let Some(SubName::Face(face)) = self.input_sub(cx, item)? {
                    toggle(&mut self.data.faces, face);
                }
            }
            Active::Points => {
                if let Some(name) = self.input_sub(cx, item)? {
                    let spot = edge_spot(cx, self.editing, &name, cx.pick_at);
                    draft_points::toggle(&mut self.data, &name, spot)?;
                }
            }
            Active::Neutral
            | Active::Pulling
            | Active::Parting
            | Active::Limit
            | Active::SecondLimit => {
                if let SelItem::Sub { feature, .. } = item {
                    // Of the drafted body: as it is before the draft only.
                    // Another body's planes and axes serve as they are.
                    if on_own_body(cx, self.editing, *feature)
                        && self.input_sub(cx, item)?.is_none()
                    {
                        return Ok(());
                    }
                }
                let Some(r) = crate::transformation::reference_of(item) else {
                    return Ok(());
                };
                let slot = match self.active {
                    Active::Neutral => &mut self.data.neutral,
                    Active::Pulling => &mut self.data.pulling,
                    Active::Limit => &mut self.data.limit,
                    Active::SecondLimit => &mut self.data.second_limit,
                    _ => &mut self.data.parting,
                };
                *slot = if slot.as_ref() == Some(&r) {
                    None
                } else {
                    Some(r)
                };
                // The neutral picked: the faces come next.
                if self.active == Active::Neutral
                    && self.data.neutral.is_some()
                    && self.data.faces.is_empty()
                    && !self.finds()
                {
                    self.active = Active::Faces;
                }
            }
        }
        Ok(())
    }

    /// The face or edge of the body before the feature that a picked one
    /// stands for: the draft keeps every face's name, so the object itself;
    /// `None` for other picks and for objects of later features (and the
    /// draft's own step faces).
    fn input_sub(&self, cx: &Cx, item: &SelItem) -> Result<Option<SubName>, Failure> {
        let SelItem::Sub { name, feature } = item else {
            return Ok(None);
        };
        if !on_own_body(cx, self.editing, *feature) {
            return Err("err_other_body".into());
        }
        if let Some(failure) = not_in_consumed_body(cx, self.editing, name) {
            return Err(failure);
        }
        let earlier = |f: FeatureId| self.editing.is_none_or(|me| cx.doc.precedes(f, me));
        let ok = match name {
            SubName::Face(face) => earlier(face.feature),
            SubName::Edge(m) | SubName::Vertex(m) => m.faces.iter().all(|f| earlier(f.feature)),
        };
        Ok(ok.then(|| name.clone()))
    }
}

/// Adds `x` to the list, or takes it out when it is there.
fn toggle<T: PartialEq>(list: &mut Vec<T>, x: T) {
    match list.iter().position(|y| *y == x) {
        Some(i) => {
            list.remove(i);
        }
        None => list.push(x),
    }
}

/// What a box of faces shows: the face, or `N elements`.
fn filled(cx: &Cx, editing: Option<FeatureId>, names: &[SubName]) -> Option<Pick> {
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

fn slot(filled: Option<Pick>, active: bool) -> FieldValue {
    FieldValue::Slot { filled, active }
}

impl Command for DraftAngleCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        // Not computed yet: OK computes it.
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        "draft_angle"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Faces if self.finds() => "prompt_draft_angle_neutral_face",
            Active::Faces if self.data.from_round => "prompt_draft_angle_rounds",
            Active::Points => "prompt_draft_angle_points",
            Active::Faces => "prompt_draft_angle_faces",
            Active::Neutral => "prompt_draft_angle_neutral",
            Active::Pulling => "prompt_draft_angle_pulling",
            Active::Parting => "prompt_draft_angle_parting",
            Active::Limit => "prompt_draft_angle_limit",
            Active::SecondLimit => "prompt_draft_angle_second_limit",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    /// A new draft takes the pulling direction of the body's first draft (it is
    /// reused, so the drafts of a part share one mould direction), with its
    /// Reverse. A first draft controlled by reference (no direction of its own)
    /// gives nothing: the new one follows its own neutral element, which a face
    /// neutral would not give as an explicit direction (a face pulls along its
    /// outward normal).
    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.editing.is_some() {
            return Ok(Flow::Continue);
        }
        let Some(body) = cx.doc.in_work_body() else {
            return Ok(Flow::Continue);
        };
        let first = cx.doc.state.features.iter().find_map(|f| match &f.kind {
            FeatureKind::DraftAngle(d) if !f.deactivated && cx.doc.body_of(f.id) == Some(body) => {
                Some(d)
            }
            _ => None,
        });
        if let Some(d) = first.filter(|d| d.pulling.is_some()) {
            self.data.pulling = d.pulling.clone();
            self.data.reverse = d.reverse;
        }
        Ok(Flow::Continue)
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Faces => SelFilter::Face,
                Active::Neutral | Active::Parting | Active::Limit | Active::SecondLimit => {
                    SelFilter::Plane
                }
                Active::Pulling => SelFilter::Direction,
                Active::Points => SelFilter::Geometry,
            }),
            point: false,
            dialog: true,
        }
    }

    fn refined(&self) -> bool {
        let d = &self.data;
        d.parting_is_neutral
            || d.both_sides
            || self.define_parting
            || d.limit.is_some()
            || d.second_limit.is_some()
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let round = self.kind == DraftKind::Round;
        let kind = DraftKind::ALL.iter().position(|k| *k == self.kind);
        let mut rows = vec![
            row(
                TYPE,
                FieldValue::Choice {
                    options: TYPES,
                    selected: kind.unwrap_or(0),
                },
            ),
            row(ANGLE, FieldValue::Angle(self.data.angle)),
            row(
                if round { ROUNDS } else { FACES },
                slot(self.filled[0], self.active == Active::Faces),
            ),
        ];
        if !round {
            rows.extend(self.neutral_rows());
        }
        if self.kind == DraftKind::Variable {
            let active = self.active == Active::Points;
            rows.push(row(POINTS, slot(self.filled[6], active)));
            rows.extend(draft_points::rows(&self.data));
        }
        rows.extend([
            row(
                PULLING,
                slot(self.filled[2], self.active == Active::Pulling),
            ),
            row(REVERSE, FieldValue::Bool(self.data.reverse)),
        ]);
        if !round {
            // Controlled by reference: the pulling direction follows the
            // neutral element while no direction of its own is given.
            rows.push(row(
                CONTROLLED,
                FieldValue::Bool(self.data.pulling.is_none()),
            ));
        }
        rows.extend(feature::note_row(NOTE, self.note()));
        rows.push(more_heading());
        if !round {
            rows.extend([
                row(
                    PARTING_NEUTRAL,
                    FieldValue::Bool(self.data.parting_is_neutral),
                ),
                row(BOTH_SIDES, FieldValue::Bool(self.data.both_sides)),
            ]);
        }
        rows.push(row(DEFINE_PARTING, FieldValue::Bool(self.define_parting)));
        // The other side's angle, while it is drafted: the first one until
        // it is typed.
        if self.data.both_sides {
            let angle = self.data.other_angle.unwrap_or(self.data.angle);
            let at = rows.len() - 1;
            rows.insert(at, row(OTHER_ANGLE, FieldValue::Angle(angle)));
        }
        if self.define_parting {
            rows.push(row(
                PARTING,
                slot(self.filled[3], self.active == Active::Parting),
            ));
        }
        // Limiting element: one plane or planar face; the faces are drafted on
        // the side its normal points to (Reverse: the other).
        rows.push(row(
            LIMIT,
            slot(self.filled[4], self.active == Active::Limit),
        ));
        rows.push(row(
            LIMIT_REVERSE,
            FieldValue::Bool(self.data.limit_reversed),
        ));
        // A second one, once there is a first: drafted between them.
        if self.data.limit.is_some() || self.data.second_limit.is_some() {
            let active = self.active == Active::SecondLimit;
            rows.push(row(SECOND_LIMIT, slot(self.filled[5], active)));
            rows.push(row(
                SECOND_REVERSE,
                FieldValue::Bool(self.data.second_limit_reversed),
            ));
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
        self.update(cx);
        let faces = if self.finds() {
            let found = self.computed.as_ref().map_or(0, |c| c.found);
            (found > 0).then_some(Pick::Several(found))
        } else {
            let names: Vec<SubName> = self.data.faces.iter().map(|f| SubName::Face(*f)).collect();
            filled(cx, self.editing, &names)
        };
        let pick =
            |r: &Option<Reference>| r.as_ref().map(|r| crate::transformation::pick_of(cx, r));
        self.filled = [
            faces,
            pick(&self.data.neutral),
            pick(&self.data.pulling),
            pick(&self.data.parting),
            pick(&self.data.limit),
            pick(&self.data.second_limit),
            (!self.data.points.is_empty()).then_some(Pick::Several(self.data.points.len())),
        ];
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        let box_of = |key: &str| match key {
            FACES | ROUNDS => Some(Active::Faces),
            POINTS => Some(Active::Points),
            NEUTRAL => Some(Active::Neutral),
            PULLING => Some(Active::Pulling),
            PARTING => Some(Active::Parting),
            LIMIT => Some(Active::Limit),
            SECOND_LIMIT => Some(Active::SecondLimit),
            _ => None,
        };
        if draft_points::set(&mut self.data, key, &value) {
            return;
        }
        match (key, value) {
            (TYPE, FieldValue::Choice { selected, .. }) => {
                self.set_kind(DraftKind::ALL.get(selected).copied().unwrap_or_default());
            }
            (ANGLE, FieldValue::Angle(v)) => self.data.angle = v,
            (BY_NEUTRAL, FieldValue::Bool(on)) => {
                self.data.by_neutral = on;
                if on {
                    self.data.all_walls = false;
                    self.data.faces.clear();
                    // The neutral comes from a face picked in the Faces box.
                    if !matches!(self.data.neutral, Some(Reference::Sub(SubName::Face(_)))) {
                        self.data.neutral = None;
                    }
                    self.active = Active::Faces;
                }
            }
            (ALL_WALLS, FieldValue::Bool(on)) => {
                self.data.all_walls = on;
                if on {
                    self.data.by_neutral = false;
                    self.data.faces.clear();
                    if self.data.neutral.is_none() {
                        self.active = Active::Neutral;
                    }
                }
            }
            (PROPAGATION, FieldValue::Choice { selected, .. }) => {
                self.data.propagation = selected == 1;
            }
            (REVERSE, FieldValue::Bool(on)) => self.data.reverse = on,
            (LIMIT_REVERSE, FieldValue::Bool(on)) => self.data.limit_reversed = on,
            (SECOND_REVERSE, FieldValue::Bool(on)) => self.data.second_limit_reversed = on,
            (OTHER_ANGLE, FieldValue::Angle(v)) => self.data.other_angle = Some(v),
            // On: the direction follows the neutral element again. Off: it
            // keeps the neutral element of now as its own direction.
            (CONTROLLED, FieldValue::Bool(on)) => {
                if on {
                    self.data.pulling = None;
                } else if self.data.pulling.is_none() {
                    self.data.pulling = self.data.neutral.clone();
                }
            }
            (PARTING_NEUTRAL, FieldValue::Bool(on)) => {
                self.data.parting_is_neutral = on;
                if on {
                    self.define_parting = false;
                    self.data.parting = None;
                    if self.active == Active::Parting {
                        self.active = Active::Faces;
                    }
                } else {
                    self.data.both_sides = false;
                }
            }
            (BOTH_SIDES, FieldValue::Bool(on)) => {
                self.data.both_sides = on;
                if on {
                    self.data.parting_is_neutral = true;
                    self.define_parting = false;
                    self.data.parting = None;
                }
            }
            (DEFINE_PARTING, FieldValue::Bool(on)) => {
                self.define_parting = on;
                if on {
                    self.data.parting_is_neutral = false;
                    self.data.both_sides = false;
                    self.active = Active::Parting;
                } else {
                    self.data.parting = None;
                    if self.active == Active::Parting {
                        self.active = Active::Faces;
                    }
                }
            }
            (key, FieldValue::Slot { filled, active }) => {
                let Some(which) = box_of(key) else { return };
                if filled.is_none() {
                    match which {
                        Active::Faces => {
                            self.data.faces.clear();
                            if self.finds() {
                                self.data.neutral = None;
                            }
                        }
                        Active::Neutral => self.data.neutral = None,
                        Active::Pulling => self.data.pulling = None,
                        Active::Parting => self.data.parting = None,
                        Active::Limit => self.data.limit = None,
                        Active::SecondLimit => self.data.second_limit = None,
                        Active::Points => self.data.points.clear(),
                    }
                }
                if active {
                    self.active = which;
                }
            }
            _ => {}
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

    /// The pulling direction, drawn from the neutral element.
    fn overlay(&self) -> Overlay {
        let mut o = Overlay::default();
        if let Some([a, b]) = self.computed.as_ref().and_then(|c| c.arrow) {
            o.lines.push([a, b]);
            o.points.push(b);
        }
        o
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    /// The boxes are shown as the selection: Cancel takes them back.
    fn holds_pick(&self) -> bool {
        !self.data.faces.is_empty()
            || self.data.neutral.is_some()
            || self.data.pulling.is_some()
            || self.data.parting.is_some()
            || self.data.limit.is_some()
            || self.data.second_limit.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            "Draft",
            FeatureKind::DraftAngle(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
