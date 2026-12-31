// SPDX-License-Identifier: AGPL-3.0-or-later
//! Limits through a Wall (docs/design/wall-limits.md): lines through walls,
//! the studies that go into the sums, and the file whose limits count. Kept
//! in the tree and in the report.

use super::super::analysis_setup::write;
use super::chosen::NAME;
use super::directions;
use crate::analysis::{
    Analysis, Course, ItemId, KeptResult, Support, WallLimits, WallLine, WallLoad,
};
use crate::analysis_session::support_of;
use crate::analysis_state::{current_solution, face_of, solved};
use crate::command::{
    Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Overlay, Request, SelFilter,
    SelItem,
};
use crate::commands::analysis_cases::text_row;
use crate::i18n::{tr, Lang};
use crate::picture::{Solved, Words};
use crate::reading::{corners, spread};
use crate::table::Table;
use crate::units::{NumberFormat, Quantity as Q};
use crate::wall_limits::{check, through, Studies, Told};
use glam::DVec3;
use kangal_walls::Rules;

const FILE: &str = "f_wall_file";
const OPEN: &str = "f_wall_open";
const EXAMPLE: &str = "f_wall_example";
const FAULT: &str = "f_wall_fault";
const CASE: &str = "f_wall_case";
const LOADS: &str = "f_wall_loads";
const COUNTS: &str = "f_wall_counts";
const GROUP: &str = "f_wall_group";
const SECONDARY: &str = "f_wall_secondary";
const EMPTY: &str = "f_wall_empty";
const LINES: &str = "f_wall_lines";
const AT_CHANGE: &str = "f_wall_at_change";
const ENDS: [[&str; 3]; 2] = [
    ["f_ana_from_x", "f_ana_from_y", "f_ana_from_z"],
    ["f_ana_end_x", "f_ana_end_y", "f_ana_end_z"],
];
const ADD: &str = "f_wall_add";
const REMOVE: &str = "f_wall_remove";
const ON_EDGE: &str = "f_wall_on_edge";
const VERDICT: &str = "f_wall_verdict";
const TABLE: &str = "f_wall_table";
const PARTS: &str = "f_wall_parts";
const BY: &str = "f_wall_by";
const NOTES: &str = "f_wall_notes";
const SAVE: &str = "f_ana_probes_save";
/// The most lines one click on an edge makes.
const MOST_ON_EDGE: i64 = 50;

pub struct Limits {
    editing: Option<(ItemId, String)>,
    kept: WallLimits,
    /// The file as it is understood; else why it is not.
    rules: Result<Rules, String>,
    /// The studies that can go in, by name.
    offered: Vec<(ItemId, String)>,
    studies: Studies,
    /// Why the studies cannot be read.
    unread: Option<&'static str>,
    /// The rows the fields below the lists are of.
    line: Option<usize>,
    load: Option<usize>,
    /// The ends of a line to add while no row is chosen.
    typed: [[f64; 3]; 2],
    on_edge: u32,
    format: NumberFormat,
    lang: Lang,
    table: Table,
    parts: Table,
    verdict: Option<String>,
    by: String,
    notes: Vec<String>,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            editing: None,
            kept: WallLimits::default(),
            rules: Err(String::new()),
            offered: Vec::new(),
            studies: Studies::default(),
            unread: None,
            line: None,
            load: None,
            typed: [[0.0; 3]; 2],
            on_edge: 5,
            format: NumberFormat::default(),
            lang: Lang::default(),
            table: Table::default(),
            parts: Table::default(),
            verdict: None,
            by: String::new(),
            notes: Vec::new(),
        }
    }
}

/// The studies of `a` with a solution whose stresses can be added up.
fn offered(a: &Analysis, cx: &Cx) -> Vec<(ItemId, String)> {
    let fits = a.studies.iter().filter(|s| s.kind.adds_up());
    let fits = fits.filter(|s| current_solution(a, s, &cx.analysis).is_some());
    fits.map(|s| (s.id, s.name.clone())).collect()
}

impl Limits {
    /// Takes the text of a file; the case stays when the file has it too.
    fn take_rules(&mut self, text: &str) {
        self.rules = match text.trim() {
            "" => Err(String::new()),
            _ => Rules::read(text).map_err(|e| e.to_string()),
        };
        let Ok(rules) = &self.rules else { return };
        text.clone_into(&mut self.kept.rules);
        if rules.k_of(&self.kept.case).is_none() || rules.cases.is_empty() {
            let first = rules.cases.first();
            self.kept.case = first.map_or_else(String::new, |c| c.name.clone());
        }
    }

    /// Reads the studies again when they are others, or `anew`.
    fn read_studies(&mut self, cx: &Cx, anew: bool) {
        self.format = cx.options.reading_format();
        self.lang = cx.options.language;
        let Some(a) = cx.doc.analysis() else { return };
        self.offered = offered(a, cx);
        if anew || !self.studies.is_of(&self.kept.loads) {
            let read = Studies::of(a, &cx.analysis, &self.kept.loads);
            self.unread = read.as_ref().err().copied();
            self.studies = read.unwrap_or_default();
        }
        self.studies.rename(&self.kept.loads);
    }

    fn update(&mut self, cx: &Cx, anew: bool) {
        self.read_studies(cx, anew);
        let n = self.kept.lines.len();
        self.line = self.line.filter(|i| *i < n);
        self.load = self.load.filter(|i| *i < self.offered.len());
        (self.table, self.parts) = Default::default();
        (self.verdict, self.by) = Default::default();
        self.notes.clear();
        let Ok(rules) = &self.rules else { return };
        if self.unread.is_some() || self.kept.loads.is_empty() || n == 0 {
            return;
        }
        let checked = check(&mut self.studies, &self.kept, rules, self.lang);
        let words = Words {
            lang: self.lang,
            format: &self.format,
        };
        let told = Told {
            checked: &checked,
            rules,
            words: &words,
        };
        self.table = told.table();
        self.verdict = told.verdict();
        self.by = told.by();
        self.notes = told.notes();
        let shown = self.line.or_else(|| told.worst_line());
        self.parts = told.parts(shown.unwrap_or(0));
    }

    /// Why it cannot be kept as it is.
    fn lacks(&self) -> Option<&'static str> {
        if self.rules.is_err() {
            return Some("prompt_wall_file");
        }
        if self.kept.loads.is_empty() {
            return Some("err_wall_no_study");
        }
        if self.kept.lines.is_empty() {
            return Some("prompt_wall_limits");
        }
        self.unread
    }

    /// The study of the row chosen and what is kept of it.
    fn chosen_load(&self) -> Option<(ItemId, Option<usize>)> {
        let (id, _) = self.offered.get(self.load?)?;
        let own = self.kept.loads.iter().position(|l| l.study == *id);
        Some((*id, own))
    }

    fn ends(&self) -> [[f64; 3]; 2] {
        self.line.map_or(self.typed, |i| self.kept.lines[i].ends)
    }

    /// Lines through the wall at `at`, a point of the face or edge `on`: one
    /// at a face, several along an edge.
    fn lines_at(&self, on: &Support, faces: &[Support], at: DVec3) -> Vec<WallLine> {
        let Some(solved) = self.studies.solved() else {
            return Vec::new();
        };
        let Some(solid) = solved.solid_of(on) else {
            return Vec::new();
        };
        let faces: Vec<usize> = faces.iter().filter_map(|f| face_of(solid, f)).collect();
        let places = match &on.edge {
            Some(_) => self.along_edge(solved, on),
            None => vec![at],
        };
        let line = |at: &DVec3| {
            let ends = through(solid, &faces, *at)?;
            Some(WallLine {
                ends: ends.map(|p| p.to_array()),
                at_change: false,
            })
        };
        places.iter().filter_map(line).collect()
    }

    /// Places on the edge, not at its corners: a wall ends there.
    fn along_edge(&self, solved: &Solved, on: &Support) -> Vec<DVec3> {
        let Some(line) = corners(solved, &Course::Edge(on.clone())) else {
            return Vec::new();
        };
        let count = self.on_edge as usize;
        let all = spread(&line, 2 * count + 1);
        let middle = all.iter().skip(1).step_by(2);
        middle.take(count).map(|p| p.at).collect()
    }

    fn list(&self, key: &str) -> Option<&Table> {
        match key {
            TABLE => Some(&self.table),
            PARTS => Some(&self.parts),
            _ => None,
        }
    }

    fn load_fields(&self, out: &mut Vec<Field>) {
        let mut push = |key, value| out.push(Field { key, value });
        let (rows, selected) = (self.offered.len(), self.load);
        push(LOADS, FieldValue::List { rows, selected });
        let Some((_, own)) = self.chosen_load() else {
            return;
        };
        push(COUNTS, FieldValue::Bool(own.is_some()));
        if let Some(i) = own {
            push(GROUP, FieldValue::Edit);
            push(SECONDARY, FieldValue::Bool(self.kept.loads[i].secondary));
        }
    }

    fn line_fields(&self, out: &mut Vec<Field>) {
        let mut push = |key, value| out.push(Field { key, value });
        let on = |enabled| FieldValue::Button { enabled };
        if !self.kept.lines.is_empty() {
            let (rows, selected) = (self.kept.lines.len(), self.line);
            push(LINES, FieldValue::List { rows, selected });
        }
        for (keys, end) in ENDS.iter().zip(self.ends()) {
            for (key, v) in keys.iter().zip(end) {
                push(key, FieldValue::Length(v));
            }
        }
        if let Some(i) = self.line {
            push(AT_CHANGE, FieldValue::Bool(self.kept.lines[i].at_change));
        }
        let full = self.kept.lines.len() >= WallLimits::LINES;
        push(ADD, on(self.line.is_none() && !full));
        push(REMOVE, on(self.line.is_some()));
        push(
            ON_EDGE,
            FieldValue::Integer {
                value: self.on_edge.into(),
                min: 1,
                max: MOST_ON_EDGE,
            },
        );
    }

    fn row_of_load(&self, (id, name): &(ItemId, String)) -> String {
        let own = self.kept.loads.iter().find(|l| l.study == *id);
        let kind = match own {
            None => "wall_not_counted",
            Some(l) if l.secondary => "wall_secondary",
            Some(_) => "wall_primary",
        };
        let group = match own.map_or("", |l| l.group.trim()) {
            "" => name.as_str(),
            group => group,
        };
        format!("{name}\t{group}\t{}", tr(self.lang, kind))
    }

    fn row_of_line(&self, i: usize, l: &WallLine) -> String {
        let [from, to] = l.ends.map(DVec3::from);
        let long = self.format.result(Q::Length, from.distance(to));
        let place = |p: DVec3| {
            let all = p
                .to_array()
                .map(|v| self.format.result_number(Q::Length, v));
            format!("({})", all.join("; "))
        };
        let change = match l.at_change {
            true => tr(self.lang, "wall_at_change"),
            false => "",
        };
        format!("{}\t{long}\t{}\t{change}", i + 1, place(from))
    }
}

impl Command for Limits {
    fn id(&self) -> &'static str {
        "ana_wall_limits"
    }

    fn prompt(&self) -> &'static str {
        self.lacks().unwrap_or("prompt_wall_limits")
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Geometry),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let edited = cx.analysis.edit.take();
        let all = a.studies.iter().flat_map(|s| &s.kept);
        let kept = all.into_iter().find(|k| Some(k.id) == edited);
        if let Some((k, KeptResult::Limits(l))) = kept.map(|k| (k, &k.what)) {
            self.editing = Some((k.id, k.name.clone()));
            self.kept = l.clone();
            let text = std::mem::take(&mut self.kept.rules);
            self.take_rules(&text);
            self.kept.rules = text;
        } else {
            let offered = offered(a, cx);
            let first = solved(a, &cx.analysis);
            let own = offered.iter().find(|o| Some(o.0) == first);
            let own = own.or(offered.first()).ok_or("err_ana_no_result")?;
            self.kept.loads = vec![WallLoad {
                study: own.0,
                group: String::new(),
                secondary: false,
            }];
        }
        self.update(cx, true);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.update(cx, true);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        let mut push = |key, value| out.push(Field { key, value });
        if self.editing.is_some() {
            push(NAME, FieldValue::Edit);
        }
        let on = |enabled| FieldValue::Button { enabled };
        push(FILE, FieldValue::Text);
        push(OPEN, on(true));
        push(EXAMPLE, on(true));
        match &self.rules {
            Err(why) if !why.is_empty() => push(FAULT, FieldValue::Text),
            Ok(rules) if !rules.cases.is_empty() => {
                let rows = rules.cases.len();
                let own = |c: &kangal_walls::Case| c.name == self.kept.case;
                let selected = rules.cases.iter().position(own);
                push(CASE, FieldValue::List { rows, selected });
            }
            _ => {}
        }
        self.load_fields(&mut out);
        if let Some(solved) = self.studies.solved() {
            directions::push_rows(self.kept.system, &solved.reference, &mut out);
        }
        self.line_fields(&mut out);
        let mut push = |key, value| out.push(Field { key, value });
        push(EMPTY, FieldValue::Bool(!self.kept.never_empty));
        if let Some(why) = self.unread {
            push("f_ana_note", FieldValue::Info(why));
        }
        if self.verdict.is_some() {
            push(VERDICT, FieldValue::Text);
        }
        for (key, table) in [(TABLE, &self.table), (PARTS, &self.parts)] {
            if !table.rows.is_empty() {
                let (rows, selected) = (table.rows.len(), None);
                push(key, FieldValue::List { rows, selected });
            }
        }
        if !self.by.is_empty() {
            push(BY, FieldValue::Text);
        }
        if !self.notes.is_empty() {
            let (rows, selected) = (self.notes.len(), None);
            push(NOTES, FieldValue::List { rows, selected });
        }
        push(SAVE, on(!self.table.rows.is_empty()));
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let texts: Vec<String> = match (key, &self.rules, self.studies.solved()) {
            (CASE, Ok(rules), _) => rules.cases.iter().map(|c| c.name.clone()).collect(),
            (LOADS, ..) => self.offered.iter().map(|o| self.row_of_load(o)).collect(),
            (LINES, ..) => {
                let all = self.kept.lines.iter().enumerate();
                all.map(|(i, l)| self.row_of_line(i, l)).collect()
            }
            (NOTES, ..) => self.notes.clone(),
            (directions::SYSTEM, _, Some(s)) => {
                return directions::rows(&s.reference, self.lang);
            }
            (key, ..) => return self.list(key).map_or_else(Vec::new, Table::list),
        };
        texts.into_iter().map(text_row).collect()
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        let own: &[&str] = match key {
            LOADS => &["wall_col_study", "wall_col_group", "wall_col_kind"],
            LINES => &[
                "wall_col_line",
                "wall_col_thick",
                "wall_col_from",
                "wall_col_place",
            ],
            key => return self.list(key).map_or_else(Vec::new, |t| t.heads.clone()),
        };
        own.iter().map(|key| tr(lang, key).to_owned()).collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match (key, row) {
            // A second click lets the row go.
            (LINES, row) => self.line = row.filter(|r| self.line != Some(*r)),
            (LOADS, row) => self.load = row,
            (CASE, Some(i)) => {
                if let Some(c) = self.rules.as_ref().ok().and_then(|r| r.cases.get(i)) {
                    self.kept.case.clone_from(&c.name);
                }
            }
            (directions::SYSTEM, Some(i)) => {
                if let Some(s) = self.studies.solved() {
                    directions::choose(&mut self.kept.system, &s.reference, i);
                }
            }
            _ => return,
        }
        self.update(cx, false);
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        let typed = (0..6).find(|i| ENDS[i / 3][i % 3] == key);
        match (key, value) {
            (COUNTS, FieldValue::Bool(on)) => {
                let Some((study, own)) = self.chosen_load() else {
                    return;
                };
                match (on, own) {
                    (true, None) => self.kept.loads.push(WallLoad {
                        study,
                        group: String::new(),
                        secondary: false,
                    }),
                    (false, Some(i)) => {
                        self.kept.loads.remove(i);
                    }
                    _ => return,
                }
            }
            (SECONDARY, FieldValue::Bool(on)) => {
                let own = self.chosen_load().and_then(|l| l.1);
                let Some(i) = own else { return };
                self.kept.loads[i].secondary = on;
            }
            (EMPTY, FieldValue::Bool(on)) => self.kept.never_empty = !on,
            (AT_CHANGE, FieldValue::Bool(on)) => {
                let Some(i) = self.line else { return };
                self.kept.lines[i].at_change = on;
            }
            (ON_EDGE, FieldValue::Integer { value, .. }) => {
                self.on_edge = value.clamp(1, MOST_ON_EDGE) as u32;
                return;
            }
            (_, FieldValue::Length(v)) if v.is_finite() => {
                let Some(i) = typed else { return };
                let ends = match self.line {
                    Some(line) => &mut self.kept.lines[line].ends,
                    None => &mut self.typed,
                };
                ends[i / 3][i % 3] = v;
                if self.line.is_none() {
                    return;
                }
            }
            (key, value) => {
                if !directions::set(&mut self.kept.system, key, value) {
                    return;
                }
            }
        }
        self.update(cx, false);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match (key, self.line) {
            (OPEN, _) => {
                cx.file_request = Some(FileRequest::Text {
                    field: FILE,
                    extensions: &["json", "txt"],
                });
            }
            (EXAMPLE, _) => {
                cx.file_request = Some(FileRequest::Export {
                    name: "limits".into(),
                    extension: "json",
                    bytes: Rules::example().as_bytes().to_vec(),
                });
            }
            (SAVE, _) => cx.file_request = Some(self.table.save("limits through walls")),
            (ADD, None) if self.kept.lines.len() < WallLimits::LINES => {
                if self.typed[0] == self.typed[1] {
                    return Err("ana_path_short");
                }
                self.kept.lines.push(WallLine {
                    ends: self.typed,
                    at_change: false,
                });
                self.update(cx, false);
            }
            (REMOVE, Some(i)) => {
                self.kept.lines.remove(i);
                self.line = None;
                self.update(cx, false);
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let (Some(on), Some(at)) = (support_of(cx, item), cx.pick_at) else {
            return Flow::Continue;
        };
        // Both faces of an edge, else the face itself.
        let faces: Vec<Support> = match &on.edge {
            None => vec![on.clone()],
            Some(edge) => {
                let of = |face: &crate::naming::FaceName| Support {
                    face: *face,
                    edge: None,
                    ..on.clone()
                };
                edge.faces.iter().map(of).collect()
            }
        };
        let new = self.lines_at(&on, &faces, at);
        let room = WallLimits::LINES.saturating_sub(self.kept.lines.len());
        self.kept.lines.extend(new.into_iter().take(room));
        self.line = None;
        self.update(cx, false);
        Flow::Continue
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            NAME => self
                .editing
                .as_ref()
                .map_or_else(String::new, |e| e.1.clone()),
            FILE => match &self.rules {
                Ok(rules) => rules.name.clone(),
                Err(_) => tr(lang, "wall_no_file").to_owned(),
            },
            FAULT => self.rules.as_ref().err().cloned().unwrap_or_default(),
            GROUP => {
                let own = self.chosen_load().and_then(|l| l.1);
                own.map_or_else(String::new, |i| self.kept.loads[i].group.clone())
            }
            VERDICT => self.verdict.clone().unwrap_or_default(),
            BY => self.by.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            FILE => {
                if text.len() > WallLimits::LONGEST {
                    return Err("err_wall_long");
                }
                self.take_rules(text);
            }
            GROUP => {
                let own = self.chosen_load().and_then(|l| l.1);
                let Some(i) = own else { return Ok(()) };
                text.trim().clone_into(&mut self.kept.loads[i].group);
            }
            NAME => {
                let text = text.trim();
                if text.is_empty() {
                    return Err("err_ana_no_name");
                }
                if let Some(e) = &mut self.editing {
                    text.clone_into(&mut e.1);
                }
                return Ok(());
            }
            _ => return Ok(()),
        }
        self.update(cx, false);
        Ok(())
    }

    fn overlay(&self) -> Overlay {
        let lines: Vec<[DVec3; 2]> = self
            .kept
            .lines
            .iter()
            .map(|l| l.ends.map(DVec3::from))
            .collect();
        let labels = lines.iter().enumerate();
        Overlay {
            labels: labels.map(|(i, l)| (l[0], (i + 1).to_string())).collect(),
            points: lines.iter().map(|l| l[0]).collect(),
            lines,
            ..Overlay::default()
        }
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.lacks().map_or(Ok(()), Err))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.ok_ready().unwrap_or(Ok(()))?;
        let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
        let what = KeptResult::Limits(self.kept.clone());
        match &self.editing {
            Some((id, name)) => {
                let mut all = next.studies.iter_mut().flat_map(|s| &mut s.kept);
                if let Some(kept) = all.find(|k| k.id == *id) {
                    kept.name.clone_from(name);
                    kept.what = what;
                }
            }
            None => {
                let first = self.kept.loads.first().ok_or("err_wall_no_study")?;
                next.keep(first.study, what);
            }
        }
        write(cx, next);
        Ok(Flow::Finish)
    }
}
