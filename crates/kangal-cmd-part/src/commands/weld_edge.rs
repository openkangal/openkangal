// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weld Edge (Part Design): the narrow side of a plate bevelled for a butt
//! weld, from one side or from both, with a blunt land left
//! (docs/design/welds.md, "The prepared edge"). It makes a chamfer with its
//! sizes worked out from the thickness of the plate; what comes after knows it
//! as one.

use super::dress_up_command::{body, not_in_consumed_body, on_own_body};
use super::feature::{self, Outcome};
use super::remove_face::filled;
use crate::body::{Body, Failure};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::{tr, Lang};
use crate::naming::SubName;
use crate::units::{NumberFormat, Quantity as Q};
use crate::weld_edge::{worked, Asked, Bevel};
use kangal_kernel::geom::Mesh;
use kangal_kernel::measure::solid_properties;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const FACE: &str = "f_weld_edge_face";
const SIDES: &str = "f_weld_edge_sides";
const SIDED: &[&str] = &["weld_edge_one", "weld_edge_both"];
const OTHER: &str = "f_weld_edge_other";
const ANGLE: &str = "f_weld_edge_angle";
const LAND: &str = "f_weld_edge_land";
const SAID: &str = "f_weld_edge_said";
/// What is made of it.
struct Made {
    bevel: Bevel,
    mesh: Mesh,
    /// mm3.
    off: f64,
}

struct Computed {
    asked: Asked,
    input: Option<Arc<Body>>,
    outcome: Outcome<Made>,
}

pub struct WeldEdge {
    asked: Asked,
    computed: Option<Computed>,
    shown: Option<Pick>,
    refused: Option<Failure>,
    reading: NumberFormat,
}

impl Default for WeldEdge {
    fn default() -> Self {
        WeldEdge {
            asked: Asked {
                face: None,
                both: false,
                other: false,
                angle: 30f64.to_radians(),
                land: 1.0,
            },
            computed: None,
            shown: None,
            refused: None,
            reading: NumberFormat::default(),
        }
    }
}

impl WeldEdge {
    fn outcome(&self) -> &Outcome<Made> {
        const NONE: &Outcome<Made> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn failure(&self) -> Option<&Failure> {
        self.refused.as_ref().or(self.outcome().failure())
    }

    fn update(&mut self, cx: &Cx) {
        self.reading = cx.options.reading_format();
        self.shown = filled(cx, None, self.asked.face.as_slice());
        let input = cx.build.input(&cx.doc, None);
        let same = self.computed.as_ref().is_some_and(|c| {
            c.asked == self.asked
                && match (&c.input, &input) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                }
        });
        if same || kangal_kernel::interrupt::stopped() {
            return;
        }
        let outcome = match (&input, self.asked.face) {
            (_, None) => Outcome::Missing("err_weld_edge_none"),
            (None, _) => Outcome::Missing("err_chamfer_no_body"),
            (Some(body), _) => Outcome::of(self.make(cx, body)),
        };
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            asked: self.asked,
            input,
            outcome,
        });
    }

    fn make(&self, cx: &Cx, body: &Body) -> Result<Made, Failure> {
        let bevel = worked(body, &self.asked)?;
        let id = FeatureId(0);
        let made = crate::dress_up::chamfer(&cx.doc, &cx.build, &bevel.chamfer, id, Some(body))?;
        let volume = |s| solid_properties(s).map_or(0.0, |p| p.volume);
        Ok(Made {
            bevel,
            off: volume(&body.solid) - volume(&made.solid),
            mesh: preview_mesh(&made.solid),
        })
    }

    fn take(&mut self, cx: &Cx, item: &SelItem) -> Result<(), Failure> {
        let SelItem::Sub {
            name: name @ SubName::Face(face),
            feature,
        } = item
        else {
            return Ok(());
        };
        if !on_own_body(cx, None, *feature) {
            return Err("err_other_body".into());
        }
        if let Some(failure) = not_in_consumed_body(cx, None, name) {
            return Err(failure);
        }
        self.asked.face = Some(*face);
        Ok(())
    }
}

impl Command for WeldEdge {
    fn id(&self) -> &'static str {
        "weld_edge"
    }

    fn prompt(&self) -> &'static str {
        "prompt_weld_edge"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Face),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut out = vec![
            row(
                FACE,
                FieldValue::Slot {
                    filled: self.shown,
                    active: true,
                },
            ),
            row(
                SIDES,
                FieldValue::Choice {
                    options: SIDED,
                    selected: usize::from(self.asked.both),
                },
            ),
        ];
        if !self.asked.both {
            out.push(row(OTHER, FieldValue::Bool(self.asked.other)));
        }
        out.push(row(ANGLE, FieldValue::Angle(self.asked.angle)));
        out.push(row(LAND, FieldValue::Length(self.asked.land)));
        if self.failure().is_some() || self.outcome().made().is_some() {
            out.push(row(SAID, FieldValue::Text));
        }
        out
    }

    /// The numbers are worked into those of the chamfer: these can be driven.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key != SAID {
            return String::new();
        }
        if let Some(why) = self.failure() {
            return why.text(lang);
        }
        let Some(made) = self.outcome().made() else {
            return String::new();
        };
        let values = [
            self.reading.result(Q::Length, made.bevel.thick),
            self.reading.result(Q::Length, made.bevel.deep),
            self.reading.result(Q::Length, made.bevel.chamfer.length2),
            self.reading.result(Q::Volume, made.off),
        ];
        let said = tr(lang, "weld_edge_said").to_owned();
        values.iter().fold(said, |t, v| t.replacen("{}", v, 1))
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (FACE, FieldValue::Slot { filled: None, .. }) => self.asked.face = None,
            (SIDES, FieldValue::Choice { selected, .. }) => self.asked.both = selected == 1,
            (OTHER, FieldValue::Bool(on)) => self.asked.other = on,
            (ANGLE, FieldValue::Angle(v)) => self.asked.angle = v,
            (LAND, FieldValue::Length(v)) => self.asked.land = v,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.take(cx, item).err();
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome().made().map(|m| m.mesh.clone())
    }

    /// The preview is the whole changed body: it is drawn instead of it.
    fn preview_replaces(&self, cx: &Cx) -> Option<FeatureId> {
        body(cx, None)
    }

    fn needs_body(&self) -> bool {
        true
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        let made = self.outcome().ready()?;
        let kind = FeatureKind::Chamfer(made.bevel.chamfer.clone());
        feature::commit(cx, None, "WeldEdge", kind);
        Ok(Flow::Finish)
    }
}
