// SPDX-License-Identifier: AGPL-3.0-or-later
//! Insert Template: a list of the templates at hand, a box for each element
//! they stand on, their values, and the result before OK. A pick that does
//! not fit an input is refused at the click.

use super::points::AllPoints;
use super::{dialog, remember, row};
use crate::body::Failure;
use crate::build::build_cached;
use crate::command::{
    Cell, Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Pick, Picture, Request,
    SelFilter, SelItem, Sheet, SheetRow,
};
use crate::commands::feature::{self, Outcome};
use crate::doc::{Document, FeatureId, Reference};
use crate::i18n::{tr, Lang};
use crate::template::{shelf, Input, TemplateSource, Value};
use crate::transformation::{pick_of, reference_of};
use crate::units::NumberFormat;
use crate::update::UpdateCache;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const FIND: &str = "f_tpl_find";
const LIST: &str = "f_tpl_list";
const FILE: &str = "f_tpl_open_file";
const INPUTS: &str = "f_tpl_places";
const ELEMENT: &str = "f_tpl_element";
const VALUES: &str = "f_tpl_values";
const ALL: &str = "f_tpl_all_points";
const POINTS: &str = "f_tpl_points";
const ONCE: &str = "f_tpl_points_once";
const AGAIN: &str = "f_tpl_again";
const FAILS: &str = "f_tpl_fails";
const NOTE: &str = "f_tpl_state";

/// The part with the features in it.
struct Trial {
    mesh: Option<Mesh>,
    body: FeatureId,
    /// The features that cannot be made there, with why.
    fails: Vec<(Failure, String)>,
    /// The points beside the picked face, by name.
    beside: Vec<String>,
}

pub struct InsertTemplate {
    sources: Vec<TemplateSource>,
    /// What is typed to find one, and the places of those that fit.
    typed: String,
    listed: Vec<usize>,
    pictures: Vec<Arc<Picture>>,
    chosen: usize,
    inputs: Vec<Input>,
    /// What stands for each input.
    picked: Vec<Option<Reference>>,
    shown: Vec<Option<Pick>>,
    /// The input the next pick is for.
    active: usize,
    values: Vec<Value>,
    /// The points of the sketch whose point is picked.
    points: Option<AllPoints>,
    /// Insert at all of them.
    all: bool,
    /// Insert the template again after OK.
    again: bool,
    outcome: Outcome<Trial>,
    /// What `outcome` was made from.
    made_from: Option<(usize, Vec<Vec<Reference>>, Vec<f64>, u64)>,
    cache: UpdateCache,
    refused: Option<&'static str>,
    units: NumberFormat,
    lang: Lang,
}

impl InsertTemplate {
    pub fn new(cx: &Cx) -> Self {
        let mut made = InsertTemplate {
            sources: TemplateSource::all_of(&cx.doc),
            typed: String::new(),
            listed: Vec::new(),
            pictures: Vec::new(),
            chosen: 0,
            inputs: Vec::new(),
            picked: Vec::new(),
            shown: Vec::new(),
            active: 0,
            values: Vec::new(),
            points: None,
            all: false,
            again: false,
            outcome: Outcome::Missing("err_template_none"),
            made_from: None,
            cache: UpdateCache::default(),
            refused: None,
            units: NumberFormat::default(),
            lang: Lang::En,
        };
        made.offer(cx);
        made.choose(&cx.doc, 0);
        made
    }

    /// Lists the templates kept for all parts: saved in another one, read
    /// from a file or found in the folder of own parts.
    fn offer(&mut self, cx: &Cx) {
        for kept in &cx.memory.templates {
            if !self.sources.contains(kept) {
                self.sources.push(kept.clone());
            }
        }
        if self.pictures.len() != self.sources.len() {
            self.pictures = super::pictures::of(self.sources.iter());
        }
        self.listed = shelf::find(&self.sources, &self.typed);
    }

    fn choose(&mut self, doc: &Document, at: usize) {
        let Some(source) = self.sources.get(at) else {
            return;
        };
        self.chosen = at;
        self.inputs = source.inputs();
        self.values = source.values();
        let inputs = self.inputs.iter();
        self.picked = inputs.map(|i| i.standing(&source.document, doc)).collect();
        self.active = self.next_empty().unwrap_or(0);
        self.made_from = None;
    }

    fn next_empty(&self) -> Option<usize> {
        self.picked.iter().position(Option::is_none)
    }

    fn numbers(&self) -> Vec<f64> {
        self.values.iter().map(|v| v.now).collect()
    }

    fn all_picked(&self) -> Option<Vec<Reference>> {
        self.picked.iter().cloned().collect()
    }

    /// The points to insert at, when it is to be at all.
    fn every_point(&self) -> Option<&AllPoints> {
        self.points.as_ref().filter(|_| self.all)
    }

    /// What is picked for each place the template goes to.
    fn places(&self) -> Option<Vec<Vec<Reference>>> {
        let picked = self.all_picked()?;
        Some(match self.every_point() {
            Some(points) => points.places(&picked),
            None => vec![picked],
        })
    }

    /// `Point.4`, the point of place `at`.
    fn point_name(&self, at: usize) -> Option<String> {
        let number = self.every_point()?.number(at);
        Some(format!("{}.{number}", tr(self.lang, "name_point")))
    }

    /// Can `item` stand for one of the inputs?
    fn fits(&self, doc: &Document, item: &SelItem) -> bool {
        let (Some(source), Some(element)) = (self.sources.get(self.chosen), reference_of(item))
        else {
            return false;
        };
        let mut inputs = self.inputs.iter();
        inputs.any(|i| i.takes(&source.document, doc, &element))
    }

    /// Where the features go: the container in work.
    fn place(cx: &Cx) -> Result<FeatureId, &'static str> {
        cx.doc.in_work_container().ok_or("err_template_empty")
    }

    fn compute(&mut self, cx: &Cx) -> Outcome<Trial> {
        let Some(source) = self.sources.get(self.chosen) else {
            return Outcome::Missing("err_template_none");
        };
        let (Some(places), Some(picked)) = (self.places(), self.all_picked()) else {
            return Outcome::Missing("err_template_input");
        };
        let mut trial = cx.doc.without_history();
        let made = Self::place(cx).map_err(Failure::from).and_then(|body| {
            let made = trial.insert_template_at(source, &places, &self.numbers(), body)?;
            Ok((body, made))
        });
        let (body, made) = match made {
            Ok(made) => made,
            Err(why) => return Outcome::Failed(why),
        };
        let build = build_cached(&trial, &mut self.cache);
        let made = made.into_iter().enumerate();
        let made = made.flat_map(|(at, ids)| ids.into_iter().map(move |id| (at, id)));
        let fails = made.filter_map(|(at, id)| {
            let why = build.failure(id).filter(|f| !f.is_warning())?;
            let name = trial.feature(id)?.name.clone();
            let name = match self.point_name(at) {
                Some(point) => format!("{point}, {name}"),
                None => name,
            };
            Some((why, name))
        });
        let fails: Vec<(Failure, String)> = fails.collect();
        let beside = (self.every_point()).map_or(Vec::new(), |p| p.beside(cx, &picked));
        let beside = beside.into_iter().filter_map(|at| self.point_name(at));
        let beside: Vec<String> = beside.collect();
        Outcome::Made(Trial {
            fails,
            beside,
            mesh: build.shape(body).map(|s| preview_mesh(&s.solid)),
            body,
        })
    }
}

impl Command for InsertTemplate {
    fn id(&self) -> &'static str {
        "template_insert"
    }

    fn prompt(&self) -> &'static str {
        match (self.sources.is_empty(), self.next_empty()) {
            (true, _) => "prompt_template_file",
            (_, Some(_)) => "prompt_template_pick",
            _ => "prompt_template_ok",
        }
    }

    /// Of the selection only what fits an input is offered to the box: what
    /// was selected for something else is no wrong pick.
    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.read_own_parts();
        let doc = &cx.doc;
        cx.selection.retain(|item| self.fits(doc, item));
        Ok(Flow::Continue)
    }

    fn request(&self) -> Request {
        dialog(SelFilter::Wireframe)
    }

    fn held(&self) -> Vec<SelItem> {
        let picked = self.picked.iter().flatten();
        picked.filter_map(crate::transformation::item_of).collect()
    }

    fn holds_pick(&self) -> bool {
        true
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.outcome.ready().map(|_| ()))
    }

    fn fields(&self) -> Vec<Field> {
        let list = |rows, selected| FieldValue::List { rows, selected };
        let mut rows = Vec::new();
        if !self.sources.is_empty() {
            rows.push(row(FIND, FieldValue::Edit));
            let chosen = self.listed.iter().position(|&i| i == self.chosen);
            rows.push(row(LIST, list(self.listed.len(), chosen)));
        }
        rows.push(row(FILE, FieldValue::Button { enabled: true }));
        if !self.inputs.is_empty() {
            rows.push(row(INPUTS, list(self.inputs.len(), Some(self.active))));
            let filled = self.shown.get(self.active).copied().flatten();
            rows.push(row(
                ELEMENT,
                FieldValue::Slot {
                    filled,
                    active: true,
                },
            ));
        }
        if !self.values.is_empty() {
            rows.push(row(
                VALUES,
                FieldValue::Table {
                    rows: self.values.len(),
                    selected: None,
                },
            ));
        }
        if let Some(points) = &self.points {
            rows.push(row(ALL, FieldValue::Bool(self.all)));
            if self.all {
                rows.push(row(POINTS, FieldValue::Count(points.count())));
                rows.push(row(ONCE, FieldValue::Info("tpl_points_once")));
            }
        }
        rows.push(row(AGAIN, FieldValue::Bool(self.again)));
        let fails = self
            .outcome
            .made()
            .map_or(0, |t| t.fails.len() + t.beside.len());
        if fails > 0 {
            rows.push(row(FAILS, list(fails, None)));
        }
        if self.refused.is_some() {
            rows.push(row(NOTE, FieldValue::Text));
        } else {
            rows.extend(feature::note_row(NOTE, self.outcome.failure()));
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match self.refused {
            _ if key == FIND => self.typed.clone(),
            Some(why) if key == NOTE => tr(lang, why).to_owned(),
            _ => feature::note_text(key, NOTE, self.outcome.failure(), lang),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            LIST => {
                let text = |s: &TemplateSource| match s.template.comment.as_str() {
                    "" => s.template.name.clone(),
                    comment => format!("{}: {comment}", s.template.name),
                };
                (self.listed.iter())
                    .map(|&i| ListRow::plain(text(&self.sources[i])))
                    .collect()
            }
            INPUTS => {
                let filled = self.picked.iter().map(Option::is_some);
                let mark = |(input, done): (&Input, bool)| {
                    ListRow::plain(if done {
                        input.name.clone()
                    } else {
                        format!("{} ...", input.name)
                    })
                };
                self.inputs.iter().zip(filled).map(mark).collect()
            }
            FAILS => {
                let Some(trial) = self.outcome.made() else {
                    return Vec::new();
                };
                let text = |(why, name): &(Failure, String)| {
                    ListRow::plain(format!("{name}: {}", why.text(self.lang)))
                };
                let off = |name: &String| {
                    let why = tr(self.lang, "tpl_point_beside");
                    ListRow::plain(format!("{name}: {why}"))
                };
                (trial.beside.iter().map(off))
                    .chain(trial.fails.iter().map(text))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    fn pictures(&self, key: &str) -> Vec<Arc<Picture>> {
        let of = |&i: &usize| self.pictures.get(i).cloned().unwrap_or_default();
        match key {
            LIST => self.listed.iter().map(of).collect(),
            _ => Vec::new(),
        }
    }

    fn sheet(&self, key: &str) -> Sheet {
        if key != VALUES {
            return Sheet::default();
        }
        let heads = ["tpl_col_name", "tpl_col_value"];
        let line = |v: &Value| {
            SheetRow::of(vec![
                Cell::text(v.name.clone()),
                Cell::typed(self.units.param_text(v.kind, v.now), true),
            ])
        };
        Sheet {
            columns: heads.map(|h| tr(self.lang, h).to_owned()).into(),
            rows: self.values.iter().map(line).collect(),
        }
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        _key: &str,
        (line, _): (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        if let Some(value) = self.values.get_mut(line) {
            let read = self.units.parse_over(value.kind, text, value.now);
            value.now = read.map_err(|_| "fx_err_value")?;
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            // The document is needed to choose: `sync` does it.
            (
                LIST,
                FieldValue::List {
                    selected: Some(i), ..
                },
            ) if i < self.listed.len() => {
                let i = self.listed[i];
                if i != self.chosen {
                    self.chosen = i;
                    self.inputs.clear();
                    self.picked.clear();
                }
            }
            (
                INPUTS,
                FieldValue::List {
                    selected: Some(i), ..
                },
            ) if i < self.inputs.len() => {
                self.active = i;
            }
            (ELEMENT, FieldValue::Slot { filled: None, .. }) => {
                if let Some(held) = self.picked.get_mut(self.active) {
                    *held = None;
                }
            }
            (ALL, FieldValue::Bool(on)) => self.all = on,
            (AGAIN, FieldValue::Bool(on)) => self.again = on,
            _ => {}
        }
        self.refused = None;
    }

    /// The text of a template's file ([`FILE`] asked for it).
    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == FIND {
            text.trim().clone_into(&mut self.typed);
        }
        if key != FILE {
            return Ok(());
        }
        let found = TemplateSource::all_of(&Document::from_json(text)?);
        if found.is_empty() {
            return Err("err_template_file");
        }
        self.sources.retain(|s| !found.contains(s));
        self.pictures.clear();
        // The one just opened is to be seen.
        self.typed.clear();
        let first = self.sources.len();
        for source in found {
            self.sources.push(source.clone());
            remember(cx, source);
        }
        self.choose(&cx.doc, first);
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == FILE {
            cx.file_request = Some(FileRequest::Text {
                field: FILE,
                extensions: &[crate::format::EXTENSION],
            });
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let (Some(source), Some(input), Some(element)) = (
            self.sources.get(self.chosen),
            self.inputs.get(self.active),
            reference_of(item),
        ) else {
            return Flow::Continue;
        };
        if input.takes(&source.document, &cx.doc, &element) {
            self.picked[self.active] = Some(element);
            self.active = self.next_empty().unwrap_or(self.active);
            self.refused = None;
        } else {
            self.refused = Some("err_template_misfit");
        }
        Flow::Continue
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.offer(cx);
        self.units = cx.options.number_format();
        if self.inputs.is_empty() {
            self.choose(&cx.doc, self.chosen);
        }
        for picked in &mut self.picked {
            let gone = |r: &Reference| r.features().iter().any(|&f| cx.doc.feature(f).is_none());
            if picked.as_ref().is_some_and(gone) {
                *picked = None;
            }
        }
        let shown = self.picked.iter();
        self.shown = shown.map(|r| r.as_ref().map(|r| pick_of(cx, r))).collect();
        self.points = AllPoints::of(&cx.doc, &self.picked);
        let from = self
            .places()
            .map(|places| (self.chosen, places, self.numbers(), cx.doc.steps_taken()));
        if from.is_none() || from != self.made_from {
            self.outcome = self.compute(cx);
            self.made_from = from;
        }
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome.made().and_then(|t| t.mesh.clone())
    }

    fn preview_replaces(&self, _cx: &Cx) -> Option<FeatureId> {
        let trial = self.outcome.made()?;
        trial.mesh.is_some().then_some(trial.body)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.outcome.ready()?;
        let (Some(source), Some(places)) = (self.sources.get(self.chosen), self.places()) else {
            return Err("err_template_input");
        };
        let body = Self::place(cx)?;
        cx.doc.checkpoint();
        let made = cx
            .doc
            .insert_template_at(source, &places, &self.numbers(), body)
            .map_err(|e| e.key)?;
        cx.selection = made.concat().into_iter().map(SelItem::Feature).collect();
        if !self.again {
            return Ok(Flow::Finish);
        }
        cx.selection.clear();
        self.choose(&cx.doc, self.chosen);
        Ok(Flow::Continue)
    }
}
