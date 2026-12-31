// SPDX-License-Identifier: AGPL-3.0-or-later
//! Connection (docs/design/analysis-bodies.md, "Connections"): the two sides
//! and what they can do to each other. It makes one by hand, changes one,
//! or, with several chosen in the tree or alike ones, changes the behaviour
//! of all of them at once.

use super::analysis_marks::Marks;
use super::analysis_setup::{write, NO_ANALYSIS};
use super::joining_values;
use crate::analysis::{
    Analysis, Behaviour, BoltValues, Connection, HeatPass, ItemId, Origin, Shows, Side, Start,
    Study, Support, Wearing, WeldForm,
};
use crate::analysis_bolts::USUAL_HEAD;
use crate::analysis_connect::free_name;
use crate::analysis_session::{item_of_support, pick_of_support, support_of, supports_now};
use crate::bolt_tightening::BoltTightening;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, SelFilter,
    SelItem, Symbol, SymbolKind,
};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};
use crate::weld_marks::{weld_marks, WeldMarks};

const FIRST: &str = "f_ana_side_first";
const SECOND: &str = "f_ana_side_second";
const LINE: &str = "f_ana_weld_line";
const FOUND: &str = "f_ana_weld_found";
const GROUPS: &str = "f_ana_side_groups";
const SWAP: &str = "f_ana_swap";
const BEHAVIOUR: &str = "f_ana_behaviour";
const FRICTION: &str = "f_ana_friction";
const MOST_FRICTION: &str = "f_ana_friction_most";
const PRELOAD: &str = "f_ana_preload";
const DIAMETER: &str = "f_ana_bolt_diameter";
const HEAD: &str = "f_ana_bolt_head";
const STIFFNESS: [&str; 3] = ["f_ana_stiff_x", "f_ana_stiff_y", "f_ana_stiff_z"];
const TURNING: [&str; 3] = ["f_ana_turn_x", "f_ana_turn_y", "f_ana_turn_z"];
const START: &str = "f_ana_start";
const START_GAP: &str = "f_ana_start_gap";
const REACH: &str = "f_ana_reach";
const SAME_SIZE: &str = "f_ana_same_size";
const SAME_MESH: &str = "f_ana_same_mesh";
const HEAT: &str = "f_ana_heat_pass";
const CONDUCTANCE: &str = "f_ana_conductance";
const ROUGHNESS: &str = "f_ana_roughness";
const EMISSIVITIES: [&str; 2] = ["f_ana_emissivity_first", "f_ana_emissivity_second"];
const ON: &str = "f_ana_connection_on";
const ALIKE: &str = "f_ana_alike";
const MEASURED: &str = "f_ana_measured";
const REASON: &str = "f_ana_reason";

mod faces;
mod values;
mod wearing;

/// The box of the edges a weld runs along, behind those of the sides.
const ON_LINE: usize = 2;

#[derive(Default)]
pub struct ConnectionSetup {
    /// The command it was opened by; empty: Connection.
    id: &'static str,
    /// What is changed; none: a new one is made.
    editing: Vec<ItemId>,
    /// The others that differ from the edited one only in their place.
    alike: Vec<ItemId>,
    /// Change those too.
    with_alike: bool,
    sides: [Side; 2],
    /// The edges a weld runs along; none: they are found.
    line: Vec<Support>,
    /// Which side the next face goes to; [`ON_LINE`]: the next edge to the
    /// line of the weld.
    active: usize,
    groups: Marks,
    behaviour: Behaviour,
    /// Class and torque of a bolt.
    tightening: BoltTightening,
    start: Start,
    /// 0: the program chooses.
    reach: f64,
    /// The same element size on both sides; `None`: as usual for the
    /// behaviour.
    same_size: Option<bool>,
    same_mesh: bool,
    heat: HeatPass,
    /// Electrical, Ω·mm²; 0: none.
    resistance: f64,
    /// MPa; 0: no limit.
    most_friction: f64,
    wear: Option<Wearing>,
    enters: Option<f64>,
    /// Is there a study that follows the way of the loads?
    of_way: bool,
    /// Is there a study with a current to use it?
    of_current: bool,
    /// Is there a study of heat to use it?
    of_heat: bool,
    on: bool,
    /// The diameter the bolt was found with.
    found_diameter: Option<f64>,
    /// And that of its head.
    found_head: Option<f64>,
    /// The sides were changed or swapped.
    sides_changed: bool,
    swapped: bool,
    measured: String,
    reason: String,
    /// All faces of the sides, those of groups too, for the view.
    shown: [Vec<SelItem>; 2],
    shown_line: Vec<SelItem>,
    /// Where the weld would run.
    weld: WeldMarks,
    format: NumberFormat,
}

impl ConnectionSetup {
    /// Command `id`: Connection, opened with one of its behaviours.
    pub fn starting(id: &'static str, behaviour: Behaviour) -> ConnectionSetup {
        ConnectionSetup {
            id,
            behaviour,
            ..Default::default()
        }
    }

    /// Does it take the edges it runs along?
    fn has_line(&self) -> bool {
        let along = |form| !matches!(form, WeldForm::Butt { .. });
        self.has_sides() && matches!(self.behaviour, Behaviour::Weld(w) if along(w.form))
    }

    /// Are the sides of one connection set, not only values of several?
    fn has_sides(&self) -> bool {
        self.editing.len() < 2
    }

    fn load(&mut self, cx: &Cx, a: &Analysis, ids: Vec<ItemId>) {
        let Some(c) = ids.first().and_then(|id| a.connection(*id)) else {
            return;
        };
        self.sides = [c.first.clone(), c.second.clone()];
        for side in &mut self.sides {
            side.faces = supports_now(cx, &side.faces);
        }
        self.line = supports_now(cx, &c.line);
        self.tightening = BoltTightening::of(cx.analysis.source.as_ref(), Some(c));
        (self.behaviour, self.start, self.on) = (c.behaviour, c.start, c.on);
        self.reach = c.reach.unwrap_or(0.0);
        self.same_size = c.same_size;
        self.same_mesh = c.same_mesh;
        self.heat = c.heat;
        self.resistance = c.contact_resistance.unwrap_or(0.0);
        self.most_friction = c.most_friction.unwrap_or(0.0);
        (self.wear, self.enters) = (c.wear, c.enters);
        self.found_diameter = c.bolt.as_ref().map(|b| b.diameter);
        let ring = c.bolt.as_ref().and_then(|b| b.bearing);
        self.found_head = ring.map(|r| 2.0 * r[0]);
        self.reason.clone_from(&c.reason);
        self.measured = c.measured.map_or_else(String::new, |m| {
            let [from, to] = m.gap.map(|g| self.format.result(Quantity::Length, g));
            tr(cx.options.language, "ana_measured")
                .replacen("{}", &self.format.result(Quantity::Area, m.area), 1)
                .replacen("{}", &from, 1)
                .replacen("{}", &to, 1)
        });
        if ids.len() == 1 {
            self.alike = a.alike_to(c.id);
            self.alike.retain(|id| *id != c.id);
        }
        self.editing = ids;
    }

    /// Brings the highlight and the group marks up to date.
    fn follow(&mut self, cx: &Cx) {
        if !self.has_line() {
            self.active = self.active.min(1);
        }
        let Some(a) = cx.doc.analysis() else { return };
        self.shown = [0, 1].map(|i| {
            let faces = a.faces_of_side(&self.sides[i]);
            faces.iter().map(item_of_support).collect()
        });
        self.weld = match (self.behaviour, &cx.analysis.source) {
            (Behaviour::Weld(w), Some(source)) if self.has_sides() => {
                let form = w.seam.and_then(|n| source.weld_form(n)).unwrap_or(w.form);
                weld_marks(a, source, form, &self.sides, &self.line)
            }
            _ => WeldMarks::default(),
        };
        let rows = a.groups.iter().map(|g| (g.id, g.name.clone()));
        self.groups.set_rows(rows.collect());
        self.shown_line = self.line.iter().map(item_of_support).collect();
        if let Some(side) = self.sides.get(self.active) {
            self.groups.mark_only(&side.groups);
        }
    }

    /// The behaviour as it goes into connection `c`, with what is kept of a
    /// bolt found.
    fn put_values(&self, c: &mut Connection) {
        c.behaviour = self.behaviour;
        if !matches!(self.behaviour, Behaviour::Weld(_)) {
            c.line.clear();
        }
        c.start = match self.behaviour.is_contact() {
            true => self.start,
            false => Start::Closed,
        };
        c.reach = (self.reach > 0.0).then_some(self.reach);
        c.same_size = self.same_size.filter(|_| self.behaviour.is_contact());
        c.same_mesh = self.same_mesh && self.behaviour.is_contact();
        c.heat = match self.behaviour.is_contact() {
            true => self.heat,
            false => HeatPass::Perfect,
        };
        let resists = self.resistance > 0.0 && self.behaviour.is_contact();
        c.contact_resistance = resists.then_some(self.resistance);
        let rubs = self.most_friction > 0.0 && matches!(self.behaviour, Behaviour::Friction(_));
        c.most_friction = rubs.then_some(self.most_friction);
        self.put_wear(c);
        c.on = self.on;
        if c.origin == Origin::Found {
            c.origin = Origin::Changed;
        }
    }

    /// Makes the connection of the dialog in `a`.
    fn make(&self, a: &mut Analysis) {
        let (id, _) = a.name_new("Connection");
        let body = |side: &Side| {
            let faces = a.faces_of_side(side);
            let on = faces.first().and_then(|s| a.body_shown(s.shown()));
            on.map(|b| b.name.clone())
        };
        let names: Vec<String> = self.sides.iter().filter_map(body).collect();
        let name = free_name(a, &names.join(" - "));
        let [first, second] = self.sides.clone();
        let mut c = Connection {
            id,
            name,
            first,
            second,
            behaviour: self.behaviour,
            start: self.start,
            reach: None,
            on: true,
            origin: Origin::User,
            reason: String::new(),
            measured: None,
            bolt: None,
            same_size: None,
            same_mesh: false,
            heat: Default::default(),
            contact_resistance: None,
            most_friction: None,
            wear: None,
            enters: None,
            alike: None,
            line: self.line.clone(),
        };
        self.put_values(&mut c);
        a.connections.push(c);
    }

    /// The connection that joins the faces of the dialog already, if one does:
    /// a second one beside it would carry nothing.
    fn there_already(&self, a: &Analysis) -> Option<ItemId> {
        if !self.behaviour.is_contact() {
            return None;
        }
        let own = [0, 1].map(|i| a.faces_of_side(&self.sides[i]));
        let is_same = |side: &Side, own: &[Support]| {
            let faces = a.faces_of_side(side);
            let known = |f: &Support| faces.iter().any(|g| g.is_same(f));
            faces.len() == own.len() && own.iter().all(known)
        };
        let mut contacts = a.connections.iter().filter(|c| c.behaviour.is_contact());
        let found = contacts.find(|c| {
            (is_same(&c.first, &own[0]) && is_same(&c.second, &own[1]))
                || (is_same(&c.first, &own[1]) && is_same(&c.second, &own[0]))
        });
        found.map(|c| c.id)
    }

    fn side_field(&self, i: usize) -> Field {
        let side = &self.sides[i];
        let filled = match (side.faces.as_slice(), self.shown[i].len()) {
            ([one], 1) => Some(pick_of_support(one)),
            (_, 0) => None,
            (_, n) => Some(Pick::Several(n)),
        };
        Field {
            key: [FIRST, SECOND][i],
            value: FieldValue::Slot {
                filled,
                active: self.active == i,
            },
        }
    }
}

/// Do the two sides share a body? Only a bolt can press on one twice.
fn on_one_body(a: &Analysis, sides: &[Side; 2]) -> bool {
    let bodies = |s: &Side| -> Vec<_> {
        let faces = a.faces_of_side(s);
        faces.iter().map(Support::shown).collect()
    };
    let second = bodies(&sides[1]);
    bodies(&sides[0]).iter().any(|b| second.contains(b))
}

impl Command for ConnectionSetup {
    fn id(&self) -> &'static str {
        match self.id {
            "" => "ana_connection",
            own => own,
        }
    }

    fn prompt(&self) -> &'static str {
        let empty = |i: usize| self.shown[i].is_empty();
        match () {
            _ if !self.has_sides() => "prompt_ana_connections",
            _ if self.active == ON_LINE => "prompt_ana_weld_line",
            _ if self.active == 0 && empty(0) => "prompt_ana_side_first",
            _ if self.active == 1 && empty(1) => "prompt_ana_side_second",
            _ => "prompt_ana_connection",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: self.has_sides().then_some(match self.active {
                ON_LINE => SelFilter::Edge,
                _ => SelFilter::Face,
            }),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        if a.bodies.len() < 2 {
            return Err("err_ana_one_body");
        }
        self.format = cx.options.reading_format();
        let heat = |s: &Study| s.kind.about().shows == Shows::Heat;
        self.of_heat = a.studies.iter().any(heat);
        self.of_way = wearing::used(a);
        let mut loads = a.studies.iter().flat_map(|s| &s.loads);
        self.of_current = loads.any(|l| l.what.is_electric());
        self.on = true;
        let mut ids = std::mem::take(&mut cx.analysis.edit_all);
        ids.retain(|id| a.connection(*id).is_some());
        self.load(cx, a, ids);
        self.follow(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        if self.has_sides() {
            out.extend([0, 1].map(|i| self.side_field(i)));
            if !self.groups.is_empty() && self.active < ON_LINE {
                out.push(Field {
                    key: GROUPS,
                    value: self.groups.field(),
                });
            }
            out.push(Field {
                key: SWAP,
                value: FieldValue::Button { enabled: true },
            });
        } else {
            out.push(Field {
                key: "f_ana_connection_count",
                value: FieldValue::Count(self.editing.len()),
            });
        }
        out.push(Field {
            key: BEHAVIOUR,
            value: FieldValue::Choice {
                options: Behaviour::KEYS,
                selected: self.behaviour.index(),
            },
        });
        self.value_rows(&mut out);
        if self.has_line() {
            let several = self.line.len();
            out.push(Field {
                key: LINE,
                value: FieldValue::Slot {
                    filled: (several > 0).then_some(Pick::Several(several)),
                    active: self.active == ON_LINE,
                },
            });
        }
        if !self.weld.is_empty() {
            out.push(Field {
                key: FOUND,
                value: FieldValue::Text,
            });
        }
        if !self.alike.is_empty() {
            out.push(Field {
                key: ALIKE,
                value: FieldValue::Bool(self.with_alike),
            });
        }
        if !self.editing.is_empty() {
            out.push(Field {
                key: ON,
                value: FieldValue::Bool(self.on),
            });
        }
        let texts = [(MEASURED, &self.measured), (REASON, &self.reason)];
        let known = texts.iter().filter(|t| self.has_sides() && !t.1.is_empty());
        out.extend(known.map(|t| Field {
            key: t.0,
            value: FieldValue::Text,
        }));
        if self.behaviour.is_contact() {
            out.push(more_heading());
            self.contact_rows(&mut out);
            self.wear_rows(&mut out);
        }
        out
    }

    fn refined(&self) -> bool {
        self.reach > 0.0
            || !self.start.is_usual()
            || self.same_size.is_some()
            || self.same_mesh
            || !self.heat.is_usual()
            || self.resistance > 0.0
            || self.wear.is_some()
            || self.enters.is_some()
    }

    fn field_quantity(&self, key: &str) -> Option<Quantity> {
        match key {
            PRELOAD => Some(Quantity::Force),
            CONDUCTANCE => Some(Quantity::HeatTransfer),
            faces::PRESSING | faces::HARDNESS => Some(Quantity::Pressure),
            _ => BoltTightening::quantity(key).or_else(|| joining_values::quantity(key)),
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            MEASURED => self.measured.clone(),
            REASON => self.reason.clone(),
            FOUND => self.weld.said(lang, &self.format),
            _ => String::new(),
        }
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.groups.list()
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<crate::command::RowSign> {
        (key == GROUPS).then(|| self.groups.sign(row)).flatten()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == GROUPS && self.active < ON_LINE {
            self.groups.click(row);
            self.sides[self.active].groups = self.groups.marked().to_vec();
            self.sides_changed = true;
            self.follow(cx);
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        let torque = match &mut self.behaviour {
            Behaviour::Bolt(b) => self.tightening.set(key, &value, b),
            _ => false,
        };
        let worn = wearing::has(key) && self.set_wear(key, &value);
        if torque || worn || joining_values::set(&mut self.behaviour, key, &value) {
            self.follow(cx);
            return;
        }
        match (key, value) {
            (LINE, FieldValue::Slot { filled, active }) => {
                if active {
                    self.active = ON_LINE;
                }
                if filled.is_none() {
                    self.line.clear();
                }
            }
            (FIRST | SECOND, FieldValue::Slot { filled, active }) => {
                let i = usize::from(key == SECOND);
                if active {
                    self.active = i;
                }
                if filled.is_none() {
                    self.sides[i] = Side::default();
                    self.sides_changed = true;
                }
            }
            (BEHAVIOUR, FieldValue::Choice { selected, .. }) => {
                if selected != self.behaviour.index() {
                    self.behaviour = Behaviour::of_index(selected);
                }
            }
            (START, FieldValue::Choice { selected, .. }) => {
                self.start = match selected {
                    1 => Start::AsDrawn,
                    2 => Start::Gap(0.0),
                    _ => Start::Closed,
                };
            }
            (HEAT, FieldValue::Choice { selected, .. }) => {
                if selected != self.heat.index() {
                    self.heat = HeatPass::of_index(selected);
                }
            }
            (faces::AIR, FieldValue::Bool(on)) => {
                if let HeatPass::Radiation { air, .. } = &mut self.heat {
                    *air = on;
                }
            }
            (faces::TIPS_AIR, FieldValue::Bool(on)) => {
                if let HeatPass::Pressed(p) = &mut self.heat {
                    p.air = on;
                }
            }
            (ALIKE, FieldValue::Bool(on)) => self.with_alike = on,
            (SAME_SIZE, FieldValue::Bool(on)) => {
                self.same_size = (on != self.behaviour.opens()).then_some(on);
                self.same_mesh &= on;
            }
            (SAME_MESH, FieldValue::Bool(on)) => self.same_mesh = on,
            (ON, FieldValue::Bool(on)) => self.on = on,
            (_, FieldValue::Number(v) | FieldValue::Length(v)) => self.set_number(key, v),
            _ => {}
        }
        self.follow(cx);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == SWAP {
            self.sides.swap(0, 1);
            self.behaviour.swap_sides();
            self.swapped = !self.swapped;
            self.follow(cx);
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let Some(support) = support_of(cx, item) else {
            return Flow::Continue;
        };
        let taken = match self.active {
            ON_LINE => &mut self.line,
            side => &mut self.sides[side].faces,
        };
        match taken.iter().position(|s| s.is_same(&support)) {
            Some(i) => {
                taken.remove(i);
            }
            None => taken.push(support),
        }
        self.sides_changed |= self.active < ON_LINE;
        self.follow(cx);
        Flow::Continue
    }

    fn held(&self) -> Vec<SelItem> {
        match self.active {
            ON_LINE => self.shown_line.clone(),
            side => self.shown[side].clone(),
        }
    }

    /// The weld as it would run.
    fn overlay(&self) -> Overlay {
        let lines = &self.weld.lines;
        let weld = (!lines.is_empty()).then(|| Symbol {
            item: None,
            kind: SymbolKind::Load,
            lines: lines.clone(),
        });
        Overlay {
            symbols: weld.into_iter().collect(),
            ..Overlay::default()
        }
    }

    fn two_sides(&self) -> Option<[Vec<SelItem>; 2]> {
        self.has_sides().then(|| self.shown.clone())
    }

    /// The colours of the sides are not hidden under that of the selection.
    fn paints_selection(&self) -> bool {
        false
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        let to_ground = self.behaviour.takes_ground();
        let bare = self.shown[0].is_empty() || (self.shown[1].is_empty() && !to_ground);
        Some(match self.bad_value() {
            _ if self.has_sides() && bare => Err("err_ana_two_sides"),
            Some(why) => Err(why),
            None => Ok(()),
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.ok_ready().unwrap_or(Ok(()))?;
        let mut next = cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone();
        let one_body_fits = matches!(self.behaviour, Behaviour::Bolt(_));
        if self.has_sides() && !one_body_fits && on_one_body(&next, &self.sides) {
            return Err("err_ana_same_body");
        }
        let mut ids = self.editing.clone();
        if self.with_alike {
            ids.extend(&self.alike);
        }
        for (i, id) in ids.iter().enumerate() {
            let Some(c) = next.connection_mut(*id) else {
                continue;
            };
            let before = c.clone();
            if i == 0 && self.has_sides() {
                if self.swapped {
                    c.swap_sides();
                }
                if self.sides_changed {
                    [c.first, c.second] = self.sides.clone();
                }
                c.line.clone_from(&self.line);
            }
            self.put_values(c);
            // OK on a connection as it was leaves it untouched.
            let untouched = Connection {
                origin: before.origin,
                ..c.clone()
            };
            if untouched == before {
                *c = before;
            }
        }
        let mut changed = None;
        if ids.is_empty() {
            let there = self.there_already(&next);
            match there.and_then(|id| next.connection_mut(id)) {
                Some(c) => {
                    [c.first, c.second] = self.sides.clone();
                    self.put_values(c);
                    changed = Some(c.name.clone());
                }
                None => self.make(&mut next),
            }
        }
        write(cx, next);
        if let Some(name) = changed {
            cx.note = Some(("ana_note_connection_changed", name));
        }
        Ok(Flow::Finish)
    }
}
