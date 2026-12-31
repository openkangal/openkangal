// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tolerance Chain (`asm_tolerance_chain`, docs/design/tolerance-chain.md):
//! the sizes that make a gap of a product, typed or taken from pairs of
//! faces, and what the gap can become: at worst, likely, and in a draw of
//! many products. Find the Chain takes the sizes from the parts and the
//! constraints themselves, round corners and with angles (space.rs); a wanted
//! gap is shared back over the sizes (share.rs). Nothing is kept in the product;
//! the table stays for the next time in this session.

mod places;
mod results;
mod share;
mod sizes;
mod space;
mod work;

use super::asm_pick::{child_of, choose, slot, Chosen};
use crate::chain_bridge::Bridge;
use crate::command::{
    more_heading, Cell, Command, Cx, Field, FieldValue, Flow, Overlay, Request, SelFilter, SelItem,
    Sheet, SheetRow,
};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_handcalc::chain::{Gap, Wanted};
use kangal_handcalc::shared::Sum;
use sizes::{Row, MADES, NAME, NOMINAL, WAYS};
use space::{Space, Wish};

const ID: &str = "asm_tolerance_chain";
/// The boxes, in the order they are filled.
const BOXES: [&str; 4] = [
    "f_chain_gap_from",
    "f_chain_gap_to",
    "f_chain_size_from",
    "f_chain_size_to",
];
const MEASURE: &str = "f_chain_measure";
const MEASURES: &[&str] = &["chain_distance", "chain_angle"];
const MODEL: &str = "f_chain_model";
const FIND: &str = "f_chain_find";
const FOUND: &str = "f_chain_found";
const GENERAL: &str = "f_chain_general";
const ZONE: &str = "f_chain_zone";
const PLAY: &str = "f_chain_play";
const PLAYS: &[&str] = &["chain_play_none", "chain_play_full"];
const SIZES: &str = "f_chain_sizes";
const ADD: &str = "f_chain_add";
const REMOVE: &str = "f_chain_remove";
const CLEAR: &str = "f_chain_clear";
const LEAST: &str = "f_chain_least";
const GREATEST: &str = "f_chain_greatest";
const SHARE_BY: &str = "f_chain_share_by";
const SHARES: &[&str] = &["chain_share_worst", "chain_share_likely"];
const SHARE: &str = "f_chain_share";
const SHARE_TAKE: &str = "f_chain_share_take";
const NOMINAL_GAP: &str = "f_chain_nominal";
const WORST: &str = "f_chain_worst";
const LIKELY: &str = "f_chain_likely";
const DRAW: &str = "f_chain_drawn";
const BENT: &str = "f_chain_bent";
const RESTS: &str = "f_chain_rests";
const SAVE: &str = "f_chain_save";
/// Which product the kept table is of.
const OF: &str = "of";
const COLUMNS: [&str; 7] = [
    "chain_col_name",
    "chain_col_way",
    "chain_col_size",
    "chain_col_tolerance",
    "chain_col_made",
    "chain_col_share",
    "chain_col_proposed",
];

#[derive(Default)]
pub struct ToleranceChain {
    /// The two sides of the gap, then of the size being taken.
    picked: [Option<Chosen>; 4],
    active: usize,
    rows: Vec<Row>,
    chosen: Option<usize>,
    wanted: Wanted,
    gap: Option<Gap>,
    format: NumberFormat,
    lang: Lang,
    refused: Option<&'static str>,
    /// The angle between the two is the gap.
    angle: bool,
    wish: Wish,
    /// The chain found from the constraints, or in words why there is none.
    space: Option<Result<Space, String>>,
    /// The parts are pushed to the bad side in their joints.
    pushed: bool,
    /// How far that lets the gap go: in the middle and with the loosest sizes; or
    /// what holds it nowhere.
    play: Option<Result<[f64; 2], String>>,
    share_by: Sum,
}

impl ToleranceChain {
    pub fn new() -> Self {
        Self::default()
    }

    /// What the gap is measured in.
    fn quantity(&self) -> Q {
        match self.angle {
            true => Q::Angle,
            false => Q::Length,
        }
    }

    /// The angle between the two sides in the model, 0 to a half turn.
    fn angle_in_model(&self) -> Option<Result<f64, &'static str>> {
        let [a, b] = [0, 1].map(|i| self.picked[i].as_ref().and_then(|c| c.element));
        let (a, b) = (a?.direction(), b?.direction());
        let both = a.zip(b).ok_or("err_asm_angle_types");
        Some(both.map(|(a, b)| a.cross(b).length().atan2(a.dot(b))))
    }

    /// The way across the gap and its width in the model; `None` for an angle.
    fn in_model(&self) -> Option<Result<(DVec3, f64), &'static str>> {
        if self.angle {
            return None;
        }
        let [a, b] = [0, 1].map(|i| self.picked[i].as_ref().and_then(|c| c.element));
        let (a, b) = (a?, b?);
        let way = places::way(&a, &b);
        Some(way.and_then(|way| Ok((way, places::along(&a, &b, way)?))))
    }

    /// Works the chain out again and keeps the table for the next time.
    fn changed(&mut self, cx: &mut Cx) {
        self.compute();
        let edit = |key, text| (key, FieldValue::Edit, text);
        // What was found is found again; the rest was typed.
        let typed = self.rows.iter().filter(|r| r.found.is_none());
        let typed: Vec<String> = typed.map(|r| self.line(r)).collect();
        let mut kept = vec![
            edit(OF, cx.doc.state.name.clone()),
            edit(SIZES, typed.join("\n")),
            edit(GENERAL, self.half(self.wish.general)),
            edit(ZONE, self.half(self.wish.zone)),
        ];
        if !self.angle {
            kept.push(edit(LEAST, self.limit(self.wanted.least)));
            kept.push(edit(GREATEST, self.limit(self.wanted.greatest)));
        }
        cx.memory.rows.insert(ID, kept);
    }

    /// The table as it was left in this product.
    fn recall(&mut self, cx: &mut Cx) {
        let kept = cx.memory.rows.get(ID).cloned().unwrap_or_default();
        let of = kept.iter().find(|(key, ..)| *key == OF);
        if of.is_some_and(|(.., name)| *name == cx.doc.state.name) {
            for (key, _, text) in &kept {
                let _ = self.set_text(cx, key, text);
            }
        }
    }

    fn lines(&self) -> String {
        let lines: Vec<String> = self.rows.iter().map(|r| self.line(r)).collect();
        lines.join("\n")
    }

    fn line(&self, r: &Row) -> String {
        r.line(self.quantity(), &self.format)
    }

    fn limit(&self, v: Option<f64>) -> String {
        v.map_or_else(String::new, |v| self.format.number(self.quantity(), v))
    }

    /// A name no size has yet: `name`, else with a number.
    fn free_name(&self, name: &str) -> String {
        let taken = |n: &str| self.rows.iter().any(|r| r.name == n);
        if !name.is_empty() && !taken(name) {
            return name.to_owned();
        }
        let base = match name {
            "" => tr(self.lang, "chain_size"),
            name => name,
        };
        let mut n = 1 + usize::from(!name.is_empty());
        while taken(&format!("{base} {n}")) {
            n += 1;
        }
        format!("{base} {n}")
    }

    fn put(&mut self, row: Row) {
        self.rows.push(row);
        self.chosen = Some(self.rows.len() - 1);
    }

    /// The size between the two elements picked for it: along the way across
    /// the gap when that is known, and with the sign it has going from the
    /// first to the second.
    fn take_size(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let (Some(from), Some(to)) = (self.picked[2].take(), self.picked[3].take()) else {
            return Ok(());
        };
        if self.angle {
            return Err("err_chain_angle_sizes");
        }
        let (Some(a), Some(b)) = (from.element, to.element) else {
            return Err("err_asm_pick_element");
        };
        let (far, adds) = match self.in_model() {
            Some(gap) => {
                let far = places::along(&a, &b, gap?.0)?;
                (far.abs(), far >= 0.0)
            }
            None => (places::along(&a, &b, places::way(&a, &b)?)?.abs(), true),
        };
        // A size of one part has its name.
        let part = child_of(cx, &from).filter(|c| child_of(cx, &to) == Some(*c));
        let part = part.and_then(|c| cx.doc.product()?.component(c));
        let name = self.free_name(part.map_or("", |c| &c.instance));
        self.put(Row::new(name, far, adds));
        Ok(())
    }
}

impl Command for ToleranceChain {
    fn id(&self) -> &'static str {
        ID
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            0 | 1 => "prompt_chain_gap",
            _ => "prompt_chain_size",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::AsmElement),
            point: false,
            dialog: true,
        }
    }

    fn needs_view(&self) -> bool {
        false
    }

    fn held(&self) -> Vec<SelItem> {
        let picked = self.picked.iter().flatten();
        picked.map(|c| c.item.clone()).collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        cx.chain = Bridge::default();
        self.sync(cx);
        self.recall(cx);
        for item in cx.selection.clone() {
            if self.active < 2 {
                self.pick(cx, &item);
            }
        }
        self.refused = None;
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        self.take_found(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        let mut row = |key, value| out.push(Field { key, value });
        let boxed = |i: usize| slot(self.picked[i].as_ref(), self.active == i);
        row(BOXES[0], boxed(0));
        row(BOXES[1], boxed(1));
        let measure = FieldValue::Choice {
            options: MEASURES,
            selected: usize::from(self.angle),
        };
        row(MEASURE, measure);
        let both = self.picked[0].is_some() && self.picked[1].is_some();
        if both {
            row(MODEL, FieldValue::Text);
        }
        row(GENERAL, FieldValue::Edit);
        row(ZONE, FieldValue::Edit);
        row(FIND, FieldValue::Button { enabled: both });
        if self.space.is_some() {
            row(FOUND, FieldValue::Text);
        }
        if self.found().is_some_and(|s| s.chain.joints().count() > 0) {
            let play = FieldValue::Choice {
                options: PLAYS,
                selected: usize::from(self.pushed),
            };
            row(PLAY, play);
        }
        row(BOXES[2], boxed(2));
        row(BOXES[3], boxed(3));
        let table = FieldValue::Table {
            rows: self.rows.len(),
            selected: self.chosen,
        };
        row(SIZES, table);
        let button = |enabled| FieldValue::Button { enabled };
        row(ADD, button(true));
        row(REMOVE, button(!self.rows.is_empty()));
        row(LEAST, FieldValue::Edit);
        row(GREATEST, FieldValue::Edit);
        if self.gap.is_some() {
            for key in [NOMINAL_GAP, WORST, LIKELY, DRAW] {
                row(key, FieldValue::Text);
            }
            if self.bent_text(self.lang).is_some() {
                row(BENT, FieldValue::Text);
            }
            row(RESTS, FieldValue::Text);
            if !self.wanted.is_none() {
                let by = FieldValue::Choice {
                    options: SHARES,
                    selected: usize::from(self.share_by == Sum::Likely),
                };
                row(SHARE_BY, by);
                row(SHARE, button(true));
                let any = self.rows.iter().any(|r| r.proposed.is_some());
                row(SHARE_TAKE, button(any));
            }
        }
        out.push(more_heading());
        for (key, enabled) in [(SAVE, self.gap.is_some()), (CLEAR, !self.rows.is_empty())] {
            out.push(Field {
                key,
                value: button(enabled),
            });
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let FieldValue::Choice { selected, .. } = value {
            match key {
                MEASURE if (selected == 1) != self.angle => {
                    self.angle = selected == 1;
                    self.wanted = Wanted::default();
                    self.forget();
                }
                PLAY => self.pushed = selected == 1,
                SHARE_BY => {
                    self.share_by = [Sum::Worst, Sum::Likely][selected.min(1)];
                    self.rows.iter_mut().for_each(|r| r.proposed = None);
                }
                _ => return,
            }
            return self.compute();
        }
        let at = BOXES.iter().position(|b| *b == key);
        if let (Some(i), FieldValue::Slot { filled, active }) = (at, value) {
            if active {
                self.active = i;
            } else if filled.is_none() {
                self.picked[i] = None;
                if i < 2 {
                    self.forget();
                    self.compute();
                }
            }
        }
    }

    fn sheet(&self, _key: &str) -> Sheet {
        let words = |keys: [&str; 2]| keys.map(|k| tr(self.lang, k).to_owned());
        let gap = self.quantity();
        let row = |(i, r): (usize, &Row)| {
            let share = self.gap.as_ref().and_then(|g| g.shares.get(i));
            let share = share.map_or_else(String::new, |s| {
                format!("{} %", crate::command::number_text(100.0 * s, 1))
            });
            // What the model says is changed in the model.
            let free = r.found.is_none();
            let effect = r.effect(gap, &self.format, self.lang);
            let proposed = r.proposed.map_or_else(String::new, |t| {
                sizes::deviations_text(t, -t, r.quantity, &self.format)
            });
            SheetRow::of(vec![
                Cell::typed(&r.name, true),
                match r.way(gap) {
                    Some(_) => Cell::chosen(effect, words(WAYS), free),
                    None => Cell::typed(effect, free),
                },
                Cell::typed(r.nominal(&self.format), free),
                Cell::typed(&r.tolerance, true),
                Cell::chosen(tr(self.lang, r.made()), words(MADES), true),
                Cell::text(share),
                Cell::text(proposed),
            ])
        };
        Sheet {
            columns: COLUMNS.map(|c| tr(self.lang, c).to_owned()).into(),
            rows: self.rows.iter().enumerate().map(row).collect(),
        }
    }

    fn cell_refusal(&self, _key: &str, (row, column): (usize, usize)) -> Option<&'static str> {
        let found = self.rows.get(row)?.found.is_some();
        (found && [sizes::WAY, NOMINAL].contains(&column)).then_some("err_chain_from_model")
    }

    fn takes_number(&self, key: &str, cell: Option<(usize, usize)>) -> bool {
        match cell {
            Some((_, column)) => [sizes::WAY, NOMINAL, sizes::TOLERANCE].contains(&column),
            None => [LEAST, GREATEST, GENERAL, ZONE].contains(&key),
        }
    }

    fn set_cell(
        &mut self,
        cx: &mut Cx,
        _key: &str,
        (row, column): (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        let Some(r) = self.rows.get(row) else {
            return Ok(());
        };
        // A number left as it is shown keeps the decimals it has.
        if column == NOMINAL && text.trim() == r.nominal(&self.format) {
            return Ok(());
        }
        let same = |(i, o): (usize, &Row)| i != row && o.name == text.trim();
        if column == NAME && self.rows.iter().enumerate().any(same) {
            return Err("err_chain_same_name");
        }
        let typed = r.typed(column, text, self.quantity(), &self.format)?;
        self.rows[row] = typed;
        self.changed(cx);
        Ok(())
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == SIZES {
            self.chosen = row.filter(|i| *i < self.rows.len());
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        match choose(cx, item) {
            Ok((chosen, _)) => {
                self.picked[self.active] = Some(chosen);
                if self.active < 2 {
                    self.forget();
                }
            }
            Err(why) => {
                self.refused = Some(why);
                return Flow::Continue;
            }
        }
        self.active = (self.active + 1).min(3);
        let in_model = match self.angle {
            true => self.angle_in_model().and_then(Result::err),
            false => self.in_model().and_then(Result::err),
        };
        if let Some(why) = in_model {
            // The second side does not face the first: another is asked for.
            self.refused = Some(why);
            self.picked[1] = None;
            self.active = 1;
        } else if self.picked[3].is_some() {
            self.refused = self.take_size(cx).err();
            self.active = 2;
        }
        self.changed(cx);
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            ADD => {
                let row = Row::new(self.free_name(""), 0.0, true);
                self.put(row);
            }
            REMOVE => {
                let last = self.rows.len().checked_sub(1);
                if let Some(i) = self.chosen.or(last) {
                    self.rows.remove(i);
                }
                self.chosen = None;
            }
            CLEAR => {
                self.rows.clear();
                self.space = None;
            }
            FIND => {
                self.order(cx)?;
                return Ok(Flow::Continue);
            }
            SHARE => {
                self.share()?;
                return Ok(Flow::Continue);
            }
            SHARE_TAKE => self.take_shares(),
            SAVE => cx.file_request = Some(self.table().save("tolerance chain")),
            _ => return Ok(Flow::Continue),
        }
        self.changed(cx);
        Ok(Flow::Continue)
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            MODEL => return self.model_text(lang),
            SIZES => return self.lines(),
            LEAST => return self.limit(self.wanted.least),
            GREATEST => return self.limit(self.wanted.greatest),
            GENERAL => return self.half(self.wish.general),
            ZONE => return self.half(self.wish.zone),
            FOUND => return self.found_text(lang),
            _ => {}
        }
        self.result_text(key, lang)
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let read = |text: &str, q: Q| match text.trim() {
            "" => Ok(None),
            t => {
                let v = self.format.parse_quantity(q, &t.replace(',', "."));
                v.map(Some).map_err(|_| "err_chain_number")
            }
        };
        let limit = |text: &str| read(text, self.quantity());
        let half = |text: &str| match read(text, Q::Length)? {
            Some(v) if v < 0.0 || !v.is_finite() => Err("err_chain_number"),
            v => Ok(v.filter(|v| *v > 0.0)),
        };
        match key {
            SIZES => {
                self.rows = sizes::read(text, self.quantity(), &self.format)?;
                self.space = None;
            }
            // They count when the chain is found the next time.
            GENERAL => self.wish.general = half(text)?,
            ZONE => self.wish.zone = half(text)?,
            LEAST | GREATEST => {
                let mut wanted = self.wanted;
                match key {
                    LEAST => wanted.least = limit(text)?,
                    _ => wanted.greatest = limit(text)?,
                }
                if let (Some(l), Some(g)) = (wanted.least, wanted.greatest) {
                    if l > g {
                        return Err("err_chain_limits");
                    }
                }
                self.wanted = wanted;
            }
            _ => return Ok(()),
        }
        self.changed(cx);
        Ok(())
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            SIZES => "f_chain_sizes_help",
            LIKELY => "f_chain_likely_help",
            FIND => "f_chain_find_help",
            GENERAL => "f_chain_general_help",
            ZONE => "f_chain_zone_help",
            PLAY => "f_chain_play_help",
            SHARE => "f_chain_share_help",
            k if k == BOXES[2] || k == BOXES[3] => "f_chain_size_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn overlay(&self) -> Overlay {
        let mut o = Overlay::default();
        let from = self.picked[0].as_ref().and_then(|c| c.element);
        if let (Some(from), Some(Ok((way, far)))) = (from, self.in_model()) {
            let a = places::point(&from);
            let b = a + way * far;
            o.points.extend([a, b]);
            if far.abs() > 1e-9 {
                o.lines.push([a, b]);
                o.labels.push(((a + b) / 2.0, self.mm(far)));
            }
        }
        o
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
