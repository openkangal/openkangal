// SPDX-License-Identifier: AGPL-3.0-or-later
//! Take Over Newer Template: the places of this part where a template with a
//! newer version was inserted, what both sides changed, and the result
//! before OK (docs/design/feature-templates.md, section 7).

use super::held::{at_hand, selected_group};
use super::row;
use crate::body::Failure;
use crate::build::{build_cached, Build};
use crate::command::{
    Cell, Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, RowSign, SelFilter,
    SelItem, Sheet, SheetRow, Unit,
};
use crate::commands::feature::{self, Outcome};
use crate::doc::{Document, FeatureId, Reference};
use crate::i18n::{tr, Lang};
use crate::template::{About, Input, Question, Standing, TemplateSource};
use crate::transformation::{pick_of, reference_of};
use crate::units::NumberFormat;
use crate::update::UpdateCache;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

const PLACES: &str = "f_ren_places";
const ALL: &str = "f_ren_all";
const INPUTS: &str = "f_ren_inputs";
const ELEMENT: &str = "f_ren_element";
const ASKED: &str = "f_ren_asked";
const VOLUME: &str = "f_ren_volume";
const FAILS: &str = "f_ren_fails";
const NOTE: &str = "f_ren_state";

/// One place a template was inserted at.
#[derive(Clone, Debug, PartialEq)]
struct Place {
    group: u32,
    at: usize,
    name: String,
    standing: Standing,
}

/// A new input of the template, and what was picked for it.
struct NewInput {
    input: Input,
    picked: Option<Reference>,
    shown: Option<Pick>,
}

struct Trial {
    document: Document,
    questions: Vec<Question>,
    mesh: Option<Mesh>,
    body: Option<FeatureId>,
    /// The places that stay as they are, with why.
    fails: Vec<String>,
    /// The change of the volume of all solids, mm³.
    volume: Option<f64>,
}

/// What a result was computed from.
type Basis = (usize, bool, Vec<Option<Reference>>, Vec<Question>, u64);

pub struct RenewTemplate {
    sources: Vec<TemplateSource>,
    /// How many templates of other parts there were when they were listed.
    known: usize,
    places: Vec<Place>,
    chosen: usize,
    all: bool,
    inputs: Vec<NewInput>,
    active: usize,
    /// The questions answered with the side of the template.
    takes: Vec<Question>,
    outcome: Outcome<Trial>,
    made_from: Option<Basis>,
    cache: UpdateCache,
    refused: Option<&'static str>,
    units: NumberFormat,
    lang: Lang,
}

impl RenewTemplate {
    pub fn new() -> Self {
        RenewTemplate {
            sources: Vec::new(),
            known: 0,
            places: Vec::new(),
            chosen: 0,
            all: false,
            inputs: Vec::new(),
            active: 0,
            takes: Vec::new(),
            outcome: Outcome::Missing("err_renew_none"),
            made_from: None,
            cache: UpdateCache::default(),
            refused: None,
            units: NumberFormat::default(),
            lang: Lang::En,
        }
    }

    /// Every place of the document, those with something to take over first.
    fn find(&mut self, cx: &Cx) {
        self.sources = at_hand(cx);
        self.known = cx.memory.templates.len();
        let mut places = Vec::new();
        for group in &cx.doc.state.organisation.groups {
            for (at, origin) in group.origins.iter().enumerate() {
                let name = match group.origins.len() {
                    1 => group.name.clone(),
                    _ => format!("{} {}", group.name, at + 1),
                };
                places.push(Place {
                    group: group.id,
                    at,
                    name,
                    standing: origin.standing(&self.sources),
                });
            }
        }
        places.sort_by_key(|p| !p.standing.offers());
        self.places = places;
    }

    fn source_of(&self, doc: &Document, place: &Place) -> Option<&TemplateSource> {
        let group = doc.state.organisation.group(place.group)?;
        group.origins.get(place.at)?.source(&self.sources)
    }

    /// The boxes for the inputs the older version did not have.
    fn ask_inputs(&mut self, cx: &Cx) {
        let place = self.places.get(self.chosen).cloned();
        let new = place.filter(|p| p.standing.offers()).and_then(|place| {
            let group = cx.doc.state.organisation.group(place.group)?;
            let origin = group.origins.get(place.at)?;
            let source = self.source_of(&cx.doc, &place)?;
            let box_of = |input: Input| NewInput {
                picked: input.standing(&source.document, &cx.doc),
                input,
                shown: None,
            };
            let new = Document::new_inputs(origin, source).into_iter();
            Some(new.map(box_of).collect())
        });
        self.inputs = new.unwrap_or_default();
        self.active = self.next_empty().unwrap_or(0);
    }

    fn next_empty(&self) -> Option<usize> {
        self.inputs.iter().position(|i| i.picked.is_none())
    }

    /// The places to change: the chosen one, or all of its template.
    fn wanted(&self, cx: &Cx) -> Vec<Place> {
        let Some(chosen) = self.places.get(self.chosen) else {
            return Vec::new();
        };
        let template = |p: &Place| {
            let group = cx.doc.state.organisation.group(p.group)?;
            Some(group.origins.get(p.at)?.template.clone())
        };
        let same = |p: &&Place| {
            *p == chosen || (self.all && p.standing.offers() && template(p) == template(chosen))
        };
        self.places.iter().filter(same).cloned().collect()
    }

    fn compute(&mut self, cx: &Cx) -> Outcome<Trial> {
        let Some(chosen) = self.places.get(self.chosen).cloned() else {
            return Outcome::Missing("err_renew_none");
        };
        if !chosen.standing.offers() {
            return Outcome::Missing(match chosen.standing {
                Standing::Missing => "err_renew_missing",
                _ => "err_renew_up_to_date",
            });
        }
        if self.next_empty().is_some() {
            return Outcome::Missing("err_template_input");
        }
        let extra: Vec<(String, Reference)> = (self.inputs.iter())
            .filter_map(|i| Some((i.input.name.clone(), i.picked.clone()?)))
            .collect();
        let takes = self.takes.clone();
        let answer = |q: &Question| takes.iter().any(|t| t.same(q));
        let mut cache = std::mem::take(&mut self.cache);
        let mut document = cx.doc.without_history();
        let mut build: Option<Build> = None;
        let mut questions = Vec::new();
        let (mut fails, mut last, mut done) = (Vec::new(), None, 0);
        for place in self.wanted(cx) {
            // Each by itself: one that fails stays as it was.
            let mut next = document.without_history();
            let made = match self.source_of(&document, &place) {
                Some(source) => {
                    next.renew_template((place.group, place.at), source, &extra, &answer)
                }
                None => Err("err_renew_missing".into()),
            };
            let asked = match made {
                Ok(asked) => asked,
                Err(why) => {
                    fails.push(format!("{}: {}", place.name, why.text(self.lang)));
                    last = Some(why);
                    continue;
                }
            };
            let now = build_cached(&next, &mut cache);
            if let Some((name, why)) = new_failure(cx, &next, &now) {
                fails.push(format!("{}: {name}: {}", place.name, why.text(self.lang)));
                last = Some(why);
                // The answers to what it asks may help.
                questions.extend(asked);
                continue;
            }
            questions.extend(asked);
            document = next;
            build = Some(now);
            done += 1;
        }
        self.cache = cache;
        if done == 0 && questions.is_empty() {
            return Outcome::Failed(last.unwrap_or_else(|| "err_renew_none".into()));
        }
        let members = document.group_members(chosen.group);
        let body = members.first().and_then(|&f| document.container_of(f));
        let shape = build.as_ref().zip(body).and_then(|(b, id)| b.shape(id));
        let mesh = shape.map(|s| preview_mesh(&s.solid));
        let volume = build
            .as_ref()
            .and_then(|b| Some(volume(b)? - volume(&cx.build)?));
        let trial = Trial {
            document,
            questions,
            mesh,
            body,
            fails,
            volume,
        };
        match last {
            Some(why) if done == 0 => Outcome::Noted(trial, why),
            _ => Outcome::Made(trial),
        }
    }

    fn trial(&self) -> Option<&Trial> {
        self.outcome.made()
    }

    fn questions(&self) -> &[Question] {
        self.trial().map_or(&[][..], |t| &t.questions)
    }

    fn sheet_row(&self, question: &Question) -> SheetRow {
        let word = |key| tr(self.lang, key).to_owned();
        let trial = self.trial();
        let feature = trial.and_then(|t| t.document.feature(question.feature));
        let name = feature.map_or_else(String::new, |f| f.name.clone());
        let (what, mine, new) = match &question.about {
            About::Number {
                path,
                kind,
                mine,
                new,
            } => {
                let shown =
                    feature.and_then(|f| crate::params::fields::shown_of_path(&f.kind, path));
                (
                    shown.unwrap_or_else(|| path.clone()).replace('\\', " "),
                    self.units.param_text(*kind, *mine),
                    self.units.param_text(*kind, *new),
                )
            }
            About::Settings => (word("ren_settings"), word("ren_mine"), word("ren_new")),
            About::Gone => (word("ren_gone"), word("ren_keep"), word("ren_delete")),
        };
        let takes = self.takes.iter().any(|t| t.same(question));
        let choice = [word("ren_side_mine"), word("ren_side_new")];
        let chosen = choice[usize::from(takes)].clone();
        SheetRow::of(vec![
            Cell::text(name),
            Cell::text(what),
            Cell::text(mine),
            Cell::text(new),
            Cell::chosen(chosen, choice, true),
        ])
    }
}

impl Default for RenewTemplate {
    fn default() -> Self {
        Self::new()
    }
}

/// The volume of all solids; `None` when one cannot be measured.
fn volume(build: &Build) -> Option<f64> {
    let of = |s: &crate::build::Shape| Some(crate::measure::solid_properties(&s.solid)?.volume);
    build.shapes.iter().map(of).sum()
}

/// A feature that fails in `document` and does not in the part now.
fn new_failure(cx: &Cx, document: &Document, build: &Build) -> Option<(String, Failure)> {
    document.state.features.iter().find_map(|f| {
        let why = build.failure(f.id).filter(|why| !why.is_warning())?;
        let before = cx.build.failure(f.id).filter(|why| !why.is_warning());
        before.is_none().then(|| (f.name.clone(), why))
    })
}

impl Command for RenewTemplate {
    fn id(&self) -> &'static str {
        "template_renew"
    }

    fn prompt(&self) -> &'static str {
        match self.next_empty() {
            Some(_) => "prompt_template_pick",
            None => "prompt_template_renew",
        }
    }

    fn request(&self) -> Request {
        super::dialog(SelFilter::Wireframe)
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.read_own_parts();
        let group = selected_group(cx);
        self.find(cx);
        if self.places.is_empty() {
            return Err("err_renew_none");
        }
        let of_group = self.places.iter().position(|p| Some(p.group) == group);
        self.chosen = of_group.unwrap_or(0);
        self.ask_inputs(cx);
        cx.selection.clear();
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        let picked = self.inputs.iter().filter_map(|i| i.picked.as_ref());
        picked.filter_map(crate::transformation::item_of).collect()
    }

    fn holds_pick(&self) -> bool {
        true
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(match &self.outcome {
            Outcome::Noted(_, why) => Err(why.key),
            other => other.ready().map(|_| ()),
        })
    }

    fn fields(&self) -> Vec<Field> {
        let list = |rows, selected| FieldValue::List { rows, selected };
        let mut rows = vec![
            row(PLACES, list(self.places.len(), Some(self.chosen))),
            row(ALL, FieldValue::Bool(self.all)),
        ];
        if let Some(input) = self.inputs.get(self.active) {
            rows.push(row(INPUTS, list(self.inputs.len(), Some(self.active))));
            let slot = FieldValue::Slot {
                filled: input.shown,
                active: true,
            };
            rows.push(row(ELEMENT, slot));
        }
        if !self.questions().is_empty() {
            let table = FieldValue::Table {
                rows: self.questions().len(),
                selected: None,
            };
            rows.push(row(ASKED, table));
        }
        if let Some(value) = self.trial().and_then(|t| t.volume) {
            let reading = FieldValue::Reading {
                value,
                unit: Unit::Volume,
                approx: false,
            };
            rows.push(row(VOLUME, reading));
        }
        let fails = self.trial().map_or(0, |t| t.fails.len());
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
            Some(why) if key == NOTE => tr(lang, why).to_owned(),
            _ => feature::note_text(key, NOTE, self.outcome.failure(), lang),
        }
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        match key {
            PLACES => ["tpl_col_name", "ren_col_standing"]
                .map(|k| tr(lang, k).to_owned())
                .into(),
            _ => Vec::new(),
        }
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<RowSign> {
        let place = self.places.get(row).filter(|_| key == PLACES)?;
        match place.standing {
            Standing::UpToDate => Some(RowSign::Good),
            Standing::Missing => None,
            _ => Some(RowSign::Warning),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            PLACES => {
                let line = |p: &Place| {
                    let standing = tr(self.lang, p.standing.key());
                    ListRow::plain(format!("{}\t{standing}", p.name))
                };
                self.places.iter().map(line).collect()
            }
            INPUTS => (self.inputs.iter())
                .map(|i| ListRow::plain(i.input.name.clone()))
                .collect(),
            FAILS => {
                let fails = self.trial().map_or(&[][..], |t| &t.fails);
                fails.iter().cloned().map(ListRow::plain).collect()
            }
            _ => Vec::new(),
        }
    }

    fn sheet(&self, key: &str) -> Sheet {
        if key != ASKED {
            return Sheet::default();
        }
        let heads = [
            "ren_col_feature",
            "ren_col_setting",
            "ren_col_mine",
            "ren_col_new",
            "ren_col_take",
        ];
        Sheet {
            columns: heads.map(|h| tr(self.lang, h).to_owned()).into(),
            rows: (self.questions().iter())
                .map(|q| self.sheet_row(q))
                .collect(),
        }
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        key: &str,
        (line, column): (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        let question = self.questions().get(line).cloned();
        if let (ASKED, 4, Some(question)) = (key, column, question) {
            self.takes.retain(|t| !t.same(&question));
            if text.trim() == tr(self.lang, "ren_side_new") {
                self.takes.push(question);
            }
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (
                PLACES,
                FieldValue::List {
                    selected: Some(i), ..
                },
            ) if i < self.places.len() && i != self.chosen => {
                self.chosen = i;
                self.takes.clear();
                // `sync` asks for the inputs: it has the document.
                self.made_from = None;
                self.inputs.clear();
            }
            (ALL, FieldValue::Bool(on)) => self.all = on,
            (
                INPUTS,
                FieldValue::List {
                    selected: Some(i), ..
                },
            ) if i < self.inputs.len() => self.active = i,
            (ELEMENT, FieldValue::Slot { filled: None, .. }) => {
                if let Some(input) = self.inputs.get_mut(self.active) {
                    input.picked = None;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let place = self.places.get(self.chosen);
        let source = place.and_then(|p| self.source_of(&cx.doc, p)).cloned();
        let (Some(source), Some(input), Some(element)) =
            (source, self.inputs.get_mut(self.active), reference_of(item))
        else {
            return Flow::Continue;
        };
        if input.input.takes(&source.document, &cx.doc, &element) {
            input.picked = Some(element);
            self.active = self.next_empty().unwrap_or(self.active);
            self.refused = None;
        } else {
            self.refused = Some("err_template_misfit");
        }
        Flow::Continue
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.units = cx.options.number_format();
        // The folder may have been read since the window opened.
        if cx.memory.templates.len() != self.known {
            let chosen = self.places.get(self.chosen).map(|p| (p.group, p.at));
            self.find(cx);
            let again = self
                .places
                .iter()
                .position(|p| Some((p.group, p.at)) == chosen);
            self.chosen = again.unwrap_or(0);
            self.made_from = None;
        }
        if self.made_from.is_none() && self.inputs.is_empty() {
            self.ask_inputs(cx);
        }
        for input in &mut self.inputs {
            input.shown = input.picked.as_ref().map(|r| pick_of(cx, r));
        }
        let picked = self.inputs.iter().map(|i| i.picked.clone()).collect();
        let steps = cx.doc.steps_taken();
        let from = Some((self.chosen, self.all, picked, self.takes.clone(), steps));
        if from != self.made_from {
            self.outcome = self.compute(cx);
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
        if let Outcome::Noted(_, why) = &self.outcome {
            return Err(why.key);
        }
        let state = self.outcome.ready()?.document.state.clone();
        cx.doc.checkpoint();
        cx.doc.state = state;
        Ok(Flow::Finish)
    }
}
