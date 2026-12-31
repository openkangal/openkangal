// SPDX-License-Identifier: AGPL-3.0-or-later
//! Follow a Program: a finished program for a milling machine with three axes,
//! read back from its file and followed (docs/design/tool-paths.md, "The
//! program followed"). It changes no document.

use super::follow_told::Say;
use super::kept_rows;
use crate::command::{
    more_heading, Chart, Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Request,
    RowSign,
};
use crate::i18n::{tr, Lang};
use crate::units::NumberFormat;
use glam::DVec3;
use kangal_paths::follow::{follow, read, Block, Followed, Held, Machine, Read, Refused};

const OPEN: &str = "f_fol_open";
/// The text of the program: the row a chosen file goes to.
const PROGRAM: &str = "f_fol_program";
const FILE: &str = "f_fol_file";
const TOOLS: &str = "f_fol_tools";
const ACROSS: &str = "f_fol_across";
const TIP: &str = "f_fol_tip";
const OUT: &str = "f_fol_out";
const HOLDER: &str = "f_fol_holder";
const HIGH: &str = "f_fol_high";
const RAW: [&str; 3] = ["f_fol_raw_x", "f_fol_raw_y", "f_fol_raw_z"];
const TABLE: &str = "f_fol_table";
const CLAMPS: &str = "f_fol_clamps";
const FOLLOW: &str = "f_fol_follow";
const SAID: &str = "f_fol_said";
const CLASHES: &str = "f_fol_clashes";
const PICTURE: &str = "f_tpa_picture";
const REACH: [&str; 3] = ["f_fol_reach_x", "f_fol_reach_y", "f_fol_reach_z"];
const RAPID: &str = "f_tpa_rapid";
/// Of the machine, kept for the next program; the rest belongs to one piece.
const KEPT: &[&str] = &[REACH[0], REACH[1], REACH[2], RAPID];

pub struct FollowProgram {
    file: String,
    text: String,
    read: Option<Read>,
    tools: Vec<(u32, Held)>,
    chosen: usize,
    /// As typed.
    raw: [String; 3],
    reach: [String; 3],
    table: String,
    clamps: String,
    rapid: f64,
    found: Option<Followed>,
    clash: Option<usize>,
    said: String,
    say: Say,
}

impl Default for FollowProgram {
    fn default() -> Self {
        FollowProgram {
            file: String::new(),
            text: String::new(),
            read: None,
            tools: Vec::new(),
            chosen: 0,
            raw: Default::default(),
            reach: Default::default(),
            table: String::new(),
            clamps: String::new(),
            rapid: 5000.0,
            found: None,
            clash: None,
            said: String::new(),
            say: Say {
                lang: Lang::default(),
                reading: NumberFormat::default(),
            },
        }
    }
}

/// The numbers in `text`, parted by blanks; with a comma or a point.
fn numbers(text: &str) -> Option<Vec<f64>> {
    let own = text.split_whitespace();
    own.map(|w| {
        w.replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
    })
    .collect()
}

/// Lowest and highest; `None`: the row is empty.
fn span(text: &str) -> Result<Option<[f64; 2]>, &'static str> {
    match numbers(text).as_deref() {
        Some([]) => Ok(None),
        Some([lo, hi]) if lo < hi => Ok(Some([*lo, *hi])),
        _ => Err("err_fol_span"),
    }
}

fn block(v: &[f64]) -> Option<Block> {
    let [a, b, c, d, e, f] = *v else { return None };
    let (lo, hi) = (DVec3::new(a, c, e), DVec3::new(b, d, f));
    lo.cmplt(hi).all().then_some(Block { lo, hi })
}

fn blocks(text: &str) -> Result<Vec<Block>, &'static str> {
    let own = text.split(';').filter(|t| !t.trim().is_empty());
    own.map(|t| {
        numbers(t)
            .as_deref()
            .and_then(block)
            .ok_or("err_fol_clamps")
    })
    .collect()
}

/// The tool that a remark written here tells: its diameter, of a drill the
/// angle of the point too. Any other remark tells nothing: no size is guessed.
fn named(remark: &str, lang: Lang) -> Held {
    let rest = |key: &str| remark.strip_prefix(tr(lang, key)).map(str::trim);
    let mut held = Held::default();
    if let Some(v) = rest("mil_tool").and_then(|t| t.parse::<f64>().ok()) {
        held.radius = (v / 2.0).max(0.0);
    }
    if let Some((v, angle)) = rest("dri_tool").and_then(|t| t.split_once(',')) {
        if let (Ok(v), Ok(angle)) = (v.trim().parse::<f64>(), angle.trim().parse::<f64>()) {
            held.radius = (v / 2.0).max(0.0);
            if (1.0..180.0).contains(&angle) {
                held.tip = held.radius / (angle / 2.0).to_radians().tan();
            }
        }
    }
    held
}

impl FollowProgram {
    fn forget(&mut self) {
        self.found = None;
        self.clash = None;
        self.said = match &self.read {
            Some(own) => self.say.read(own),
            None => String::new(),
        };
    }

    fn open(&mut self, text: &str) {
        self.text = text.to_owned();
        self.read = None;
        self.tools.clear();
        self.chosen = 0;
        self.forget();
        if text.trim().is_empty() {
            return;
        }
        match read(text) {
            Ok(own) => {
                let tool = |t: &(u32, String)| (t.0, named(&t.1, self.say.lang));
                self.tools = own.tools.iter().map(tool).collect();
                self.read = Some(own);
                self.forget();
            }
            Err(why) => self.said = self.say.refused(&why),
        }
    }

    fn machine(&self) -> Result<Machine, &'static str> {
        let mut reach = [None; 3];
        for (own, text) in reach.iter_mut().zip(&self.reach) {
            *own = span(text)?;
        }
        let mut raw = [None; 3];
        for (own, text) in raw.iter_mut().zip(&self.raw) {
            *own = span(text)?;
        }
        let raw = match raw {
            [None, None, None] => None,
            [Some([a, b]), Some([c, d]), Some([e, f])] => block(&[a, b, c, d, e, f]),
            _ => return Err("err_fol_raw"),
        };
        let table = match numbers(&self.table).as_deref() {
            Some([]) => None,
            Some([z]) => Some(*z),
            _ => return Err("err_fol_table"),
        };
        Ok(Machine {
            reach,
            table,
            clamps: blocks(&self.clamps)?,
            raw,
        })
    }

    fn compute(&mut self) -> Result<(), &'static str> {
        self.forget();
        let own = self.read.as_ref().ok_or("err_fol_none")?;
        let machine = self.machine()?;
        let held = |n: u32| self.tools.iter().find(|t| t.0 == n).map(|t| t.1);
        match follow(own, &machine, &held) {
            Ok(found) => {
                let told = self
                    .say
                    .followed(own, &found, &machine, &self.tools, self.rapid);
                self.said = told;
                self.found = Some(found);
            }
            Err(why) => {
                if let Refused::Tool(n) = why {
                    let at = self.tools.iter().position(|t| t.0 == n);
                    self.chosen = at.unwrap_or(self.chosen);
                }
                self.said = self.say.refused(&why);
            }
        }
        Ok(())
    }

    fn typed(&mut self, key: &str) -> Option<&mut String> {
        if let Some(k) = RAW.iter().position(|r| *r == key) {
            return self.raw.get_mut(k);
        }
        if let Some(k) = REACH.iter().position(|r| *r == key) {
            return self.reach.get_mut(k);
        }
        match key {
            TABLE => Some(&mut self.table),
            CLAMPS => Some(&mut self.clamps),
            _ => None,
        }
    }

    fn clashes(&self) -> &[kangal_paths::follow::Clash] {
        self.found.as_ref().map_or(&[], |f| &f.clashes)
    }
}

impl Command for FollowProgram {
    fn id(&self) -> &'static str {
        "make_follow_program"
    }

    fn prompt(&self) -> &'static str {
        match (&self.read, &self.found) {
            (None, _) => "prompt_fol_open",
            (_, None) => "prompt_fol_tell",
            _ => "prompt_fol_done",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::recall(cx, self, KEPT);
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.say = Say {
            lang: cx.options.language,
            reading: cx.options.reading_format(),
        };
    }

    fn file_chosen(&mut self, key: &str, location: &str) {
        if key == PROGRAM {
            let name = location.rsplit(['/', '\\']).next();
            self.file = name.unwrap_or(location).to_owned();
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut out = vec![row(OPEN, FieldValue::Button { enabled: true })];
        if !self.file.is_empty() {
            out.push(row(FILE, FieldValue::Text));
        }
        if self.read.is_some() {
            let selected = Some(self.chosen);
            let rows = self.tools.len();
            out.push(row(TOOLS, FieldValue::List { rows, selected }));
            if let Some((_, h)) = self.tools.get(self.chosen) {
                out.push(row(ACROSS, FieldValue::Length(2.0 * h.radius)));
                out.push(row(TIP, FieldValue::Length(h.tip)));
                out.push(row(OUT, FieldValue::Length(h.out)));
                out.push(row(HOLDER, FieldValue::Length(2.0 * h.holder)));
                out.push(row(HIGH, FieldValue::Length(h.high)));
            }
            out.extend(RAW.map(|key| row(key, FieldValue::Edit)));
            out.push(row(TABLE, FieldValue::Edit));
            out.push(row(CLAMPS, FieldValue::Edit));
            out.push(row(FOLLOW, FieldValue::Button { enabled: true }));
        }
        if !self.said.is_empty() {
            out.push(row(SAID, FieldValue::Text));
        }
        let rows = self.clashes().len();
        if rows > 0 {
            let selected = self.clash;
            out.push(row(CLASHES, FieldValue::List { rows, selected }));
        }
        if self.read.is_some() {
            out.push(row(PICTURE, FieldValue::Chart));
        }
        out.push(more_heading());
        out.extend(REACH.map(|key| row(key, FieldValue::Edit)));
        out.push(row(RAPID, FieldValue::Number(self.rapid)));
        out
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        if let Some(k) = RAW.iter().position(|r| *r == key) {
            return self.raw[k].clone();
        }
        if let Some(k) = REACH.iter().position(|r| *r == key) {
            return self.reach[k].clone();
        }
        match key {
            FILE => self.file.clone(),
            PROGRAM => self.text.clone(),
            SAID => self.said.clone(),
            TABLE => self.table.clone(),
            CLAMPS => self.clamps.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == PROGRAM {
            self.open(text);
            return Ok(());
        }
        // Told at once, and the row keeps what it had.
        if RAW.contains(&key) || REACH.contains(&key) {
            span(text)?;
        } else if key == CLAMPS {
            blocks(text)?;
        } else if key == TABLE && numbers(text).is_none_or(|v| v.len() > 1) {
            return Err("err_fol_table");
        }
        if let Some(own) = self.typed(key) {
            *own = text.trim().to_owned();
            self.forget();
        }
        Ok(())
    }

    /// These numbers are no part of the document.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            CLASHES => self.say.table(self.clashes()).list(),
            _ => self.say.tools(self.read.as_ref(), &self.tools).list(),
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        match key {
            CLASHES => self.say.table(&[]).heads,
            _ => self.say.tools(None, &[]).heads,
        }
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<RowSign> {
        match key {
            CLASHES => Some(RowSign::Bad),
            _ => {
                let own = self.tools.get(row)?;
                (own.1.radius <= 0.0).then_some(RowSign::Warning)
            }
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        match (key, row) {
            (CLASHES, row) => self.clash = row.filter(|i| *i < self.clashes().len()),
            (TOOLS, Some(i)) if i < self.tools.len() => self.chosen = i,
            _ => {}
        }
    }

    fn chart(&self, _key: &str) -> Chart {
        let Some(own) = &self.read else {
            return Chart::default();
        };
        let machine = self.machine().unwrap_or_default();
        self.say.picture(own, &machine, self.clashes(), self.clash)
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            OPEN => "f_fol_open_help",
            TOOLS => "f_fol_tools_help",
            TIP => "f_fol_tip_help",
            OUT | HOLDER | HIGH => "f_fol_out_help",
            TABLE => "f_fol_table_help",
            CLAMPS => "f_fol_clamps_help",
            CLASHES => "f_fol_clashes_help",
            RAPID => "f_tpa_rapid_help",
            key if key == REACH[2] => "f_fol_reach_z_help",
            key if REACH.contains(&key) => "f_fol_reach_help",
            key if RAW.contains(&key) => "f_fol_raw_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (RAPID, FieldValue::Number(v)) if v >= 1.0 => self.rapid = v,
            (_, FieldValue::Length(v)) if v >= 0.0 => {
                let Some((_, own)) = self.tools.get_mut(self.chosen) else {
                    return;
                };
                match key {
                    ACROSS => own.radius = v / 2.0,
                    TIP => own.tip = v,
                    OUT => own.out = v,
                    HOLDER => own.holder = v / 2.0,
                    HIGH => own.high = v,
                    _ => return,
                }
            }
            _ => return,
        }
        self.forget();
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            OPEN => {
                cx.file_request = Some(FileRequest::Text {
                    field: PROGRAM,
                    extensions: &["nc", "ngc", "tap", "cnc", "txt"],
                });
            }
            FOLLOW => self.compute()?,
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        Ok(Flow::Finish)
    }
}
