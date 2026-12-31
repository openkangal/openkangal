// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values along a Path (docs/design/analysis-results-kept.md, "Values along
//! a path"): a value along an edge or through the part from one point to
//! another, as a curve and a table; a stress also split into membrane and
//! bending. `cuts.rs` reads force and moment through cuts in its place.

use super::chosen::{Chosen, NAME};
use super::cuts::CutRows;
use crate::analysis::{Course, KeptResult, PathValues, Support};
use crate::analysis_reference::Drawn;
use crate::analysis_session::support_of;
use crate::command::{
    Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, SelFilter,
    SelItem,
};
use crate::commands::analysis_cases::text_row;
use crate::doc::FeatureId;
use crate::i18n::Lang;
use crate::reading::{path, Path};
use crate::table::Table;
use glam::DVec3;

const COURSE: &str = "f_ana_course";
const COURSES: &[&str] = &["ana_course_points", "ana_course_edge", "ana_course_sketch"];
const SKETCH: &str = "f_ana_path_sketch";
const EDGE: &str = "f_ana_path_edge";
const ENDS: [[&str; 3]; 2] = [
    ["f_ana_from_x", "f_ana_from_y", "f_ana_from_z"],
    ["f_ana_end_x", "f_ana_end_y", "f_ana_end_z"],
];
const COUNT: &str = "f_ana_path_count";
const SPLIT: &str = "f_ana_path_split";
const CHART: &str = "f_ana_path_chart";
const TABLE: &str = "f_ana_path_table";
const PARTS: &str = "f_ana_path_parts";

/// What the path runs along, in the order of [`COURSES`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Way {
    #[default]
    Points,
    Edge,
    Sketch,
}

pub struct Along {
    chosen: Chosen,
    way: Way,
    edge: Option<Support>,
    sketch: Option<FeatureId>,
    ends: [Option<[f64; 3]>; 2],
    count: u32,
    split: bool,
    cuts: CutRows,
    /// What the path gives, or why nothing.
    read: Result<Path, &'static str>,
    /// Why there are no cuts, while they are read.
    no_cuts: Option<&'static str>,
    table: Table,
    parts: Table,
    chart: Chart,
}

impl Default for Along {
    fn default() -> Self {
        Along {
            chosen: Chosen::default(),
            way: Way::Points,
            edge: None,
            sketch: None,
            ends: [None; 2],
            count: 41,
            split: false,
            cuts: CutRows::default(),
            read: Err("prompt_ana_path_from"),
            no_cuts: None,
            table: Table::default(),
            parts: Table::default(),
            chart: Chart::default(),
        }
    }
}

/// A line as its straight pieces.
fn pieces(line: &[DVec3]) -> Vec<[DVec3; 2]> {
    line.windows(2).map(|w| [w[0], w[1]]).collect()
}

impl Along {
    /// The path as it is kept; else what is still to be chosen.
    fn kept(&self) -> Result<PathValues, &'static str> {
        let course = match self.way {
            Way::Edge => Course::Edge(self.edge.clone().ok_or("prompt_ana_path_edge")?),
            Way::Sketch => Course::Sketch(self.sketch.ok_or("prompt_ana_path_sketch")?),
            Way::Points => {
                let from = self.ends[0].ok_or("prompt_ana_path_from")?;
                let to = self.ends[1].ok_or("prompt_ana_path_to")?;
                Course::Points(vec![from, to])
            }
        };
        let cuts = self.cuts.kept();
        Ok(PathValues {
            shown: self.chosen.shown,
            step: self.chosen.step,
            course,
            count: match cuts {
                Some(_) => self.cuts.count,
                None => self.count,
            },
            split: cuts.is_none() && self.splits() && self.split,
            system: self.chosen.system,
            cuts,
        })
    }

    /// Only a stress straight through a wall has a membrane and a bending
    /// part.
    fn splits(&self) -> bool {
        self.way == Way::Points && self.chosen.shown.of_stress()
    }

    /// The sketches of the part.
    fn sketches(&self) -> &[Drawn] {
        let solved = self.chosen.solved.as_ref();
        solved.map_or(&[], |s| &s.reference.sketches)
    }

    fn load(&mut self, kept: PathValues) {
        (self.chosen.shown, self.chosen.step) = (kept.shown, kept.step);
        self.cuts.load(&kept);
        if kept.cuts.is_none() {
            (self.count, self.split) = (kept.count, kept.split);
        }
        self.chosen.system = kept.system;
        match kept.course {
            Course::Points(p) => self.ends = [p.first().copied(), p.last().copied()],
            Course::Edge(on) => (self.way, self.edge) = (Way::Edge, Some(on)),
            Course::Sketch(id) => (self.way, self.sketch) = (Way::Sketch, Some(id)),
        }
    }

    /// Reads the study on show anew.
    fn read_study(&mut self, cx: &Cx) {
        let (study, solved) = (self.chosen.study(), self.chosen.solved.as_ref());
        self.cuts.read(cx, study, solved);
        self.update();
    }

    /// Why nothing can be shown.
    fn why_not(&self) -> Option<&'static str> {
        match self.cuts.is_on() {
            true => self.no_cuts,
            false => self.read.as_ref().err().copied(),
        }
    }

    fn update(&mut self) {
        let (solved, step) = (self.chosen.solved.as_ref(), self.chosen.step);
        self.cuts.offer(solved, step, self.chosen.has_forces());
        if self.cuts.is_on() {
            let path = self.kept();
            let words = self.chosen.words();
            self.no_cuts = match (solved, path) {
                (None, _) => Some("err_ana_no_result"),
                (_, Err(why)) => Some(why),
                (Some(s), Ok(path)) => self.cuts.update(s, &path, &words).err(),
            };
            return;
        }
        let solved = self.chosen.solved.as_ref().ok_or("err_ana_no_result");
        self.read = solved.and_then(|s| path(s, &self.kept()?));
        let words = self.chosen.words();
        let (table, parts, chart) = match &self.read {
            Ok(p) => (
                p.table(&words),
                p.split_table(&words).unwrap_or_default(),
                p.chart(&words),
            ),
            Err(_) => Default::default(),
        };
        (self.table, self.parts, self.chart) = (table, parts, chart);
    }

    fn table(&self, key: &str) -> Option<&Table> {
        match key {
            TABLE => Some(&self.table),
            PARTS => Some(&self.parts),
            key => self.cuts.table(key),
        }
    }

    fn course_rows(&self, out: &mut Vec<Field>) {
        let mut push = |key, value| out.push(Field { key, value });
        push(
            COURSE,
            FieldValue::Choice {
                options: COURSES,
                selected: self.way as usize,
            },
        );
        if self.way == Way::Sketch {
            let all = self.sketches();
            let selected = all.iter().position(|s| Some(s.id) == self.sketch);
            let rows = all.len();
            push(SKETCH, FieldValue::List { rows, selected });
            return;
        }
        if self.way == Way::Edge {
            let filled = self.edge.as_ref().map(|_| Pick::Several(1));
            push(
                EDGE,
                FieldValue::Slot {
                    filled,
                    active: true,
                },
            );
            return;
        }
        for (keys, end) in ENDS.iter().zip(self.ends) {
            for (key, v) in keys.iter().zip(end.unwrap_or_default()) {
                push(key, FieldValue::Length(v));
            }
        }
    }
}

impl Command for Along {
    fn id(&self) -> &'static str {
        "ana_path"
    }

    fn prompt(&self) -> &'static str {
        self.kept().err().unwrap_or("prompt_ana_path")
    }

    fn request(&self) -> Request {
        Request {
            pick: match self.way {
                Way::Edge => Some(SelFilter::Edge),
                Way::Points => Some(SelFilter::Geometry),
                Way::Sketch => None,
            },
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some(KeptResult::Path(kept)) = self.chosen.begin(cx)? {
            self.load(kept);
        }
        self.read_study(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.chosen.read(cx);
        self.read_study(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.chosen.push_study_rows(&mut out);
        self.cuts.push_choice(&mut out);
        if self.cuts.is_on() {
            self.course_rows(&mut out);
            self.cuts.push_rows(&mut out);
            match self.no_cuts {
                Some(why) => out.push(Field {
                    key: "f_ana_note",
                    value: FieldValue::Info(why),
                }),
                None => {
                    self.cuts.push_found(&mut out);
                    out.push(Field {
                        key: "f_ana_probes_save",
                        value: FieldValue::Button { enabled: true },
                    });
                }
            }
            return out;
        }
        self.chosen.push_value_rows(&mut out);
        self.course_rows(&mut out);
        let mut push = |key, value| out.push(Field { key, value });
        let [min, max] = PathValues::COUNT.map(i64::from);
        let value = self.count.into();
        push(COUNT, FieldValue::Integer { value, min, max });
        if self.splits() {
            push(SPLIT, FieldValue::Bool(self.split));
        }
        if let Err(why) = &self.read {
            push("f_ana_note", FieldValue::Info(why));
            return out;
        }
        push(CHART, FieldValue::Chart);
        for (key, table) in [(PARTS, &self.parts), (TABLE, &self.table)] {
            if !table.rows.is_empty() {
                let rows = table.rows.len();
                let selected = None;
                push(key, FieldValue::List { rows, selected });
            }
        }
        push("f_ana_probes_save", FieldValue::Button { enabled: true });
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == SKETCH {
            let names = self.sketches().iter().map(|s| s.name.clone());
            return names.map(text_row).collect();
        }
        self.table(key)
            .map_or_else(|| self.chosen.rows(key), Table::list)
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        self.table(key).map_or_else(Vec::new, |t| t.heads.clone())
    }

    fn chart(&self, key: &str) -> Chart {
        self.cuts.chart(key).unwrap_or(&self.chart).clone()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == SKETCH {
            let own = row.and_then(|i| self.sketches().get(i));
            self.sketch = own.map(|s| s.id);
            self.update();
        } else if self.cuts.select(self.chosen.solved.as_ref(), key, row) {
            self.update();
        } else if self.chosen.select(cx, key, row) {
            self.read_study(cx);
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let typed = (0..6).find(|i| ENDS[i / 3][i % 3] == key);
        match (key, value) {
            (COURSE, FieldValue::Choice { selected, .. }) => {
                let all = [Way::Points, Way::Edge, Way::Sketch];
                self.way = all.get(selected).copied().unwrap_or_default();
            }
            (EDGE, FieldValue::Slot { filled: None, .. }) => self.edge = None,
            (COUNT, FieldValue::Integer { value, .. }) => {
                let [least, most] = PathValues::COUNT.map(i64::from);
                self.count = value.clamp(least, most) as u32;
            }
            (SPLIT, FieldValue::Bool(on)) => self.split = on,
            (_, FieldValue::Length(v)) if typed.is_some() && v.is_finite() => {
                let i = typed.unwrap_or(0);
                self.ends[i / 3].get_or_insert_default()[i % 3] = v;
            }
            (key, value) if self.cuts.set(key, value) => {}
            (key, value) if self.chosen.set(key, value) => {}
            _ => return,
        }
        self.update();
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == "f_ana_probes_save" {
            cx.file_request = Some(match self.cuts.found_table() {
                Some(table) => table.save("forces through cuts"),
                None => self.table.save("values along path"),
            });
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.way == Way::Edge {
            self.edge = support_of(cx, item).filter(|s| s.edge.is_some());
        } else if let (SelItem::Sub { .. }, Some(at)) = (item, cx.pick_at) {
            // The third point begins a new path.
            if self.ends[0].is_none() || self.ends[1].is_some() {
                self.ends = [Some(at.to_array()), None];
            } else {
                self.ends[1] = Some(at.to_array());
            }
        }
        self.update();
        Flow::Continue
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        if key == NAME {
            return self.chosen.name();
        }
        self.cuts.text(key).unwrap_or_default()
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == NAME {
            self.chosen.set_name(text)?;
        }
        Ok(())
    }

    fn overlay(&self) -> Overlay {
        let own = self.ends.iter().flatten().map(|p| DVec3::from(*p));
        let mut out = Overlay {
            points: match self.way {
                Way::Points => own.collect(),
                Way::Edge | Way::Sketch => Vec::new(),
            },
            ..Overlay::default()
        };
        if self.cuts.is_on() {
            out.lines = pieces(&self.cuts.line());
            // Where the force and the moment are told.
            out.points.extend(self.cuts.middles());
        } else if let Ok(path) = &self.read {
            let line: Vec<DVec3> = path.readings.iter().map(|r| r.at).collect();
            out.lines = pieces(&line);
        }
        out
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.why_not().map_or(Ok(()), Err))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.ok_ready().unwrap_or(Ok(()))?;
        self.chosen.keep(cx, KeptResult::Path(self.kept()?))?;
        Ok(Flow::Finish)
    }
}
