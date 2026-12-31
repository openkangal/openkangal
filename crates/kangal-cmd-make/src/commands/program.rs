// SPDX-License-Identifier: AGPL-3.0-or-later
//! What every program for a milling machine has in its window: heights, the
//! words of the control, the picture of the path, its checks and its file
//! (docs/design/tool-paths.md, "The windows").

use super::clamped::{Clamped, ZEROS};
use super::words::filled;
use crate::command::{Axis, Chart, Cx, Field, FieldValue, FileRequest, Series};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity as Q};
use glam::{DVec3, Vec3Swizzles};
use kangal_paths::moves::{plain, seen_from_above, Coolant, Move};
use kangal_paths::reader::{differs, read};
use kangal_paths::time;
use kangal_paths::words::{write, Control, Unwritten};

const ZERO: &str = "f_tpa_zero";
const COOLANT: &str = "f_tpa_coolant";
const COOLANTS: &[&str] = &["sho_none", "tpa_mist", "tpa_flood"];
const TRAVEL: &str = "f_tpa_travel";
const START: &str = "f_tpa_start";
const MOST: &str = "f_tpa_most";
const RAPID: &str = "f_tpa_rapid";
const FIRST_TOOL: &str = "f_tpa_tool";
const NUMBER: &str = "f_tpa_g54";
const NUMBERS: &[&str] = &[
    "tpa_g54", "tpa_g55", "tpa_g56", "tpa_g57", "tpa_g58", "tpa_g59",
];
const CYCLES: &str = "f_tpa_cycles";
const LENGTHS: &str = "f_tpa_lengths";
const RETURNS: &str = "f_tpa_returns";
const DECIMALS: &str = "f_tpa_decimals";
const NUMBERED: &str = "f_tpa_numbered";
const INCHES: &str = "f_tpa_inches";
const FIRST: &str = "f_tpa_first";
const LAST: &str = "f_tpa_last";
/// The rows kept for the next program.
pub const KEPT: &[&str] = &[
    ZERO, COOLANT, TRAVEL, START, MOST, FIRST_TOOL, NUMBER, CYCLES, LENGTHS, RETURNS, DECIMALS,
    NUMBERED, INCHES, FIRST, LAST, RAPID,
];

/// How far a side of the tool may be in the part besides the triangles' own
/// error, mm.
const SLACK: f64 = 0.02;
/// How near the program read back must be, mm.
const SAME: f64 = 3e-4;

/// What one tool does.
pub struct Work {
    pub radius: f64,
    /// How much shorter it is at its whole width than at its tip.
    pub end: f64,
    pub moves: Vec<Move>,
}

pub struct Program {
    /// A place in [`ZEROS`].
    pub zero: usize,
    pub coolant: Coolant,
    pub travel: f64,
    pub start: f64,
    /// The most turns a minute the machine makes.
    pub most: f64,
    pub first_tool: u32,
    /// How fast the rapid moves of the machine go, mm/min; for the time only.
    pub rapid: f64,
    pub control: Control,
}

impl Default for Program {
    fn default() -> Self {
        Program {
            zero: 0,
            coolant: Coolant::Flood,
            travel: 20.0,
            start: 2.0,
            most: 10_000.0,
            first_tool: 1,
            rapid: 5000.0,
            control: Control::default(),
        }
    }
}

/// Lines in one row are kept apart by this.
const LINES: char = '|';

fn lines(text: &str) -> String {
    let own = text.split(LINES).map(str::trim);
    own.collect::<Vec<_>>().join("\n")
}

impl Program {
    /// The rows in sight.
    pub fn main_rows(&self) -> Vec<Field> {
        let selected = self.zero;
        let options = ZEROS;
        vec![Field {
            key: ZERO,
            value: FieldValue::Choice { options, selected },
        }]
    }

    /// Those folded away.
    pub fn more_rows(&self, holes: bool) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let whole = |value: i64, min, max| FieldValue::Integer { value, min, max };
        let c = &self.control;
        let mut out = vec![
            row(TRAVEL, FieldValue::Length(self.travel)),
            row(START, FieldValue::Length(self.start)),
            row(MOST, FieldValue::Number(self.most)),
            row(RAPID, FieldValue::Number(self.rapid)),
            row(COOLANT, choice(COOLANTS, self.coolant as usize)),
            row(FIRST_TOOL, whole(i64::from(self.first_tool), 1, 999)),
            row(NUMBER, choice(NUMBERS, c.zero as usize - 1)),
            row(LENGTHS, FieldValue::Bool(c.lengths)),
        ];
        if holes {
            out.push(row(CYCLES, FieldValue::Bool(c.cycles)));
            if c.cycles {
                out.push(row(RETURNS, FieldValue::Bool(c.returns)));
            }
        }
        out.push(row(INCHES, FieldValue::Bool(c.inches)));
        out.push(row(DECIMALS, whole(c.decimals as i64, 3, 6)));
        out.push(row(NUMBERED, FieldValue::Bool(c.numbered)));
        out.push(row(FIRST, FieldValue::Edit));
        out.push(row(LAST, FieldValue::Edit));
        out
    }

    /// Those of a program put together of kept paths: heights, speeds and
    /// coolant are those of each path.
    pub fn joined_rows(&self) -> Vec<Field> {
        let of_path = [TRAVEL, START, MOST, COOLANT];
        let mut out = self.more_rows(true);
        out.retain(|f| !of_path.contains(&f.key));
        out
    }

    /// Was `key` one of these rows?
    pub fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        let c = &mut self.control;
        match (key, value) {
            (ZERO, FieldValue::Choice { selected, .. }) if *selected < ZEROS.len() => {
                self.zero = *selected;
            }
            (COOLANT, FieldValue::Choice { selected, .. }) => {
                self.coolant = match selected {
                    0 => Coolant::None,
                    1 => Coolant::Mist,
                    _ => Coolant::Flood,
                };
            }
            (TRAVEL, FieldValue::Length(v)) if *v >= self.start => self.travel = *v,
            (START, FieldValue::Length(v)) if *v > 0.0 && *v <= self.travel => self.start = *v,
            (MOST, FieldValue::Number(v)) if *v >= 1.0 => self.most = *v,
            (RAPID, FieldValue::Number(v)) if *v >= 1.0 => self.rapid = *v,
            (FIRST_TOOL, FieldValue::Integer { value, .. }) => {
                self.first_tool = (*value).clamp(1, 999) as u32;
            }
            (NUMBER, FieldValue::Choice { selected, .. }) if *selected < NUMBERS.len() => {
                c.zero = *selected as u32 + 1;
            }
            (CYCLES, FieldValue::Bool(on)) => c.cycles = *on,
            (LENGTHS, FieldValue::Bool(on)) => c.lengths = *on,
            (RETURNS, FieldValue::Bool(on)) => c.returns = *on,
            (INCHES, FieldValue::Bool(on)) => c.inches = *on,
            (NUMBERED, FieldValue::Bool(on)) => c.numbered = *on,
            (DECIMALS, FieldValue::Integer { value, .. }) => {
                c.decimals = (*value).clamp(3, 6) as usize;
            }
            _ => return KEPT.contains(&key),
        }
        true
    }

    pub fn text(&self, key: &str) -> Option<String> {
        let own = match key {
            FIRST => &self.control.first,
            LAST => &self.control.last,
            _ => return None,
        };
        Some(own.replace('\n', " | "))
    }

    pub fn set_text(&mut self, key: &str, text: &str) -> bool {
        match key {
            FIRST => self.control.first = lines(text),
            LAST => self.control.last = lines(text),
            _ => return false,
        }
        true
    }

    pub fn row_help(key: &str, lang: Lang) -> String {
        let help = match key {
            "f_tpa_keep" => "f_tpa_keep_help",
            ZERO => "f_tpa_zero_help",
            START => "f_tpa_start_help",
            RAPID => "f_tpa_rapid_help",
            LENGTHS => "f_tpa_lengths_help",
            CYCLES => "f_tpa_cycles_help",
            RETURNS => "f_tpa_returns_help",
            DECIMALS => "f_tpa_decimals_help",
            FIRST | LAST => "f_tpa_first_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    /// The turns for a tool, no more than the machine makes.
    pub fn turns(&self, diameter: f64, speed: f64) -> f64 {
        kangal_paths::cutting::turns(diameter, speed)
            .min(self.most)
            .round()
            .max(1.0)
    }

    /// How long `works` take, in words.
    pub fn time(&self, works: &[Work], lang: Lang) -> String {
        let seconds: f64 = works
            .iter()
            .map(|w| time::seconds(&w.moves, self.rapid))
            .sum();
        filled(tr(lang, "tpa_time"), &[super::words::time(seconds / 60.0)])
    }

    /// Hands the program of `works` out, when it reads back as it was meant.
    pub fn save(&self, cx: &mut Cx, name: &str, works: &[Work]) -> Result<(), &'static str> {
        let all: Vec<Move> = works.iter().flat_map(|w| w.moves.clone()).collect();
        let text = write(&all, name, &self.control).map_err(|e| match e {
            Unwritten::Arc => "err_tpa_decimals",
            _ => "err_tpa_number",
        })?;
        let found = read(&text).map_err(|_| "err_tpa_back")?;
        let same = SAME.max(0.6 * 0.1f64.powi(self.control.decimals as i32));
        if differs(&all, &found, same).is_some() {
            return Err("err_tpa_back");
        }
        cx.file_request = Some(FileRequest::Export {
            name: name.to_owned(),
            extension: "nc",
            bytes: text.into_bytes(),
        });
        Ok(())
    }
}

/// Which tools go into the part, in words; empty: none does.
pub fn hits(works: &[Work], on: &Clamped, f: &NumberFormat, lang: Lang) -> String {
    let within = on.sag + SLACK;
    let one = |w: &Work| {
        let all = on.part.hits(&w.moves, w.radius, w.end, within);
        let worst = all.iter().max_by(|a, b| a.deep.total_cmp(&b.deep))?;
        let length = |v: f64| f.result(Q::Length, v);
        let values = [
            length(2.0 * w.radius),
            length(worst.deep),
            length(worst.place.x),
            length(worst.place.y),
        ];
        Some(filled(tr(lang, "tpa_hits"), &values))
    };
    let all: Vec<String> = works.iter().filter_map(one).collect();
    all.join("\n")
}

/// The path seen from above: the part, what is cut, what is not.
pub fn picture(works: &[Work], on: &Clamped, lang: Lang) -> Chart {
    const GAP: [f64; 2] = [f64::NAN; 2];
    let axis = |title: &str| Axis {
        title: title.to_owned(),
        logarithmic: false,
    };
    let mut part = Vec::new();
    for e in &on.edges {
        if let Some(first) = e.ring.first() {
            part.push(first.start().to_array());
        }
        let points = e.ring.iter().flat_map(|p| p.chords(0.05));
        part.extend(points.map(|p| p.to_array()));
        part.push(GAP);
    }
    let (mut cut, mut fast) = (Vec::new(), Vec::new());
    for w in works {
        let mut at: Option<DVec3> = None;
        for m in plain(&w.moves) {
            let was = at.unwrap_or_else(|| m.end(DVec3::ZERO));
            let Some(way) = seen_from_above(&m, was) else {
                continue;
            };
            let to = m.end(was);
            at = Some(to);
            let line = match m {
                Move::Rapid(_) => &mut fast,
                _ => &mut cut,
            };
            if was.xy().distance(to.xy()) < 1e-9 && way.length() < 1e-9 {
                // Straight down: a point where a hole is.
                continue;
            }
            line.push(was.xy().to_array());
            line.extend(way.chords(0.05).iter().map(|p| p.to_array()));
            line.push(GAP);
        }
    }
    let series = [
        ("tpa_part", part),
        ("tpa_cutting", cut),
        ("tpa_rapid", fast),
    ];
    Chart {
        x: axis("X"),
        y: axis("Y"),
        series: series
            .map(|(name, points)| Series {
                name: tr(lang, name).to_owned(),
                points,
            })
            .into(),
    }
}
