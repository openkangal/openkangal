// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands that make a restraint, a load or a local mesh size
//! (docs/design/analysis-document.md, "Commands"). One dialog: a box of
//! faces (for a local size also edges; none for a load on the whole body)
//! and the rows of what it makes (analysis_values.rs). Clicking a face
//! again takes it out. The faces are kept by their persistent names. A
//! restraint or load goes into the study chosen in the Case list, which is the
//! current one or, when that cannot take it, the one the person clicks; a local
//! size goes into the mesh of the current study.

use super::analysis_cases::{Cases, KEY as CASES};
use super::analysis_load_table::LoadTable;
use super::analysis_marks::Marks;
use super::analysis_typed_rows::TypedRows;
use super::analysis_values::{quantity_of, What};
use super::given_courses::LoadCourses;
use super::given_values::GivenBy;
use super::lamp_file;
use super::place_rows::{self, PlaceRows};
use super::study_feeds;
use crate::analysis::{self, Analysis, FacesNeeded, Item, ItemId, Study, Support};
use crate::analysis_bodies::is_structure;
use crate::analysis_session::{item_of_support, pick_of_support, support_of, supports_now};
use crate::analysis_symbols::glyphs_on;
use crate::command::{
    Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, SelItem, Symbol,
};
use crate::i18n::{tr, Lang};
use crate::units::Quantity;

const FACES: &str = "f_ana_faces";
const GROUPS: &str = "f_ana_groups";
/// Which study does not take it.
const NOT_FOR: &str = "f_ana_not_for";
/// The edges along which a heat moves.
const WAY: &str = "f_ana_spot_way";

pub struct OnFaces {
    what: What,
    /// The command that runs; what it makes can change its kind (a pressure
    /// given as a force), not this.
    id: &'static str,
    /// What is edited; `None` makes a new one.
    editing: Option<ItemId>,
    supports: Vec<Support>,
    /// The named groups whose faces it stands on too.
    groups: Marks,
    /// The faces picked and those of the groups.
    all: Vec<Support>,
    refused: Option<&'static str>,
    /// Why it cannot act on the faces chosen.
    problem: Option<&'static str>,
    /// The study it goes into; of what is edited, the one it is in.
    cases: Cases,
    /// How the restraint or load looks on its faces.
    symbol: Option<Symbol>,
    /// Of a load: its values over time, and whether time runs in the study.
    table: LoadTable,
    over_time: bool,
    /// It is a drop or an impact: loads come by factors, and supports may move.
    in_blow: bool,
    /// The calculated bearing its values come from.
    given: GivenBy,
    /// Of a load: what it follows of a Flow Network.
    courses: LoadCourses,
    /// Of a described load: the table typed for it.
    typed: TypedRows,
    /// Of a load: how it differs from place to place, and whether the study
    /// knows that.
    place: PlaceRows,
    by_place: bool,
    lang: Lang,
}

/// Can `what` stand in `study`?
fn fits(what: What, study: &Study) -> bool {
    match what {
        What::Load(l) => study.takes_load(&l),
        What::Restraint(r) => study.takes_restraint(&r),
        What::Size(_) => true,
    }
}

/// What the values of `what` measure where it differs from place to place.
fn varies_in(what: What) -> Quantity {
    let own = match what {
        What::Load(l) => l.varies_in(),
        _ => None,
    };
    own.unwrap_or(Quantity::Real)
}

/// Can `what` differ from place to place in `study`?
fn knows_places(what: What, study: &Study) -> bool {
    matches!(what, What::Load(l) if study.takes_values_by_place(&l))
}

impl OnFaces {
    /// The dialog that makes things like `what`, starting with its values.
    pub fn new(what: What) -> Self {
        OnFaces {
            what,
            id: what.command(),
            editing: None,
            supports: Vec::new(),
            groups: Marks::default(),
            all: Vec::new(),
            refused: None,
            problem: None,
            cases: Cases::default(),
            symbol: None,
            table: LoadTable::default(),
            over_time: false,
            in_blow: false,
            given: GivenBy::default(),
            courses: LoadCourses::default(),
            typed: TypedRows::default(),
            place: PlaceRows::of(None, varies_in(what)),
            by_place: false,
            lang: Lang::default(),
        }
    }

    /// Takes over item `id` of `a`, when it is one this command makes.
    fn load(&mut self, a: &Analysis, id: ItemId) {
        let study = a.studies.iter().find(|s| s.holds(id));
        let restraint = study.and_then(|s| s.restraints.iter().find(|i| i.id == id));
        let load = study.and_then(|s| s.loads.iter().find(|i| i.id == id));
        let mut sizes = a.meshes.iter().flat_map(|m| &m.local_sizes);
        let size = sizes.find(|i| i.id == id);
        let found = (restraint.map(|i| (i.supported(), What::Restraint(i.what))))
            .or(load.map(|i| (i.supported(), What::Load(i.what))))
            .or(size.map(|i| (i.supported(), What::Size(i.what))));
        let Some((on, what)) = found.filter(|f| f.1.command() == self.id) else {
            return;
        };
        (self.editing, self.supports, self.what) = (Some(id), on.supports.to_vec(), what);
        self.groups.mark_only(on.groups);
        self.table = (load.map(LoadTable::of))
            .or(restraint.map(LoadTable::of))
            .unwrap_or_default();
        self.typed = load.map_or_else(TypedRows::default, TypedRows::of);
        self.place = PlaceRows::of(load.and_then(|l| l.varies.as_ref()), varies_in(what));
        if let Some(study) = study {
            self.cases.choose(study.id);
            self.given.load(study.given_to(id));
            self.courses.load(study, id);
        }
    }

    /// The symbol of the restraint or load as it stands, which takes the
    /// place of the kept one of what is edited, and whether it can act so.
    fn draw(&mut self, cx: &Cx) {
        if let Some(a) = cx.doc.analysis() {
            let groups = a.groups.iter().map(|g| (g.id, g.name.clone()));
            self.groups.set_rows(groups.collect());
            self.all = a.with_groups(&self.supports, self.groups.marked());
            let study = self.cases.chosen().and_then(|id| a.study(id));
            self.over_time = study.is_some_and(|s| s.kind.about().over_time);
            self.in_blow = study.is_some_and(|s| s.kind.blow().is_some());
            let what = self.what;
            self.by_place = study.is_some_and(|s| knows_places(what, s));
            self.given.follow(a, study, self.what);
            self.courses.follow(a, study, self.what);
        }
        let source = cx.analysis.source.as_ref();
        let body = self.body(cx);
        let first = self.all.first().map(Support::shown);
        let solid = source.and_then(|s| s.solid(first.or(body)));
        self.problem = solid.and_then(|s| self.what.problem(s, &self.all));
        // A choice in the rows can make it one the study does not know.
        let study = cx.doc.analysis().zip(self.cases.chosen());
        let study = study.and_then(|(a, id)| a.study(id));
        if matches!(self.what, What::Restraint(r) if r.only_presses() == Some(true))
            && study.is_some_and(|s| !fits(self.what, s))
        {
            self.problem = Some("err_ana_only_presses");
        }
        if matches!(self.what, What::Restraint(r) if r.is_of_point())
            && study.is_some_and(|s| !fits(self.what, s))
        {
            self.problem = Some("err_ana_from_point");
        }
        if self.is_varied() && study.is_some_and(|s| !knows_places(self.what, s)) {
            self.problem = Some("err_ana_not_by_place");
        }
        self.symbol = self.what.glyph().map(|glyph| Symbol {
            item: self.editing.map(analysis::item),
            kind: glyph.kind(),
            lines: source.map_or_else(Vec::new, |s| glyphs_on(s, body, &self.all, glyph)),
        });
    }

    /// The body the faces belong to: that of the mesh of the chosen study;
    /// none when several are analysed, which all can be picked.
    fn body(&self, cx: &Cx) -> Option<crate::doc::FeatureId> {
        let a = cx.doc.analysis()?;
        let study = a.study(self.cases.chosen()?)?;
        a.mesh_of(study).body
    }

    /// Can a face of the solid shown under `shown` be taken?
    fn takes(&self, cx: &Cx, shown: crate::doc::FeatureId) -> bool {
        let Some(a) = cx.doc.analysis() else {
            return false;
        };
        if is_structure(a) {
            return a.body_shown(shown).is_some_and(|b| b.on);
        }
        let solid = (cx.analysis.source.as_ref()).and_then(|s| s.solid(self.body(cx)));
        solid.is_some_and(|s| s.feature == shown)
    }

    /// Does it differ from place to place?
    fn is_varied(&self) -> bool {
        let can = matches!(self.what, What::Load(l) if l.varies_in().is_some());
        can && self.place.own().is_some()
    }

    /// Takes a row of how it differs from place to place; false: it is none.
    fn place_set(&mut self, key: &str, value: &FieldValue) -> bool {
        let What::Load(load) = &mut self.what else {
            return false;
        };
        let even = self.place.own().is_none();
        if load.varies_in().is_none() || !self.place.set(key, value) {
            return false;
        }
        if even && self.place.own().is_some() {
            place_rows::begin(load);
        }
        true
    }

    /// Puts the item into `a`.
    fn store(&self, a: &mut Analysis) {
        fn put<T>(list: &mut Vec<Item<T>>, new: Item<T>) {
            match list.iter_mut().find(|i| i.id == new.id) {
                Some(old) => *old = new,
                None => list.push(new),
            }
        }
        let (id, name) = match self.editing {
            Some(id) => {
                let name = a.name_of(id).unwrap_or_default().to_owned();
                (id, name)
            }
            None => a.name_new(self.what.base()),
        };
        let on = (self.supports.clone(), self.groups.marked().to_vec());
        fn item<T>(
            id: ItemId,
            name: String,
            (supports, groups): (Vec<Support>, Vec<ItemId>),
            what: T,
        ) -> Item<T> {
            Item {
                id,
                name,
                supports,
                groups,
                what,
                over_time: Vec::new(),
                rows: Vec::new(),
                varies: None,
            }
        }
        // What is edited stays in its study and mesh.
        let Some(study) = self.cases.chosen().and_then(|id| a.study(id)) else {
            return;
        };
        let holder = (a.meshes.iter()).find(|m| m.local_sizes.iter().any(|l| l.id == id));
        let (study, on_mesh, holder) = (study.id, study.mesh, holder.map(|m| m.id));
        // A size for a study without a mesh gives it one.
        let mesh = match (self.what, holder) {
            (_, Some(mesh)) => mesh,
            (What::Size(_), None) => a.mesh_to_edit(study).unwrap_or(on_mesh),
            _ => on_mesh,
        };
        let study = a.study_mut(study);
        match (self.what, study) {
            (What::Restraint(r), Some(s)) => {
                let new = Item {
                    over_time: self.table.clone().into_restraint(r),
                    ..item(id, name, on, r)
                };
                put(&mut s.restraints, new);
                s.give(id, self.given.given());
            }
            (What::Load(l), Some(s)) => {
                let over_time = self.table.clone().into_load(l);
                let new = Item {
                    over_time,
                    rows: self.typed.clone().into_load(l),
                    varies: self.place.own().filter(|_| self.is_varied()).cloned(),
                    ..item(id, name, on, l)
                };
                put(&mut s.loads, new);
                s.give(id, self.given.given());
                s.give_courses(id, self.courses.inputs());
            }
            (What::Size(size), _) => {
                if let Some(m) = a.mesh_mut(mesh) {
                    put(&mut m.local_sizes, item(id, name, on, size));
                }
            }
            _ => {}
        }
    }
}

impl Command for OnFaces {
    fn id(&self) -> &'static str {
        self.id
    }

    fn prompt(&self) -> &'static str {
        if self.all.is_empty() {
            self.what.empty_prompt()
        } else if !self.what.has_values() {
            "prompt_ana_ok"
        } else {
            "prompt_ana_values"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: self.what.filter(),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.lang = cx.options.language;
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        self.cases = Cases::taking(cx, |s| fits(self.what, s));
        if self.cases.is_empty() {
            return Err(self.what.no_case());
        }
        let mesh = crate::analysis_state::current_mesh(a, &cx.analysis);
        if let What::Size(own) = &mut self.what {
            // Half the size of the rest: finer without a value typed.
            let source = cx.analysis.source.as_ref();
            let solid = source.and_then(|s| s.solid(mesh.body));
            let size = solid.map_or(1.0, |s| crate::analysis_case::size_of(mesh, s));
            own.size = size / 2.0;
            if let Some(layers) = &mut own.layers {
                // Three of them end about where the usual elements begin.
                layers.first = size / 6.0;
            }
        }
        if let Some(id) = cx.analysis.edit.take() {
            self.groups
                .set_rows(a.groups.iter().map(|g| (g.id, g.name.clone())).collect());
            self.load(a, id);
            self.supports = supports_now(cx, &self.supports);
        }
        self.draw(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let way = self.what.has_way();
        let filled = |edges: Option<bool>| {
            let mut own = self.supports.iter();
            let first = own.find(|s| edges.is_none_or(|e| s.edge.is_some() == e))?;
            let more = own.filter(|s| edges.is_none_or(|e| s.edge.is_some() == e));
            Some(match more.count() {
                0 if first.edge.is_none() => pick_of_support(first),
                n => Pick::Several(n + 1),
            })
        };
        let mut out = Vec::new();
        if self.editing.is_none() && !matches!(self.what, What::Size(_)) {
            self.cases.push_field(&mut out);
            if self.cases.refusing().is_some() {
                out.push(Field {
                    key: NOT_FOR,
                    value: FieldValue::Text,
                });
            }
        }
        if self.what.needs() != FacesNeeded::None {
            out.push(Field {
                key: FACES,
                value: FieldValue::Slot {
                    filled: filled(way.then_some(false)),
                    active: true,
                },
            });
        }
        if way {
            // Both are open: a click on an edge goes here.
            out.push(Field {
                key: WAY,
                value: FieldValue::Slot {
                    filled: filled(Some(true)),
                    active: true,
                },
            });
        }
        if self.what.needs() != FacesNeeded::None && !self.groups.is_empty() {
            out.push(Field {
                key: GROUPS,
                value: self.groups.field(),
            });
        }
        self.given.push_rows(&mut out);
        self.courses.push_rows(&mut out);
        let own = self.what.rows(&self.all).into_iter();
        // The table or formula has the values; the number says how many times.
        let varied = self.is_varied();
        let own = own.filter(|f| !varied || !place_rows::stands_for(f.key));
        out.extend(own.filter(|f| !self.given.hides(f.key) && !self.courses.hides(f.key)));
        if let What::Load(load) = self.what {
            let given = self.given.given().is_some() || self.courses.is_some();
            if let Some(times) = place_rows::times(&load).filter(|_| varied && !given) {
                out.push(Field {
                    key: place_rows::TIMES,
                    value: FieldValue::Number(times),
                });
            }
            if varied || self.by_place && !given {
                self.place.push_rows(&mut out);
            }
        }
        let over_time = self.over_time && self.given.given().is_none() && !self.courses.is_some();
        match self.what {
            What::Load(l) if over_time && (self.in_blow || !l.scales_over_time()) => {
                self.table.push_rows(l, &mut out);
            }
            What::Restraint(r) if self.in_blow => self.table.push_moved(r, &mut out),
            _ => {}
        }
        if let What::Load(l) = self.what {
            lamp_file::push_rows(l, &mut out);
            self.typed.push_rows(l, &mut out);
        }
        if let Some(why) = self.problem {
            out.push(Field {
                key: "f_ana_problem",
                value: FieldValue::Info(why),
            });
        }
        out
    }

    fn field_quantity(&self, key: &str) -> Option<Quantity> {
        quantity_of(key).or_else(|| study_feeds::quantity_of(key))
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        if key == FACES || key == WAY {
            // Without anything it is emptied, active or not: that is what a click
            // on the active box and a new list of names send.
            if matches!(value, FieldValue::Slot { filled: None, .. }) {
                let apart = self.what.has_way();
                (self.supports).retain(|s| apart && s.edge.is_some() != (key == WAY));
            }
        } else if let (place_rows::TIMES, FieldValue::Number(v)) = (key, value) {
            if let What::Load(l) = &mut self.what {
                place_rows::set_times(l, v);
            }
        } else if !self.place_set(key, &value)
            && !self.given.set(key, &value)
            && !self.courses.set(key, &value)
        {
            self.what.set(key, value);
            self.place.measure(varies_in(self.what));
        }
        self.draw(cx);
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if let (NOT_FOR, Some(study)) = (key, self.cases.refusing()) {
            return tr(lang, "ana_not_for").replacen("{}", study, 1);
        }
        match self.what {
            What::Load(l) => {
                let own = self.table.text(l, key);
                own.or_else(|| self.typed.text(l, key))
                    .or_else(|| self.place.text(key))
                    .unwrap_or_default()
            }
            What::Restraint(_) => self.table.text_moved(key).unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match self.what {
            What::Load(l) => {
                if let Some((lamp, rows)) = lamp_file::opened(l, key, text)? {
                    self.typed.set_text(lamp, key, &rows)?;
                    self.what = What::Load(lamp);
                    return Ok(());
                }
                self.table.set_text(l, key, text)?;
                self.place.set_text(key, text)?;
                self.typed.set_text(l, key, text)
            }
            What::Restraint(r) => self.table.set_moved(r, key, text),
            _ => Ok(()),
        }
    }

    fn chart(&self, key: &str) -> Chart {
        match self.what {
            What::Load(l) => (self.typed.chart(l, key, self.lang))
                .unwrap_or_else(|| self.table.chart(l, self.lang)),
            _ => Chart::default(),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        lamp_file::press(cx, key);
        self.what.press(key);
        self.draw(cx);
        Ok(Flow::Continue)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            GROUPS => self.groups.list(),
            key => {
                let own = self.given.list(key, self.lang);
                let own = own.or_else(|| self.courses.list(key, self.lang));
                own.unwrap_or_else(|| self.cases.rows())
            }
        }
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<crate::command::RowSign> {
        (key == GROUPS).then(|| self.groups.sign(row)).flatten()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            CASES => self.cases.select(row),
            GROUPS => self.groups.click(row),
            key if self.given.select(key, row) || self.courses.select(key, row) => {}
            _ => return,
        }
        self.draw(cx);
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let Some(support) = support_of(cx, item) else {
            return Flow::Continue;
        };
        if !self.takes(cx, support.shown()) {
            self.refused = Some("err_ana_other_body");
            return Flow::Continue;
        }
        match self.supports.iter().position(|s| s.is_same(&support)) {
            Some(i) => {
                self.supports.remove(i);
            }
            None => self.supports.push(support),
        }
        self.draw(cx);
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn held(&self) -> Vec<SelItem> {
        self.all.iter().map(item_of_support).collect()
    }

    fn overlay(&self) -> Overlay {
        Overlay {
            symbols: self.symbol.iter().cloned().collect(),
            ..Overlay::default()
        }
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        let bare = self
            .all
            .iter()
            .all(|s| self.what.has_way() && s.edge.is_some())
            && self.what.needs() == FacesNeeded::Some;
        let table = match self.what {
            What::Load(l) => self.table.fits(l),
            _ => true,
        };
        let lacking = match self.what {
            What::Load(l) => self.typed.problem(l),
            _ => None,
        };
        Some(match self.problem.or(lacking) {
            _ if self.cases.refusing().is_some() => Err("err_ana_choose_case"),
            _ if bare => Err(self.what.empty_prompt()),
            None if !table => Err("err_ana_table_values"),
            None if self.is_varied() && !self.place.fits() => Err(place_rows::BAD),
            Some(why) => Err(why),
            None => Ok(()),
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.ok_ready().unwrap_or(Ok(()))?;
        let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
        self.store(&mut next);
        super::analysis_setup::write(cx, next);
        // The tree goes on in the study it went into.
        cx.analysis.current = self.cases.chosen();
        Ok(Flow::Finish)
    }
}
