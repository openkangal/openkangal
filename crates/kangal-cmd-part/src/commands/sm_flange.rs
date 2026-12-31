// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flange, Hem and Tear Drop (Generative Sheetmetal Design): their
//! Definition dialogs (docs/design/sheetmetal-flanges.md), one command for
//! the three shapes. A bend and a straight part swept along each edge of
//! the Edges box; the wall the edge belongs to keeps its length.
//!
//! A click in the view fills the active box; a second click on the same
//! object takes it out. An empty box is never an error: OK says what is
//! missing.

use super::dress_up_command::body;
use super::feature::{self, Outcome};
use super::sm_options;
use super::sm_shape::{self, UP_TO, UP_TO_FACE};
use super::sm_wall_on_edge::{filled, input_sub, toggle};
use crate::body::{Body, Failure};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, SmFlange, SmFlangeShape, SmHeightType};
use crate::i18n::Lang;
use crate::naming::SubName;
use crate::sheet_metal::SmHemForm;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const LENGTH: &str = "f_sm_flange_length";
const LENGTH_TYPE: &str = "f_sm_flange_length_type";
const LENGTH_TYPES: &[&str] = &["sm_height_straight", "sm_height_outer", "sm_height_inner"];
const ANGLE: &str = "f_sm_flange_angle";
const EDGES: &str = "f_sm_flange_edges";
const REVERSE: &str = "f_sm_flange_reverse";
const OWN_RADIUS: &str = "f_sm_flange_own_radius";
const RADIUS: &str = "f_sm_flange_radius";
const HEM: &str = "f_sm_hem_form";
const HEMS: &[&str] = &[
    "sm_hem_radius",
    "sm_hem_open",
    "sm_hem_closed",
    "sm_hem_rolled",
];
const GAP: &str = "f_sm_hem_gap";
const ROLL: &str = "f_sm_hem_roll";
const MEASURED: &str = "f_sm_hem_measured";
const FLAT: &str = "f_sm_hem_flat";
const NOTE: &str = "f_sm_flange_state";

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Edges,
    UpTo,
}

/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {
    data: SmFlange,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
}

/// The Flange, Hem or Tear Drop dialog; also used to redefine one.
pub struct SmFlangeCommand {
    editing: Option<FeatureId>,
    data: SmFlange,
    active: Active,
    /// What the boxes show, as of the last update.
    filled: [Option<Pick>; 2],
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
    computed: Option<Computed>,
    /// The part's bend radius, shown while the wall has none of its own.
    part_radius: f64,
    /// The part's thickness, and the depth and the width of its relief.
    part_thickness: f64,
    /// What the bend adds to the flat sheet by the K factor.
    start_flat: f64,
    part_relief: [f64; 2],
    /// The K factor its bends get, and who decided it.
    decided: sm_options::Decided,
}

impl SmFlangeCommand {
    pub fn new(shape: SmFlangeShape) -> Self {
        SmFlangeCommand {
            editing: None,
            data: SmFlange::new(shape),
            active: Active::Edges,
            filled: [None; 2],
            refused: None,
            computed: None,
            part_radius: 0.0,
            part_thickness: 0.0,
            start_flat: 0.0,
            part_relief: [0.0; 2],
            decided: sm_options::Decided::default(),
        }
    }

    pub fn edit(id: FeatureId, data: &SmFlange) -> Self {
        SmFlangeCommand {
            editing: Some(id),
            data: data.clone(),
            ..SmFlangeCommand::new(data.shape)
        }
    }

    /// Selects what the boxes hold in the view (highlighted while the
    /// dialog is open), as far as it exists in the displayed solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        let mut items = Vec::new();
        if let Some(shape) = body(cx, self.editing).and_then(|b| cx.build.shape(b)) {
            for name in self.subs() {
                if shape.resolve(&name).is_ok() {
                    items.push(SelItem::Sub {
                        feature: shape.owner(&name),
                        name,
                    });
                }
            }
        }
        let up_to = self.data.up_to.as_ref().and_then(|u| u.face.as_ref());
        items.extend(up_to.and_then(crate::transformation::item_of));
        cx.selection = items;
    }

    /// The faces and edges the boxes hold, as names.
    fn subs(&self) -> Vec<SubName> {
        let mut names = Vec::new();
        names.extend(self.data.edges.iter().map(|m| SubName::Edge(m.clone())));
        names
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<&Failure> {
        self.refused.as_ref().or(self.outcome().failure())
    }

    /// What is missing before the kernel can run: the i18n key. An empty
    /// box is only "missing"; values that cannot make a wall are said by
    /// the replay (`sheet_metal::preview`).
    fn check(&self) -> Result<(), &'static str> {
        if self.data.edges.is_empty() {
            return Err("err_sm_wall_on_edge_no_edges");
        }
        if self.data.up_to.as_ref().is_some_and(|u| u.face.is_none()) {
            return Err("err_sm_no_face");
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
        let outcome = match self.check() {
            Err(key) => Outcome::Missing(key),
            Ok(()) => Outcome::noted(crate::sheet_metal::preview_noted(
                &cx.doc,
                &cx.build,
                self.editing,
                FeatureKind::SmFlange(self.data.clone()),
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
        });
    }

    /// An object picked while the dialog is open: into the active box, out
    /// of it when it is there already.
    fn pick_item(&mut self, cx: &mut Cx, item: &SelItem) -> Result<(), Failure> {
        match self.active {
            Active::Edges => {
                if let Some(SubName::Edge(edge)) = input_sub(self.editing, cx, item)? {
                    toggle(&mut self.data.edges, edge);
                }
            }
            Active::UpTo => {
                if let Some(x) = &mut self.data.up_to {
                    sm_shape::take(&mut x.face, item);
                }
            }
        }
        Ok(())
    }
}

impl SmFlangeCommand {
    /// Another form of hem, with sizes to begin with: a gap of one thickness, a
    /// wire three times as thick as the sheet and a short straight end.
    fn set_form(&mut self, selected: usize) {
        let t = self.part_thickness.max(0.1);
        let form = match selected {
            1 => SmHemForm::Open,
            2 => SmHemForm::Closed,
            3 => SmHemForm::Rolled,
            _ => SmHemForm::Radius,
        };
        if form == self.data.hem {
            return;
        }
        let rolled = self.data.hem == SmHemForm::Rolled;
        self.data.hem = form;
        self.data.roll = None;
        self.data.flat_length = None;
        self.data.gap = match form {
            SmHemForm::Open => Some(t),
            SmHemForm::Rolled => Some(3.0 * t),
            _ => None,
        };
        match form {
            SmHemForm::Rolled => self.data.length = 0.5 * t,
            _ if rolled => self.data.length = SmFlange::new(SmFlangeShape::Hem).length,
            _ => {}
        }
    }
}

impl Command for SmFlangeCommand {
    fn id(&self) -> &'static str {
        match self.data.shape {
            SmFlangeShape::Flange => "sm_flange",
            SmFlangeShape::Hem => "sm_hem",
            SmFlangeShape::TearDrop => "sm_tear_drop",
        }
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Edges => "prompt_sm_flange_edges",
            Active::UpTo => "prompt_sm_up_to_face",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Edges => SelFilter::Edge,
                Active::UpTo => SelFilter::Plane,
            }),
            point: false,
            dialog: true,
        }
    }

    fn refined(&self) -> bool {
        self.data.limits.is_some()
            || self.data.k_factor.is_some()
            || self.data.ends.is_some()
            || self.data.flat_length.is_some()
    }

    fn fields(&self) -> Vec<Field> {
        let flange = self.data.shape == SmFlangeShape::Flange;
        let hem = self.data.shape == SmFlangeShape::Hem;
        let row = |key, value| Field { key, value };
        let mut rows = Vec::new();
        if hem {
            rows.push(row(
                HEM,
                FieldValue::Choice {
                    options: HEMS,
                    selected: match self.data.hem {
                        SmHemForm::Radius => 0,
                        SmHemForm::Open => 1,
                        SmHemForm::Closed => 2,
                        SmHemForm::Rolled => 3,
                    },
                },
            ));
            if matches!(self.data.hem, SmHemForm::Open | SmHemForm::Rolled) {
                rows.push(row(GAP, FieldValue::Length(self.data.gap.unwrap_or(0.0))));
            }
            if self.data.hem == SmHemForm::Rolled {
                rows.push(row(ROLL, FieldValue::Angle(self.data.roll())));
            }
        }
        rows.push(row(LENGTH, FieldValue::Length(self.data.length)));
        if flange {
            rows.push(Field {
                key: LENGTH_TYPE,
                value: FieldValue::Choice {
                    options: LENGTH_TYPES,
                    selected: match self.data.length_type {
                        SmHeightType::Straight => 0,
                        SmHeightType::OuterMould => 1,
                        SmHeightType::InnerMould => 2,
                    },
                },
            });
            rows.push(Field {
                key: ANGLE,
                value: FieldValue::Angle(self.data.angle.unwrap_or(std::f64::consts::FRAC_PI_2)),
            });
        }
        rows.extend([
            Field {
                key: EDGES,
                value: FieldValue::Slot {
                    filled: self.filled[0],
                    active: self.active == Active::Edges,
                },
            },
            Field {
                key: REVERSE,
                value: FieldValue::Bool(self.data.reverse),
            },
        ]);
        // The gap of a hem says its radius.
        if !hem || self.data.hem == SmHemForm::Radius {
            let own = self.data.radius.is_some();
            let radius = self.data.radius.unwrap_or(self.part_radius);
            rows.push(row(OWN_RADIUS, FieldValue::Bool(own)));
            rows.push(row(RADIUS, FieldValue::Length(radius)));
        }
        if flange {
            let active = self.active == Active::UpTo;
            let up_to = sm_shape::up_to_rows(&self.data.up_to, self.filled[1], active);
            rows.extend(up_to);
        }
        rows.extend(feature::note_row(NOTE, self.note()));
        rows.push(more_heading());
        if hem {
            rows.push(row(
                MEASURED,
                FieldValue::Bool(self.data.flat_length.is_some()),
            ));
            if let Some(length) = self.data.flat_length {
                rows.push(row(FLAT, FieldValue::Length(length)));
            }
        }
        rows.extend(sm_shape::end_rows(&self.data.ends));
        rows.extend(sm_options::limit_rows(&self.data.limits, self.part_relief));
        rows.extend(sm_options::k_rows(&self.data.k_factor, self.decided.k()));
        rows
    }

    /// The radius row is the part's until the wall has a radius of its own.
    fn field_enabled(&self, key: &str) -> bool {
        (key != RADIUS || self.data.radius.is_some())
            && (!matches!(key, LENGTH | LENGTH_TYPE) || self.data.up_to.is_none())
            && sm_options::enabled(&self.data.limits, &self.data.k_factor, key)
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        let decided = self.decided.text(key, lang);
        decided.unwrap_or_else(|| feature::note_text(key, NOTE, self.note(), lang))
    }

    fn sync(&mut self, cx: &mut Cx) {
        if let Some((_, p)) = cx.doc.sheet_parameters() {
            self.decided = sm_options::Decided::of(crate::sheet_metal::flange_k(p, &self.data));
            self.part_radius = p.bend_radius;
            self.part_thickness = p.thickness;
            self.part_relief = [p.relief_l1, p.relief_l2];
            let turn = match self.data.hem {
                SmHemForm::Rolled => self.data.roll(),
                _ => std::f64::consts::PI,
            };
            let k = self.decided.k();
            self.start_flat = turn * (self.data.bend_radius(p) + k * p.thickness);
        }
        let up_to = self.data.up_to.as_ref().and_then(|u| u.face.as_ref());
        self.filled = [
            filled(cx, self.editing, &self.subs()),
            sm_shape::shown(cx, up_to),
        ];
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (LENGTH, FieldValue::Length(v)) => self.data.length = v,
            (LENGTH_TYPE, FieldValue::Choice { selected, .. }) => {
                self.data.length_type = match selected {
                    1 => SmHeightType::OuterMould,
                    2 => SmHeightType::InnerMould,
                    _ => SmHeightType::Straight,
                }
            }
            (ANGLE, FieldValue::Angle(v)) if self.data.shape == SmFlangeShape::Flange => {
                self.data.angle = Some(v)
            }
            (REVERSE, FieldValue::Bool(b)) => self.data.reverse = b,
            (HEM, FieldValue::Choice { selected, .. }) => self.set_form(selected),
            (GAP, FieldValue::Length(v)) => self.data.gap = Some(v),
            (ROLL, FieldValue::Angle(v)) => self.data.roll = Some(v),
            (MEASURED, FieldValue::Bool(on)) => {
                self.data.flat_length =
                    on.then_some(self.data.flat_length.unwrap_or(self.start_flat));
            }
            (FLAT, FieldValue::Length(v)) => self.data.flat_length = Some(v),
            (UP_TO_FACE, FieldValue::Slot { filled, active }) => {
                if let (None, Some(x)) = (filled, &mut self.data.up_to) {
                    x.face = None;
                }
                if active {
                    self.active = Active::UpTo;
                }
            }
            (OWN_RADIUS, FieldValue::Bool(b)) => {
                self.data.radius = b.then_some(self.data.radius.unwrap_or(self.part_radius))
            }
            (RADIUS, FieldValue::Length(v)) if self.data.radius.is_some() => {
                self.data.radius = Some(v)
            }
            (EDGES, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.edges.clear();
                }
                if active {
                    self.active = Active::Edges;
                }
            }
            _ => {
                sm_shape::set_up_to(&mut self.data.up_to, key, &value);
                sm_shape::set_ends(&mut self.data.ends, key, &value);
                self.active = match (key, &value) {
                    (UP_TO, FieldValue::Bool(true)) => Active::UpTo,
                    (UP_TO, _) => Active::Edges,
                    _ => self.active,
                };
                sm_options::set_limits(&mut self.data.limits, self.part_relief, key, value);
                sm_options::set_k(&mut self.data.k_factor, self.decided.k(), key, value);
            }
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

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    /// The boxes are shown as the selection: Cancel takes them back.
    fn holds_pick(&self) -> bool {
        !self.data.edges.is_empty()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            match self.data.shape {
                SmFlangeShape::Flange => "Flange",
                SmFlangeShape::Hem => "Hem",
                SmFlangeShape::TearDrop => "Tear Drop",
            },
            FeatureKind::SmFlange(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
