// SPDX-License-Identifier: AGPL-3.0-or-later
//! Make Mesh and Mesh Quality on a Thin Part study
//! (docs/design/thin-part-case.md, "Seen before the run"): the walls it would be
//! computed on, coloured by their thickness or by how well the elements are
//! shaped, with the worst of them, where the shell ends and where it is torn.
//! Which command is opened follows the kind of the current study
//! (`mesh_dialog`).

use super::analysis_cases::{text_row, Cases, KEY as CASES};
use super::analysis_quality::MeshQuality;
use super::analysis_setup::NO_ANALYSIS;
use crate::analysis::THIN;
use crate::analysis_mesh_picture::{self as picture, Colours};
use crate::analysis_run::reason;
use crate::analysis_state::current;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Request, ViewRequest,
};
use crate::doc::FeatureId;
use crate::engines::Job;
use crate::forms::{seen_walls, SeenWalls};
use crate::i18n::{tr, Lang};
use crate::progress;
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_analysis::thin::{CellJudged, Grade, Look};
use kangal_analysis::{AnalysisError, Outside, Watch};
use kangal_kernel::geom::Mesh;

const WORST: &str = "f_ana_worst";
const NOTES: &str = "f_ana_mesh_notes";
const COLOUR: &str = "f_ana_mesh_colour";
const DOUBTFUL: &str = "f_ana_only_doubtful";
/// How many of the worst elements are listed.
const LISTED: usize = 12;
/// The view of a worst element is this many times as wide as it is.
const AROUND: f64 = 6.0;
/// Where the shell ends, and where it was meant to go on.
const END: [u8; 3] = [240, 150, 30];
const TORN: [u8; 3] = [220, 30, 30];

/// None, the thickness, then [`Look::ALL`].
const COLOURS: &[&str] = &[
    "ana_colour_none",
    "ana_wall_thickness",
    "ana_colour_min_angle",
    "ana_colour_max_angle",
    "ana_colour_aspect",
    "ana_colour_warp",
    "ana_colour_bend",
    "ana_colour_slender",
];

/// The word of [`COLOURS`] for `look`.
fn word(look: Look) -> &'static str {
    let at = Look::ALL.iter().position(|l| *l == look);
    COLOURS[2 + at.unwrap_or(0)]
}

/// The dialog of Make Mesh (`makes`) or Mesh Quality that fits the current study.
pub(crate) fn mesh_dialog(cx: &Cx, makes: bool) -> Box<dyn Command> {
    let study = cx.doc.analysis().and_then(|a| current(a, &cx.analysis));
    let of_walls = study.is_some_and(is_of_walls);
    match (of_walls, makes) {
        (true, _) => Box::new(WallMesh::new(makes)),
        (_, true) => Box::new(MeshQuality::making()),
        (_, false) => Box::new(MeshQuality::new()),
    }
}

/// An element with its corners.
struct Element {
    corners: Vec<DVec3>,
    thickness: f64,
    judged: CellJudged,
}

impl Element {
    fn middle(&self) -> DVec3 {
        self.corners.iter().sum::<DVec3>() / self.corners.len() as f64
    }
}

/// The walls of all bodies together.
#[derive(Default)]
struct Walls {
    elements: Vec<Element>,
    /// The worst ones, the worst first.
    worst: Vec<usize>,
    ends: Vec<[DVec3; 2]>,
    torn: Vec<[DVec3; 2]>,
    /// Bodies whose walls do not hang together: their name and the pieces.
    apart: Vec<(String, usize)>,
    bodies: Vec<FeatureId>,
    notes: Vec<String>,
}

impl Walls {
    fn of(all: Vec<SeenWalls>) -> Walls {
        let mut out = Walls::default();
        let several = all.len() > 1;
        for own in all {
            let judged = own.mesh.judged();
            let each = own.mesh.outlines().into_iter();
            let each = each.zip(own.mesh.thicknesses()).zip(judged.cells);
            out.elements
                .extend(each.map(|((corners, thickness), judged)| Element {
                    corners,
                    thickness,
                    judged,
                }));
            out.ends.extend(judged.ends);
            out.torn.extend(judged.torn);
            if judged.pieces > 1 {
                out.apart.push((own.name.clone(), judged.pieces));
            }
            out.bodies.push(own.body);
            let notes = own.mesh.notes().into_iter();
            out.notes.extend(notes.map(|n| match several {
                true => format!("{}: {n}", own.name),
                false => n,
            }));
        }
        let weight = |n: &usize| out.elements[*n].judged.worst().1;
        let mut worst: Vec<usize> = (0..out.elements.len()).collect();
        worst.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
        worst.truncate(LISTED);
        out.worst = worst;
        out
    }

    fn count(&self, grade: Grade) -> usize {
        let all = self.elements.iter();
        all.filter(|e| e.judged.grade() == grade).count()
    }

    fn grade(&self) -> Grade {
        if self.count(Grade::Bad) > 0 {
            Grade::Bad
        } else if self.count(Grade::Doubtful) > 0 || !self.torn.is_empty() || !self.apart.is_empty()
        {
            Grade::Doubtful
        } else {
            Grade::Good
        }
    }
}

pub(crate) struct WallMesh {
    makes: bool,
    cases: Cases,
    walls: Option<Walls>,
    failed: Option<String>,
    colour: usize,
    colours: Option<Colours>,
    doubtful: bool,
    outside: Outside,
    /// In [`Walls::worst`].
    marked: Option<usize>,
    lang: Lang,
    format: NumberFormat,
}

impl WallMesh {
    fn new(makes: bool) -> WallMesh {
        WallMesh {
            makes,
            cases: Cases::default(),
            walls: None,
            failed: None,
            // What a study of walls is wrong by first.
            colour: 1,
            colours: None,
            doubtful: false,
            outside: Outside::default(),
            marked: None,
            lang: Lang::En,
            format: NumberFormat::default(),
        }
    }

    /// Makes the walls of the chosen study. A part without them is no refusal: the
    /// dialog says why.
    fn make(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        const LACKS: &str = "err_ana_incomplete";
        let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        let study = (self.cases.chosen().and_then(|id| a.study(id))).ok_or(NO_ANALYSIS)?;
        let source = cx.analysis.source.as_ref().ok_or(LACKS)?;
        let id = study.id;
        let job = Job::by_itself(a, study, source);
        let line = tr(cx.options.language, "ana_stage_mesh");
        let bodies = job.bodies().map_err(|_| LACKS)?.len();
        progress::begin_work(&cx.doc.state.name, "progress_work", Some(bodies));
        let mut index = 0;
        let mut watch = Watch {
            stage: &mut |_| {
                index += 1;
                progress::feature(index - 1, line)
            },
            stopped: progress::cancelled,
        };
        let made = seen_walls(&job, &mut watch);
        (self.walls, self.failed, self.marked) = (None, None, None);
        match made {
            Ok(all) => self.walls = Some(Walls::of(all)),
            Err(AnalysisError::Stopped) => {
                progress::stopped_inside();
                return Err("err_ana_stopped");
            }
            Err(e) => self.failed = Some(reason(self.lang, &e)),
        }
        cx.analysis.current = Some(id);
        self.recolour();
        self.show();
        Ok(())
    }

    fn recolour(&mut self) {
        let Some(walls) = &self.walls else {
            self.colours = None;
            return;
        };
        let look = self.colour.checked_sub(2).map(|n| Look::ALL[n]);
        let value = |e: &Element| match look {
            Some(look) => e.judged.value(look),
            None => e.thickness,
        };
        let (quantity, turned) = match look {
            Some(look) => (Q::Real, look.small_is_bad()),
            None => (Q::Length, true),
        };
        let values = walls.elements.iter().map(|e| Some(value(e))).collect();
        let title = tr(self.lang, COLOURS[self.colour]);
        self.colours = Colours::of_values(values, title, quantity, turned, &self.format)
            .filter(|_| self.colour > 0);
    }

    fn show(&mut self) {
        let mut out = Outside::default();
        for (n, e) in self
            .walls
            .iter()
            .flat_map(|w| w.elements.iter().enumerate())
        {
            if self.doubtful && e.judged.grade() == Grade::Good {
                continue;
            }
            let c = &e.corners;
            for k in 1..c.len() - 1 {
                out.triangles.push(([c[0], c[k], c[k + 1]], false));
                out.owners.push(n);
            }
            out.edges
                .extend((0..c.len()).map(|k| [c[k], c[(k + 1) % c.len()]]));
            out.elements += 1;
        }
        self.outside = out;
    }

    /// Marks the worst element of `row` and shows it; a second click takes the mark
    /// away.
    fn mark(&mut self, cx: &mut Cx, row: Option<usize>) {
        self.marked = row.filter(|r| Some(*r) != self.marked);
        let Some(e) = self.marked_element() else {
            return;
        };
        let place = e.middle();
        let far = e.corners.iter().map(|c| c.distance(place));
        let half = DVec3::splat(far.fold(0.0, kangal_field::larger) * AROUND);
        cx.request_view(ViewRequest::ShowBox {
            lo: place - half,
            hi: place + half,
        });
    }

    fn marked_element(&self) -> Option<&Element> {
        let walls = self.walls.as_ref()?;
        walls.elements.get(*walls.worst.get(self.marked?)?)
    }

    /// `text` with its places filled.
    fn fill(&self, key: &str, parts: &[String]) -> String {
        let text = tr(self.lang, key).to_owned();
        parts.iter().fold(text, |t, p| t.replacen("{}", p, 1))
    }

    fn line(&self, e: &Element) -> String {
        let (look, _) = e.judged.worst();
        let value = self.format.result_number(Q::Real, e.judged.value(look));
        let at = self.format.result_list(Q::Length, &e.middle().to_array());
        let unit = self.format.result_suffix(Q::Length);
        format!("{} {value} ({at}{unit})", tr(self.lang, word(look)))
    }

    /// What is wrong with the walls as a whole, then what the mesher says.
    fn notes(&self) -> Vec<String> {
        let Some(walls) = &self.walls else {
            return Vec::new();
        };
        let apart = walls.apart.iter();
        let mut out: Vec<String> = apart
            .map(|(name, n)| self.fill("ana_walls_apart", &[name.clone(), n.to_string()]))
            .collect();
        if !walls.torn.is_empty() {
            out.push(self.fill("ana_walls_torn", &[walls.torn.len().to_string()]));
        }
        out.extend(walls.notes.iter().cloned());
        out
    }

    fn verdict(&self, walls: &Walls) -> String {
        let key = match walls.grade() {
            Grade::Good => "ana_mesh_good",
            Grade::Doubtful => "ana_mesh_care",
            Grade::Bad => "ana_mesh_bad",
        };
        let worst = walls.worst.first().map(|n| &walls.elements[*n]);
        let why = match walls.grade() {
            Grade::Good => None,
            _ if worst.is_some_and(|e| e.judged.grade() == Grade::Good) => {
                self.notes().first().cloned()
            }
            _ => worst.map(|e| self.line(e)),
        };
        let word = tr(self.lang, key);
        why.map_or_else(|| word.to_owned(), |why| format!("{word}: {why}"))
    }
}

fn is_of_walls(s: &crate::analysis::Study) -> bool {
    s.kind.form().is_some_and(|f| f.of.id == THIN.id)
}

impl Command for WallMesh {
    fn id(&self) -> &'static str {
        if self.makes {
            "ana_make_mesh"
        } else {
            "ana_quality"
        }
    }

    fn prompt(&self) -> &'static str {
        match self.walls {
            Some(_) => "prompt_ana_quality",
            None => "prompt_ana_make_mesh",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn needs_view(&self) -> bool {
        true
    }

    /// Walls are meshed in moments and kept nowhere: both commands make them.
    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        (self.lang, self.format) = (cx.options.language, cx.options.reading_format());
        self.cases = Cases::of(cx, is_of_walls);
        self.make(cx)?;
        Ok(Flow::Continue)
    }

    fn reframes_preview(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.cases.push_field(&mut out);
        let mut push = |key, value| out.push(Field { key, value });
        let Some(walls) = &self.walls else {
            push("f_ana_status", FieldValue::Text);
            return out;
        };
        push("f_ana_elements", FieldValue::Text);
        push("f_ana_quality", FieldValue::Text);
        push("f_ana_mesh_counts", FieldValue::Text);
        let (options, selected) = (COLOURS, self.colour);
        push(COLOUR, FieldValue::Choice { options, selected });
        let (rows, selected) = (walls.worst.len(), self.marked);
        push(WORST, FieldValue::List { rows, selected });
        let (rows, selected) = (self.notes().len(), None);
        if rows > 0 {
            push(NOTES, FieldValue::List { rows, selected });
        }
        push(DOUBTFUL, FieldValue::Bool(self.doubtful));
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let lines: Vec<String> = match (key, &self.walls) {
            (CASES, _) => return self.cases.rows(),
            (WORST, Some(w)) => w.worst.iter().map(|n| self.line(&w.elements[*n])).collect(),
            _ => self.notes(),
        };
        lines.into_iter().map(text_row).collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            CASES => {
                self.cases.select(row);
                if let Err(why) = self.make(cx) {
                    self.failed = Some(tr(self.lang, why).to_owned());
                }
            }
            WORST => self.mark(cx, row),
            _ => {}
        }
    }

    fn set_field_in(&mut self, _cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (COLOUR, FieldValue::Choice { selected, .. }) if selected < COLOURS.len() => {
                self.colour = selected;
                self.recolour();
            }
            (DOUBTFUL, FieldValue::Bool(on)) => {
                self.doubtful = on;
                self.show();
            }
            _ => {}
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        let Some(walls) = &self.walls else {
            return self.failed.clone().unwrap_or_default();
        };
        match key {
            "f_ana_elements" => {
                let four = walls.elements.iter().filter(|e| e.corners.len() == 4);
                let four = four.count();
                let three = walls.elements.len() - four;
                self.fill("ana_walls_elements", &[four, three].map(|n| n.to_string()))
            }
            "f_ana_quality" => self.verdict(walls),
            "f_ana_mesh_counts" => {
                let all = [Grade::Good, Grade::Doubtful, Grade::Bad];
                self.fill("ana_mesh_counts", &all.map(|g| walls.count(g).to_string()))
            }
            _ => String::new(),
        }
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.walls.as_ref()?;
        Some(picture::part(&self.outside))
    }

    fn preview_replaces(&self, _cx: &Cx) -> Option<FeatureId> {
        self.walls.as_ref()?.bodies.first().copied()
    }

    fn preview_replaces_all(&self) -> bool {
        self.walls.as_ref().is_some_and(|w| w.bodies.len() > 1)
    }

    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        let Some(walls) = &self.walls else {
            return out;
        };
        picture::paint(&self.outside, self.colours.as_ref(), &mut out);
        out.coloured.extend(walls.ends.iter().map(|e| (*e, END)));
        out.coloured.extend(walls.torn.iter().map(|e| (*e, TORN)));
        if let Some(e) = self.marked_element() {
            let c = &e.corners;
            let sides = (0..c.len()).map(|k| ([c[k], c[(k + 1) % c.len()]], TORN));
            out.coloured.extend(sides);
            out.points.push(e.middle());
            out.labels.push((e.middle(), self.line(e)));
        }
        out
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(Ok(()))
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
