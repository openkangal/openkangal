// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turning Program: a round part on a lathe, from its front (docs/design/
//! turning-paths.md). It changes no document.

use super::kept_path::{Besides, Keeping};
use super::turning_path::{Asked, InChuck, Kind, Path, Wrong};
use super::{kept_rows, words};
use crate::command::{
    more_heading, Axis, Chart, Command, Cx, Field, FieldValue, FileRequest, Flow, Pick, Request,
    SelFilter, SelItem, Series,
};
use crate::i18n::{tr, Lang};
use crate::naming::{FaceName, SubName};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_paths::lathe::insert::{mean_height, ridge, Insert};
use kangal_paths::lathe::passes::Turning;
use kangal_paths::lathe::speed::{minutes, Speed};
use kangal_paths::lathe::thread::Thread;
use kangal_paths::lathe::words::{differs, read, write, Control};
use kangal_paths::lathe::Step;

const FACE: &str = "f_trn_face";
const KIND: &str = "f_trn_kind";
const KINDS: &[&str] = &[
    "trn_front",
    "trn_rough",
    "trn_finish",
    "trn_groove",
    "trn_thread",
    "trn_off",
];
const BAR: &str = "f_trn_bar";
const MOST: &str = "f_trn_most";
const EVEN: &str = "f_trn_even";
const SPEED: &str = "f_tpa_speed";
const FEED: &str = "f_trn_feed";
const NOSE: &str = "f_trn_nose";
const BEHIND: &str = "f_trn_behind";
const AHEAD: &str = "f_trn_ahead";
const WIDE: &str = "f_trn_wide";
const DEEP: &str = "f_mil_deep";
const LEFT: &str = "f_trn_left";
const BEFORE: &str = "f_trn_before";
const PITCH: &str = "f_trn_pitch";
const FROM: &str = "f_trn_from";
const TO: &str = "f_trn_to";
const CUTS: &str = "f_trn_cuts";
const STARTS: &str = "f_trn_starts";
const AGAIN: &str = "f_trn_again";
const COMPUTE: &str = "f_frm_compute";
const SAID: &str = "f_tpa_said";
const PICTURE: &str = "f_trn_picture";
const WRITE: &str = "f_tpa_write";
const PAST: &str = "f_trn_past";
const CLEAR: &str = "f_trn_clear";
const TOLERANCE: &str = "f_frm_tolerance";
const RAPID: &str = "f_tpa_rapid";
const TOOL: &str = "f_trn_tool";
const COOLANT: &str = "f_trn_coolant";
const NUMBER: &str = "f_tpa_g54";
const NUMBERS: &[&str] = &[
    "tpa_g54", "tpa_g55", "tpa_g56", "tpa_g57", "tpa_g58", "tpa_g59",
];
const DECIMALS: &str = "f_tpa_decimals";
const DIAMETER: &str = "f_trn_diameter";
const FIRST: &str = "f_tpa_first";
const LAST: &str = "f_tpa_last";
/// Kept for the next part. The most turns are not: they belong to one part in
/// one chuck.
pub(super) const KEPT: &[&str] = &[
    KIND, EVEN, SPEED, FEED, NOSE, BEHIND, AHEAD, WIDE, DEEP, LEFT, BEFORE, PITCH, CUTS, STARTS,
    AGAIN, PAST, CLEAR, TOLERANCE, RAPID, TOOL, COOLANT, NUMBER, DECIMALS, DIAMETER, FIRST, LAST,
];
/// Kept with the part only; the first one is always there.
pub(super) const OF_PART: &[&str] = &[BAR, FROM, TO];
/// More cuts one over the other than anybody means.
const CUTS_MOST: f64 = 2000.0;

pub struct TurningProgram {
    face: Option<FaceName>,
    on: Option<InChuck>,
    name: String,
    asked: Asked,
    /// m/min.
    speed: f64,
    is_even: bool,
    /// Turns a minute; 0: not told yet.
    most: f64,
    rapid: f64,
    control: Control,
    keeping: Keeping,
    path: Option<Path>,
    said: String,
    reading: NumberFormat,
    lang: Lang,
}

impl Default for TurningProgram {
    fn default() -> Self {
        TurningProgram {
            face: None,
            on: None,
            name: String::new(),
            asked: Asked {
                kind: Kind::Rough,
                insert: Insert {
                    nose: 0.4,
                    behind: 32f64.to_radians(),
                    before: 93f64.to_radians(),
                },
                wide: 3.0,
                turning: Turning {
                    bar: 0.0,
                    before: 1.0,
                    deep: 1.0,
                    left: 0.3,
                    feed: 0.1,
                    to: 0.0,
                    clear: 2.0,
                    sag: 0.005,
                },
                past: 4.0,
                thread: Thread {
                    radius: 0.0,
                    pitch: 1.5,
                    starts: 1,
                    from: 0.0,
                    to: -10.0,
                    cuts: 8,
                    again: 1,
                },
            },
            speed: 100.0,
            is_even: true,
            most: 0.0,
            rapid: 5000.0,
            control: Control::default(),
            keeping: Keeping::default(),
            path: None,
            said: String::new(),
            reading: NumberFormat::default(),
            lang: Lang::default(),
        }
    }
}

fn lines(text: &str) -> String {
    let own = text.split('|').map(str::trim);
    own.collect::<Vec<_>>().join("\n")
}

impl TurningProgram {
    fn word(&self, key: &str) -> String {
        tr(self.lang, key).to_owned()
    }

    fn say(&self, key: &str, values: &[String]) -> String {
        words::filled(tr(self.lang, key), values)
    }

    fn length(&self, v: f64) -> String {
        self.reading.result(Q::Length, v)
    }

    fn forget(&mut self) {
        self.path = None;
        self.said.clear();
    }

    fn take(&mut self, cx: &Cx) {
        self.name = format!("{} {}", cx.doc.state.name, self.word("trn_file"));
        self.forget();
        self.on = None;
        let Some(face) = self.face else { return };
        match InChuck::new(cx, &face) {
            Ok(on) => {
                let least = on.part.largest();
                if self.asked.turning.bar < least {
                    // A bar a little larger, in whole millimetres across.
                    self.asked.turning.bar = (2.0 * least + 1.0).ceil() / 2.0;
                }
                self.on = Some(on);
            }
            Err(why) => self.said = self.word(why),
        }
    }

    /// How the spindle turns for `asked`.
    fn turning(&self, on: &InChuck) -> Result<Speed, &'static str> {
        if self.most < 1.0 {
            return Err("err_trn_most");
        }
        let even = Speed::Even {
            speed: self.speed,
            most: self.most,
        };
        if self.asked.kind == Kind::Thread {
            // Its cuts follow the spindle: the turns must not change.
            let thread = self.asked.thread_on(on)?;
            return Ok(Speed::Turns(
                even.turns(2.0 * thread.radius).round().max(1.0),
            ));
        }
        let bar = 2.0 * self.asked.turning.bar;
        Ok(match self.is_even {
            true => even,
            false => Speed::Turns(even.turns(bar).round().max(1.0)),
        })
    }

    fn check(&self) -> Result<(), &'static str> {
        let (a, t) = (&self.asked, &self.asked.turning);
        let with_nose = matches!(a.kind, Kind::Front | Kind::Rough | Kind::Finish);
        // With a feed wider than the nose nothing even stays behind it.
        let widest = 2.0 * a.insert.nose;
        if with_nose && a.insert.nose > 0.0 && t.feed >= widest {
            return Err("err_trn_feed");
        }
        if (t.bar + t.before) / t.deep > CUTS_MOST {
            return Err("err_tpa_number");
        }
        Ok(())
    }

    fn compute(&mut self) -> Result<(), &'static str> {
        self.forget();
        let on = self.on.as_ref().ok_or("err_trn_none")?;
        self.check()?;
        let speed = self.turning(on)?;
        let path = self.asked.path(on)?;
        self.said = self.words_of(on, &path, &speed);
        self.path = Some(path);
        Ok(())
    }

    fn words_of(&self, on: &InChuck, path: &Path, speed: &Speed) -> String {
        let length = |v: f64| self.length(v);
        let a = &self.asked;
        let t = &a.turning;
        let took = minutes(&path.steps, speed, self.rapid);
        let mut out = vec![self.say("tpa_time", &[words::time(took)])];
        if let Speed::Turns(n) = speed {
            out.push(self.say("trn_turns", &[format!("{n:.0}")]));
        }
        if let Some(removed) = path.removed {
            let removed = self.reading.result(Q::Volume, removed);
            out.push(self.say("mil_removed", &[removed]));
        }
        if a.kind == Kind::Finish {
            if let Some(high) = ridge(a.insert.nose, t.feed) {
                let mean = mean_height(a.insert.nose, t.feed);
                let micro = |v: f64| format!("{:.2} µm", 1000.0 * v);
                out.push(self.say("trn_ridge", &[micro(high), micro(mean)]));
            }
        }
        if let Some(left) = path.left.filter(|l| *l > 0.05) {
            out.push(self.say("trn_left", &[length(left)]));
        }
        if let Some((count, stays)) = path.grooves {
            out.push(self.say("trn_grooves", &[count.to_string()]));
            if stays > 0.05 {
                out.push(self.say("trn_stays", &[length(stays)]));
            }
        }
        let ends = path.steps.iter().map(|s| s.end().x);
        let out_of = t.before - ends.fold(on.part.back(), f64::min);
        out.push(self.say("trn_out", &[length(out_of)]));
        let slender = out_of / (2.0 * on.part.largest());
        if slender > 4.0 {
            out.push(self.word("trn_slender"));
        }
        out.push(match &path.wrong {
            None => self.word("trn_air"),
            Some(Wrong::Fast(f)) => self.say(
                "trn_crash",
                &[length(f.deep), length(f.at.x), length(2.0 * f.at.y)],
            ),
            Some(Wrong::In(f)) => self.say(
                "trn_in",
                &[length(f.deep), length(f.at.x), length(2.0 * f.at.y)],
            ),
        });
        out.join("\n")
    }

    fn is_good(&self) -> bool {
        self.path.as_ref().is_some_and(|p| p.wrong.is_none())
    }

    /// Hands the program out when, read back, it is the path that was meant and
    /// stays out of the part.
    fn save(&self, cx: &mut Cx) -> Result<(), &'static str> {
        let on = self.on.as_ref().ok_or("err_trn_none")?;
        let path = self.path.as_ref().ok_or("err_frm_compute")?;
        let speed = self.turning(on)?;
        let text =
            write(&path.steps, &self.name, speed, &self.control).map_err(|_| "err_tpa_number")?;
        let found = read(&text).map_err(|_| "err_tpa_back")?;
        if differs(&path.steps, &found.steps, self.control.decimals).is_some() {
            return Err("err_tpa_back");
        }
        if self.asked.into_part(on, &found.steps).is_some() {
            return Err("err_tpa_hits");
        }
        cx.file_request = Some(FileRequest::Export {
            name: self.name.clone(),
            extension: "nc",
            bytes: text.into_bytes(),
        });
        Ok(())
    }

    fn tool_rows(&self, out: &mut Vec<Field>) {
        let row = |key, value| Field { key, value };
        let length = FieldValue::Length;
        let whole = |value: usize, min, max| FieldValue::Integer {
            value: value as i64,
            min,
            max,
        };
        let a = &self.asked;
        let t = &a.turning;
        if !matches!(a.kind, Kind::Thread | Kind::Off) {
            out.push(row(NOSE, length(a.insert.nose)));
            out.push(row(BEHIND, FieldValue::Angle(a.insert.behind)));
            out.push(row(AHEAD, FieldValue::Angle(a.insert.before)));
        }
        if matches!(a.kind, Kind::Groove | Kind::Off) {
            out.push(row(WIDE, length(a.wide)));
        }
        if matches!(a.kind, Kind::Front | Kind::Rough) {
            out.push(row(DEEP, length(t.deep)));
            out.push(row(LEFT, length(t.left)));
        }
        if a.kind == Kind::Thread {
            out.push(row(PITCH, length(a.thread.pitch)));
            out.push(row(FROM, length(-a.thread.from)));
            out.push(row(TO, length(-a.thread.to)));
            out.push(row(CUTS, whole(a.thread.cuts, 1, 60)));
        } else {
            out.push(row(FEED, length(t.feed)));
        }
    }

    fn more_rows(&self, out: &mut Vec<Field>) {
        let row = |key, value| Field { key, value };
        let length = FieldValue::Length;
        let whole = |value: usize, min, max| FieldValue::Integer {
            value: value as i64,
            min,
            max,
        };
        let a = &self.asked;
        let c = &self.control;
        if a.kind == Kind::Thread {
            out.push(row(STARTS, whole(a.thread.starts, 1, 12)));
            out.push(row(AGAIN, whole(a.thread.again, 0, 10)));
        } else {
            out.push(row(EVEN, FieldValue::Bool(self.is_even)));
        }
        if matches!(a.kind, Kind::Rough | Kind::Finish) {
            out.push(row(PAST, length(a.past)));
            out.push(row(TOLERANCE, length(a.turning.sag)));
        }
        out.push(row(CLEAR, length(a.turning.clear)));
        out.push(row(RAPID, FieldValue::Number(self.rapid)));
        out.push(row(TOOL, whole(c.tool as usize, 1, 999)));
        out.push(row(COOLANT, FieldValue::Bool(c.coolant)));
        let (options, selected) = (NUMBERS, c.zero as usize - 1);
        out.push(row(NUMBER, FieldValue::Choice { options, selected }));
        out.push(row(DECIMALS, whole(c.decimals, 3, 6)));
        out.push(row(DIAMETER, FieldValue::Bool(c.says_diameter)));
        out.push(row(FIRST, FieldValue::Edit));
        out.push(row(LAST, FieldValue::Edit));
    }
}

impl Command for TurningProgram {
    fn id(&self) -> &'static str {
        "make_turning_program"
    }

    fn prompt(&self) -> &'static str {
        "prompt_trn_face"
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
        let besides = self.keeping.begin(cx, "make_turning_program");
        if self.keeping.is_opened() {
            kept_rows::recall(cx, self, OF_PART);
            self.most = besides.most_turns.unwrap_or(0.0);
        }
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
        let a = &self.asked;
        let mut out = vec![
            row(
                FACE,
                FieldValue::Slot {
                    filled: self.face.map(Pick::Face),
                    active: true,
                },
            ),
            row(
                KIND,
                FieldValue::Choice {
                    options: KINDS,
                    selected: a.kind as usize,
                },
            ),
            row(BAR, FieldValue::Length(2.0 * a.turning.bar)),
        ];
        if matches!(a.kind, Kind::Front | Kind::Rough) {
            out.push(row(BEFORE, FieldValue::Length(a.turning.before)));
        }
        out.push(row(MOST, FieldValue::Number(self.most)));
        out.push(row(SPEED, FieldValue::Number(self.speed)));
        self.tool_rows(&mut out);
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
        self.more_rows(&mut out);
        out
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            SAID => self.said.clone(),
            FIRST => self.control.first.replace('\n', " | "),
            LAST => self.control.last.replace('\n', " | "),
            key => self.keeping.text(key).unwrap_or_default(),
        }
    }

    /// These numbers are no part of the document.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    fn chart(&self, _key: &str) -> Chart {
        const GAP: [f64; 2] = [f64::NAN; 2];
        let (Some(on), Some(path)) = (&self.on, &self.path) else {
            return Chart::default();
        };
        let axis = |key: &str| Axis {
            title: self.word(key),
            logarithmic: false,
        };
        let mut part = vec![[on.part.front(), 0.0]];
        part.extend(on.part.points.iter().map(|p| p.to_array()));
        part.push([on.part.back(), 0.0]);
        let (mut cut, mut fast) = (Vec::new(), Vec::new());
        for p in path.steps.windows(2) {
            let line = match p[1] {
                Step::Rapid(_) => &mut fast,
                _ => &mut cut,
            };
            line.extend([p[0].end().to_array(), p[1].end().to_array(), GAP]);
        }
        let all = [
            ("tpa_part", part),
            ("tpa_cutting", cut),
            ("tpa_rapid", fast),
        ];
        Chart {
            x: axis("trn_axis_z"),
            y: axis("trn_axis_r"),
            series: all
                .map(|(name, points)| Series {
                    name: self.word(name),
                    points,
                })
                .into(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            FIRST => self.control.first = lines(text),
            LAST => self.control.last = lines(text),
            key => {
                self.keeping.set_text(key, text);
            }
        }
        Ok(())
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            FACE => "f_trn_face_help",
            KIND => "f_trn_kind_help",
            BEFORE => "f_trn_before_help",
            MOST => "f_trn_most_help",
            EVEN => "f_trn_even_help",
            SPEED | FEED => "f_tpa_speed_help",
            BEHIND | AHEAD => "f_trn_behind_help",
            NOSE if self.asked.kind == Kind::Groove => "f_trn_groove_help",
            LEFT => "f_trn_left_help",
            FROM | TO => "f_trn_from_help",
            CUTS | AGAIN => "f_trn_cuts_help",
            PAST => "f_trn_past_help",
            TOLERANCE => "f_frm_tolerance_help",
            RAPID => "f_tpa_rapid_help",
            DIAMETER => "f_trn_diameter_help",
            FIRST | LAST => "f_tpa_first_help",
            "f_tpa_keep" => "f_tpa_keep_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        // The path stays the one that was worked out.
        if self.keeping.set(key, &value) {
            return;
        }
        let a = &mut self.asked;
        let t = &mut a.turning;
        let c = &mut self.control;
        let count = |v: i64, lo: i64, hi: i64| v.clamp(lo, hi) as usize;
        match (key, value) {
            (FACE, FieldValue::Slot { filled: None, .. }) => {
                self.face = None;
                self.on = None;
            }
            (KIND, FieldValue::Choice { selected, .. }) => {
                a.kind = match selected {
                    0 => Kind::Front,
                    1 => Kind::Rough,
                    2 => Kind::Finish,
                    3 => Kind::Groove,
                    4 => Kind::Thread,
                    _ => Kind::Off,
                }
            }
            (BAR, FieldValue::Length(v)) if v > 0.0 => t.bar = v / 2.0,
            (BEFORE, FieldValue::Length(v)) if v >= 0.0 => t.before = v,
            (MOST, FieldValue::Number(v)) if v >= 0.0 => self.most = v,
            (EVEN, FieldValue::Bool(on)) => self.is_even = on,
            (SPEED, FieldValue::Number(v)) if v > 0.0 => self.speed = v,
            (FEED, FieldValue::Length(v)) if v >= 0.001 => t.feed = v,
            (NOSE, FieldValue::Length(v)) if v >= 0.0 => a.insert.nose = v,
            (BEHIND, FieldValue::Angle(v)) if (0.0..=1.58).contains(&v) => a.insert.behind = v,
            (AHEAD, FieldValue::Angle(v)) if (0.1..=2.4).contains(&v) => a.insert.before = v,
            (WIDE, FieldValue::Length(v)) if v >= 0.1 => a.wide = v,
            (DEEP, FieldValue::Length(v)) if v >= 0.01 => t.deep = v,
            (LEFT, FieldValue::Length(v)) if v >= 0.0 => t.left = v,
            (PITCH, FieldValue::Length(v)) if v >= 0.05 => a.thread.pitch = v,
            (FROM, FieldValue::Length(v)) if v >= 0.0 => a.thread.from = -v,
            (TO, FieldValue::Length(v)) if v >= 0.0 => a.thread.to = -v,
            (CUTS, FieldValue::Integer { value, .. }) => a.thread.cuts = count(value, 1, 60),
            (STARTS, FieldValue::Integer { value, .. }) => a.thread.starts = count(value, 1, 12),
            (AGAIN, FieldValue::Integer { value, .. }) => a.thread.again = count(value, 0, 10),
            (PAST, FieldValue::Length(v)) if v >= 0.0 => a.past = v,
            (CLEAR, FieldValue::Length(v)) if v >= 0.1 => t.clear = v,
            (TOLERANCE, FieldValue::Length(v)) if (5e-4..=0.5).contains(&v) => t.sag = v,
            (RAPID, FieldValue::Number(v)) if v >= 1.0 => self.rapid = v,
            (TOOL, FieldValue::Integer { value, .. }) => c.tool = count(value, 1, 999) as u32,
            (COOLANT, FieldValue::Bool(on)) => c.coolant = on,
            (NUMBER, FieldValue::Choice { selected, .. }) if selected < NUMBERS.len() => {
                c.zero = selected as u32 + 1;
            }
            (DECIMALS, FieldValue::Integer { value, .. }) => c.decimals = count(value, 3, 6),
            (DIAMETER, FieldValue::Bool(on)) => c.says_diameter = on,
            _ => {}
        }
        self.forget();
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            COMPUTE => match self.compute() {
                Ok(()) => {
                    let base = self.word("trn_file");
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
                self.save(cx)?;
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        // A path that is not worked out, or goes into the part, is not kept.
        if let Some(face) = self.face.filter(|_| self.is_good()) {
            let besides = Besides {
                most_turns: Some(self.most),
                ..Besides::default()
            };
            let mut keeping = std::mem::take(&mut self.keeping);
            keeping.keep(cx, self, &face, besides);
            self.keeping = keeping;
        }
        Ok(Flow::Finish)
    }
}
