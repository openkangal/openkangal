// SPDX-License-Identifier: AGPL-3.0-or-later
//! Exploded View in Steps (`asm_taking_apart`, docs/design/taking-apart.md):
//! the ways of taking a product apart that are kept with it. Steps are made by
//! hand or found from what stands in the way of what, and shown by a slider or
//! played, both ways.
//!
//! As in Simulation, the placements of the document move while the window is
//! open, inside one undo step taken when it starts. Closing it puts every part
//! back; OK keeps the steps, which move nothing.

use super::asm_multi::MI_AXES;
use super::asm_pick::{choose, slot, Chosen};
use super::explode::centres;
use super::{kept_rows, way_out};
use crate::asm_constraint::refresh;
use crate::asm_flexible::AsBuilt;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, SelFilter,
    SelItem, Unit,
};
use crate::i18n::{tr, Lang};
use crate::kept_cuts::free_name;
use crate::product::{
    component_of, constraint_item, is_root_item, view_id, ComponentId, Product, Source,
};
use crate::taking_apart::blocks::Piece;
use crate::taking_apart::order::{find, Part};
use crate::taking_apart::standing::Standing;
use crate::taking_apart::way::{Answer, TIME as WAY_TIME};
use crate::taking_apart::{units, Explosion, Step};
use crate::units::{NumberFormat, Quantity};
use glam::DVec3;
use std::collections::HashMap;

const KEPT_LIST: &str = "f_apart_kept";
const NAME: &str = "f_apart_name";
const TIME: &str = "f_apart_time";
const STEPS: &str = "f_apart_steps";
const PARTS: &str = "f_apart_parts";
const AXIS: &str = "f_apart_axis";
const ELEMENT: &str = "f_apart_element";
const BY: &str = "f_apart_by";
const SECONDS: &str = "f_apart_seconds";
const PATHS: &str = "f_apart_paths";
const GAP: &str = "f_apart_gap";
const ANGLE: &str = "f_apart_angle";
const CONTACT: &str = "f_apart_contact";
/// The rows kept from one run to the next.
const KEPT: &[&str] = &[PATHS];
/// How far a new step goes, mm, where nothing says more.
const FAR: f64 = 50.0;

#[derive(Default)]
pub struct TakingApart {
    lang: Lang,
    all: Vec<Explosion>,
    /// The one shown.
    at: usize,
    /// The step chosen, and whether picks go into its parts or its direction.
    step: Option<usize>,
    on_line: bool,
    line: Option<Chosen>,
    /// Where the slider is, seconds; whether it plays, and backwards.
    time: f64,
    playing: bool,
    back: bool,
    paths: bool,
    /// The gap the order leaves between parts; 0: a tenth of the product.
    gap: f64,
    /// How deep touching parts may be in each other for a way out; 0: by
    /// itself.
    contact: f64,
    format: NumberFormat,
    /// What the last search said, or a pick refused.
    said: Option<String>,
    refused: Option<&'static str>,
    /// The undo depth before the command's step, and the product then.
    base: Option<usize>,
    start: Option<Product>,
    centres: HashMap<ComponentId, DVec3>,
    names: HashMap<ComponentId, String>,
    has_changed: bool,
}

/// The parts of the product a pick stands for.
fn picked(p: &Product, item: &SelItem) -> Vec<ComponentId> {
    let (SelItem::Feature(f) | SelItem::Sub { feature: f, .. }) = item else {
        return Vec::new();
    };
    if is_root_item(*f) {
        return Vec::new();
    }
    let Some(c) = p.component(component_of(*f)) else {
        return Vec::new();
    };
    match &c.source {
        Source::Document(_) => vec![c.id],
        Source::Component { components, .. } => units(components).iter().map(|c| c.id).collect(),
    }
}

impl TakingApart {
    pub fn new() -> Self {
        Self::default()
    }

    fn shown(&self) -> Option<&Explosion> {
        self.all.get(self.at)
    }

    fn step(&self) -> Option<&Step> {
        self.shown()?.steps.get(self.step?)
    }

    fn step_mut(&mut self) -> Option<&mut Step> {
        self.has_changed = true;
        self.all.get_mut(self.at)?.steps.get_mut(self.step?)
    }

    fn whole(&self) -> f64 {
        self.shown().map_or(0.0, Explosion::seconds)
    }

    /// The time at the end of the chosen step.
    fn after_step(&self) -> f64 {
        let steps = self.shown().map_or(&[][..], |e| &e.steps);
        let upto = self.step.map_or(steps.len(), |i| (i + 1).min(steps.len()));
        steps[..upto].iter().map(|s| s.seconds).sum()
    }

    /// Puts the parts where they are at the time of the slider.
    fn show(&mut self, cx: &mut Cx) {
        let Some(mut p) = self.start.clone() else {
            return;
        };
        self.time = self.time.clamp(0.0, self.whole());
        if let Some(e) = self.shown() {
            for (c, at) in e.places(&p, self.time) {
                p.set_world(c, &at);
            }
        }
        if let Some(now) = cx.doc.product_mut() {
            *now = p;
        }
        refresh(cx);
    }

    /// A new one without steps.
    fn begin_new(&mut self) {
        let taken = self.all.iter().map(|e| e.name.as_str());
        let name = free_name("Exploded", taken);
        self.at = self.all.len();
        self.all.push(Explosion {
            // Given when it is kept.
            id: u64::MAX,
            name,
            ..Explosion::default()
        });
        (self.step, self.time, self.playing) = (None, 0.0, false);
    }

    /// Finds the order of taking apart.
    fn find(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        // From how the product is together, not from where the slider or the
        // order found before left the parts in the view.
        let start = self.start.as_ref().ok_or("err_asm_not_product")?;
        let built = AsBuilt::of(cx).ok_or("err_asm_not_product")?;
        let standing = Standing::of(&built, start);
        self.time = 0.0;
        self.show(cx);
        let p = self.start.as_ref().ok_or("err_asm_not_product")?;
        let mut tris = standing.bodies();
        let parts: Vec<Part> = units(&p.components)
            .into_iter()
            .filter_map(|c| {
                Some(Part {
                    id: c.id,
                    piece: Piece::new(tris.remove(&c.id)?)?,
                    fixed: p.is_fixed(c.id),
                })
            })
            .collect();
        let gap = (self.gap > 0.0).then_some(self.gap);
        let found = find(&parts, &standing.shapes, &standing.threads, gap);
        let order = found.map_err(|r| r.key())?;
        let locked: Vec<&str> = order.locked.iter().map(|c| self.name(*c)).collect();
        self.said = Some(match locked.is_empty() {
            true => tr(self.lang, "apart_found").replacen("{}", &order.steps.len().to_string(), 1),
            false => tr(self.lang, "apart_locked").replacen("{}", &locked.join(", "), 1),
        });
        self.has_changed = true;
        if let Some(e) = self.all.get_mut(self.at) {
            (e.steps, e.with) = (order.steps, order.with);
        }
        self.step = None;
        self.time = self.whole();
        self.show(cx);
        Ok(())
    }

    /// Puts the steps of a way out in the place of the chosen one.
    fn find_way(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        let p = self.start.as_ref().ok_or("err_asm_not_product")?;
        let (Some(at), Some(e)) = (self.step, self.shown()) else {
            return Err("err_apart_way_parts");
        };
        let answer = way_out::find(cx, p, e, at, [self.contact, self.gap])?;
        let deep = |v: f64| self.format.text(Quantity::Length, v);
        let say = |key: &str, what: &str| tr(self.lang, key).replacen("{}", what, 1);
        self.said = Some(match answer {
            Answer::NotFound => say("apart_way_none", &WAY_TIME.as_secs().to_string()),
            Answer::Within { held, contact } => {
                let names: Vec<&str> = held.iter().map(|c| self.name(*c)).collect();
                say("apart_way_within", &deep(contact)).replacen("{}", &names.join(", "), 1)
            }
            Answer::Way { steps, .. } if steps.is_empty() => say("apart_way_clear", ""),
            Answer::Way { steps, contact } => {
                let text = say("apart_way_found", &steps.len().to_string());
                let text = text.replacen("{}", &deep(contact), 1);
                let last = at + steps.len() - 1;
                self.has_changed = true;
                if let Some(e) = self.all.get_mut(self.at) {
                    e.steps.splice(at..=at, steps);
                }
                // The part is shown where the way ends.
                self.step = Some(last);
                self.line = None;
                self.time = self.after_step();
                text
            }
        });
        self.show(cx);
        Ok(())
    }

    fn name(&self, c: ComponentId) -> &str {
        self.names.get(&c).map_or("?", String::as_str)
    }

    fn play_from(&mut self, cx: &mut Cx, back: bool) {
        self.back = back;
        let end = if back { 0.0 } else { self.whole() };
        if self.time == end {
            self.time = self.whole() - end;
            self.show(cx);
        }
        self.playing = true;
    }

    /// The words under the slider: what is not right.
    fn told(&self) -> Option<String> {
        if let Some(said) = &self.said {
            return Some(said.clone());
        }
        let (e, p) = (self.shown()?, self.start.as_ref()?);
        if e.steps.is_empty() {
            return None;
        }
        let there: Vec<ComponentId> = units(&p.components).iter().map(|c| c.id).collect();
        let named = e.steps.iter().flat_map(|s| &s.parts);
        let gone = named.filter(|c| !there.contains(c)).count();
        let still = e.still(p);
        let mut out = Vec::new();
        if gone > 0 {
            out.push(tr(self.lang, "apart_gone").replacen("{}", &gone.to_string(), 1));
        }
        // One part stays: the others are taken off it.
        if still.len() > 1 {
            let names: Vec<&str> = still.iter().map(|c| self.name(*c)).collect();
            out.push(tr(self.lang, "apart_still").replacen("{}", &names.join(", "), 1));
        }
        (!out.is_empty()).then(|| out.join(". "))
    }
}

impl Command for TakingApart {
    fn id(&self) -> &'static str {
        "asm_taking_apart"
    }

    fn prompt(&self) -> &'static str {
        match self.step {
            Some(_) => "prompt_asm_apart_parts",
            None => "prompt_asm_apart",
        }
    }

    fn request(&self) -> Request {
        let filter = match self.on_line {
            true => SelFilter::AsmElement,
            false => SelFilter::Component,
        };
        Request {
            pick: self.step.map(|_| filter),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let p = cx.doc.product().ok_or("err_asm_not_product")?.clone();
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        self.all = p.explosions.clone();
        let clicked = |e: &Explosion| {
            let row = SelItem::Feature(constraint_item(e.id));
            cx.selection.contains(&row)
        };
        self.at = self.all.iter().position(clicked).unwrap_or(0);
        if self.all.is_empty() {
            self.begin_new();
        }
        self.centres = centres(cx, &p);
        let all = units(&p.components).into_iter();
        self.names = all.map(|c| (c.id, c.instance.clone())).collect();
        self.start = Some(p);
        self.base = Some(cx.doc.undo_depth());
        cx.doc.checkpoint();
        kept_rows::recall(cx, self, KEPT);
        self.show(cx);
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        let parts = self.step().map_or(&[][..], |s| &s.parts);
        let item = |c: &ComponentId| SelItem::Feature(view_id(*c, 0));
        parts.iter().map(item).collect()
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let button = |key, enabled| row(key, FieldValue::Button { enabled });
        let list = |key, rows, selected| row(key, FieldValue::List { rows, selected });
        let steps = self.shown().map_or(0, |e| e.steps.len());
        let mut out = Vec::new();
        if self.all.len() > 1 {
            out.push(list(KEPT_LIST, self.all.len(), Some(self.at)));
        }
        out.push(row(NAME, FieldValue::Edit));
        out.push(button("f_apart_find", true));
        if steps > 0 {
            out.push(row(
                TIME,
                FieldValue::Slider {
                    value: self.time,
                    min: 0.0,
                    max: self.whole(),
                    unit: Unit::Of(Quantity::Time),
                },
            ));
            if self.playing {
                out.push(button("f_apart_pause", true));
            } else {
                out.push(button("f_apart_play", true));
                out.push(button("f_apart_together", true));
            }
        }
        if self.told().is_some() {
            out.push(row("f_apart_told", FieldValue::Text));
        }
        if steps > 0 {
            out.push(list(STEPS, steps, self.step));
        }
        out.push(button("f_apart_add", true));
        if let Some(s) = self.step() {
            out.push(row(
                PARTS,
                FieldValue::Slot {
                    filled: match s.parts.as_slice() {
                        [] => None,
                        [one] => Some(Pick::Feature(view_id(*one, 0))),
                        several => Some(Pick::Several(several.len())),
                    },
                    active: !self.on_line,
                },
            ));
            let way = DVec3::from_array(s.along);
            let axis = DVec3::AXES
                .iter()
                .position(|a| a.dot(way).abs() > 1.0 - 1e-9);
            if let Some(axis) = axis {
                out.push(row(
                    AXIS,
                    FieldValue::Choice {
                        options: MI_AXES,
                        selected: axis,
                    },
                ));
            }
            out.push(row(ELEMENT, slot(self.line.as_ref(), self.on_line)));
            out.push(row(BY, FieldValue::Length(s.by)));
            if let Some(t) = &s.turn {
                out.push(row(ANGLE, FieldValue::Angle(t.angle)));
            }
            out.push(button("f_apart_turn", true));
            out.push(button("f_apart_way", true));
            out.push(row(SECONDS, FieldValue::Number(s.seconds)));
            out.push(button("f_apart_up", self.step.is_some_and(|i| i > 0)));
            out.push(button("f_apart_drop", true));
        }
        out.push(row(PATHS, FieldValue::Bool(self.paths)));
        out.push(more_heading());
        out.push(row(GAP, FieldValue::Length(self.gap)));
        out.push(row(CONTACT, FieldValue::Length(self.contact)));
        out.push(button("f_apart_new", true));
        out.push(button("f_apart_delete", self.all.len() > 1 || steps > 0));
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            KEPT_LIST => self
                .all
                .iter()
                .map(|e| ListRow::plain(e.name.clone()))
                .collect(),
            STEPS => {
                let steps = self.shown().map_or(&[][..], |e| &e.steps);
                let line = |(i, s): (usize, &Step)| {
                    let names: Vec<&str> = s.parts.iter().map(|c| self.name(*c)).collect();
                    let mut text = match names.as_slice() {
                        [] => tr(self.lang, "apart_no_parts").to_owned(),
                        [a, b, c, rest @ ..] if !rest.is_empty() => {
                            format!("{a}, {b}, {c} + {}", rest.len())
                        }
                        some => some.join(", "),
                    };
                    text = format!("{}. {text}", i + 1);
                    ListRow {
                        items: s
                            .parts
                            .iter()
                            .map(|c| Pick::Feature(view_id(*c, 0)))
                            .collect(),
                        ..ListRow::plain(text)
                    }
                };
                steps.iter().enumerate().map(line).collect()
            }
            _ => Vec::new(),
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            NAME => self.shown().map_or_else(String::new, |e| e.name.clone()),
            _ => self.told().unwrap_or_default(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let text = text.trim();
        if let (NAME, false, Some(e)) = (key, text.is_empty(), self.all.get_mut(self.at)) {
            self.has_changed |= e.name != text;
            text.clone_into(&mut e.name);
        }
        Ok(())
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        (self.playing, self.said, self.on_line) = (false, None, false);
        match key {
            KEPT_LIST => {
                if let Some(r) = row.filter(|r| *r < self.all.len()) {
                    self.at = r;
                    (self.step, self.time) = (None, 0.0);
                }
            }
            STEPS => {
                self.step = row;
                self.line = None;
                // The parts of the step where it leaves them.
                self.time = self.after_step();
            }
            _ => return,
        }
        self.show(cx);
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (TIME, FieldValue::Slider { value, .. }) if value.is_finite() => {
                self.time = value;
                let end = if self.back { 0.0 } else { self.whole() };
                self.playing &= (self.time - end).abs() > 1e-9;
            }
            (AXIS, FieldValue::Choice { selected, .. }) => {
                self.line = None;
                if let Some(s) = self.step_mut() {
                    s.along = DVec3::AXES[selected.min(2)].to_array();
                }
            }
            (BY, FieldValue::Length(v)) if v.is_finite() => {
                if let Some(s) = self.step_mut() {
                    s.by = v;
                }
                self.time = self.after_step();
            }
            (ANGLE, FieldValue::Angle(v)) if v.is_finite() => {
                if let Some(t) = self.step_mut().and_then(|s| s.turn.as_mut()) {
                    t.angle = v;
                }
                self.time = self.after_step();
            }
            (SECONDS, FieldValue::Number(v)) if v.is_finite() => {
                if let Some(s) = self.step_mut() {
                    s.seconds = v.clamp(0.05, 600.0);
                }
                self.time = self.after_step();
            }
            (PARTS, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    if let Some(s) = self.step_mut() {
                        s.parts.clear();
                    }
                }
                self.on_line &= !active;
            }
            (ELEMENT, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.line = None;
                }
                self.on_line = active;
            }
            (_, value) => return self.set_field(key, value),
        }
        self.show(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (PATHS, FieldValue::Bool(on)) => self.paths = on,
            (GAP, FieldValue::Length(v)) if v.is_finite() && v >= 0.0 => self.gap = v,
            (CONTACT, FieldValue::Length(v)) if v.is_finite() && v >= 0.0 => self.contact = v,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        if self.on_line {
            let found = choose(cx, item).map(|(c, _)| {
                let way = c.element.and_then(|e| e.direction());
                (c, way.and_then(DVec3::try_normalize))
            });
            match found {
                Ok((c, Some(way))) => {
                    self.line = Some(c);
                    self.on_line = false;
                    if let Some(s) = self.step_mut() {
                        s.along = way.to_array();
                    }
                    self.show(cx);
                }
                Ok(_) => self.refused = Some("err_asm_mi_direction"),
                Err(key) => self.refused = Some(key),
            }
            return Flow::Continue;
        }
        let Some(p) = &self.start else {
            return Flow::Continue;
        };
        let parts = picked(p, item);
        if let Some(s) = self.step_mut() {
            // Picked again they go out.
            if parts.iter().all(|c| s.parts.contains(c)) {
                s.parts.retain(|c| !parts.contains(c));
            } else {
                let new = parts.into_iter().filter(|c| !s.parts.contains(c));
                let new: Vec<ComponentId> = new.collect();
                s.parts.extend(new);
            }
        }
        self.show(cx);
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        self.playing = false;
        self.said = None;
        match key {
            "f_apart_find" => self.find(cx)?,
            "f_apart_way" => self.find_way(cx)?,
            "f_apart_play" => self.play_from(cx, false),
            "f_apart_together" => self.play_from(cx, true),
            "f_apart_add" => {
                let last = self.shown().and_then(|e| e.steps.last());
                let new = Step {
                    parts: Vec::new(),
                    along: last.map_or([0.0, 0.0, 1.0], |s| s.along),
                    by: last.map_or(FAR, |s| s.by),
                    seconds: 1.0,
                    turn: None,
                };
                self.has_changed = true;
                if let Some(e) = self.all.get_mut(self.at) {
                    e.steps.push(new);
                    self.step = Some(e.steps.len() - 1);
                }
                self.line = None;
                self.time = self.whole();
                self.show(cx);
            }
            "f_apart_turn" => {
                if let Some(s) = self.step_mut() {
                    s.along = s.along.map(|v| -v);
                }
                self.show(cx);
            }
            "f_apart_up" | "f_apart_drop" => {
                let steps = self.shown().map_or(0, |e| e.steps.len());
                let Some(i) = self.step.filter(|i| *i < steps) else {
                    return Ok(Flow::Continue);
                };
                self.has_changed = true;
                if let Some(e) = self.all.get_mut(self.at) {
                    if key == "f_apart_drop" {
                        e.steps.remove(i);
                        self.step = None;
                    } else if i > 0 {
                        e.steps.swap(i - 1, i);
                        self.step = Some(i - 1);
                    }
                }
                self.time = self.after_step();
                self.show(cx);
            }
            "f_apart_new" => {
                self.begin_new();
                self.show(cx);
            }
            "f_apart_delete" => {
                self.has_changed = true;
                if self.at < self.all.len() {
                    self.all.remove(self.at);
                }
                self.at = 0;
                (self.step, self.time) = (None, 0.0);
                if self.all.is_empty() {
                    self.begin_new();
                }
                self.show(cx);
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn play(&self, seconds: f64) -> Option<(&'static str, FieldValue)> {
        if !self.playing {
            return None;
        }
        let max = self.whole();
        let value = match self.back {
            true => (self.time - seconds).max(0.0),
            false => (self.time + seconds).min(max),
        };
        Some((
            TIME,
            FieldValue::Slider {
                value,
                min: 0.0,
                max,
                unit: Unit::Of(Quantity::Time),
            },
        ))
    }

    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        if let (true, Some(e)) = (self.paths, self.shown()) {
            for (c, from) in &self.centres {
                out.curves.extend(e.trail(*c, *from));
            }
        }
        out
    }

    fn cancel(&mut self, cx: &mut Cx) -> bool {
        match self.base.take() {
            Some(b) => {
                cx.doc.roll_back_to(b);
                refresh(cx);
                true
            }
            None => false,
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        self.cancel(cx);
        // One without steps says nothing.
        self.all.retain(|e| !e.steps.is_empty());
        let before = cx.doc.product().map(|p| &p.explosions);
        if self.has_changed && before != Some(&self.all) {
            cx.doc.checkpoint();
            if let Some(p) = cx.doc.product_mut() {
                let stays = |e: &Explosion| self.all.iter().any(|o| o.id == e.id);
                p.explosions.retain(stays);
                for e in std::mem::take(&mut self.all) {
                    p.keep_explosion(e);
                }
            }
        }
        Ok(Flow::Finish)
    }
}
