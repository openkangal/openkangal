// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clash (`asm_clash`, Space Analysis): the dialog around `clash::compute`
//! (docs/design/clash.md). Type (Contact + Clash, or Clearance + Contact +
//! Clash, with the clearance), which pairs (between all components, inside
//! one selection, a selection against all, between two selections),
//! Apply, then one row per conflicting pair with its type and value; a row
//! chosen highlights the pair, shows the interference and takes a status and
//! a comment. OK keeps the check with the product.

mod checks;
mod report;
mod rows;

use super::absent_rows::{AbsentRows, ABSENT};
use super::kept_rows;
use crate::clash::news::{compare, counts, was};
use crate::clash::rules::Rule;
use crate::clash::{self, Change, Conflict, KeptCheck, Kind, Options, Scope, Seen, Status};
use crate::command::{
    Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Overlay, Pick, Request, SelFilter,
    SelItem, Sheet,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::product::{component_of, is_root_item, root_item, view_id, ComponentId};
use crate::view_settings::{Cut, Keep, Section};
use glam::DVec3;
use kangal_kernel::geom::Mesh;
use std::collections::HashSet;

/// The first Type list.
const TYPES: &[&str] = &["clash_type_contact", "clash_type_clearance"];

/// What the result list shows: everything, clashes only, without contacts,
/// or what was not inspected yet.
const SHOWN: &[&str] = &[
    "clash_show_all",
    "clash_show_clashes",
    "clash_show_no_contacts",
    "clash_show_open",
];
/// How the list is laid out: a row for each conflict, or each component
/// with its conflicts below each other.
const LAYOUTS: &[&str] = &["clash_by_conflict", "clash_by_component"];
/// The words of the sides of a rule that are no names.
const WORDS: [&str; 4] = [
    "clash_side_any",
    "clash_side_standard",
    "clash_side_same",
    "clash_side_gone",
];
/// The order of the rows: new and changed ones first, or the deepest.
const ORDERS: &[&str] = &["clash_order_new", "clash_order_deep"];
/// The rows kept from one run to the next.
const KEPT: &[&str] = &[
    "f_clash_allowed",
    "f_clash_show",
    "f_clash_layout",
    "f_clash_order",
];

#[derive(Default)]
pub struct ClashCommand {
    lang: Lang,
    /// The checks of the product as they will be kept, and the one in the
    /// window; as many as there are: a new one.
    kept: Vec<KeptCheck>,
    at: usize,
    name: String,
    rules: Vec<Rule>,
    /// The rule chosen in the table, and the table as last shown.
    rule: Option<usize>,
    table: Sheet,
    /// A screw in its thread is a clash as well.
    as_drawn: bool,
    without_hidden: bool,
    /// Of the last run: the pairs looked at, those each rule took, screws in
    /// their threads.
    pairs: usize,
    taken: Vec<usize>,
    in_threads: usize,
    /// What the results speak of (`clash::state_of`), and that it is no more.
    made_of: String,
    stale: bool,
    /// Index into [`ORDERS`].
    order: usize,
    /// The view is cut open at the chosen conflict, and as it was before.
    cut: bool,
    view_before: Option<Section>,
    /// Parts that go into each other by no more than this are taken as
    /// meant (a press fit, a thread): not listed. 0: every clash is.
    allowed: f64,
    shown: usize,
    /// 0: Contact + Clash; 1: Clearance + Contact + Clash.
    kind: usize,
    clearance: f64,
    scope: Scope,
    /// The selections: a component, a sub-product or the product itself
    /// (`root_item`), as a view id.
    one: Option<FeatureId>,
    two: Option<FeatureId>,
    /// The selection box the next pick fills (0 or 1).
    active: usize,
    results: Option<Vec<Conflict>>,
    /// The results are those kept with the product, not of this run.
    old: bool,
    /// Index into [`LAYOUTS`].
    layout: usize,
    chosen: Option<usize>,
    /// The chosen row names the pair from its second part.
    turned: bool,
    /// The instance names of the parts, for the rows.
    names: Vec<(ComponentId, String)>,
    /// What the results do not speak of.
    absent: AbsentRows,
    preview: Option<Mesh>,
}

impl ClashCommand {
    pub fn new() -> Self {
        ClashCommand {
            clearance: 1.0,
            ..Self::default()
        }
    }

    fn ready(&self) -> bool {
        let (one, two) = self.scope.selections();
        (!one || self.one.is_some()) && (!two || self.two.is_some())
    }

    fn options(&self) -> Options {
        Options {
            clearance: (self.kind == 1).then_some(self.clearance),
            ..Options::default()
        }
    }

    /// Apply: works the conflicts out again.
    fn apply(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        if !self.ready() {
            return Err("err_clash_selection");
        }
        let p = cx.doc.product().ok_or("err_clash_selection")?;
        let shapes = &cx.build.shapes;
        let parts = |item: Option<FeatureId>| match item {
            Some(f) if is_root_item(f) => clash::parts_below(p, shapes, root_item().0),
            Some(f) => clash::parts_below(p, shapes, component_of(f)),
            None => Vec::new(),
        };
        let mut all = parts(Some(root_item()));
        if self.without_hidden {
            all.retain(|c| p.state_of(component_of(FeatureId(*c))).drawn);
        }
        let mut pairs = clash::pairs(&all, self.scope, &parts(self.one), &parts(self.two));
        pairs.retain(|(a, b)| all.contains(a) && all.contains(b));
        self.names = names(cx, &all);
        let seen = Seen::of(cx);
        let options = self.options();
        let name = |c| self.name(c).to_owned();
        let found = clash::check(&seen, &pairs, &self.rules, &options, self.as_drawn, &name);
        let mut results = found.conflicts;
        if let Some(before) = &self.results {
            // Of the pairs a rule leaves out now nothing more is said. Nor of those
            // the selections do not ask for, unless a person said something of them:
            // that is not lost by looking elsewhere. What is not in the view (hidden,
            // not loaded) was not looked at.
            let looked_at: HashSet<_> = found.pairs.iter().copied().map(either_way).collect();
            let asked: HashSet<_> = pairs.iter().copied().map(either_way).collect();
            let spoken_of = |c: &Conflict| !c.status.is_open() || !c.comment.is_empty();
            let left_out = |c: &Conflict| {
                let pair = either_way((c.a, c.b));
                let in_view = all.contains(&c.a) && all.contains(&c.b);
                let ruled_out = asked.contains(&pair);
                in_view && !looked_at.contains(&pair) && (ruled_out || !spoken_of(c))
            };
            let before: Vec<Conflict> = before.iter().filter(|c| !left_out(c)).cloned().collect();
            compare(&before, &mut results, &|a, b| {
                looked_at.contains(&either_way((a, b)))
            });
        }
        let made_of = clash::state_of(&seen);
        (self.made_of, self.stale) = (made_of, false);
        (self.pairs, self.taken) = (found.pairs.len(), found.taken);
        self.in_threads = found.in_threads;
        self.results = Some(results);
        let chosen: Vec<FeatureId> = match self.scope {
            Scope::BetweenAll | Scope::AgainstAll => Vec::new(),
            Scope::InsideOne => self.one.into_iter().collect(),
            Scope::BetweenTwo => self.one.into_iter().chain(self.two).collect(),
        };
        self.absent = AbsentRows::of(cx, &chosen);
        self.old = false;
        self.show(cx, None);
        Ok(())
    }

    /// The solid a kept clash shares and the points of the others are not in
    /// the file: they are worked out when the row is looked at, and taken
    /// while the pair still does what was kept.
    fn complete(&mut self, cx: &Cx, i: usize) {
        let options = self.options();
        let Some(k) = self.results.as_mut().and_then(|r| r.get_mut(i)) else {
            return;
        };
        // One the triangles told has no solid; it would take as long again.
        let without = k.common.is_empty() && k.points.is_none() && k.accuracy.is_none();
        if !self.old || !without || k.kind == Kind::Unknown {
            return;
        }
        let now = clash::compute(&cx.build.shapes, &[(k.a, k.b)], &options);
        if let Some(now) = now.into_iter().find(|n| n.kind == k.kind) {
            (k.common, k.points) = (now.common, now.points);
        }
    }

    /// Do the rows under More leave results out?
    fn filtered(&self) -> bool {
        self.shown != 0 || self.allowed > 0.0
    }

    /// The results listed, by their place among all.
    fn listed(&self) -> Vec<usize> {
        let (shown, allowed) = (self.shown, self.allowed);
        let show = |k: &Conflict| match shown {
            1 => k.kind == Kind::Clash,
            2 => k.kind != Kind::Contact,
            3 => k.status == Status::NotInspected,
            _ => true,
        };
        let meant = |k: &Conflict| k.kind == Kind::Clash && -k.value <= allowed;
        let all = self.results.as_deref().unwrap_or_default();
        let mut out: Vec<usize> = (0..all.len())
            .filter(|&i| {
                // The one chosen stays while it is given its status.
                (show(&all[i]) || self.chosen == Some(i)) && !meant(&all[i])
            })
            .collect();
        match self.order {
            // The kinds in their order, the smallest value first.
            1 => out.sort_by(|&i, &j| {
                let of = |k: usize| (all[k].kind, all[k].value);
                let ((a, x), (b, y)) = (of(i), of(j));
                a.cmp(&b).then(x.total_cmp(&y))
            }),
            _ => out.sort_by_key(|&i| all[i].change.unwrap_or(Change::Same)),
        }
        out
    }

    /// The rows of the list: a result by its place, and whether the row
    /// names it from its second part. By component every result stands below
    /// each of its two parts.
    fn lines(&self) -> Vec<(usize, bool)> {
        let listed = self.listed();
        if self.layout == 0 {
            return listed.into_iter().map(|i| (i, false)).collect();
        }
        let all = self.results.as_deref().unwrap_or_default();
        let of = |c: ComponentId| {
            let ends = listed
                .iter()
                .filter(move |&&i| all[i].a == c || all[i].b == c);
            let ends = ends.map(move |&i| (i, all[i].b == c));
            ends.collect::<Vec<_>>()
        };
        self.names.iter().flat_map(|n| of(n.0)).collect()
    }

    /// The results listed, for a file.
    fn report(&self) -> Vec<report::Line<'_>> {
        let all = self.results.as_deref().unwrap_or_default();
        let line = |i: usize| report::Line {
            conflict: &all[i],
            a: self.name(all[i].a),
            b: self.name(all[i].b),
        };
        self.listed().into_iter().map(line).collect()
    }

    fn name(&self, c: ComponentId) -> &str {
        self.names
            .iter()
            .find(|n| n.0 == c)
            .map_or("?", |n| n.1.as_str())
    }

    fn conflict(&self) -> Option<&Conflict> {
        self.results.as_ref()?.get(self.chosen?)
    }

    /// Chooses row `row`: the pair is selected (highlighted) and its
    /// interference becomes the preview.
    fn show(&mut self, cx: &mut Cx, row: Option<usize>) {
        self.chosen = row.filter(|&i| self.results.as_ref().is_some_and(|r| i < r.len()));
        self.preview = None;
        if let Some(i) = self.chosen {
            self.complete(cx, i);
        }
        let Some(k) = self.conflict() else {
            self.cut_there(cx);
            return;
        };
        cx.selection = vec![
            SelItem::Feature(view_id(k.a, 0)),
            SelItem::Feature(view_id(k.b, 0)),
        ];
        let mut mesh = Mesh::default();
        for s in &k.common {
            mesh.join(kangal_kernel::tess::preview_mesh(s));
        }
        self.preview = (!mesh.tris.is_empty()).then_some(mesh);
        self.cut_there(cx);
    }

    /// Cuts the view open through the chosen conflict, along the way the user
    /// looks as nearly as an axis does, or puts it back.
    fn cut_there(&mut self, cx: &mut Cx) {
        let Some(before) = self.view_before else {
            return;
        };
        let middle = self.conflict().and_then(|k| {
            let points = k.points.map(|(a, b)| (a + b) / 2.0);
            let bounds = self.preview.as_ref().and_then(Mesh::bounds);
            bounds.map(|(lo, hi)| (lo + hi) / 2.0).or(points)
        });
        let to_eye = cx.camera.map_or(DVec3::Y, |c| c.rot.inverse() * DVec3::Z);
        let along = |k: &usize| to_eye[*k].abs();
        let axis = (0..3).max_by(|a, b| along(a).total_cmp(&along(b)));
        let axis = axis.unwrap_or(1);
        let normal = DVec3::AXES[axis] * to_eye[axis].signum();
        let cut = middle.and_then(|at| Cut::new(at, normal));
        cx.view.section = match cut.filter(|_| self.cut) {
            Some(cut) => {
                let mut cuts = before.cuts.map(|c| Cut { on: false, ..c });
                cuts[0] = cut;
                Section {
                    on: true,
                    cuts,
                    keep: Keep::Common,
                    ..before
                }
            }
            None => before,
        };
    }

    /// `pairs checked: 212, screws in their threads: 16, 3 new, 41 as before`.
    fn summary(&self, lang: Lang) -> String {
        let say = |key: &str, n: usize| tr(lang, key).replacen("{}", &n.to_string(), 1);
        let mut out = Vec::new();
        if !self.old {
            out.push(say("clash_pairs", self.pairs));
            let left_out: usize = (self.rules.iter().zip(&self.taken))
                .filter(|(r, _)| r.action == crate::clash::rules::Action::LeaveOut)
                .map(|(_, n)| n)
                .sum();
            if left_out > 0 {
                out.push(say("clash_left_out", left_out));
            }
            if self.in_threads > 0 {
                out.push(say("clash_in_threads", self.in_threads));
            }
        }
        let results = self.results.as_deref().unwrap_or_default();
        out.extend(counts(results).into_iter().map(|(how, n)| {
            let word = tr(lang, how.key());
            format!("{n} {word}")
        }));
        out.join(", ")
    }
}

/// The same for both ways round.
fn either_way((a, b): (ComponentId, ComponentId)) -> (ComponentId, ComponentId) {
    (a.min(b), a.max(b))
}

/// The names of the parts `all`: a part of a sub-product's document has its
/// instance name below the component's.
fn names(cx: &Cx, all: &[ComponentId]) -> Vec<(ComponentId, String)> {
    let top = |c: ComponentId| {
        let component = (cx.doc.product()).and_then(|p| p.component(component_of(FeatureId(c))));
        component.map_or_else(String::new, |k| k.instance.clone())
    };
    let name = |c: ComponentId| match cx.build.part_names.iter().find(|n| n.0 == c) {
        Some((_, leaf)) => format!("{}/{leaf}", top(c)),
        None => top(c),
    };
    all.iter().map(|&c| (c, name(c))).collect()
}

impl Command for ClashCommand {
    fn id(&self) -> &'static str {
        "asm_clash"
    }

    fn prompt(&self) -> &'static str {
        if self.ready() {
            "prompt_clash_apply"
        } else {
            "prompt_clash_selection"
        }
    }

    fn request(&self) -> Request {
        let (one, two) = self.scope.selections();
        Request {
            pick: (one || two).then_some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !cx.doc.is_product() {
            return Err("err_clash_selection");
        }
        kept_rows::recall(cx, self, KEPT);
        self.lang = cx.options.language;
        self.view_before = Some(cx.view.section);
        let p = cx.doc.product().ok_or("err_clash_selection")?;
        self.kept = p.checks().cloned().collect();
        let all = clash::parts_below(p, &cx.build.shapes, root_item().0);
        self.names = names(cx, &all);
        // The one clicked in the tree, else the first.
        let clicked = |id: u64| {
            let row = SelItem::Feature(crate::product::constraint_item(id));
            cx.selection.contains(&row)
        };
        let at = self.kept.iter().position(|k| clicked(k.id));
        match self.kept.is_empty() {
            true => self.begin_check(),
            false => self.take_up(cx, at.unwrap_or(0)),
        }
        // What is selected fills the first selection in this dialog.
        if let Some(SelItem::Feature(f)) = cx.selection.first().filter(|_| at.is_none()) {
            self.one = Some(*f);
        }
        self.table = self.rules_table(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.table = self.rules_table(cx);
    }

    fn sheet(&self, _key: &str) -> Sheet {
        self.table.clone()
    }

    fn set_cell(
        &mut self,
        cx: &mut Cx,
        _key: &str,
        cell: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        self.type_rule(cx, cell, text)?;
        self.table = self.rules_table(cx);
        Ok(())
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        self.set_field(key, value);
        if key == "f_clash_cut" {
            self.cut_there(cx);
        }
    }

    fn cancel(&mut self, cx: &mut Cx) -> bool {
        if let Some(before) = self.view_before {
            cx.view.section = before;
        }
        false
    }

    fn refined(&self) -> bool {
        self.filtered()
    }

    fn fields(&self) -> Vec<Field> {
        self.dialog_rows()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_clash_type", FieldValue::Choice { selected, .. }) if selected < TYPES.len() => {
                self.kind = selected;
            }
            ("f_clash_clearance", FieldValue::Length(v)) if v > 0.0 => self.clearance = v,
            ("f_clash_order", FieldValue::Choice { selected, .. }) if selected < ORDERS.len() => {
                self.order = selected;
            }
            ("f_clash_as_drawn", FieldValue::Bool(on)) => self.as_drawn = on,
            ("f_clash_hidden", FieldValue::Bool(on)) => self.without_hidden = !on,
            ("f_clash_cut", FieldValue::Bool(on)) => self.cut = on,
            ("f_clash_allowed", FieldValue::Length(v)) if v >= 0.0 => self.allowed = v,
            ("f_clash_show", FieldValue::Choice { selected, .. }) if selected < SHOWN.len() => {
                self.shown = selected;
            }
            ("f_clash_layout", FieldValue::Choice { selected, .. }) if selected < LAYOUTS.len() => {
                (self.layout, self.turned) = (selected, false);
            }
            ("f_clash_scope", FieldValue::Choice { selected, .. })
                if selected < Scope::KEYS.len() =>
            {
                self.scope = Scope::from_index(selected);
                self.active = 0;
            }
            ("f_clash_selection_1", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.one = None;
                }
                if active {
                    self.active = 0;
                }
            }
            ("f_clash_selection_2", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.two = None;
                }
                if active {
                    self.active = 1;
                }
            }
            ("f_clash_status", FieldValue::Choice { selected, .. }) => {
                let chosen = self.chosen;
                if let (Some(i), Some(r)) = (chosen, self.results.as_mut()) {
                    if let Some(k) = r.get_mut(i) {
                        k.status = Status::from_index(selected);
                    }
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let SelItem::Feature(f) = item else {
            return Flow::Continue;
        };
        let ok = is_root_item(*f)
            || cx
                .doc
                .product()
                .is_some_and(|p| crate::product::component_at(p, *f).is_some());
        if !ok {
            return Flow::Continue;
        }
        let (_, two) = self.scope.selections();
        if self.active == 1 && two {
            self.two = Some(*f);
        } else {
            self.one = Some(*f);
            if two && self.two.is_none() {
                self.active = 1;
            }
        }
        Flow::Continue
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "f_clash_apply" => self.apply(cx)?,
            "f_clash_new" => {
                self.put(cx);
                self.begin_check();
            }
            "f_clash_delete" => {
                if self.at < self.kept.len() {
                    self.kept.remove(self.at);
                }
                match self.kept.is_empty() {
                    true => self.begin_check(),
                    false => self.take_up(cx, self.at.min(self.kept.len() - 1)),
                }
            }
            "f_clash_add_rule" => {
                self.rule = Some(self.rules.len());
                self.rules.push(Rule::default());
                self.taken.clear();
            }
            "f_clash_drop_rule" => {
                if let Some(i) = self.rule.take().filter(|i| *i < self.rules.len()) {
                    self.rules.remove(i);
                    self.taken.clear();
                }
            }
            "f_clash_rule_up" => {
                if let Some(i) = self.rule.filter(|i| *i > 0 && *i < self.rules.len()) {
                    self.rules.swap(i - 1, i);
                    self.rule = Some(i - 1);
                    self.taken.clear();
                }
            }
            _ => {}
        }
        let file = match key {
            "f_clash_export" => {
                let text = report::csv(
                    &self.report(),
                    &self.absent.list(),
                    &cx.options.reading_format(),
                );
                Some(("csv", text))
            }
            "f_clash_export_xml" => {
                let (name, away) = (&cx.doc.state.name, self.absent.list());
                Some(("xml", report::xml(name, &self.report(), &away)))
            }
            _ => None,
        };
        if let Some((extension, text)) = file {
            cx.file_request = Some(FileRequest::Export {
                name: format!("{} clash", cx.doc.state.name),
                extension,
                bytes: text.into_bytes(),
            });
        }
        Ok(Flow::Continue)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == ABSENT {
            return self.absent.rows();
        }
        if key == "f_clash_checks" {
            let open = self.at >= self.kept.len();
            let name = |(i, k): (usize, &KeptCheck)| {
                let name = if i == self.at { &self.name } else { &k.name };
                let first = tr(self.lang, "clash_first_check");
                let name = if name.is_empty() { first } else { name };
                ListRow::plain(name)
            };
            let new = open.then(|| ListRow::plain(self.name.clone()));
            return self.kept.iter().enumerate().map(name).chain(new).collect();
        }
        if key != "f_clash_results" {
            return Vec::new();
        }
        let Some(results) = &self.results else {
            return Vec::new();
        };
        self.lines()
            .into_iter()
            .map(|(i, turned)| {
                let k = &results[i];
                let (first, second) = if turned { (k.b, k.a) } else { (k.a, k.b) };
                let mark = match k.status {
                    Status::NotInspected => "",
                    Status::Relevant => " (!)",
                    Status::Irrelevant => " (-)",
                };
                // What was said before it changed.
                let mut news = match k.change {
                    None | Some(Change::Same) => String::new(),
                    Some(how) => format!(", {}", tr(self.lang, how.key())),
                };
                if let Some(old) = was(k) {
                    let old = tr(self.lang, Status::KEYS[old.index()]);
                    news += &format!(", {}", tr(self.lang, "clash_was").replacen("{}", old, 1));
                }
                ListRow {
                    key: k.type_key(),
                    items: vec![
                        Pick::Feature(view_id(k.a, 0)),
                        Pick::Feature(view_id(k.b, 0)),
                    ],
                    text: Some(format!(
                        "{} - {}, {}{news}{mark}",
                        self.name(first),
                        self.name(second),
                        clash::value_text(k)
                    )),
                }
            })
            .collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == "f_clash_results" {
            let line = row.and_then(|r| self.lines().get(r).copied());
            self.turned = line.is_some_and(|l| l.1);
            self.show(cx, line.map(|l| l.0));
        }
        match (key, row) {
            ("f_clash_rules", row) => self.rule = row.filter(|r| *r < self.rules.len()),
            ("f_clash_checks", Some(r)) if r != self.at => {
                self.put(cx);
                self.take_up(cx, r);
            }
            _ => {}
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            "f_clash_name" => return self.name.clone(),
            "f_clash_summary" => return self.summary(lang),
            _ => {}
        }
        let comment = self.conflict().filter(|_| key == "f_clash_comment");
        comment.map_or_else(String::new, |k| k.comment.clone())
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "f_clash_name" && !text.trim().is_empty() {
            self.name = text.trim().to_owned();
        }
        let chosen = self.chosen.filter(|_| key == "f_clash_comment");
        if let (Some(i), Some(r)) = (chosen, self.results.as_mut()) {
            r[i].comment = text.trim().to_owned();
        }
        Ok(())
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.preview.clone()
    }

    fn overlay(&self) -> Overlay {
        let mut o = Overlay::default();
        if let Some((a, b)) = self.conflict().and_then(|k| k.points) {
            o.points.push(a);
            o.points.push(b);
            if a.distance(b) > 1e-9 {
                o.lines.push([a, b]);
            }
        }
        o
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        self.put(cx);
        let p = cx.doc.product().ok_or("err_clash_selection")?;
        if !p.checks().eq(self.kept.iter()) {
            let gone: Vec<u64> = (p.checks().map(|k| k.id))
                .filter(|id| self.kept.iter().all(|k| k.id != *id))
                .collect();
            cx.doc.checkpoint();
            if let Some(p) = cx.doc.product_mut() {
                gone.into_iter().for_each(|id| p.drop_check(id));
                for check in std::mem::take(&mut self.kept) {
                    p.keep_check(check);
                }
            }
        }
        // The cut was for looking at a conflict.
        self.cancel(cx);
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selections_follow_the_scope() {
        let mut c = ClashCommand::new();
        assert!(c.ready(), "between all needs no selection");
        c.set_field(
            "f_clash_scope",
            FieldValue::Choice {
                options: Scope::KEYS,
                selected: 3,
            },
        );
        assert!(!c.ready());
        let keys: Vec<&str> = c.fields().iter().map(|f| f.key).collect();
        assert!(keys.contains(&"f_clash_selection_1"));
        assert!(keys.contains(&"f_clash_selection_2"));
        c.set_field(
            "f_clash_type",
            FieldValue::Choice {
                options: TYPES,
                selected: 1,
            },
        );
        assert!(c.fields().iter().any(|f| f.key == "f_clash_clearance"));
    }
}
