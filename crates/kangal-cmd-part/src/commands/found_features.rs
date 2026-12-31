// SPDX-License-Identifier: AGPL-3.0-or-later
//! Find Features (docs/design/found-features.md): the holes, pockets, bosses,
//! rounds and chamfers of the body in work in a list, and a new body in which
//! the chosen ones are ordinary features. What it makes is looked at and changed
//! as any other feature; the command itself leaves nothing in the file.

use super::own_body::{body, not_in_consumed_body, on_own_body};
use crate::body::Body;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Request, RowSign, SelFilter, SelItem,
};
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::found::{self, Found, One};
use crate::i18n::{tr, Lang};
use crate::naming::{FaceName, SubName};
use crate::progress;
use crate::units::{NumberFormat, Quantity};
use std::sync::Arc;

const ROUND: &str = "f_found_round";
const FIND: &str = "f_found_find";
const LIST: &str = "f_found_list";
const ALL: &str = "f_found_all";
const STATE: &str = "f_found_state";
const NOTE: &str = "f_found_note";

/// The rows that take a kind out, and what is of it.
const KINDS: [(&str, &[&str]); 3] = [
    (
        "f_found_holes",
        &[
            "found_hole",
            "found_tapered",
            "found_counterbored",
            "found_countersunk",
            "found_counterdrilled",
        ],
    ),
    (
        "f_found_outlines",
        &["found_pocket", "found_opening", "found_boss"],
    ),
    ("f_found_edges", &["found_round", "found_chamfer"]),
];

/// The dialog.
pub struct FoundFeaturesCommand {
    /// The body the list is of.
    input: Option<Arc<Body>>,
    /// Rounds and chamfers up to this, mm.
    round: f64,
    kinds: [bool; 3],
    found: Option<Found>,
    /// Which rows of the list become features.
    chosen: Vec<bool>,
    last: Option<usize>,
    refused: Option<&'static str>,
    held: Vec<SelItem>,
    format: NumberFormat,
    lang: Lang,
}

impl FoundFeaturesCommand {
    pub fn new(cx: &Cx) -> Self {
        FoundFeaturesCommand {
            input: None,
            round: 1.0,
            kinds: [true; 3],
            found: None,
            chosen: Vec::new(),
            last: None,
            refused: None,
            held: Vec::new(),
            format: cx.options.reading_format(),
            lang: cx.options.language,
        }
    }

    /// Takes the body in work, when it is another than before.
    fn look(&mut self, cx: &Cx) {
        let input = cx.build.input(&cx.doc, None);
        let is_same = match (&self.input, &input) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if is_same {
            return;
        }
        if let Some(body) = &input {
            // Two digits are enough.
            let most = found::largest_round(body).max(1e-3);
            let step = 10.0_f64.powf(most.log10().floor() - 1.0);
            self.round = (most / step).ceil() * step;
        }
        self.input = input;
        self.forget();
    }

    fn forget(&mut self) {
        (self.found, self.last) = (None, None);
        self.chosen.clear();
    }

    fn list(&self) -> &[One] {
        self.found.as_ref().map_or(&[], |f| &f.list)
    }

    /// The rows of the kinds asked for, by their place in the list.
    fn listed(&self) -> Vec<usize> {
        let is_on = |one: &One| {
            let mut of = KINDS.iter().zip(self.kinds);
            of.any(|((_, k), on)| on && k.contains(&one.what))
        };
        let all = self.list().iter().enumerate();
        all.filter(|(_, one)| is_on(one)).map(|(i, _)| i).collect()
    }

    /// Those that become features.
    fn going(&self) -> Vec<usize> {
        let mut all = self.listed();
        all.retain(|i| self.chosen[*i]);
        all
    }

    fn faces(&self, rows: &[usize]) -> Vec<Vec<FaceName>> {
        rows.iter().map(|i| self.list()[*i].faces.clone()).collect()
    }

    fn follow(&mut self, cx: &Cx) {
        let rows = match self.last {
            Some(i) => vec![i],
            None => self.going(),
        };
        let names = self.faces(&rows).into_iter().flatten().map(SubName::Face);
        let shape = body(cx, None).and_then(|b| cx.build.shape(b));
        self.held = shape.map_or_else(Vec::new, |shape| {
            let there = names.filter(|n| shape.resolve(n).is_ok());
            let item = |name| SelItem::Sub {
                feature: shape.owner(&name),
                name,
            };
            there.map(item).collect()
        });
    }

    /// Looks for features of `only`, or for all. `None`: stopped.
    fn search(&self, only: Option<&[Vec<FaceName>]>) -> Option<Found> {
        let input = self.input.as_ref()?;
        let mut asked = 0;
        found::find(input, self.round, only, &mut || {
            // How many there are is not known before.
            progress::part(asked, 0);
            asked += 1;
            !progress::cancelled()
        })
    }

    fn find(&mut self) {
        self.forget();
        self.found = self.search(None);
        let proved = |one: &One| one.stays.is_none();
        self.chosen = self.list().iter().map(proved).collect();
        self.refused = self.found.is_none().then_some("err_found_stopped");
    }

    /// The other way for row `i` of the list.
    fn turn(&mut self, i: usize) {
        self.last = Some(i);
        self.refused = match self.list()[i].stays {
            Some(_) => Some("err_found_stays"),
            None => {
                self.chosen[i] = !self.chosen[i];
                None
            }
        };
    }

    fn words(&self, one: &One) -> String {
        let word = |key| tr(self.lang, key);
        let mut out = match one.count {
            1 => word(one.what).to_owned(),
            n => format!("{n} × {}", word(one.what)),
        };
        for (k, size) in one.sizes.iter().enumerate() {
            let quantity = match size.is_angle {
                true => Quantity::Angle,
                false => Quantity::Length,
            };
            let value = self.format.result(quantity, size.value);
            out.push_str(if k == 0 { " " } else { ", " });
            out.push_str(&word(size.key).replacen("{}", &value, 1));
        }
        if let Some(why) = one.stays {
            out.push_str(": ");
            out.push_str(word(why));
        }
        out
    }

    /// Makes the body of `found` beside the one in work, or goes back to how the
    /// part was.
    fn make(&self, cx: &mut Cx, found: &Found) -> Result<FeatureId, &'static str> {
        let input = self.input.clone().ok_or("err_found_no_body")?;
        let old = body(cx, None).ok_or("err_found_no_body")?;
        let source = source_of(&cx.doc, old);
        let depth = cx.doc.undo_depth();
        cx.doc.checkpoint();
        match found::make(&mut cx.doc, found, &input.solid, source) {
            Ok(new) => {
                if let Some(f) = cx.doc.feature_mut(old) {
                    f.hidden = true;
                }
                cx.doc.set_in_work(new);
                Ok(new)
            }
            Err(why) => {
                cx.doc.roll_back_to(depth);
                Err(why)
            }
        }
    }
}

/// The file the solid of `body` came from, if it came from one.
fn source_of(doc: &Document, body: FeatureId) -> String {
    let members = doc.members(body);
    let of = |id: &FeatureId| match doc.feature(*id).map(|f| &f.kind) {
        Some(FeatureKind::DatumSolid(d)) => Some(d.source.clone()),
        _ => None,
    };
    members.iter().find_map(of).unwrap_or_default()
}

impl Command for FoundFeaturesCommand {
    fn id(&self) -> &'static str {
        "found_features"
    }

    fn prompt(&self) -> &'static str {
        match self.found {
            Some(_) => "prompt_found_features",
            None => "prompt_found_find",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Face),
            point: false,
            dialog: true,
        }
    }

    fn needs_body(&self) -> bool {
        true
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.look(cx);
        self.follow(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        let mut push = |key, value| out.push(Field { key, value });
        if self.input.is_some() {
            push(ROUND, FieldValue::Length(self.round));
            push(FIND, FieldValue::Button { enabled: true });
        }
        if self.found.is_some() {
            for ((key, _), on) in KINDS.into_iter().zip(self.kinds) {
                push(key, FieldValue::Bool(on));
            }
            let listed = self.listed();
            let selected = self.last.and_then(|l| listed.iter().position(|i| *i == l));
            let rows = listed.len();
            push(LIST, FieldValue::List { rows, selected });
            push(ALL, FieldValue::Button { enabled: rows > 0 });
            push(STATE, FieldValue::Text);
        }
        if self.refused.is_some() {
            push(NOTE, FieldValue::Text);
        }
        out
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            NOTE => self.refused.map_or("", |why| tr(lang, why)).to_owned(),
            STATE => {
                let of =
                    |rows: &[usize]| -> usize { rows.iter().map(|i| self.list()[*i].count).sum() };
                let (going, all) = (of(&self.going()), of(&self.listed()));
                tr(lang, "found_state")
                    .replacen("{}", &going.to_string(), 1)
                    .replacen("{}", &all.to_string(), 1)
            }
            _ => String::new(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != LIST {
            return Vec::new();
        }
        let row = |i: usize| ListRow::plain(self.words(&self.list()[i]));
        self.listed().into_iter().map(row).collect()
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<RowSign> {
        let i = self.listed().get(row).copied().filter(|_| key == LIST)?;
        match (self.list()[i].stays, self.chosen[i]) {
            (Some(_), _) => Some(RowSign::Bad),
            (None, true) => Some(RowSign::Chosen),
            (None, false) => None,
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        let row = row.filter(|_| key == LIST);
        if let Some(i) = row.and_then(|r| self.listed().get(r).copied()) {
            self.turn(i);
        }
        self.follow(cx);
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        self.refused = None;
        match value {
            FieldValue::Length(v) if key == ROUND => {
                if v.is_finite() && v > 0.0 && v != self.round {
                    self.round = v;
                    self.forget();
                }
            }
            FieldValue::Bool(on) => {
                if let Some(k) = KINDS.iter().position(|(own, _)| *own == key) {
                    (self.kinds[k], self.last) = (on, None);
                }
            }
            _ => {}
        }
        self.follow(cx);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        self.refused = None;
        match key {
            FIND => {
                self.look(cx);
                self.find();
            }
            ALL => {
                let mut able = self.listed();
                able.retain(|i| self.list()[*i].stays.is_none());
                let on = !able.iter().all(|i| self.chosen[*i]);
                able.into_iter().for_each(|i| self.chosen[i] = on);
                self.last = None;
            }
            _ => {}
        }
        self.follow(cx);
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let SelItem::Sub { name, feature } = item else {
            return Flow::Continue;
        };
        let SubName::Face(face) = name else {
            return Flow::Continue;
        };
        self.refused = if !on_own_body(cx, None, *feature) {
            Some("err_other_body")
        } else if let Some(failure) = not_in_consumed_body(cx, None, name) {
            Some(failure.key)
        } else {
            let of = |i: &usize| self.list()[*i].faces.contains(face);
            match self.listed().into_iter().find(of) {
                Some(i) => {
                    self.turn(i);
                    self.refused
                }
                None => Some("err_found_no_such"),
            }
        };
        self.follow(cx);
        Flow::Continue
    }

    fn held(&self) -> Vec<SelItem> {
        self.held.clone()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.look(cx);
        if self.input.is_none() {
            return Err("err_found_no_body");
        }
        if self.found.is_none() {
            // The list is seen before anything is made of it.
            self.find();
            self.follow(cx);
            return Err(self.refused.take().unwrap_or("err_found_look"));
        }
        let going = self.going();
        let Some(all) = self.found.as_ref().filter(|_| !going.is_empty()) else {
            return Err("err_found_none");
        };
        let id = if going.len() == all.proved() {
            self.make(cx, all)?
        } else {
            let some = self.search(Some(&self.faces(&going)));
            let some = some.ok_or("err_found_stopped")?;
            let wanted: usize = going.iter().map(|i| self.list()[*i].count).sum();
            let proved = some.list.iter().filter(|o| o.stays.is_none());
            if proved.map(|o| o.count).sum::<usize>() < wanted {
                return Err("err_found_needs");
            }
            self.make(cx, &some)?
        };
        cx.select_only(id);
        cx.committed = Some(id);
        Ok(Flow::Finish)
    }
}
