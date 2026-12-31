// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stamp (docs/design/sheetmetal-stamps.md): shapes pressed out of a wall at
//! the points of a sketch, along its line or over its areas. Sizes are typed or
//! taken from a punch of the shop. The dialog opens with the sketch box empty
//! and waits.

use super::feature;
use super::sm_shown::Shown;
use crate::body::Failure;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, SheetMetalParameters, SmStamp};
use crate::i18n::Lang;
use crate::intern;
use crate::workshop::{Punch, StampForm};
use kangal_cmd_base::shop::SheetShop;
use kangal_kernel::geom::Mesh;

const SKETCH: &str = "f_sm_stamp_sketch";
const FORM: &str = "f_sm_stamp_form";
const FORMS: &[&str] = &[
    "sm_stamp_dimple",
    "sm_stamp_field",
    "sm_stamp_bead",
    "sm_stamp_louvre",
    "sm_stamp_bridge",
    "sm_stamp_tab",
    "sm_stamp_collar",
    "sm_stamp_part_way",
];
const PUNCH: &str = "f_sm_stamp_punch";
const WIDTH: &str = "f_sm_stamp_width";
const DIAMETER: &str = "f_sm_stamp_diameter";
const LENGTH: &str = "f_sm_stamp_length";
const DEPTH: &str = "f_sm_stamp_depth";
const ANGLE: &str = "f_sm_stamp_angle";
const TURN: &str = "f_sm_stamp_turn";
const REVERSE: &str = "f_sm_stamp_reverse";
const FOOT: &str = "f_sm_stamp_foot";
const TOP: &str = "f_sm_stamp_top";
const CORNER: &str = "f_sm_stamp_corner";
const GAP: &str = "f_sm_stamp_gap";
const NOTE: &str = "f_sm_stamp_state";

/// The Stamp Definition dialog; also used to redefine one.
pub struct SmStampCommand {
    editing: Option<FeatureId>,
    data: SmStamp,
    /// Of the part, for the values that follow from the thickness.
    params: SheetMetalParameters,
    /// The punches of the shop, read when the dialog opens.
    shop: Option<SheetShop>,
    shown: Shown<SmStamp>,
}

impl SmStampCommand {
    pub fn new(doc: &crate::doc::Document) -> Self {
        let params = doc.sheet_parameters().map(|(_, p)| p.clone());
        let params = params.unwrap_or_default();
        SmStampCommand {
            editing: None,
            data: SmStamp::new(params.thickness),
            params,
            shop: None,
            shown: Shown::default(),
        }
    }

    pub fn edit(doc: &crate::doc::Document, id: FeatureId, data: &SmStamp) -> Self {
        SmStampCommand {
            editing: Some(id),
            data: data.clone(),
            ..SmStampCommand::new(doc)
        }
    }

    /// Selects the sketch the box holds.
    pub fn show_selection(&self, cx: &mut Cx) {
        cx.selection = self.data.sketch.map(SelItem::Feature).into_iter().collect();
    }

    fn punches(&self) -> Vec<Punch> {
        let shop = self.shop.as_ref();
        shop.map_or_else(Vec::new, |s| s.punches_for(self.data.form))
    }

    fn note(&self) -> Option<&Failure> {
        self.shown.note()
    }

    fn update(&mut self, cx: &Cx) {
        let kind = match self.data.sketch {
            None => Err("err_sm_stamp_no_sketch"),
            Some(_) => Ok(FeatureKind::SmStamp(self.data.clone())),
        };
        self.shown.update(cx, self.editing, &self.data, kind);
    }
}

impl Command for SmStampCommand {
    fn id(&self) -> &'static str {
        "sm_stamp"
    }

    fn prompt(&self) -> &'static str {
        match self.data.form {
            StampForm::Field => "prompt_sm_stamp_field",
            StampForm::Bead => "prompt_sm_stamp_bead",
            StampForm::PartWay => "prompt_sm_stamp_part_way",
            _ => "prompt_sm_stamp_points",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Sketch),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let x = &self.data;
        let form = x.form;
        let row = |key, value| Field { key, value };
        let length = |key, v| row(key, FieldValue::Length(v));
        let mut rows = vec![
            row(
                SKETCH,
                FieldValue::Slot {
                    filled: x.sketch.map(Pick::Feature),
                    active: true,
                },
            ),
            row(
                FORM,
                FieldValue::Choice {
                    options: FORMS,
                    selected: StampForm::ALL.iter().position(|f| *f == form).unwrap_or(0),
                },
            ),
        ];
        let punches = self.punches();
        if !punches.is_empty() {
            let names = punches.iter().map(|p| intern::text(&p.id));
            let own = |p: &Punch| x.punch.as_ref() == Some(&p.id) && x.is_of(p);
            rows.push(row(
                PUNCH,
                FieldValue::Choice {
                    options: intern::list(std::iter::once("sm_stamp_own").chain(names).collect()),
                    selected: punches.iter().position(own).map_or(0, |i| i + 1),
                },
            ));
        }
        let round = form.is_round();
        rows.push(length(if round { DIAMETER } else { WIDTH }, x.width));
        if form.is_long() {
            rows.push(length(LENGTH, x.length));
        }
        if form != StampForm::Tab {
            rows.push(length(DEPTH, x.depth));
        }
        if form.has_angle() {
            rows.push(row(ANGLE, FieldValue::Angle(x.angle)));
        }
        if !round {
            rows.push(row(TURN, FieldValue::Angle(x.turn)));
        }
        rows.push(row(REVERSE, FieldValue::Bool(x.reverse)));
        if form.has_foot() {
            rows.push(more_heading());
            rows.push(length(FOOT, x.foot(&self.params)));
        }
        if form.is_raised() {
            rows.push(length(TOP, x.top(&self.params)));
        }
        if matches!(form, StampForm::Field | StampForm::Louvre) {
            rows.push(length(CORNER, x.corner.unwrap_or(0.0)));
        }
        if form.is_cut() {
            rows.push(length(GAP, x.gap(&self.params)));
        }
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if self.shop.is_none() {
            self.shop = Some(SheetShop::of(&cx.options));
        }
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let punches = self.punches();
        let x = &mut self.data;
        match (key, value) {
            (SKETCH, FieldValue::Slot { filled: None, .. }) => x.sketch = None,
            (FORM, FieldValue::Choice { selected, .. }) => {
                if let Some(form) = StampForm::ALL.get(selected) {
                    x.change_form(*form, self.params.thickness);
                }
            }
            (PUNCH, FieldValue::Choice { selected, .. }) => {
                match selected.checked_sub(1).and_then(|i| punches.get(i)) {
                    Some(p) => x.take(p),
                    None => x.punch = None,
                }
            }
            (WIDTH | DIAMETER, FieldValue::Length(v)) => x.width = v,
            (LENGTH, FieldValue::Length(v)) => x.length = v,
            (DEPTH, FieldValue::Length(v)) => x.depth = v,
            (ANGLE, FieldValue::Angle(v)) => x.angle = v,
            (TURN, FieldValue::Angle(v)) => x.turn = v,
            (REVERSE, FieldValue::Bool(b)) => x.reverse = b,
            (FOOT, FieldValue::Length(v)) => x.foot = Some(v),
            (TOP, FieldValue::Length(v)) => x.top = Some(v),
            (CORNER, FieldValue::Length(v)) => x.corner = (v > 0.0).then_some(v),
            (GAP, FieldValue::Length(v)) => x.gap = Some(v),
            _ => {}
        }
        // A size changed by hand is no longer that of the punch.
        if let Some(id) = &x.punch {
            if punches.iter().any(|p| p.id == *id && !x.is_of(p)) {
                x.punch = None;
            }
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(id) = item {
            if cx.doc.sketch(*id).is_some() {
                self.data.sketch = (self.data.sketch != Some(*id)).then_some(*id);
            }
        }
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.shown.outcome().made().cloned()
    }

    /// The preview is the whole changed body: it is drawn instead of it.
    fn preview_replaces(&self, cx: &Cx) -> Option<FeatureId> {
        super::dress_up_command::body(cx, self.editing)
    }

    fn preview_solid(&self) -> Option<&kangal_kernel::brep::Solid> {
        self.shown.solid()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    fn holds_pick(&self) -> bool {
        self.data.sketch.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.shown.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            self.data.base_name(),
            FeatureKind::SmStamp(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
