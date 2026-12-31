// SPDX-License-Identifier: AGPL-3.0-or-later
//! Form Program: a part of any form from above, layer by layer, by lines or by
//! height, as a program for a milling machine (docs/design/
//! tool-paths-forms.md). It changes no document.

use super::form_path::{lines, Apart, Asked, Kind, Path, Wrong};
use super::kept_path::{Besides, Keeping};
use super::lying::Lying;
use super::program::{Program, Work, KEPT as PROGRAM};
use super::turned_table::{TurnedTable, KEPT as TABLE};
use super::{kept_rows, words};
use crate::command::{
    more_heading, Axis, Chart, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter,
    SelItem, Series,
};
use crate::i18n::{tr, Lang};
use crate::naming::{FaceName, SubName};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_paths::form::cutter::Cutter;
use kangal_paths::form::holder::Holder;
use kangal_paths::mill::Feeds;
use kangal_paths::moves::Move;

const FACE: &str = "f_tpa_face";
const LIES: &str = "f_frm_lies";
const LYING: &[&str] = &["frm_up", "frm_down"];
const KIND: &str = "f_frm_kind";
const KINDS: &[&str] = &["frm_layers", "frm_lines", "frm_height", "frm_corners"];
const CUTTER: &str = "f_mil_cutter";
const CORNER: &str = "f_frm_corner";
const TEETH: &str = "f_mil_teeth";
const SPEED: &str = "f_tpa_speed";
const FEED: &str = "f_mil_feed";
const DEEP: &str = "f_mil_deep";
const ROWS: &str = "f_frm_rows";
const BY: &str = "f_frm_by";
const BYS: &[&str] = &["frm_by_ridge", "frm_by_apart"];
const RIDGE: &str = "f_frm_ridge";
const SLOPE: &str = "f_frm_slope";
const SPLIT: &str = "f_frm_split";
const CORNERS: &str = "f_frm_corners";
const BEFORE: &str = "f_frm_before";
const BEFORE_CORNER: &str = "f_frm_before_corner";
const LEAST: &str = "f_frm_least";
const APART: &str = "f_frm_apart";
const COMPUTE: &str = "f_frm_compute";
const SAID: &str = "f_tpa_said";
const PICTURE: &str = "f_tpa_picture";
const WRITE: &str = "f_tpa_write";
const LEFT: &str = "f_frm_left";
const ANGLE: &str = "f_frm_angle";
const ONE_WAY: &str = "f_frm_one_way";
const AWAY: &str = "f_frm_away";
const AWAY_BY: &str = "f_frm_away_by";
const TOLERANCE: &str = "f_frm_tolerance";
const RAW: &str = "f_mil_raw";
const BESIDE: &str = "f_frm_beside";
const LOWEST: &str = "f_frm_lowest";
const RAMP: &str = "f_frm_ramp";
const SINK: &str = "f_mil_angle";
const CLIMB: &str = "f_mil_climb";
const DOWN: &str = "f_mil_down";
const HOLDER: &str = "f_frm_holder";
const STICKS: &str = "f_frm_sticks";
pub(super) const KEPT: &[&str] = &[
    CORNERS,
    LIES,
    KIND,
    CUTTER,
    CORNER,
    TEETH,
    SPEED,
    FEED,
    DEEP,
    ROWS,
    BY,
    RIDGE,
    SLOPE,
    APART,
    LEFT,
    ANGLE,
    ONE_WAY,
    AWAY_BY,
    TOLERANCE,
    RAW,
    BESIDE,
    LOWEST,
    RAMP,
    SINK,
    CLIMB,
    DOWN,
    HOLDER,
    STICKS,
    SPLIT,
    BEFORE,
    BEFORE_CORNER,
    LEAST,
];

pub struct FormProgram {
    face: Option<FaceName>,
    /// The part lies on the face.
    down_on: bool,
    on: Option<Lying>,
    name: String,
    /// Clicks are faces to keep away from.
    picks_away: bool,
    teeth: i64,
    /// m/min.
    speed: f64,
    /// mm a tooth.
    feed: f64,
    /// Feed straight down, percent.
    down: f64,
    diameter: f64,
    corner: f64,
    /// Between rows of a layer, percent of the diameter.
    rows: f64,
    by_apart: bool,
    ridge: f64,
    slope: f64,
    /// Lines only up to the slope, heights only from it on.
    split: bool,
    /// The diameter of the cutter before and the radius of its corners; 0: none.
    before: [f64; 2],
    /// Less than this of what it left does not count.
    least: f64,
    apart: f64,
    ramp: bool,
    sink: f64,
    holder: f64,
    sticks: f64,
    /// The rest of what is asked; what stands above goes in when it is worked
    /// out.
    asked: Asked,
    table: TurnedTable,
    program: Program,
    keeping: Keeping,
    path: Option<Path>,
    works: Vec<Work>,
    said: String,
    reading: NumberFormat,
    lang: Lang,
}

impl Default for FormProgram {
    fn default() -> Self {
        FormProgram {
            face: None,
            down_on: true,
            on: None,
            name: String::new(),
            picks_away: false,
            teeth: 2,
            speed: 60.0,
            feed: 0.02,
            down: 30.0,
            diameter: 6.0,
            corner: 0.0,
            rows: 40.0,
            by_apart: false,
            ridge: 0.005,
            slope: std::f64::consts::FRAC_PI_4,
            split: false,
            before: [0.0; 2],
            least: 0.05,
            apart: 0.3,
            ramp: true,
            sink: 3f64.to_radians(),
            holder: 0.0,
            sticks: 30.0,
            asked: Asked {
                kind: Kind::Layers,
                cutter: Cutter::new(6.0, 0.0),
                left: 0.3,
                deep: 1.5,
                rows: 2.4,
                apart: Apart::Typed(0.3),
                angle: 0.0,
                one_way: false,
                climb: true,
                ramp: None,
                tolerance: 0.02,
                above: 0.0,
                beside: 0.0,
                lowest: 0.0,
                away: Vec::new(),
                away_by: 0.5,
                holder: None,
                split: None,
                before: None,
                corners: 0,
            },
            table: TurnedTable::default(),
            program: Program::default(),
            keeping: Keeping::default(),
            path: None,
            works: Vec::new(),
            said: String::new(),
            reading: NumberFormat::default(),
            lang: Lang::default(),
        }
    }
}

impl FormProgram {
    fn word(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }

    /// Something is asked otherwise: the path is no longer the one asked for.
    fn forget(&mut self) {
        self.path = None;
        self.works.clear();
        self.said.clear();
    }

    fn take(&mut self, cx: &Cx) {
        self.name = format!("{} {}", cx.doc.state.name, self.word("frm_file"));
        self.forget();
        self.on = None;
        if let Some(face) = self.face {
            match Lying::new(cx, &face, self.down_on, self.program.zero, &self.table) {
                Ok(on) => self.on = Some(on),
                Err(why) => self.said = self.word(why),
            }
        }
    }

    fn turns(&self) -> f64 {
        self.program.turns(self.diameter, self.speed)
    }

    fn feeds(&self) -> Feeds {
        let cut = self.turns() * self.teeth as f64 * self.feed;
        Feeds {
            cut,
            down: cut * self.down / 100.0,
        }
    }

    fn compute(&mut self) -> Result<(), &'static str> {
        self.forget();
        let on = self.on.as_ref().ok_or("err_frm_face")?;
        let asked = Asked {
            cutter: Cutter::new(self.diameter, self.corner),
            rows: self.diameter * self.rows / 100.0,
            apart: match self.by_apart {
                true => Apart::Typed(self.apart),
                false => Apart::Ridge {
                    high: self.ridge,
                    slope: self.slope,
                },
            },
            split: self.split.then_some(self.slope),
            before: (self.before[0] > 0.0)
                .then(|| (Cutter::new(self.before[0], self.before[1]), self.least)),
            ramp: self.ramp.then_some(self.sink),
            holder: (self.holder > 0.0).then_some(Holder {
                radius: self.holder / 2.0,
                from: self.sticks,
            }),
            ..self.asked.clone()
        };
        let feeds = self.feeds();
        let path = asked.path(on, self.program.travel, self.program.start, feeds)?;
        let mut moves = vec![Move::Tool {
            number: self.program.first_tool,
            name: format!("{} {:.3}", self.word("mil_tool"), self.diameter),
            turns: self.turns(),
            coolant: self.program.coolant,
        }];
        moves.extend(on.side.as_ref().map(|s| self.table.turn(s)));
        moves.extend(path.moves.iter().cloned());
        self.works = vec![Work {
            radius: asked.cutter.radius(),
            end: asked.cutter.round,
            moves,
        }];
        self.said = self.words_of(&path, feeds);
        self.path = Some(path);
        Ok(())
    }

    fn words_of(&self, path: &Path, feeds: Feeds) -> String {
        let say = |key: &str, values: &[String]| words::filled(&self.word(key), values);
        let length = |v: f64| self.reading.result(Q::Length, v);
        let turns = format!("{:.0}", self.turns());
        let mut out = vec![say("mil_said", &[turns, format!("{:.0}", feeds.cut)])];
        out.push(self.program.time(&self.works, self.lang));
        if let Some((on, side)) = self.on.as_ref().and_then(|on| Some((on, on.side?))) {
            let corners = on.corners();
            let f = &self.reading;
            out.push(self.table.said(&side, on.zero, &corners, f, self.lang));
        }
        if let Some(apart) = path.apart {
            out.push(say("frm_apart_said", &[length(apart)]));
        }
        if let Some(removed) = path.removed {
            let removed = self.reading.result(Q::Volume, removed);
            out.push(say("mil_removed", &[removed]));
        }
        if let Some(sticks) = path.out {
            out.push(say("frm_sticks_said", &[length(sticks)]));
        }
        out.push(match &path.wrong {
            None => self.word("frm_air"),
            Some(Wrong::Fast(c)) => {
                let values = [length(c.deep), length(c.place.x), length(c.place.y)];
                say("mil_crash", &values)
            }
            Some(Wrong::In(f)) => {
                let values = [length(f.deep), length(f.place.x), length(f.place.y)];
                say("frm_in", &values)
            }
            Some(Wrong::Holder(f)) => {
                let values = [length(f.deep), length(f.place.x), length(f.place.y)];
                say("frm_holder_in", &values)
            }
        });
        out.join("\n")
    }

    /// There is a path, and nothing is wrong with it.
    fn is_good(&self) -> bool {
        self.path.as_ref().is_some_and(|p| p.wrong.is_none())
    }
}

impl Command for FormProgram {
    fn id(&self) -> &'static str {
        "make_form_program"
    }

    fn prompt(&self) -> &'static str {
        match self.picks_away {
            true => "prompt_frm_away",
            false => "prompt_frm_face",
        }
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
        kept_rows::recall(cx, self, TABLE);
        self.asked.away = self.keeping.begin(cx, "make_form_program").away;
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
        if self.on.as_ref().map(|on| on.is_of(cx, &face)) == Some(false) {
            self.take(cx);
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let SelItem::Sub { name, .. } = item else {
            return Flow::Continue;
        };
        if self.picks_away {
            // A second click takes it out again.
            match self.asked.away.iter().position(|n| n == name) {
                Some(k) => drop(self.asked.away.remove(k)),
                None => self.asked.away.push(name.clone()),
            }
            self.forget();
        } else if let SubName::Face(face) = name {
            self.face = Some(*face);
            self.take(cx);
        }
        Flow::Continue
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let length = FieldValue::Length;
        let a = &self.asked;
        let is_layers = a.kind == Kind::Layers;
        let mut out = vec![
            row(
                FACE,
                FieldValue::Slot {
                    filled: self.face.map(Pick::Face),
                    active: !self.picks_away,
                },
            ),
            row(LIES, choice(LYING, usize::from(self.down_on))),
            row(KIND, choice(KINDS, a.kind as usize)),
        ];
        out.extend(self.program.main_rows());
        out.push(row(CUTTER, length(self.diameter)));
        out.push(row(CORNER, length(self.corner)));
        let (value, min, max) = (self.teeth, 1, 20);
        out.push(row(TEETH, FieldValue::Integer { value, min, max }));
        out.push(row(SPEED, FieldValue::Number(self.speed)));
        out.push(row(FEED, length(self.feed)));
        out.push(row(LEFT, length(a.left)));
        if is_layers {
            out.push(row(DEEP, length(a.deep)));
            out.push(row(ROWS, FieldValue::Number(self.rows)));
        } else {
            if a.kind == Kind::Corners {
                let (value, min, max) = (a.corners as i64, 0, 20);
                out.push(row(CORNERS, FieldValue::Integer { value, min, max }));
            }
            out.push(row(BY, choice(BYS, usize::from(self.by_apart))));
            if self.by_apart {
                out.push(row(APART, length(self.apart)));
            } else {
                out.push(row(RIDGE, length(self.ridge)));
            }
            let split = self.split && a.kind != Kind::Corners;
            if split || !self.by_apart {
                out.push(row(SLOPE, FieldValue::Angle(self.slope)));
            }
            if a.kind != Kind::Corners {
                out.push(row(SPLIT, FieldValue::Bool(self.split)));
            }
        }
        let enabled = self.on.is_some();
        out.push(row(COMPUTE, FieldValue::Button { enabled }));
        if !self.said.is_empty() {
            out.push(row(SAID, FieldValue::Text));
        }
        if self.path.is_some() {
            out.push(row(PICTURE, FieldValue::Chart));
        }
        if self.is_good() {
            out.extend(self.keeping.rows());
        }
        let enabled = self.is_good();
        out.push(row(WRITE, FieldValue::Button { enabled }));
        out.push(more_heading());
        if matches!(a.kind, Kind::Layers | Kind::Lines) {
            out.push(row(ANGLE, FieldValue::Angle(a.angle)));
        }
        if !is_layers {
            out.push(row(ONE_WAY, FieldValue::Bool(a.one_way)));
        }
        if matches!(a.kind, Kind::Lines | Kind::Height) {
            out.push(row(BEFORE, length(self.before[0])));
            if self.before[0] > 0.0 {
                out.push(row(BEFORE_CORNER, length(self.before[1])));
                out.push(row(LEAST, length(self.least)));
            }
        }
        out.push(row(
            AWAY,
            FieldValue::Slot {
                filled: (!a.away.is_empty()).then_some(Pick::Several(a.away.len())),
                active: self.picks_away,
            },
        ));
        if !a.away.is_empty() {
            out.push(row(AWAY_BY, length(a.away_by)));
        }
        out.push(row(LOWEST, length(a.lowest)));
        out.push(row(RAW, length(a.above)));
        if is_layers {
            out.push(row(BESIDE, length(a.beside)));
            out.push(row(CLIMB, FieldValue::Bool(a.climb)));
            out.push(row(RAMP, FieldValue::Bool(self.ramp)));
            if self.ramp {
                out.push(row(SINK, FieldValue::Angle(self.sink)));
            }
        }
        out.push(row(DOWN, FieldValue::Number(self.down)));
        out.push(row(TOLERANCE, length(a.tolerance)));
        out.push(row(HOLDER, length(self.holder)));
        if self.holder > 0.0 {
            out.push(row(STICKS, length(self.sticks)));
        }
        out.extend(self.table.rows());
        out.extend(self.program.more_rows(false));
        out
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            SAID => self.said.clone(),
            key => {
                let own = self.keeping.text(key);
                own.or_else(|| self.program.text(key)).unwrap_or_default()
            }
        }
    }

    /// These numbers are no part of the document.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    fn chart(&self, _key: &str) -> Chart {
        let (Some(on), Some(path)) = (&self.on, &self.path) else {
            return Chart::default();
        };
        let axis = |title: &str| Axis {
            title: title.to_owned(),
            logarithmic: false,
        };
        let names = ["frm_part", "tpa_cutting", "tpa_rapid"];
        let all = names.into_iter().zip(lines(&path.moves, on));
        Chart {
            x: axis("X"),
            y: axis("Y"),
            series: all
                .map(|(name, points)| Series {
                    name: self.word(name),
                    points,
                })
                .collect(),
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
            LIES => "f_frm_lies_help",
            KIND => "f_frm_kind_help",
            CORNER => "f_frm_corner_help",
            SPEED | FEED => "f_tpa_speed_help",
            ROWS => "f_frm_rows_help",
            RIDGE | SLOPE => "f_frm_ridge_help",
            CORNERS => "f_frm_corners_help",
            SPLIT => "f_frm_split_help",
            BEFORE | BEFORE_CORNER | LEAST => "f_frm_before_help",
            LEFT => "f_frm_left_help",
            AWAY => "f_frm_away_help",
            LOWEST => "f_frm_lowest_help",
            RAW => "f_mil_raw_help",
            TOLERANCE => "f_frm_tolerance_help",
            HOLDER | STICKS => "f_frm_holder_help",
            DOWN => "f_mil_down_help",
            CLIMB => "f_mil_climb_help",
            key => match TurnedTable::row_help(key) {
                Some(help) => help,
                None => return Program::row_help(key, lang),
            },
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if self.keeping.set(key, &value)
            || self.program.set(key, &value)
            || self.table.set(key, &value)
        {
            return;
        }
        let a = &mut self.asked;
        match (key, value) {
            (FACE, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.face = None;
                    self.on = None;
                }
                self.picks_away &= !active;
            }
            (AWAY, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    a.away.clear();
                }
                self.picks_away = active;
            }
            (LIES, FieldValue::Choice { selected, .. }) => self.down_on = selected == 1,
            (KIND, FieldValue::Choice { selected, .. }) => {
                a.kind = match selected {
                    0 => Kind::Layers,
                    1 => Kind::Lines,
                    2 => Kind::Height,
                    _ => Kind::Corners,
                }
            }
            (CUTTER, FieldValue::Length(v)) if v >= 0.05 => self.diameter = v,
            (CORNER, FieldValue::Length(v)) if v >= 0.0 => self.corner = v,
            (TEETH, FieldValue::Integer { value, .. }) => self.teeth = value.clamp(1, 20),
            (SPEED, FieldValue::Number(v)) if v > 0.0 => self.speed = v,
            (FEED, FieldValue::Length(v)) if v > 0.0 => self.feed = v,
            (LEFT, FieldValue::Length(v)) if v >= 0.0 => a.left = v,
            (DEEP, FieldValue::Length(v)) if v >= 0.01 => a.deep = v,
            // Wider than the cutter strips would stay.
            (ROWS, FieldValue::Number(v)) if (1.0..=95.0).contains(&v) => self.rows = v,
            (BY, FieldValue::Choice { selected, .. }) => self.by_apart = selected == 1,
            (RIDGE, FieldValue::Length(v)) if v >= 1e-5 => self.ridge = v,
            (SLOPE, FieldValue::Angle(v)) if (0.08..=1.5).contains(&v) => self.slope = v,
            (SPLIT, FieldValue::Bool(on)) => self.split = on,
            (BEFORE, FieldValue::Length(v)) if v >= 0.0 => self.before[0] = v,
            (BEFORE_CORNER, FieldValue::Length(v)) if v >= 0.0 => self.before[1] = v,
            (LEAST, FieldValue::Length(v)) if v >= 0.001 => self.least = v,
            (CORNERS, FieldValue::Integer { value, .. }) => {
                a.corners = value.clamp(0, 20) as usize;
            }
            (APART, FieldValue::Length(v)) if v >= 0.001 => self.apart = v,
            (ANGLE, FieldValue::Angle(v)) => a.angle = v,
            (ONE_WAY, FieldValue::Bool(on)) => a.one_way = on,
            (AWAY_BY, FieldValue::Length(v)) if v >= 0.0 => a.away_by = v,
            (TOLERANCE, FieldValue::Length(v)) if (1e-3..=1.0).contains(&v) => a.tolerance = v,
            (RAW, FieldValue::Length(v)) if v >= 0.0 => a.above = v,
            (BESIDE, FieldValue::Length(v)) if v >= 0.0 => a.beside = v,
            (LOWEST, FieldValue::Length(v)) if v >= 0.0 => a.lowest = v,
            (RAMP, FieldValue::Bool(on)) => self.ramp = on,
            (SINK, FieldValue::Angle(v)) if (0.005..=0.8).contains(&v) => self.sink = v,
            (CLIMB, FieldValue::Bool(on)) => a.climb = on,
            (DOWN, FieldValue::Number(v)) if (1.0..=100.0).contains(&v) => self.down = v,
            (HOLDER, FieldValue::Length(v)) if v >= 0.0 => self.holder = v,
            (STICKS, FieldValue::Length(v)) if v > 0.0 => self.sticks = v,
            _ => {}
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        // The path stays the one that was worked out.
        if self.keeping.set(key, &value) {
            return;
        }
        let lay = (self.program.zero, self.down_on, self.table.clone());
        self.set_field(key, value);
        let now = (self.program.zero, self.down_on, self.table.clone());
        match now == lay {
            true => self.forget(),
            false => self.take(cx),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            COMPUTE => match self.compute() {
                Ok(()) => {
                    let base = self.word("frm_file");
                    self.keeping.propose(&cx.doc, &base);
                }
                Err(why) => self.said = self.word(why),
            },
            WRITE => {
                if self.path.is_none() {
                    return Err("err_frm_compute");
                }
                if !self.is_good() {
                    return Err("err_tpa_hits");
                }
                self.ok(cx)?;
                self.program.save(cx, &self.name, &self.works)?;
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        kept_rows::remember(cx, self, PROGRAM);
        kept_rows::remember(cx, self, TABLE);
        // A path that is not worked out, or goes into the part, is not kept.
        if let Some(face) = self.face.filter(|_| self.is_good()) {
            let besides = Besides {
                away: self.asked.away.clone(),
                ..Besides::default()
            };
            let mut keeping = std::mem::take(&mut self.keeping);
            keeping.keep(cx, self, &face, besides);
            self.keeping = keeping;
        }
        Ok(Flow::Finish)
    }
}
