// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheet from Solid (docs/design/sheetmetal-from-solid.md): the solid of the
//! body read as walls and bends, its sharp edges bent or cut open.

use super::dress_up_command::body;
use super::feature;
use super::sm_shown::Shown;
use super::sm_wall_on_edge::{filled, input_sub, toggle};
use crate::body::Failure;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{Document, FeatureId, FeatureKind, SheetMetalParameters, SmFromSolid};
use crate::i18n::Lang;
use crate::naming::SubName;
use kangal_kernel::geom::Mesh;
use kangal_kernel::sheet::SolidLinks;

const BASE: &str = "f_sm_solid_base";
const OPEN: &str = "f_sm_solid_open";
const RADIUS: &str = "f_sm_solid_radius";
const GAP: &str = "f_sm_solid_gap";
const ROUND: &str = "f_sm_solid_round";
const BENT: &str = "f_sm_solid_bent";
const OPENED: &str = "f_sm_solid_opened";
const NOTE: &str = "f_sm_solid_state";

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Base,
    Open,
}

/// The Sheet from Solid dialog; also used to redefine one.
pub struct SmFromSolidCommand {
    editing: Option<FeatureId>,
    data: SmFromSolid,
    params: SheetMetalParameters,
    active: Active,
    /// What the boxes show, as of the last update.
    filled: [Option<Pick>; 2],
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
    shown: Shown<SmFromSolid>,
    /// The edges between the walls, and the data they were found for.
    links: Option<(SmFromSolid, Option<SolidLinks>)>,
}

impl SmFromSolidCommand {
    pub fn new(doc: &Document) -> Self {
        let params = doc.sheet_parameters().map(|(_, p)| p.clone());
        SmFromSolidCommand {
            editing: None,
            data: SmFromSolid::default(),
            params: params.unwrap_or_default(),
            active: Active::Open,
            filled: [None; 2],
            refused: None,
            shown: Shown::default(),
            links: None,
        }
    }

    pub fn edit(doc: &Document, id: FeatureId, data: &SmFromSolid) -> Self {
        SmFromSolidCommand {
            editing: Some(id),
            data: data.clone(),
            ..SmFromSolidCommand::new(doc)
        }
    }

    fn base(&self) -> Vec<SubName> {
        self.data.base.iter().cloned().map(SubName::Face).collect()
    }

    fn open(&self) -> Vec<SubName> {
        self.data.open.iter().cloned().map(SubName::Edge).collect()
    }

    /// Selects the face and the edges of the boxes, as far as they exist in
    /// the displayed solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        let mut items = Vec::new();
        if let Some(shape) = body(cx, self.editing).and_then(|b| cx.build.shape(b)) {
            for name in self.base().into_iter().chain(self.open()) {
                if shape.resolve(&name).is_ok() {
                    items.push(SelItem::Sub {
                        feature: shape.owner(&name),
                        name,
                    });
                }
            }
        }
        cx.selection = items;
    }

    fn note(&self) -> Option<&Failure> {
        self.refused.as_ref().or(self.shown.note())
    }

    fn links(&self) -> Option<&SolidLinks> {
        self.links.as_ref()?.1.as_ref()
    }

    fn update(&mut self, cx: &Cx) {
        let kind = match cx.build.input(&cx.doc, self.editing) {
            None => Err("err_sm_solid_none"),
            Some(_) => Ok(FeatureKind::SmFromSolid(self.data.clone())),
        };
        self.shown.update(cx, self.editing, &self.data, kind);
        let known = self.links.as_ref().is_some_and(|l| l.0 == self.data);
        if !known && !kangal_kernel::interrupt::stopped() {
            let found =
                crate::sheet_metal::solid_links(&cx.doc, &cx.build, self.editing, &self.data);
            self.links = Some((self.data.clone(), found.ok()));
        }
    }
}

impl Command for SmFromSolidCommand {
    fn id(&self) -> &'static str {
        "sm_from_solid"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Base => "prompt_sm_from_solid_base",
            Active::Open => "prompt_sm_from_solid_open",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Base => SelFilter::Face,
                Active::Open => SelFilter::Edge,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let x = &self.data;
        let row = |key, value| Field { key, value };
        let slot = |key, which: Active| {
            let value = FieldValue::Slot {
                filled: self.filled[which as usize],
                active: self.active == which,
            };
            row(key, value)
        };
        let mut rows = vec![
            slot(BASE, Active::Base),
            slot(OPEN, Active::Open),
            row(RADIUS, FieldValue::Length(x.radius(&self.params))),
            row(GAP, FieldValue::Length(x.gap(&self.params))),
        ];
        if let Some(links) = self.links() {
            rows.push(row(ROUND, FieldValue::Count(links.round)));
            rows.push(row(BENT, FieldValue::Count(links.bent.len())));
            rows.push(row(OPENED, FieldValue::Count(links.open.len())));
        }
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.filled = [
            filled(cx, self.editing, &self.base()),
            filled(cx, self.editing, &self.open()),
        ];
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        let x = &mut self.data;
        match (key, value) {
            // A click on the active box empties it.
            (BASE, FieldValue::Slot { filled, .. }) => {
                if filled.is_none() && self.active == Active::Base {
                    x.base = None;
                }
                self.active = Active::Base;
            }
            (OPEN, FieldValue::Slot { filled, .. }) => {
                if filled.is_none() && self.active == Active::Open {
                    x.open.clear();
                }
                self.active = Active::Open;
            }
            (RADIUS, FieldValue::Length(v)) => x.radius = Some(v),
            (GAP, FieldValue::Length(v)) => x.gap = Some(v),
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        match input_sub(self.editing, cx, item) {
            Ok(Some(SubName::Face(face))) if self.active == Active::Base => {
                let again = self.data.base.as_ref() == Some(&face);
                self.data.base = (!again).then_some(face);
                self.active = Active::Open;
            }
            Ok(Some(SubName::Edge(edge))) if self.active == Active::Open => {
                toggle(&mut self.data.open, edge);
            }
            Ok(_) => {}
            Err(why) => self.refused = Some(why),
        }
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.shown.outcome().made().cloned()
    }

    /// The preview is the whole changed body: it is drawn instead of it.
    fn preview_replaces(&self, cx: &Cx) -> Option<FeatureId> {
        body(cx, self.editing)
    }

    fn preview_solid(&self) -> Option<&kangal_kernel::brep::Solid> {
        self.shown.solid()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    /// The boxes are shown as the selection: Cancel takes it back.
    fn holds_pick(&self) -> bool {
        self.data.base.is_some() || !self.data.open.is_empty()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.shown.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            "Sheet from Solid",
            FeatureKind::SmFromSolid(self.data.clone()),
        );
        Ok(Flow::Finish)
    }
}
