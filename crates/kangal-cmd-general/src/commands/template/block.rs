// SPDX-License-Identifier: AGPL-3.0-or-later
//! Block: a group as one row of the tree, with a window of only the values
//! and elements its template asks for
//! (docs/design/feature-templates.md, section 7).

use super::held::selected_group;
use super::row;
use crate::body::Failure;
use crate::build::build_cached;
use crate::command::{
    Cell, Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem, Sheet,
    SheetRow,
};
use crate::commands::feature::{self, Outcome};
use crate::doc::{Document, FeatureId, Reference};
use crate::i18n::{tr, Lang};
use crate::template::BlockValue;
use crate::transformation::{pick_of, reference_of};
use crate::units::NumberFormat;
use crate::update::UpdateCache;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

const CLOSED: &str = "f_blk_closed";
const VALUES: &str = "f_blk_values";
const INPUTS: &str = "f_blk_inputs";
const ELEMENT: &str = "f_blk_element";
const FAILS: &str = "f_blk_fails";
const NOTE: &str = "f_blk_state";

/// An element the block stands on.
struct Stands {
    /// The place in the group, and the input there.
    at: (usize, usize),
    name: String,
    old: Reference,
    now: Reference,
    shown: Option<Pick>,
}

struct Trial {
    document: Document,
    mesh: Option<Mesh>,
    body: Option<FeatureId>,
    fails: Vec<String>,
}

#[derive(Default)]
pub struct Block {
    group: Option<u32>,
    closed: bool,
    values: Vec<BlockValue>,
    found: Vec<BlockValue>,
    stands: Vec<Stands>,
    active: usize,
    outcome: Option<Outcome<Trial>>,
    made_from: Option<(Vec<f64>, Vec<Reference>, u64)>,
    cache: UpdateCache,
    refused: Option<&'static str>,
    units: NumberFormat,
    lang: Lang,
}

impl Block {
    fn changed(&self) -> bool {
        self.values != self.found || self.stands.iter().any(|s| s.old != s.now)
    }

    /// The document with the values and elements as they are in the window.
    fn written(&self, cx: &Cx) -> Result<Document, Failure> {
        let mut doc = cx.doc.without_history();
        let Some(group) = self.group else {
            return Err("err_block_none".into());
        };
        for (at, place) in self.places() {
            doc.block_stands_on(group, at, &place)?;
        }
        for (value, old) in self.values.iter().zip(&self.found) {
            if value.now != old.now {
                doc.set_param_value(&value.param, value.now)
                    .map_err(|_| Failure::from("err_template_value"))?;
            }
        }
        Ok(doc)
    }

    /// The elements changed, by place: the input's number and the new one.
    fn places(&self) -> Vec<(usize, Vec<(usize, Reference)>)> {
        let mut out: Vec<(usize, Vec<(usize, Reference)>)> = Vec::new();
        for s in self.stands.iter().filter(|s| s.old != s.now) {
            let change = (s.at.1, s.now.clone());
            match out.iter_mut().find(|(at, _)| *at == s.at.0) {
                Some((_, changes)) => changes.push(change),
                None => out.push((s.at.0, vec![change])),
            }
        }
        out
    }

    fn compute(&mut self, cx: &Cx) -> Outcome<Trial> {
        let document = match self.written(cx) {
            Ok(document) => document,
            Err(why) => return Outcome::Failed(why),
        };
        let build = build_cached(&document, &mut self.cache);
        let members = self.group.map(|g| document.group_members(g));
        let members = members.unwrap_or_default();
        let told = |&id: &FeatureId| {
            let why = build.failure(id).filter(|f| !f.is_warning())?;
            Some(format!(
                "{}: {}",
                document.feature(id)?.name,
                why.text(self.lang)
            ))
        };
        let fails = members.iter().filter_map(told).collect();
        let body = members.first().and_then(|&f| document.container_of(f));
        let shape = body.and_then(|b| build.shape(b));
        let mesh = shape.map(|s| preview_mesh(&s.solid));
        Outcome::Made(Trial {
            document,
            mesh,
            body,
            fails,
        })
    }

    fn trial(&self) -> Option<&Trial> {
        self.outcome.as_ref()?.made()
    }

    fn failure(&self) -> Option<&Failure> {
        self.outcome.as_ref()?.failure()
    }
}

impl Command for Block {
    fn id(&self) -> &'static str {
        "template_block"
    }

    fn prompt(&self) -> &'static str {
        "prompt_template_block"
    }

    fn request(&self) -> Request {
        super::dialog(SelFilter::Wireframe)
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let group = selected_group(cx).ok_or("err_block_none")?;
        let organisation = &cx.doc.state.organisation;
        let kept = organisation.group(group).ok_or("err_block_none")?;
        self.group = Some(group);
        self.closed = kept.closed;
        self.values = cx.doc.block_values(group);
        self.found.clone_from(&self.values);
        let many = kept.origins.len() > 1;
        for (at, origin) in kept.origins.iter().enumerate() {
            for (n, input) in origin.inputs.iter().enumerate() {
                let name = match many {
                    true => format!("{}: {}", at + 1, input.name),
                    false => input.name.clone(),
                };
                self.stands.push(Stands {
                    at: (at, n),
                    name,
                    old: input.element.clone(),
                    now: input.element.clone(),
                    shown: None,
                });
            }
        }
        // The features selected are no pick for an element.
        cx.selection.clear();
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        let stands = self.stands.iter().map(|s| &s.now);
        stands.filter_map(crate::transformation::item_of).collect()
    }

    fn holds_pick(&self) -> bool {
        true
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        let ready = self.outcome.as_ref().map(|o| o.ready().map(|_| ()));
        Some(ready.unwrap_or(Ok(())))
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![row(CLOSED, FieldValue::Bool(self.closed))];
        if !self.values.is_empty() {
            let table = FieldValue::Table {
                rows: self.values.len(),
                selected: None,
            };
            rows.push(row(VALUES, table));
        }
        if let Some(stands) = self.stands.get(self.active) {
            let list = FieldValue::List {
                rows: self.stands.len(),
                selected: Some(self.active),
            };
            rows.push(row(INPUTS, list));
            let slot = FieldValue::Slot {
                filled: stands.shown,
                active: true,
            };
            rows.push(row(ELEMENT, slot));
        }
        let fails = self.trial().map_or(0, |t| t.fails.len());
        if fails > 0 {
            let list = FieldValue::List {
                rows: fails,
                selected: None,
            };
            rows.push(row(FAILS, list));
        }
        if self.refused.is_some() {
            rows.push(row(NOTE, FieldValue::Text));
        } else {
            rows.extend(feature::note_row(NOTE, self.failure()));
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match self.refused {
            Some(why) if key == NOTE => tr(lang, why).to_owned(),
            _ => feature::note_text(key, NOTE, self.failure(), lang),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            INPUTS => (self.stands.iter())
                .map(|s| ListRow::plain(s.name.clone()))
                .collect(),
            FAILS => {
                let fails = self.trial().map_or(&[][..], |t| &t.fails);
                fails.iter().cloned().map(ListRow::plain).collect()
            }
            _ => Vec::new(),
        }
    }

    fn sheet(&self, key: &str) -> Sheet {
        if key != VALUES {
            return Sheet::default();
        }
        let line = |v: &BlockValue| {
            SheetRow::of(vec![
                Cell::text(v.name.clone()),
                Cell::typed(self.units.param_text(v.kind, v.now), true),
            ])
        };
        let heads = ["tpl_col_name", "tpl_col_value"];
        Sheet {
            columns: heads.map(|h| tr(self.lang, h).to_owned()).into(),
            rows: self.values.iter().map(line).collect(),
        }
    }

    fn set_cell(
        &mut self,
        cx: &mut Cx,
        _key: &str,
        (line, _): (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        if let Some(value) = self.values.get_mut(line) {
            let read = self.units.parse_over(value.kind, text, value.now);
            let read = read.map_err(|_| "fx_err_value")?;
            let taken = cx.doc.check_param_value(&value.param, read);
            value.now = taken.map_err(|_| "err_template_value")?;
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (CLOSED, FieldValue::Bool(on)) => self.closed = on,
            (
                INPUTS,
                FieldValue::List {
                    selected: Some(i), ..
                },
            ) if i < self.stands.len() => self.active = i,
            // Emptied: as it was.
            (ELEMENT, FieldValue::Slot { filled: None, .. }) => {
                if let Some(s) = self.stands.get_mut(self.active) {
                    s.now = s.old.clone();
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let (Some(stands), Some(element)) = (self.stands.get_mut(self.active), reference_of(item))
        else {
            return Flow::Continue;
        };
        let own = |f: &FeatureId| {
            let group = self.group.and_then(|g| cx.doc.state.organisation.group(g));
            group.is_some_and(|g| (g.origins.iter()).any(|o| o.features.iter().any(|m| m.id == *f)))
        };
        // It cannot stand on itself.
        if element.features().iter().any(own) {
            self.refused = Some("err_template_misfit");
        } else {
            self.refused = None;
            stands.now = element;
        }
        Flow::Continue
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.units = cx.options.number_format();
        for s in &mut self.stands {
            s.shown = Some(pick_of(cx, &s.now));
        }
        let numbers = self.values.iter().map(|v| v.now).collect();
        let elements = self.stands.iter().map(|s| s.now.clone()).collect();
        let from = Some((numbers, elements, cx.doc.steps_taken()));
        if from != self.made_from {
            self.outcome = self.changed().then(|| self.compute(cx));
            self.made_from = from;
        }
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.trial()?.mesh.clone()
    }

    fn preview_replaces(&self, _cx: &Cx) -> Option<FeatureId> {
        let trial = self.trial()?;
        trial.mesh.as_ref().and(trial.body)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let group = self.group.ok_or("err_block_none")?;
        let state = match &self.outcome {
            Some(outcome) => Some(outcome.ready()?.document.state.clone()),
            None => None,
        };
        let kept = cx.doc.state.organisation.group(group);
        if state.is_none() && kept.is_some_and(|g| g.closed == self.closed) {
            return Ok(Flow::Finish);
        }
        cx.doc.checkpoint();
        if let Some(state) = state {
            cx.doc.state = state;
        }
        cx.doc.state.organisation.close_group(group, self.closed);
        Ok(Flow::Finish)
    }
}
