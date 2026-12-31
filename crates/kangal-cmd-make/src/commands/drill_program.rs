// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drill Program: the Hole features that go into the face picked, a drill for
//! each diameter and what follows it, as a program for a milling machine (docs/design/
//! tool-paths.md). The path is kept with the part on request.

use super::clamped::{Bore, Clamped};
use super::hole_stages::{self, Head, Thread, Tool};
use super::kept_path::{Besides, Keeping};
use super::program::{hits, picture, Program, Work, KEPT as PROGRAM};
use super::{kept_rows, words};
use crate::command::{
    more_heading, Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter,
    SelItem,
};
use crate::i18n::{tr, Lang};
use crate::naming::{FaceName, SubName};
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use glam::{DVec2, Vec3Swizzles};
use kangal_paths::holes::{order, tip, to_drive, way, Depth};
use kangal_paths::moves::{Cycle, Move, Return};
use std::collections::BTreeSet;

mod own_steps;

const FACE: &str = "f_tpa_face";
const HOLES: &str = "f_dri_holes";
const CYCLE: &str = "f_dri_cycle";
const CYCLES: &[&str] = &["dri_drill", "dri_dwell", "dri_peck", "dri_ream"];
const PECK: &str = "f_dri_peck";
const WAIT: &str = "f_dri_wait";
const SPEED: &str = "f_tpa_speed";
const FEED: &str = "f_dri_feed";
const SAID: &str = "f_tpa_said";
const PICTURE: &str = "f_tpa_picture";
const WRITE: &str = "f_tpa_write";
const TIP: &str = "f_dri_tip";
const TO: &str = "f_dri_to";
const TOS: &[&str] = &["dri_full", "dri_tip"];
const OUT: &str = "f_dri_out";
const FROM: &str = "f_dri_from";
const FROMS: &[&str] = &["dri_top", "dri_hole"];
const TOPS: &str = "f_dri_tops";
const THREADS: &str = "f_dri_threads";
const TAPPING: &str = "f_dri_tapping";
pub(super) const STEPS: &str = "f_dri_steps";
pub(super) const KEPT: &[&str] = &[
    CYCLE, PECK, WAIT, SPEED, FEED, TIP, TO, OUT, FROM, TOPS, THREADS, TAPPING, STEPS,
];

/// Holes made alike with one tool.
struct Group {
    diameter: f64,
    depth: f64,
    through: bool,
    head: Option<Head>,
    thread: Option<Thread>,
    bores: Vec<Bore>,
}

/// The tool of one stage and how it cuts.
struct By {
    number: u32,
    name: String,
    turns: f64,
    feed: f64,
    cycle: Cycle,
    /// Its whole diameter, and what of it is held against the part.
    wide: f64,
    radius: f64,
    end: f64,
}

pub struct DrillProgram {
    face: Option<FaceName>,
    on: Option<Clamped>,
    refused: Option<&'static str>,
    name: String,
    groups: Vec<Group>,
    without: BTreeSet<usize>,
    cycle: usize,
    /// How deep between two times out, in diameters.
    peck: f64,
    wait: f64,
    /// m/min.
    speed: f64,
    /// Feed a turn, percent of the diameter.
    feed: f64,
    /// Radians.
    tip: f64,
    to: usize,
    out: f64,
    from: usize,
    /// Counterbores and countersinks, threads: made too.
    tops: bool,
    threads: bool,
    /// Cutting speed of a tap, m/min.
    tapping: f64,
    steps: own_steps::OwnSteps,
    program: Program,
    keeping: Keeping,
    works: Vec<Work>,
    /// What is wrong with them; empty: nothing.
    wrong: String,
    /// The way between the holes, mm.
    way: f64,
    reading: NumberFormat,
    lang: Lang,
}

impl Default for DrillProgram {
    fn default() -> Self {
        DrillProgram {
            face: None,
            on: None,
            refused: None,
            name: String::new(),
            groups: Vec::new(),
            without: BTreeSet::new(),
            cycle: 0,
            peck: 1.0,
            wait: 0.5,
            speed: 20.0,
            feed: 1.0,
            tip: 118f64.to_radians(),
            to: 0,
            out: 1.0,
            from: 0,
            tops: true,
            threads: true,
            tapping: 8.0,
            steps: Default::default(),
            program: Program::default(),
            keeping: Keeping::default(),
            works: Vec::new(),
            wrong: String::new(),
            way: 0.0,
            reading: NumberFormat::default(),
            lang: Lang::default(),
        }
    }
}

fn grouped(bores: &[Bore]) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    for b in bores {
        let same = |g: &&mut Group| {
            (g.diameter - b.diameter).abs() < 1e-6
                && (g.depth - b.depth).abs() < 1e-6
                && g.through == b.through
                && g.head == b.head
                && g.thread == b.thread
        };
        match out.iter_mut().find(same) {
            Some(g) => g.bores.push(*b),
            None => out.push(Group {
                diameter: b.diameter,
                depth: b.depth,
                through: b.through,
                head: b.head,
                thread: b.thread,
                bores: vec![*b],
            }),
        }
    }
    out.sort_by(|a, b| {
        let by_size = a.diameter.total_cmp(&b.diameter);
        by_size.then(a.depth.total_cmp(&b.depth))
    });
    out
}

impl DrillProgram {
    /// Its tools with their moves and how the part lies, or why there are none.
    pub(super) fn made(self) -> Result<(Vec<Work>, Clamped), String> {
        let lang = self.lang;
        match (self.refused, self.on) {
            (None, Some(on)) if !self.works.is_empty() => Ok((self.works, on)),
            (why, _) => Err(tr(lang, why.unwrap_or("err_dri_none")).to_owned()),
        }
    }

    fn word(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }

    fn take(&mut self, cx: &Cx) {
        self.name = format!("{} {}", cx.doc.state.name, self.word("dri_file"));
        let same = |on: &Clamped, face: &FaceName| on.is_of(cx, face);
        let made = self
            .face
            .map(|face| Clamped::new(cx, &face, self.program.zero));
        let again = matches!((&self.on, &self.face), (Some(on), Some(face)) if same(on, face));
        self.refused = match &made {
            Some(Err(why)) => Some(*why),
            _ => None,
        };
        self.on = made.and_then(Result::ok);
        let bores = self.on.as_ref().map(|on| grouped(&on.bores));
        self.groups = bores.unwrap_or_default();
        if !again {
            self.without.clear();
        }
        let base = self.word("dri_file");
        self.keeping.propose(&cx.doc, &base);
        if self.on.is_some() && self.groups.is_empty() {
            self.refused = Some("err_dri_none");
        }
        self.renew();
    }

    fn cycle(&self, diameter: f64) -> Cycle {
        match self.cycle {
            0 => Cycle::Drill,
            1 => Cycle::Dwell(self.wait),
            2 => Cycle::Peck(self.peck * diameter),
            _ => Cycle::Ream,
        }
    }

    /// The holes chosen, the one nearest to the zero first.
    fn chosen(&self) -> Vec<&Bore> {
        let all = self.groups.iter().enumerate();
        let mut out: Vec<&Bore> = all
            .filter(|(i, _)| !self.without.contains(i))
            .flat_map(|(_, g)| &g.bores)
            .collect();
        let near = |b: &&Bore| b.top.xy().length();
        out.sort_by(|a, b| near(a).total_cmp(&near(b)));
        out
    }

    /// Where the feed begins over a hole.
    fn above(&self, b: &Bore) -> f64 {
        let over = if self.from == 0 { 0.0 } else { b.top.z };
        over + self.program.start
    }

    /// One tool over `holes`, each with its depth below its top.
    fn over(&self, on: &Clamped, holes: &[(&Bore, f64)], by: By) -> (Work, f64) {
        let places: Vec<DVec2> = holes.iter().map(|(b, _)| b.top.xy()).collect();
        let order = order(&places);
        let mut moves = vec![Move::Tool {
            number: by.number,
            name: by.name,
            turns: by.turns,
            coolant: self.program.coolant,
        }];
        // Low between the holes only when nothing stands in any way there.
        let free = order.windows(2).all(|p| {
            let (a, b) = (holes[p[0]].0, holes[p[1]].0);
            let z = self.above(a).min(self.above(b));
            on.part.is_free(a.top.xy(), b.top.xy(), z, by.wide / 2.0)
        });
        let back = if free { Return::Low } else { Return::High };
        let travel = self.program.travel;
        if let Some(first) = order.first() {
            moves.push(Move::Rapid(places[*first].extend(travel)));
        }
        for i in &order {
            let (b, depth) = &holes[*i];
            moves.push(Move::Hole {
                cycle: by.cycle,
                at: b.top.xy(),
                from: self.above(b),
                bottom: b.top.z - depth,
                back,
                feed: by.feed,
            });
        }
        if let Some(last) = order.last() {
            moves.push(Move::Rapid(places[*last].extend(travel)));
        }
        let work = Work {
            radius: by.radius,
            end: by.end,
            moves,
        };
        (work, way(&places, &order))
    }

    /// What one drill does: all holes of its diameter that are chosen.
    fn drilled(&self, on: &Clamped, diameter: f64, number: u32) -> (Work, f64) {
        let chosen = self.chosen().into_iter();
        let own = chosen.filter(|b| (b.diameter - diameter).abs() < 1e-6);
        let holes: Vec<(&Bore, f64)> = own.map(|b| (b, self.deep(b, diameter))).collect();
        self.over(on, &holes, self.drill(diameter, number))
    }

    /// How deep a drill of `diameter` goes in the hole `b`.
    fn deep(&self, b: &Bore, diameter: f64) -> f64 {
        let to = match (b.through, self.to) {
            (true, _) => Depth::Through(self.out),
            (false, 0) => Depth::Full,
            _ => Depth::Tip,
        };
        to_drive(b.depth, diameter, self.tip, to)
    }

    fn drill(&self, diameter: f64, number: u32) -> By {
        let turns = self.program.turns(diameter, self.speed);
        let angle = self.tip.to_degrees();
        By {
            number,
            name: format!("{} {diameter:.3}, {angle:.0}", self.word("dri_tool")),
            turns,
            feed: turns * self.feed / 100.0 * diameter,
            cycle: self.cycle(diameter),
            wide: diameter,
            radius: diameter / 2.0,
            end: tip(diameter, self.tip),
        }
    }

    /// What a tool after the drills does.
    fn followed(&self, on: &Clamped, tool: &Tool, number: u32) -> (Work, f64) {
        let chosen = self.chosen().into_iter();
        let holes: Vec<(&Bore, f64)> = chosen
            .filter_map(|b| Some((b, hole_stages::depth(b, tool, self.out)?)))
            .collect();
        self.over(on, &holes, self.follower(tool, &holes, number))
    }

    fn follower(&self, tool: &Tool, holes: &[(&Bore, f64)], number: u32) -> By {
        let (wide, speed, name) = match *tool {
            Tool::Head {
                diameter,
                angle: None,
            } => {
                let name = format!("{} {diameter:.3}", self.word("dri_bore"));
                (diameter, self.speed, name)
            }
            Tool::Head {
                diameter,
                angle: Some(angle),
            } => {
                let angle = angle.to_degrees();
                let name = format!("{} {diameter:.3}, {angle:.0}", self.word("dri_sink"));
                (diameter, self.speed, name)
            }
            Tool::Tap { diameter, pitch } => {
                let name = format!("{} {diameter:.3} x {pitch:.3}", self.word("dri_tap"));
                (diameter, self.tapping, name)
            }
        };
        let turns = self.program.turns(wide, speed);
        let (feed, cycle) = hole_stages::cut(tool, turns, self.feed / 100.0 * wide);
        // The part is drawn with the core of a thread: the tap cuts beside it.
        let core = holes.iter().map(|(b, _)| b.diameter).fold(wide, f64::min);
        let radius = match tool {
            Tool::Tap { .. } => core / 2.0,
            Tool::Head { .. } => wide / 2.0,
        };
        By {
            number,
            name,
            turns,
            feed,
            cycle,
            wide,
            radius,
            end: tool.end(),
        }
    }

    fn renew(&mut self) {
        let mut works = Vec::new();
        self.way = 0.0;
        self.wrong.clear();
        self.steps.wrong = None;
        if let Some(on) = self.on.as_ref().filter(|_| self.steps.told()) {
            match self.stepped(on) {
                Ok((made, way)) => {
                    self.wrong = hits(&made, on, &self.reading, self.lang);
                    (works, self.way) = (made, way);
                }
                Err(why) => self.steps.wrong = Some(why),
            }
        } else if let Some(on) = &self.on {
            let chosen = self.chosen();
            let mut sizes: Vec<f64> = chosen.iter().map(|b| b.diameter).collect();
            sizes.sort_by(f64::total_cmp);
            sizes.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
            let mut after = Vec::new();
            if self.tops {
                after.extend(hole_stages::heads(&chosen));
            }
            if self.threads {
                after.extend(hole_stages::taps(&chosen));
            }
            let first = self.program.first_tool;
            let drills = sizes.len() as u32;
            let mut way = 0.0;
            for (k, diameter) in sizes.into_iter().enumerate() {
                let (work, own) = self.drilled(on, diameter, first + k as u32);
                way += own;
                works.push(work);
            }
            for (k, tool) in after.iter().enumerate() {
                let (work, own) = self.followed(on, tool, first + drills + k as u32);
                way += own;
                works.push(work);
            }
            self.way = way;
            self.wrong = hits(&works, on, &self.reading, self.lang);
        }
        self.works = works;
    }

    fn table(&self) -> Table {
        let f = &self.reading;
        let told = self.steps.told();
        let row = |(i, g): (usize, &Group)| {
            let sign = match self.without.contains(&i) {
                true => "sho_out",
                false => "sho_in",
            };
            let depth = Cell::of(f, Q::Length, g.depth);
            let mut cells = vec![
                Cell::text(self.word(sign)),
                Cell::of(f, Q::Length, g.diameter),
                depth,
                Cell::text(match g.through {
                    true => self.word("dri_through"),
                    false => String::new(),
                }),
                Cell::text(match g.head {
                    None => String::new(),
                    Some(Head::Bore { diameter, .. }) => {
                        format!("{} {}", self.word("dri_bore"), f.text(Q::Length, diameter))
                    }
                    Some(Head::Sink { diameter, .. } | Head::Drill { diameter, .. }) => {
                        format!("{} {}", self.word("dri_sink"), f.text(Q::Length, diameter))
                    }
                }),
                Cell::text(match g.thread {
                    None => String::new(),
                    Some(t) if t.pitch > 0.0 => format!(
                        "{} x {}",
                        f.text(Q::Length, t.diameter),
                        f.text(Q::Length, t.pitch)
                    ),
                    Some(_) => self.word("make_not_known"),
                }),
                Cell::text(g.bores.len().to_string()),
            ];
            if told {
                let name = g.bores.first().and_then(|b| self.steps.name(b));
                cells.push(Cell::text(name.unwrap_or_default().to_owned()));
            }
            cells
        };
        let mut table = Table {
            heads: vec![
                String::new(),
                head(&self.word("dri_col_diameter"), f, Q::Length),
                head(&self.word("dri_col_depth"), f, Q::Length),
                String::new(),
                self.word("dri_col_top"),
                self.word("dri_col_thread"),
                self.word("nest_col_count"),
            ],
            rows: self.groups.iter().enumerate().map(row).collect(),
        };
        table.heads.extend(told.then(|| self.word("dri_col_steps")));
        table
    }

    fn said(&self) -> String {
        if let Some(why) = self.refused {
            return self.word(why);
        }
        let steps = self.steps_said();
        if let Some(why) = steps.clone().filter(|_| self.steps.wrong.is_some()) {
            return why;
        }
        let chosen = self.chosen();
        let count = chosen.len();
        let values = [
            count.to_string(),
            self.works.len().to_string(),
            self.reading.result(Q::Length, self.way),
        ];
        let mut out = vec![words::filled(&self.word("dri_said"), &values)];
        out.push(self.program.time(&self.works, self.lang));
        out.extend(steps);
        let aslant = self.on.as_ref().map_or(0, |on| on.aslant);
        if aslant > 0 {
            let said = self.word("dri_aslant");
            out.push(words::filled(&said, &[aslant.to_string()]));
        }
        let conical = self.on.as_ref().map_or(0, |on| on.conical);
        if conical > 0 {
            let said = self.word("dri_conical");
            out.push(words::filled(&said, &[conical.to_string()]));
        }
        let threads = chosen.iter().filter_map(|b| b.thread);
        if self.threads && threads.clone().any(|t| !t.left && t.pitch > 0.0) {
            out.push(self.word("dri_holder"));
        }
        let left = threads.filter(|t| t.left || t.pitch <= 0.0).count();
        if self.threads && left > 0 {
            let said = self.word("dri_untapped");
            out.push(words::filled(&said, &[left.to_string()]));
        }
        out.push(match self.wrong.is_empty() {
            true => self.word("tpa_air"),
            false => self.wrong.clone(),
        });
        out.join("\n")
    }
}

impl Command for DrillProgram {
    fn id(&self) -> &'static str {
        "make_drill_program"
    }

    fn prompt(&self) -> &'static str {
        "prompt_tpa_face"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Face),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !cx.doc.is_part() {
            return Err("err_make_part_only");
        }
        kept_rows::recall(cx, self, KEPT);
        kept_rows::recall(cx, self, PROGRAM);
        let out = self.keeping.begin(cx, "make_drill_program").left_out;
        self.sync(cx);
        let chosen = cx.selection.first().cloned();
        if let Some(item) = chosen {
            self.pick(cx, &item);
        }
        if self.keeping.is_opened() {
            let there = |i: &usize| *i < self.groups.len();
            self.without = out.into_iter().filter(there).collect();
            self.renew();
        }
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.lang = cx.options.language;
        self.reading = cx.options.reading_format();
        let Some(face) = self.face else { return };
        let same = self.on.as_ref().map(|on| on.is_of(cx, &face));
        if same == Some(false) {
            self.take(cx);
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Sub {
            name: SubName::Face(face),
            ..
        } = item
        {
            self.face = Some(*face);
            self.on = None;
            self.take(cx);
        }
        Flow::Continue
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let mut out = vec![row(
            FACE,
            FieldValue::Slot {
                filled: self.face.map(Pick::Face),
                active: true,
            },
        )];
        if !self.groups.is_empty() {
            let (rows, selected) = (self.groups.len(), None);
            out.push(row(HOLES, FieldValue::List { rows, selected }));
        }
        out.extend(self.program.main_rows());
        out.push(row(CYCLE, choice(CYCLES, self.cycle)));
        match self.cycle {
            1 => out.push(row(WAIT, FieldValue::Number(self.wait))),
            2 => out.push(row(PECK, FieldValue::Number(self.peck))),
            _ => {}
        }
        out.push(row(SPEED, FieldValue::Number(self.speed)));
        out.push(row(FEED, FieldValue::Number(self.feed)));
        let any = |of: &dyn Fn(&Group) -> bool| self.groups.iter().any(of);
        if any(&|g| g.head.is_some()) {
            out.push(row(TOPS, FieldValue::Bool(self.tops)));
        }
        if any(&|g| g.thread.is_some()) {
            out.push(row(THREADS, FieldValue::Bool(self.threads)));
            if self.threads {
                out.push(row(TAPPING, FieldValue::Number(self.tapping)));
            }
        }
        out.push(row(STEPS, FieldValue::Edit));
        if self.face.is_some() {
            out.push(row(SAID, FieldValue::Text));
        }
        if !self.works.is_empty() {
            out.push(row(PICTURE, FieldValue::Chart));
        }
        if !self.works.is_empty() {
            out.extend(self.keeping.rows());
        }
        let enabled = !self.works.is_empty() && self.wrong.is_empty();
        out.push(row(WRITE, FieldValue::Button { enabled }));
        out.push(more_heading());
        out.push(row(TIP, FieldValue::Angle(self.tip)));
        out.push(row(TO, choice(TOS, self.to)));
        out.push(row(OUT, FieldValue::Length(self.out)));
        out.push(row(FROM, choice(FROMS, self.from)));
        out.extend(self.program.more_rows(true));
        out
    }

    /// These numbers are no part of the document.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.table().list()
    }

    fn list_columns(&self, _key: &str, _lang: Lang) -> Vec<String> {
        self.table().heads
    }

    /// A click takes holes out or in again.
    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        let row = row.filter(|i| key == HOLES && *i < self.groups.len());
        if let Some(i) = row {
            if !self.without.remove(&i) {
                self.without.insert(i);
            }
            self.renew();
        }
    }

    fn chart(&self, _key: &str) -> Chart {
        let made = self.on.as_ref();
        made.map_or_else(Chart::default, |on| picture(&self.works, on, self.lang))
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            SAID => self.said(),
            STEPS => self.steps.text.clone(),
            key => {
                let own = self.keeping.text(key);
                own.or_else(|| self.program.text(key)).unwrap_or_default()
            }
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == STEPS {
            self.steps.set(text);
            self.renew();
        } else if !self.keeping.set_text(key, text) {
            self.program.set_text(key, text);
        }
        Ok(())
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            FACE => "f_tpa_face_help",
            HOLES => "f_dri_holes_help",
            SPEED | FEED | TAPPING => "f_tpa_speed_help",
            STEPS => "f_dri_steps_help",
            TOPS => "f_dri_tops_help",
            THREADS => "f_dri_threads_help",
            PECK => "f_dri_peck_help",
            TO => "f_dri_to_help",
            FROM => "f_dri_from_help",
            key => return Program::row_help(key, lang),
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if self.keeping.set(key, &value) {
            return;
        }
        if self.program.set(key, &value) {
            return;
        }
        match (key, value) {
            (FACE, FieldValue::Slot { filled: None, .. }) => {
                self.face = None;
                self.on = None;
                self.refused = None;
                self.groups.clear();
                self.without.clear();
            }
            (CYCLE, FieldValue::Choice { selected, .. }) if selected < CYCLES.len() => {
                self.cycle = selected;
            }
            (PECK, FieldValue::Number(v)) if v >= 0.05 => self.peck = v,
            (WAIT, FieldValue::Number(v)) if (0.0..=60.0).contains(&v) => self.wait = v,
            (SPEED, FieldValue::Number(v)) if v > 0.0 => self.speed = v,
            (TAPPING, FieldValue::Number(v)) if v > 0.0 => self.tapping = v,
            (TOPS, FieldValue::Bool(on)) => self.tops = on,
            (THREADS, FieldValue::Bool(on)) => self.threads = on,
            (FEED, FieldValue::Number(v)) if v > 0.0 && v <= 20.0 => self.feed = v,
            (TIP, FieldValue::Angle(v)) if (1.0..=std::f64::consts::PI).contains(&v) => {
                self.tip = v;
            }
            (TO, FieldValue::Choice { selected, .. }) if selected < TOS.len() => self.to = selected,
            (OUT, FieldValue::Length(v)) if v >= 0.0 => self.out = v,
            (FROM, FieldValue::Choice { selected, .. }) if selected < FROMS.len() => {
                self.from = selected;
            }
            _ => {}
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        let zero = self.program.zero;
        self.set_field(key, value);
        match self.program.zero == zero {
            true => self.renew(),
            false => self.take(cx),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == WRITE {
            self.unhindered()?;
            if self.works.is_empty() {
                return Err(self.refused.unwrap_or("err_dri_none"));
            }
            if !self.wrong.is_empty() {
                return Err("err_tpa_hits");
            }
            self.ok(cx)?;
            self.program.save(cx, &self.name, &self.works)?;
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.unhindered()?;
        kept_rows::remember(cx, self, KEPT);
        kept_rows::remember(cx, self, PROGRAM);
        // A path that cannot be made is not kept.
        if let Some(face) = self.face.filter(|_| !self.works.is_empty()) {
            let mut keeping = std::mem::take(&mut self.keeping);
            let besides = Besides {
                left_out: self.without.iter().copied().collect(),
                ..Besides::default()
            };
            keeping.keep(cx, self, &face, besides);
            self.keeping = keeping;
        }
        Ok(Flow::Finish)
    }
}
