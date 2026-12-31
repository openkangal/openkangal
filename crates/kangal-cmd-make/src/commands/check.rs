// SPDX-License-Identifier: AGPL-3.0-or-later
//! The check of a part against one process: Machining, 3D Printing, Sheet
//! Metal, Moulding and Casting, Bent Tube. One dialog; the process gives its ways and
//! the values of the shop it reads.

use super::check_hold::{self, Holding};
use super::judge::{judge, Ask, Facts, Found, Judged, Known, CANNOT, COSTLY};
use super::proposal::Proposal;
use super::thickness_view::{self, ThicknessView};
use super::values::Values;
use super::way::{Process, Way};
use super::{feature, kept_rows, kept_up, subject, words};
use crate::body::Failure;
use crate::build::Shape;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, RowSign,
    SelFilter, SelItem, Sheet, ViewRequest,
};
use crate::doc::{FeatureId, Reference};
use crate::i18n::{tr, Lang};
use crate::settings;
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_cmd_base::shop::factor_words;
use kangal_make::machining::Hold;
use kangal_make::sheet::Bent;
use kangal_make::shop::{MouldLimits, Stuff};
use kangal_make::Shop;

const BODY: &str = "f_make_body";
pub(super) const WAY: &str = "f_make_way";
const STUFF: &str = "f_make_stuff";
const PULL: &str = "f_make_pull";
const UPS: &str = "f_make_ups";
const FOUND: &str = "f_make_found";
const WHY: &str = "f_make_why";
const PROPOSED: &str = "f_make_proposed";
const LENGTH: &str = "f_make_length";
const ANGLE: &str = "f_make_angle";
const DO: &str = "f_make_do";
const FACTS: &str = "f_make_facts";
const BENDS: &str = "f_make_bends";
const BACK: &str = "f_make_tube_back";
const TUBE: &str = "f_make_tube_table";
const TUBE_SAVE: &str = "f_make_tube_save";
const PRICE: &str = "f_make_price";
const NOTE: &str = "f_make_note";
const SAVE: &str = "f_make_save";
const LIMITS: &str = "f_make_limits";
const ORIGIN: &str = "f_make_origin";

/// The body's own material first.
const STUFFS: &[&str] = &[
    "make_stuff_own",
    "make_stuff_light",
    "make_stuff_steel",
    "make_stuff_plastic",
];

/// What the dialog's result was made from.
struct Seen {
    shape: Shape,
    ask: Ask,
    shop: Shop,
}

pub struct Check {
    process: Process,
    way: usize,
    body: Option<FeatureId>,
    stuff: usize,
    pull: Option<Reference>,
    pull_pick: Option<Pick>,
    picks_pull: bool,
    /// Up in the printer: as the part is drawn, until another is chosen.
    up: DVec3,
    /// A tube from its other end.
    back: bool,
    /// What holds it on the mill.
    holding: Holding,
    shop: Shop,
    values: Values,
    seen: Option<Seen>,
    judged: Option<Judged>,
    failed: Option<Failure>,
    /// The chosen finding, and its change as the user has it.
    chosen: Option<usize>,
    change: Option<Proposal>,
    /// Of a moulded part.
    thickness: ThicknessView,
    name: String,
    material: String,
    lang: Lang,
    reading: NumberFormat,
    typing: NumberFormat,
}

impl Check {
    pub fn new(process: Process) -> Check {
        Check {
            process,
            way: 0,
            body: None,
            stuff: 0,
            pull: None,
            pull_pick: None,
            picks_pull: false,
            up: DVec3::Z,
            back: false,
            holding: Holding::default(),
            shop: Shop::default(),
            values: Values::default(),
            seen: None,
            judged: None,
            failed: None,
            chosen: None,
            change: None,
            thickness: ThicknessView::default(),
            name: String::new(),
            material: String::new(),
            lang: Lang::default(),
            reading: NumberFormat::default(),
            typing: NumberFormat::default(),
        }
    }

    fn way(&self) -> Way {
        self.process.ways()[self.way]
    }

    /// The shop with the price of the body's own material.
    fn asked(&self) -> Shop {
        self.shop.for_material(&self.material)
    }

    fn show_values(&mut self) {
        let chosen = self.values.chosen.take();
        let own = Values::plain(self.process.limits(self.way()));
        self.values = own.of_material(&self.material, &self.shop);
        self.values.chosen = chosen;
    }

    fn ask(&self, cx: &Cx, body: FeatureId, shape: &Shape) -> Ask {
        let (own, density, _) = subject::stuff(cx, body);
        let stuff = match self.stuff.checked_sub(1) {
            Some(n) => Stuff::ALL[n],
            None => own,
        };
        let pull = self.pull.as_ref().and_then(|r| {
            let there = crate::transformation::resolve(&cx.doc, &cx.build, None, None, r);
            there.ok()?.direction()
        });
        let mut known = Known::of(cx, body, &self.shop);
        if stuff != own {
            // Cut from something else than it is made of here.
            known.elastic = None;
        }
        Ask {
            way: self.way(),
            stuff,
            density,
            up: Some(self.up),
            pull,
            back: self.back,
            coated: false,
            known,
            hold: match self.process {
                Process::Machining => self.holding.asked(shape),
                _ => Hold::default(),
            },
        }
    }

    /// Judges again when the part, a choice or a value of the shop changed.
    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.reading = cx.options.reading_format();
        self.typing = cx.options.number_format();
        self.name.clone_from(&cx.doc.state.name);
        let pick = |r| crate::transformation::pick_of(cx, r);
        self.pull_pick = self.pull.as_ref().map(pick);
        let body = self.body.filter(|b| subject::is_solid(cx, *b));
        let Some((body, shape)) = body.and_then(|b| Some((b, cx.build.shape(b)?))) else {
            (self.seen, self.judged, self.failed) = (None, None, None);
            self.thickness.read(None, [0.0; 2]);
            self.choose(None);
            return;
        };
        let material = subject::material(cx, body);
        if material != self.material {
            self.material = material;
            self.show_values();
        }
        if let Way::Moulded(kind) = self.way() {
            let wall = MouldLimits::of(&self.asked(), kind).wall;
            self.thickness.read(Some(shape), wall);
        }
        let ask = self.ask(cx, body, shape);
        let same = |s: &Seen| Shape::ptr_eq(&s.shape, shape) && s.ask == ask && s.shop == self.shop;
        if self.seen.as_ref().is_some_and(same) {
            return;
        }
        let before = self
            .chosen_found()
            .map(|f| (f.finding.rule, f.items.clone()));
        let judged = judge(cx, body, &ask, &self.shop);
        self.failed = judged.as_ref().err().map(|key| Failure::from(*key));
        self.judged = judged.ok();
        // The finding chosen stays chosen while it is there.
        let found = self.judged.as_ref().and_then(|j| {
            let (rule, items) = before?;
            let same = |f: &Found| f.finding.rule == rule && f.items == items;
            j.found.iter().position(same)
        });
        self.choose(found);
        // What Cancel cut short is made again next time.
        self.seen = (!kangal_kernel::interrupt::stopped()).then(|| Seen {
            shape: shape.clone(),
            ask,
            shop: self.shop.clone(),
        });
    }

    fn chosen_found(&self) -> Option<&Found> {
        self.judged.as_ref()?.found.get(self.chosen?)
    }

    fn choose(&mut self, row: Option<usize>) {
        let count = self.judged.as_ref().map_or(0, |j| j.found.len());
        self.chosen = row.filter(|r| *r < count);
        self.change = self.chosen_found().and_then(|f| f.change.clone());
    }

    /// The findings as they are listed and saved.
    fn table(&self) -> Table {
        let word = |key: &str| tr(self.lang, key).to_owned();
        let found = self.judged.iter().flat_map(|j| &j.found);
        let row = |f: &Found| {
            let [value, limit] = words::measured(&f.finding, &self.reading);
            let rule = words::rule(f.finding.rule, self.lang);
            vec![Cell::text(rule), Cell::text(value), Cell::text(limit)]
        };
        Table {
            heads: ["make_col_finding", "make_col_measured", "make_col_limit"]
                .map(word)
                .to_vec(),
            rows: found.map(row).collect(),
        }
    }

    /// The table with what is said of each finding, for a file.
    fn report(&self) -> Table {
        let mut table = self.table();
        let word = |key: &str| tr(self.lang, key).to_owned();
        table
            .heads
            .extend(["f_make_why", "f_make_proposed"].map(word));
        let found = self.judged.iter().flat_map(|j| &j.found);
        for (row, f) in table.rows.iter_mut().zip(found) {
            row.push(Cell::text(words::why(f.finding.rule, self.lang)));
            row.push(Cell::text(words::change(f, &self.reading, self.lang)));
        }
        table
    }

    fn bends(&self) -> Option<&Vec<Bent>> {
        match &self.judged.as_ref()?.facts {
            Facts::Folded { bends, .. } => Some(bends),
            _ => None,
        }
    }

    /// What the press needs for each bend.
    fn bend_table(&self) -> Table {
        let word = |key: &str| tr(self.lang, key).to_owned();
        let f = &self.reading;
        let (factors, punches): (&[_], &[String]) = match self.judged.as_ref().map(|j| &j.facts) {
            Some(Facts::Folded {
                factors, punches, ..
            }) => (factors, punches),
            _ => (&[], &[]),
        };
        let row = |(i, b): (usize, &Bent)| {
            let factor = factors.get(i).map(|k| factor_words(k, self.lang));
            let force = match b.force {
                Some(force) => Cell::of(f, Q::Force, force),
                None => Cell::text(word("make_not_known")),
            };
            vec![
                Cell::of(f, Q::Length, b.radius),
                Cell::of(f, Q::Angle, b.angle),
                Cell::of(f, Q::Length, b.length),
                Cell::of(f, Q::Length, b.die),
                force,
                Cell::text(factor.unwrap_or_default()),
                match b.press {
                    Some(angle) => Cell::of(f, Q::Angle, angle),
                    None => Cell::text(word("make_not_known")),
                },
                Cell::text(b.step.map_or_else(|| "-".to_owned(), |n| n.to_string())),
                Cell::text(match b.punch.and_then(|p| punches.get(p)) {
                    Some(name) if name.is_empty() => word("make_punch_straight"),
                    Some(name) => name.clone(),
                    None => "-".to_owned(),
                }),
            ]
        };
        Table {
            heads: vec![
                head(&word("make_col_radius"), f, Q::Length),
                head(&word("make_col_angle"), f, Q::Angle),
                head(&word("make_col_length"), f, Q::Length),
                head(&word("make_col_die"), f, Q::Length),
                head(&word("make_col_force"), f, Q::Force),
                word("make_col_flat"),
                head(&word("make_col_press"), f, Q::Angle),
                word("make_col_step"),
                word("make_col_punch"),
            ],
            rows: self
                .bends()
                .into_iter()
                .flatten()
                .enumerate()
                .map(row)
                .collect(),
        }
    }

    /// The points of a tube and what the bending machine does at each.
    fn tube_table(&self) -> Option<Table> {
        let facts = &self.judged.as_ref()?.facts;
        super::tube_table::table(facts, &self.reading, self.lang)
    }

    fn ups(&self) -> Table {
        let word = |key: &str| tr(self.lang, key).to_owned();
        let f = &self.reading;
        let ups = self.judged.iter().flat_map(|j| &j.ups);
        Table {
            heads: vec![
                word("make_col_up"),
                head(&word("make_col_height"), f, Q::Length),
                head(&word("make_col_support"), f, Q::Volume),
                word("make_col_time"),
            ],
            rows: ups
                .map(|w| {
                    vec![
                        Cell::text(words::direction(w.up)),
                        Cell::of(f, Q::Length, w.size[2]),
                        Cell::of(f, Q::Volume, w.hanging.below),
                        Cell::text(words::time(60.0 * w.hours)),
                    ]
                })
                .collect(),
        }
    }

    /// The row of the way up that is shown.
    fn up_row(&self) -> Option<usize> {
        let ups = &self.judged.as_ref()?.ups;
        ups.iter().position(|w| w.up.dot(self.up) > 0.9999)
    }
}

impl Command for Check {
    fn id(&self) -> &'static str {
        self.process.command()
    }

    fn prompt(&self) -> &'static str {
        match (self.picks_pull, self.holding.picks) {
            (true, _) => "prompt_make_pull",
            (_, true) => "prompt_make_free",
            _ => "prompt_make_body",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match (self.picks_pull, self.holding.picks) {
                (true, _) => SelFilter::Direction,
                (_, true) => SelFilter::Face,
                _ => SelFilter::Body,
            }),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !cx.doc.is_part() {
            return Err("err_make_part_only");
        }
        self.shop = settings::shop(cx);
        kept_rows::recall(cx, self, &[WAY, STUFF, check_hold::HOLD]);
        self.body = subject::first(cx);
        self.up = kept_up::of(cx).unwrap_or(self.up);
        self.show_values();
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let slot = |filled, active| FieldValue::Slot { filled, active };
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let list = |rows, selected| FieldValue::List { rows, selected };
        let mut out = vec![row(
            BODY,
            slot(
                self.body.map(Pick::Feature),
                !self.picks_pull && !self.holding.picks,
            ),
        )];
        if self.process.ways().len() > 1 {
            out.push(row(WAY, choice(self.process.names(), self.way)));
        }
        match self.process {
            Process::Machining => {
                out.push(row(STUFF, choice(STUFFS, self.stuff)));
                out.extend(self.holding.rows(self.judged.as_ref()));
            }
            Process::Moulding => out.push(row(PULL, slot(self.pull_pick, self.picks_pull))),
            Process::Printing => {
                let ups = self.judged.as_ref().map_or(0, |j| j.ups.len());
                out.push(row(UPS, list(ups, self.up_row())));
            }
            Process::Sheet => {}
            Process::Tube => out.push(row(BACK, FieldValue::Bool(self.back))),
        }
        let count = self.judged.as_ref().map_or(0, |j| j.found.len());
        if self.judged.is_some() {
            out.push(row(FACTS, FieldValue::Text));
            out.push(row(PRICE, FieldValue::Text));
        }
        if self.process == Process::Moulding {
            out.extend(self.thickness.rows());
        }
        if let Some(bends) = self.bends().filter(|b| !b.is_empty()) {
            out.push(row(BENDS, list(bends.len(), None)));
        }
        let lines = self.tube_table().map_or(0, |t| t.rows.len());
        if lines > 0 {
            out.push(row(TUBE, list(lines, None)));
            out.push(row(TUBE_SAVE, FieldValue::Button { enabled: true }));
        }
        out.push(row(FOUND, list(count, self.chosen)));
        if self.chosen.is_some() {
            out.push(row(WHY, FieldValue::Text));
            out.push(row(PROPOSED, FieldValue::Text));
            if let Some(value) = self.change.as_ref().and_then(Proposal::value) {
                let key = match value {
                    FieldValue::Angle(_) => ANGLE,
                    _ => LENGTH,
                };
                out.push(row(key, value));
            }
            let enabled = self.change.is_some();
            out.push(row(DO, FieldValue::Button { enabled }));
        }
        out.extend(feature::note_row(NOTE, self.failed.as_ref()));
        out.push(row(SAVE, FieldValue::Button { enabled: count > 0 }));
        out.push(more_heading());
        let (rows, selected) = (self.values.rows(), self.values.selected());
        out.push(row(LIMITS, FieldValue::Table { rows, selected }));
        if selected.is_some() {
            out.push(row(ORIGIN, FieldValue::Text));
        }
        out
    }

    /// The proposed number is written into the part once, by the button.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            UPS => self.ups().list(),
            BENDS => self.bend_table().list(),
            check_hold::CLAMPINGS => check_hold::table(self.judged.as_ref(), self.lang).list(),
            TUBE => self.tube_table().map_or_else(Vec::new, |t| t.list()),
            _ => self.table().list(),
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        match key {
            UPS => self.ups().heads,
            BENDS => self.bend_table().heads,
            check_hold::CLAMPINGS => check_hold::table(self.judged.as_ref(), self.lang).heads,
            TUBE => self.tube_table().map_or_else(Vec::new, |t| t.heads),
            _ => self.table().heads,
        }
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<RowSign> {
        let judged = self.judged.as_ref()?;
        if matches!(key, BENDS | TUBE | check_hold::CLAMPINGS) {
            return None;
        }
        if key == UPS {
            return match judged.ups.get(row)?.fits {
                false => Some(RowSign::Bad),
                true => (row == 0).then_some(RowSign::Best),
            };
        }
        words::sign(judged.found.get(row)?.finding.weight)
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            UPS => {
                let ups = self.judged.iter().flat_map(|j| &j.ups);
                if let Some(up) = row.and_then(|r| ups.map(|w| w.up).nth(r)) {
                    self.up = up;
                }
            }
            LIMITS => self.values.select(row),
            check_hold::CLAMPINGS => self.holding.clamping = row,
            BENDS => {
                let bend = row.and_then(|r| self.bends()?.get(r));
                if let Some(b) = bend {
                    cx.request_view(ViewRequest::LookAt(b.at));
                }
            }
            TUBE => {
                let facts = self.judged.as_ref().map(|j| &j.facts);
                if let (Some(row), Some(Facts::Bent { points, .. })) = (row, facts) {
                    if let Some(at) = points.get(row).copied().flatten() {
                        cx.request_view(ViewRequest::LookAt(at));
                    }
                }
            }
            _ => {
                self.choose(row);
                if let Some(f) = self.chosen_found() {
                    cx.request_view(ViewRequest::LookAt(f.finding.place.at));
                }
            }
        }
    }

    fn sheet(&self, _key: &str) -> Sheet {
        self.values.sheet(&self.shop, &self.typing, self.lang)
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        _key: &str,
        cell: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        self.values.set(&mut self.shop, cell, text, &self.typing)
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        let found = self.chosen_found();
        match key {
            WHY => found.map_or_else(String::new, |f| words::why(f.finding.rule, lang)),
            PROPOSED => found.map_or_else(String::new, |f| {
                let now = Found {
                    change: self.change.clone(),
                    ..f.clone()
                };
                words::change(&now, &self.reading, lang)
            }),
            FACTS => {
                let said = self.judged.as_ref();
                said.map_or_else(String::new, |j| words::facts(j, &self.reading, lang))
            }
            PRICE => {
                let said = self.judged.as_ref();
                said.map_or_else(String::new, |j| {
                    words::price(&j.estimate, &self.asked(), lang)
                })
            }
            thickness_view::TOLD => self.thickness.told(&self.reading, lang),
            ORIGIN => self.values.origin(&self.shop, &self.typing, lang),
            _ => feature::note_text(key, NOTE, self.failed.as_ref(), lang),
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            UPS => "f_make_ups_help",
            FOUND => "f_make_found_help",
            BENDS => "f_make_bends_help",
            BACK => "f_make_tube_back_help",
            check_hold::HOLD => "f_make_hold_help",
            check_hold::FREE => "f_make_hold_free_help",
            check_hold::LONGER => "f_make_hold_longer_help",
            check_hold::CLAMPINGS => "f_make_clampings_help",
            TUBE => "f_make_tube_table_help",
            PRICE => "f_make_price_help",
            LIMITS => "f_make_limits_help",
            PULL => "f_make_pull_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let held = self.process == Process::Machining && self.holding.set(key, &value);
        if held || self.thickness.set(key, &value) {
            return;
        }
        match (key, value) {
            (BODY, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.body = None;
                }
                self.picks_pull &= !active;
                self.holding.picks &= !active;
            }
            (PULL, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.pull = None;
                }
                self.picks_pull = active;
            }
            (WAY, FieldValue::Choice { selected, .. }) if selected < self.process.ways().len() => {
                self.way = selected;
                self.show_values();
            }
            (STUFF, FieldValue::Choice { selected, .. }) if selected < STUFFS.len() => {
                self.stuff = selected;
            }
            (BACK, FieldValue::Bool(on)) => self.back = on,
            (LENGTH | ANGLE, value) => {
                if let Some(change) = &mut self.change {
                    change.set(&value);
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.picks_pull {
            self.pull = crate::transformation::reference_of(item);
        } else if self.holding.picks {
            if let SelItem::Sub { name, .. } = item {
                if subject::picked(cx, item) == self.body {
                    self.holding.pick(name.clone());
                }
            }
        } else if let Some(body) = subject::picked(cx, item) {
            if self.body != Some(body) {
                self.holding.forget();
            }
            self.body = Some(body);
        }
        self.read(cx);
        Flow::Continue
    }

    fn held(&self) -> Vec<SelItem> {
        let (Some(feature), Some(found)) = (self.body, self.chosen_found()) else {
            return Vec::new();
        };
        let item = |name: &crate::naming::SubName| SelItem::Sub {
            feature,
            name: name.clone(),
        };
        found.items.iter().map(item).collect()
    }

    fn overlay(&self) -> Overlay {
        if self.thickness.is_on() && self.chosen.is_none() {
            return self.thickness.overlay(&self.reading, self.lang);
        }
        let mut out = Overlay::default();
        let Some(judged) = &self.judged else {
            return out;
        };
        match self.chosen_found() {
            Some(f) => {
                let rule = words::rule(f.finding.rule, self.lang);
                out.labels.push((f.finding.place.at, rule));
                out.points.push(f.finding.place.at);
            }
            // All at once, until one is chosen.
            None => out.shaded = judged.shaded.clone(),
        }
        let holds = self.holding.drawn(judged).into_iter().map(|l| (l, COSTLY));
        out.coloured.extend(holds);
        let shown = judged.parting.iter().map(|l| (*l, CANNOT));
        out.coloured.extend(shown);
        for (from, d, number) in &judged.arrows {
            let tip = *from + *d;
            let side = 0.12 * d.any_orthogonal_vector().normalize() * d.length();
            let back = tip - 0.25 * *d;
            for line in [[*from, tip], [tip, back + side], [tip, back - side]] {
                out.coloured.push((line, COSTLY));
            }
            if let Some(n) = number {
                out.labels.push((tip, n.to_string()));
            }
        }
        out
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            SAVE => {
                let name = format!("{} {}", self.name, tr(Lang::En, self.id()));
                cx.file_request = Some(self.report().save(&name));
            }
            TUBE_SAVE => {
                if let Some(table) = self.tube_table() {
                    let name = format!("{} {}", self.name, tr(Lang::En, "make_tube_file"));
                    cx.file_request = Some(table.save(&name));
                }
            }
            DO => match (self.change.clone(), self.body) {
                (Some(Proposal::Turn { up }), _) => self.up = up,
                (Some(change), Some(body)) => {
                    change.make(cx, body)?;
                    self.choose(None);
                }
                _ => {}
            },
            _ => {}
        }
        Ok(Flow::Continue)
    }

    /// The way chosen and the shop's values are kept for the next part.
    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        settings::keep(cx, &self.shop)?;
        if self.process == Process::Printing {
            kept_up::keep(cx, self.up);
        }
        kept_rows::remember(cx, self, &[WAY, STUFF, check_hold::HOLD]);
        Ok(Flow::Finish)
    }
}
