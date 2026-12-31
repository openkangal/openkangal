// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mill Program: round the outline of a face, along its openings, or a pocket
//! down to it, as a program for a milling machine (docs/design/
//! tool-paths.md). The path is kept with the part on request.

use super::clamped::Clamped;
use super::kept_path::{Besides, Keeping};
use super::program::{hits, picture, Program, Work, KEPT as PROGRAM};
use super::{kept_rows, words};
use crate::command::{
    more_heading, Chart, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::i18n::{tr, Lang};
use crate::naming::{FaceName, SubName};
use crate::units::{NumberFormat, Quantity as Q};
use glam::Vec3Swizzles;
use kangal_paths::cutting::{Cut, RESISTANCES};
use kangal_paths::entry;
use kangal_paths::facing;
use kangal_paths::field::Field as Raw;
use kangal_paths::inside_first;
use kangal_paths::leads::{self, with_leads, Bridges};
use kangal_paths::mill::{
    beside, depths, outline, plunge, pocket, rings, Entry, Feeds, Heights, Refused,
};
use kangal_paths::moves::Move;
use kangal_paths::piece::{reversed, Ring};
use kangal_paths::rest;

const FACE: &str = "f_tpa_face";
const KIND: &str = "f_mil_kind";
const KINDS: &[&str] = &[
    "mil_outline",
    "mil_openings",
    "mil_pocket",
    "mil_both",
    "mil_flat",
];
const CUTTER: &str = "f_mil_cutter";
const TEETH: &str = "f_mil_teeth";
const SPEED: &str = "f_tpa_speed";
const FEED: &str = "f_mil_feed";
const DEEP: &str = "f_mil_deep";
const SIDE: &str = "f_mil_side";
const METAL: &str = "f_mil_metal";
/// As [`RESISTANCES`], with one before for a material not told.
const METALS: &[&str] = &[
    "tpa_not_told",
    "tpa_steel_soft",
    "tpa_steel_hard",
    "tpa_steel_low_alloy",
    "tpa_steel_tool",
    "tpa_stainless",
    "tpa_iron_grey",
    "tpa_aluminium",
    "tpa_titanium",
];
const SAID: &str = "f_tpa_said";
const PICTURE: &str = "f_tpa_picture";
const WRITE: &str = "f_tpa_write";
const EXTRA: &str = "f_mil_extra";
const FLOOR: &str = "f_mil_floor";
const RAW: &str = "f_mil_raw";
const OUT: &str = "f_mil_out";
const DOWN: &str = "f_mil_down";
const CLIMB: &str = "f_mil_climb";
pub(super) const KEPT: &[&str] = &[
    KIND, CUTTER, TEETH, SPEED, FEED, DEEP, SIDE, METAL, EXTRA, FLOOR, RAW, OUT, DOWN, CLIMB, LEAD,
    BRIDGES, WIDE, HIGH, ENTRY, ANGLE, BEFORE,
];
/// How much more a worn edge takes.
const WORN: f64 = 1.3;
const ENTRY: &str = "f_mil_entry";
/// A helix has room in a pocket only.
const ENTRIES: [&[&str]; 2] = [
    &["mil_straight", "mil_ramp"],
    &["mil_straight", "mil_ramp", "mil_helix"],
];
const ANGLE: &str = "f_mil_angle";
const BEFORE: &str = "f_mil_before";
const LEAD: &str = "f_mil_lead";
const BRIDGES: &str = "f_mil_bridges";
const WIDE: &str = "f_mil_bridge_wide";
const HIGH: &str = "f_mil_bridge_high";
const POCKET: usize = 2;
/// The openings, then the outline.
const BOTH: usize = 3;
/// The top of the raw piece, cut flat down to the face.
const FLAT: usize = 4;

pub struct MillProgram {
    face: Option<FaceName>,
    on: Option<Clamped>,
    /// Why there is no path, in words.
    refused: Option<String>,
    name: String,
    kind: usize,
    cutter: f64,
    teeth: i64,
    /// m/min.
    speed: f64,
    /// mm a tooth.
    feed: f64,
    deep: f64,
    /// Between rings, percent of the diameter.
    side: f64,
    metal: usize,
    /// Left standing at walls and floor.
    extra: f64,
    floor: f64,
    /// How far the raw piece reaches above the part.
    raw: f64,
    /// How far an outline goes below the part.
    out: f64,
    /// Feed straight down, percent.
    down: f64,
    climb: bool,
    /// Radius of the quarter circles in and out; 0: none.
    lead: f64,
    bridges: Bridges,
    /// A place in [`ENTRIES`], and the angle down, radians.
    entry: usize,
    angle: f64,
    /// The diameter of the cutter that was there before; 0: none.
    before: f64,
    program: Program,
    keeping: Keeping,
    works: Vec<Work>,
    notes: Vec<String>,
    wrong: String,
    reading: NumberFormat,
    lang: Lang,
}

impl Default for MillProgram {
    fn default() -> Self {
        MillProgram {
            face: None,
            on: None,
            refused: None,
            name: String::new(),
            kind: 0,
            cutter: 6.0,
            teeth: 2,
            speed: 60.0,
            feed: 0.02,
            deep: 1.5,
            side: 40.0,
            metal: 0,
            extra: 0.0,
            floor: 0.0,
            raw: 0.0,
            out: 0.5,
            down: 30.0,
            climb: true,
            lead: 3.0,
            bridges: Bridges {
                count: 4,
                wide: 6.0,
                high: 1.5,
            },
            entry: 1,
            angle: 3f64.to_radians(),
            before: 0.0,
            program: Program::default(),
            keeping: Keeping::default(),
            works: Vec::new(),
            notes: Vec::new(),
            wrong: String::new(),
            reading: NumberFormat::default(),
            lang: Lang::default(),
        }
    }
}

impl MillProgram {
    /// Its tools with their moves and how the part lies, or why there are none.
    pub(super) fn made(self) -> Result<(Vec<Work>, Clamped), String> {
        match (self.refused, self.on) {
            (None, Some(on)) if !self.works.is_empty() => Ok((self.works, on)),
            (why, _) => Err(why.unwrap_or_default()),
        }
    }

    fn word(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }

    fn take(&mut self, cx: &Cx) {
        self.name = format!("{} {}", cx.doc.state.name, self.word("mil_file"));
        self.refused = None;
        self.on = None;
        if let Some(face) = self.face {
            match Clamped::new(cx, &face, self.program.zero) {
                Ok(on) => {
                    self.on = Some(on);
                    let base = self.word("mil_file");
                    self.keeping.propose(&cx.doc, &base);
                }
                Err(why) => self.refused = Some(self.word(why)),
            }
        }
        self.renew();
    }

    fn radius(&self) -> f64 {
        self.cutter / 2.0
    }

    fn cut(&self) -> Cut {
        let turns = self.program.turns(self.cutter, self.speed);
        Cut {
            diameter: self.cutter,
            teeth: self.teeth as u32,
            // As fast as the machine lets it be.
            speed: turns * std::f64::consts::PI * self.cutter / 1000.0,
            feed_per_tooth: self.feed,
            wide: self.cutter,
            deep: self.deep,
        }
    }

    fn feeds(&self) -> Feeds {
        let cut = self.cut().feed();
        Feeds {
            cut,
            down: cut * self.down / 100.0,
        }
    }

    /// What stands round the path, what is cut on its left.
    fn border(&self, on: &Clamped) -> Vec<Ring> {
        let edges = on.edges.iter();
        match self.kind {
            0 => {
                let outer = edges.filter(|e| e.outer);
                outer.map(|e| reversed(&e.ring)).collect()
            }
            1 => {
                let inner = edges.filter(|e| !e.outer);
                inner.map(|e| e.ring.clone()).collect()
            }
            BOTH => edges
                .map(|e| match e.outer {
                    true => reversed(&e.ring),
                    false => e.ring.clone(),
                })
                .collect(),
            // An opening in the floor is no island: nothing stands there.
            _ => edges
                .filter(|e| e.outer || e.walled > 0.0)
                .map(|e| match e.outer {
                    true => e.ring.clone(),
                    false => reversed(&e.ring),
                })
                .collect(),
        }
    }

    /// The path, and what is to be said of it.
    fn work(&self, on: &Clamped) -> Result<(Work, Vec<String>), String> {
        let mut notes = Vec::new();
        let because = |r: Refused| match r {
            Refused::Broken => self.word("err_mil_border"),
            Refused::TooWide => self.word("err_mil_wide"),
            Refused::Size => self.word("err_tpa_number"),
            Refused::Step(most) => {
                let share = format!("{:.0}", (100.0 * most / self.cutter).floor());
                words::filled(&self.word("mil_step"), &[share])
            }
        };
        let border = self.border(on);
        if border.is_empty() && self.kind != FLAT {
            return Err(self.word("err_mil_none"));
        }
        let bottom = match self.kind {
            POCKET | FLAT => on.face + self.floor,
            _ => on.lo.z - self.out,
        };
        let zs = depths(self.raw, bottom, self.deep);
        if zs.is_empty() {
            return Err(self.word("err_mil_flat"));
        }
        let heights = Heights {
            travel: self.raw + self.program.travel,
            start: self.raw + self.program.start,
        };
        let feeds = self.feeds();
        let (radius, top) = (self.radius(), self.raw);
        let keep = radius + self.extra;
        let straight = plunge(feeds.down);
        let ramp = entry::ramp(self.angle, feeds.cut, feeds.down);
        // A little less than the radius, so that no pin stays in the middle.
        let around = 0.9 * radius;
        let helix = entry::helix(&border, keep, around, self.angle, feeds.cut, feeds.down);
        let entry: Entry = match self.entry {
            0 => &straight,
            2 if self.kind == POCKET => &helix,
            _ => &ramp,
        };
        let path = if self.kind == FLAT {
            let step = self.cutter * self.side / 100.0;
            let ways = facing::ways(on.lo.xy(), on.hi.xy(), radius, step).map_err(because)?;
            facing::moves(&ways, &zs, heights, feeds)
        } else if self.kind == POCKET {
            let step = self.cutter * self.side / 100.0;
            if self.before > 0.0 {
                let ways = rest::ways(&border, radius, self.before / 2.0, self.extra, step);
                let ways = ways.map_err(because)?;
                if ways.is_empty() {
                    return Err(self.word("err_mil_rest"));
                }
                rest::moves(&ways, &zs, heights, feeds)
            } else {
                let ways = rings(&border, radius, self.extra, step).map_err(because)?;
                pocket(
                    &border, &ways, keep, &zs, top, heights, feeds, self.climb, entry,
                )
            }
        } else {
            let found = beside(&border, radius, self.extra).map_err(because)?;
            let order = inside_first::order(&found).into_iter();
            let led = |i: usize| with_leads(&found[i], &border, self.lead, keep);
            let ways: Vec<Ring> = order.map(led).collect();
            let mut places = Vec::new();
            let mut fewer = 0;
            for way in &ways {
                // As many as there is room for.
                let of = |count| {
                    let bridges = Bridges {
                        count,
                        ..self.bridges
                    };
                    leads::places(way, bridges, radius)
                };
                let own = (0..=self.bridges.count).rev().find_map(of);
                let own = own.unwrap_or_default();
                fewer += usize::from(own.len() < self.bridges.count);
                places.extend(own);
            }
            let all = outline(&ways, &zs, top, heights, feeds, self.climb, entry);
            // No higher than half the part, or nothing would be cut there.
            let high = self.bridges.high.min(-on.lo.z / 2.0);
            let reach = self.bridges.wide / 2.0 + radius;
            if fewer > 0 {
                let said = self.word("mil_fewer");
                notes.push(words::filled(&said, &[fewer.to_string()]));
            }
            leads::over(&all, &places, reach, on.lo.z + high, feeds.down)
        };
        let mut moves = vec![Move::Tool {
            number: self.program.first_tool,
            name: format!("{} {:.3}", self.word("mil_tool"), self.cutter),
            turns: self.program.turns(self.cutter, self.speed),
            coolant: self.program.coolant,
        }];
        moves.extend(path);
        let work = Work {
            radius,
            end: 0.0,
            moves,
        };
        Ok((work, notes))
    }

    /// Cuts a box as large as the part: what is taken away, and what is wrong.
    fn watched(&self, on: &Clamped, works: &[Work]) -> (String, String) {
        let cell = (self.radius() / 8.0).max(0.1);
        let mut raw = Raw::new(on.lo.xy(), on.hi.xy(), self.raw, cell);
        let length = |v: f64| self.reading.result(Q::Length, v);
        let mut crash = String::new();
        for w in works {
            if let Some(c) = raw.run(&w.moves, w.radius).first() {
                let values = [length(c.deep), length(c.place.x), length(c.place.y)];
                crash = words::filled(&self.word("mil_crash"), &values);
            }
        }
        let removed = self.reading.result(Q::Volume, raw.removed());
        let said = words::filled(&self.word("mil_removed"), &[removed]);
        (said, crash)
    }

    fn renew(&mut self) {
        self.works.clear();
        self.wrong.clear();
        let Some(on) = &self.on else { return };
        match self.work(on) {
            Ok((work, notes)) => {
                self.notes = notes;
                let works = vec![work];
                self.wrong = hits(&works, on, &self.reading, self.lang);
                // What a cutter before it took away is not known here.
                if self.kind != POCKET || self.before == 0.0 {
                    let (said, crash) = self.watched(on, &works);
                    self.notes.push(said);
                    if self.wrong.is_empty() {
                        self.wrong = crash;
                    }
                }
                self.works = works;
                self.refused = None;
            }
            Err(why) => self.refused = Some(why),
        }
    }

    fn said(&self) -> String {
        if let Some(why) = &self.refused {
            return why.clone();
        }
        let Some(on) = &self.on else {
            return String::new();
        };
        let feeds = self.feeds();
        let values = [
            format!("{:.0}", self.cut().turns()),
            format!("{:.0}", feeds.cut),
        ];
        let mut out = vec![words::filled(&self.word("mil_said"), &values)];
        if let Some((_, metal)) = self.metal.checked_sub(1).and_then(|k| RESISTANCES.get(k)) {
            let load = self.cut().load(*metal, WORN);
            let values = [format!("{:.2}", load.power), format!("{:.2}", load.moment)];
            out.push(words::filled(&self.word("mil_load"), &values));
        }
        let open = on.edges.iter().any(|e| e.outer && e.walled < 1.0 - 1e-9);
        if self.kind == POCKET && open {
            out.push(self.word("mil_open"));
        }
        out.push(self.program.time(&self.works, self.lang));
        out.extend(self.notes.iter().cloned());
        out.push(match self.wrong.is_empty() {
            true => self.word("tpa_air"),
            false => self.wrong.clone(),
        });
        out.join("\n")
    }
}

impl Command for MillProgram {
    fn id(&self) -> &'static str {
        "make_mill_program"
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
        self.keeping.begin(cx, "make_mill_program");
        self.sync(cx);
        let chosen = cx.selection.first().cloned();
        if let Some(item) = chosen {
            self.pick(cx, &item);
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
            self.take(cx);
        }
        Flow::Continue
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let mut out = vec![
            row(
                FACE,
                FieldValue::Slot {
                    filled: self.face.map(Pick::Face),
                    active: true,
                },
            ),
            row(KIND, choice(KINDS, self.kind)),
        ];
        out.extend(self.program.main_rows());
        out.push(row(CUTTER, FieldValue::Length(self.cutter)));
        let (value, min, max) = (self.teeth, 1, 20);
        out.push(row(TEETH, FieldValue::Integer { value, min, max }));
        out.push(row(SPEED, FieldValue::Number(self.speed)));
        out.push(row(FEED, FieldValue::Length(self.feed)));
        out.push(row(DEEP, FieldValue::Length(self.deep)));
        match self.kind {
            POCKET | FLAT => out.push(row(SIDE, FieldValue::Number(self.side))),
            _ => {
                out.push(row(OUT, FieldValue::Length(self.out)));
                let (value, min, max) = (self.bridges.count as i64, 0, 50);
                out.push(row(BRIDGES, FieldValue::Integer { value, min, max }));
            }
        }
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
        if self.kind != FLAT {
            out.push(row(EXTRA, FieldValue::Length(self.extra)));
        }
        if self.kind == FLAT {
            out.push(row(FLOOR, FieldValue::Length(self.floor)));
        } else if self.kind == POCKET {
            out.push(row(FLOOR, FieldValue::Length(self.floor)));
            out.push(row(BEFORE, FieldValue::Length(self.before)));
        } else {
            out.push(row(LEAD, FieldValue::Length(self.lead)));
            if self.bridges.count > 0 {
                out.push(row(WIDE, FieldValue::Length(self.bridges.wide)));
                out.push(row(HIGH, FieldValue::Length(self.bridges.high)));
            }
        }
        out.push(row(RAW, FieldValue::Length(self.raw)));
        out.push(row(DOWN, FieldValue::Number(self.down)));
        // Over a flat top the cutter goes forth and back, and down beside it.
        if self.kind != FLAT {
            out.push(row(CLIMB, FieldValue::Bool(self.climb)));
            let ways = ENTRIES[usize::from(self.kind == POCKET)];
            let chosen = self.entry.min(ways.len() - 1);
            out.push(row(ENTRY, choice(ways, chosen)));
            if chosen > 0 {
                out.push(row(ANGLE, FieldValue::Angle(self.angle)));
            }
        }
        out.push(row(METAL, choice(METALS, self.metal)));
        out.extend(self.program.more_rows(false));
        out
    }

    /// These numbers are no part of the document.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    fn chart(&self, _key: &str) -> Chart {
        let made = self.on.as_ref();
        made.map_or_else(Chart::default, |on| picture(&self.works, on, self.lang))
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            SAID => self.said(),
            key => {
                let own = self.keeping.text(key);
                own.or_else(|| self.program.text(key)).unwrap_or_default()
            }
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if !self.keeping.set_text(key, text) {
            self.program.set_text(key, text);
        }
        Ok(())
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            FACE => "f_tpa_face_help",
            KIND => "f_mil_kind_help",
            SPEED | FEED => "f_tpa_speed_help",
            SIDE => "f_mil_side_help",
            DOWN => "f_mil_down_help",
            RAW => "f_mil_raw_help",
            ENTRY | ANGLE => "f_mil_entry_help",
            BEFORE => "f_mil_before_help",
            LEAD => "f_mil_lead_help",
            BRIDGES | HIGH => "f_mil_bridges_help",
            CLIMB => "f_mil_climb_help",
            METAL => "f_mil_metal_help",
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
            }
            (KIND, FieldValue::Choice { selected, .. }) if selected < KINDS.len() => {
                self.kind = selected;
            }
            (METAL, FieldValue::Choice { selected, .. }) if selected < METALS.len() => {
                self.metal = selected;
            }
            (CUTTER, FieldValue::Length(v)) if v >= 0.05 => self.cutter = v,
            (TEETH, FieldValue::Integer { value, .. }) => self.teeth = value.clamp(1, 20),
            (SPEED, FieldValue::Number(v)) if v > 0.0 => self.speed = v,
            (FEED, FieldValue::Length(v)) if v > 0.0 => self.feed = v,
            (DEEP, FieldValue::Length(v)) if v >= 0.01 => self.deep = v,
            (SIDE, FieldValue::Number(v)) if (1.0..=100.0).contains(&v) => self.side = v,
            (OUT, FieldValue::Length(v)) if v >= 0.0 => self.out = v,
            (EXTRA, FieldValue::Length(v)) if v >= 0.0 => self.extra = v,
            (FLOOR, FieldValue::Length(v)) if v >= 0.0 => self.floor = v,
            (RAW, FieldValue::Length(v)) if v >= 0.0 => self.raw = v,
            (DOWN, FieldValue::Number(v)) if (1.0..=100.0).contains(&v) => self.down = v,
            (CLIMB, FieldValue::Bool(on)) => self.climb = on,
            (ENTRY, FieldValue::Choice { selected, .. }) if selected < ENTRIES[1].len() => {
                self.entry = selected;
            }
            (ANGLE, FieldValue::Angle(v)) if (0.005..=0.8).contains(&v) => self.angle = v,
            (BEFORE, FieldValue::Length(v)) if v >= 0.0 => self.before = v,
            (LEAD, FieldValue::Length(v)) if v >= 0.0 => self.lead = v,
            (BRIDGES, FieldValue::Integer { value, .. }) => {
                self.bridges.count = value.clamp(0, 50) as usize;
            }
            (WIDE, FieldValue::Length(v)) if v > 0.0 => self.bridges.wide = v,
            (HIGH, FieldValue::Length(v)) if v > 0.0 => self.bridges.high = v,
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
            if self.works.is_empty() {
                return Err("err_mil_none");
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
        kept_rows::remember(cx, self, KEPT);
        kept_rows::remember(cx, self, PROGRAM);
        // A path that cannot be made is not kept.
        if let Some(face) = self.face.filter(|_| !self.works.is_empty()) {
            let mut keeping = std::mem::take(&mut self.keeping);
            keeping.keep(cx, self, &face, Besides::default());
            self.keeping = keeping;
        }
        Ok(Flow::Finish)
    }
}
