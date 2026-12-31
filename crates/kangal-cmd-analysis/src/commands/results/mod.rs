// SPDX-License-Identifier: AGPL-3.0-or-later
//! Results (docs/design/analysis-results-kept.md, "Pictures"): the numbers
//! of a solution that is up to date and its picture, standing or moving,
//! which can be kept in the tree. Definition of a kept picture opens the
//! same dialog on it.
//!
//! `numbers.rs` holds the numbers, `tables.rs` the tables, `picture_rows.rs` the rows of the
//! picture, `compare.rs` those that hold it against another study,
//! `movement.rs` how it moves. The commands `points.rs` and `along.rs` read
//! values, `cuts.rs` forces through cuts, `inside.rs` what a value adds up to,
//! `own.rs` the formula of one's own; `chosen.rs` is what they share. `high.rs` tells the highest stresses.

mod along;
mod buckling;
mod chosen;
mod compare;
mod cuts;
mod directions;
mod fatigue;
mod flow;
mod form;
mod form_choices;
mod heat;
mod high;
mod impact;
mod inside;
mod movement;
mod nonlinear;
mod numbers;
mod own;
mod picture_rows;
mod points;
mod response;
mod room;
mod rotor;
mod sizes;
mod sizes_read;
mod tables;
mod wall_limits;
mod yielding;

pub use along::Along;
pub(crate) use picture_rows::{shown_of, shown_row};
pub use points::Points;
pub use sizes::Sizes;
pub(crate) use sizes_read::Pattern;
pub use wall_limits::Limits;

use super::analysis_cases::{text_row, Cases, KEY as CASES};
use super::analysis_setup::write;
use crate::analysis::{
    Beside, ItemId, KeptResult, Picture, PointValues, Shown, Shows, Solution, Values,
};
use crate::analysis_session::support_of;
use crate::analysis_state::{current_solution, is_picture_lost, solved};
use crate::command::{
    more_heading, Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Request,
    SelFilter, SelItem,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::mode_pairs;
use crate::picture::{
    draw, peaks_of, title_of, values_of, Ground, Mark, Probe, Scene, Solved, Words,
};
use crate::result_tables::{at_points, peaks};
use crate::room_tables::{OVER_LOAD, OVER_TIME};
use crate::table::Table;
use crate::units::{NumberFormat, Quantity as Q};
use crate::wished_error::WISHED_ERROR;
use compare::Others;
use flow::FLOW_MOMENTS;
use heat::{HEAT_FLOWS, MOMENTS, TERMINALS};
use high::{AWAY, SAFETY_AWAY};
use impact::BLOW_MOMENTS;
use kangal_kernel::geom::Mesh;
use movement::Movement;
use nonlinear::STATES;
use numbers::push_table;
pub(crate) use numbers::several;
use picture_rows::{
    fitting, is_of_value, known_in, main_rows, more_rows, Filling, AXES, CUT_FACE, FACES,
    FACES_DONE,
};
pub(crate) use response::{brings, damped, naturals};
pub(crate) use room::{room_words, ROOM};
use rotor::CRITICALS;
use tables::Tables;

const MODES: &str = "f_ana_mode";
const REACTIONS: &str = "f_ana_reactions";
const CONNECTIONS: &str = "f_ana_joints";
const BOLTS: &str = "f_ana_bolts";
const BODIES: &str = "f_ana_result_bodies";
const PASSES: &str = "f_ana_passes";
const EFFECTIVE: &str = "f_ana_effective_mass";
const TREND: &str = "f_ana_trend";
const TREND_CHART: &str = "f_ana_trend_chart";
const PAIRS: &str = "f_ana_mode_pairs";
const PROBES: &str = "f_ana_probes";
const PEAK_LIST: &str = "f_ana_peak_list";
const NAME: &str = "f_ana_picture_name";
const KEEP: &str = "f_ana_keep";

/// The picture where the movement has taken it.
#[derive(Default)]
struct Drawn {
    part: Option<Mesh>,
    overlay: Overlay,
}

/// Results.
#[derive(Default)]
pub struct Results {
    /// The kept picture that is changed, and its name.
    editing: Option<(ItemId, String)>,
    cases: Cases,
    solution: Option<Solution>,
    solved: Option<Solved>,
    /// The same without the movement as a whole, while the picture is that.
    still: Option<Solved>,
    /// There was a picture, and its file is gone.
    is_lost: bool,
    body: Option<FeatureId>,
    picture: Picture,
    others: Others,
    /// What is told of the formula of one's own.
    own: own::Told,
    filling: Filling,
    probes: Vec<Probe>,
    movement: Movement,
    /// Its colours and lines, for any place of the movement.
    scene: Option<Scene>,
    drawn: Drawn,
    tables: Tables,
    /// The name of the picture kept last.
    kept: String,
    /// The units and decimals of the values.
    format: NumberFormat,
    lang: Lang,
    /// What it is drawn on.
    on: Ground,
}

/// The step `study` is first looked at for.
fn first_step(cx: &Cx, study: Option<ItemId>) -> usize {
    let study = cx.doc.analysis().and_then(|a| a.study(study?));
    let solution = study.and_then(|s| s.solution.as_ref());
    solution.map_or(0, |s| s.values.telling_step())
}

impl Results {
    fn words(&self) -> Words<'_> {
        Words {
            lang: self.lang,
            format: &self.format,
        }
    }

    /// What the solution on show can be looked at for.
    fn shows(&self) -> Shows {
        match self.solution.as_ref().map(|s| &s.values) {
            Some(Values::Static(_)) => Shows::Stress,
            Some(Values::Heat(_)) if self.has_current() => Shows::HeatOfCurrent,
            Some(Values::Heat(_)) => Shows::Heat,
            Some(Values::Flow(_)) => Shows::Flow,
            Some(Values::Fatigue(v)) if v.turns.is_some() => Shows::LifeTurning,
            Some(Values::Fatigue(_)) => Shows::Life,
            Some(Values::Form(v)) => v.known().map_or(Shows::Shapes, |f| f.kind.shows),
            Some(Values::Response(_)) => Shows::Largest,
            Some(Values::Nonlinear(v)) => Shows::Yielding(v.beside()),
            Some(Values::Impact(_)) => Shows::Yielding(Beside::NOTHING),
            Some(Values::Frequency(_) | Values::Buckling(_) | Values::Rotor(_)) | None => {
                Shows::Shapes
            }
        }
    }

    /// Has the moment on show a voltage? Over time only the last one has.
    fn has_current(&self) -> bool {
        let steps = self.solved.as_ref().map(|s| &s.fields.steps);
        let shown = steps.and_then(|all| all.get(self.picture.step));
        shown.is_some_and(|s| !s.voltage.is_empty())
    }

    /// Reads the chosen study as it is now.
    fn read(&mut self, cx: &Cx) {
        let sources = &cx.analysis;
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        self.on = Ground::of(&cx.options);
        let a = cx.doc.analysis();
        let study = a.and_then(|a| Some((a, a.study(self.cases.chosen()?)?)));
        self.solution = study
            .and_then(|(a, s)| current_solution(a, s, sources))
            .cloned();
        self.solved = study.and_then(|(a, s)| Solved::of(a, s, sources));
        self.is_lost = study.is_some_and(|(a, s)| is_picture_lost(a, s, sources));
        self.body = self
            .solved
            .as_ref()
            .and_then(|s| Some(s.parts.first()?.solid.as_ref()?.feature));
        let steps = self.solved.as_ref().map_or(1, |s| s.fields.steps.len());
        self.picture.step = self.picture.step.min(steps.saturating_sub(1));
        let shows = self.shows();
        self.movement.both_sides = shows.swings();
        self.movement.by_steps = shows.is_true_size();
        if shows.is_true_size() {
            self.picture.amplify = Some(1.0);
        }
        self.picture.shown = fitting(self.picture.shown, shows);
        if let Some((_, s)) = study {
            self.others = Others::of(cx, s.id, &self.picture);
            self.read_tables(cx, s);
        }
    }

    /// Shows a value the step has, where a study or step is first looked at.
    fn show_known(&mut self, cx: &Cx) {
        let steps = self.solved.as_ref().map(|s| &s.fields.steps);
        let step = steps.and_then(|all| all.get(self.picture.step));
        let known = known_in(self.picture.shown, self.shows(), step);
        if known != self.picture.shown {
            self.picture.shown = known;
            self.read(cx);
        }
    }

    /// Another study or mode is shown: what belonged to the old one goes.
    fn show_step(&mut self, cx: &Cx) {
        self.picture.colours.range = None;
        self.picture.beyond = None;
        self.probes.clear();
        self.read(cx);
        self.show_known(cx);
        self.draw(cx);
    }

    /// How many times the displacement is amplified.
    fn times(&self) -> f64 {
        let proposed = |s: &Solved| s.proposed_scale(self.picture.step);
        let amplify = self.picture.amplify;
        let seen = self.still.as_ref().or(self.solved.as_ref());
        amplify.unwrap_or_else(|| seen.map_or(1.0, proposed))
    }

    /// Works the picture out again.
    fn draw(&mut self, cx: &Cx) {
        let other = self.picture.against.and_then(|held| {
            let a = cx.doc.analysis()?;
            Solved::of(a, a.study(held.study)?, &cx.analysis)
        });
        let step = self.picture.step;
        let wants_still = self.solved.as_ref().filter(|_| self.picture.still);
        self.still = wants_still.and_then(|s| s.still(step));
        let words = self.words();
        let solved = self.solved.as_ref();
        let shown = self.picture.shown != Shown::Part;
        let scene = solved
            .filter(|_| shown)
            .and_then(|s| draw(s, &self.picture, other.as_ref(), &words, self.on));
        let pairs = self.solution.as_ref().zip(solved).zip(other.as_ref());
        let pairs = pairs.filter(|((own, _), _)| own.as_frequency().is_some());
        let pairs = pairs.map(|((_, own), other)| mode_pairs::table(&words, own, other));
        let inside = self.inside_table(other.as_ref());
        let told = self.tell_own();
        self.scene = scene;
        self.tables.inside = inside;
        self.own = told;
        self.tables.pairs = pairs.unwrap_or_default();
        self.tables.through = self.through_picture(cx);
        self.mark_probes();
        self.place();
    }

    /// The values read and the peaks, in the picture and as tables.
    fn mark_probes(&mut self) {
        let words = self.words();
        let Some(solved) = self.still.as_ref().or(self.solved.as_ref()) else {
            return;
        };
        let step = &solved.fields.steps[self.picture.step];
        let mut at_nodes = self.picture.clone();
        at_nodes.each_element = false;
        let all = values_of(solved, &at_nodes);
        let name = title_of(&self.picture, self.lang);
        let name = name.as_str();
        let skin = &solved.fields.skin;
        let mut marks = Vec::new();
        let mut points = Vec::new();
        for p in &self.probes {
            let place = p.place(skin, step);
            let value = all.as_ref().map(|v| p.value(&v.on_nodes));
            let value = value.filter(|v| v.is_finite());
            points.push((place.at, value));
            if let Some((value, v)) = value.zip(all.as_ref()) {
                let text = self.format.result(v.what, value);
                marks.push(Mark { place, text });
            }
        }
        let what = all.as_ref().map_or(Q::Real, |v| v.what);
        let probes = at_points(&words, name, what, &points);
        let peaks = all.as_ref().map_or_else(Table::default, |v| {
            let count = self.picture.peaks as usize;
            peaks(&words, name, v, &peaks_of(skin, step, v, count))
        });
        (self.tables.probes, self.tables.peaks) = (probes, peaks);
        if let Some(scene) = &mut self.scene {
            scene.marks.extend(marks);
        }
    }

    /// Puts the picture where the movement is.
    fn place(&mut self) {
        let times = self.times() * self.movement.part();
        let scene = self.scene.as_ref();
        self.drawn = scene.map_or_else(Drawn::default, |s| Drawn {
            part: Some(s.mesh(times)),
            overlay: s.overlay(times),
        });
    }

    /// The kept picture that Definition opens the dialog on.
    fn load(&mut self, cx: &Cx, id: ItemId) {
        let mut studies = cx.doc.analysis().map_or(&[][..], |a| &a.studies).iter();
        let found = studies.find_map(|s| Some((s.id, s.kept_of(id)?)));
        if let Some((study, kept)) = found {
            if let KeptResult::Picture(p) = &kept.what {
                self.editing = Some((id, kept.name.clone()));
                self.picture = p.clone();
                self.cases.choose(study);
            }
        }
    }

    /// Keeps `what` of the chosen study in the tree. Its name.
    fn keep(&self, cx: &mut Cx, what: KeptResult) -> Option<String> {
        let mut next = cx.doc.analysis()?.clone();
        let study = self.cases.chosen()?;
        let id = next.keep(study, what)?;
        let name = next.study(study)?.kept_of(id)?.name.clone();
        write(cx, next);
        Some(name)
    }

    /// The picture's rows, or why there is none.
    fn picture_rows(&self, out: &mut Vec<Field>) {
        let field = |key, value| Field { key, value };
        if self.solved.is_none() {
            if self.is_lost {
                out.push(field("f_ana_note", FieldValue::Info("ana_note_no_fields")));
            }
            return;
        }
        let shows = self.shows();
        out.extend(main_rows(&self.picture, shows, self.times()));
        self.own_rows(out);
        if shows.moves() || !self.tables.modes.rows.is_empty() {
            self.movement.push_buttons(out);
        }
        push_table(out, PROBES, &self.tables.probes, None);
        if !self.probes.is_empty() {
            let button = FieldValue::Button { enabled: true };
            out.push(field("f_ana_probes_clear", button));
            out.push(field("f_ana_probes_keep", button));
            out.push(field("f_ana_probes_save", button));
        }
        push_table(out, PEAK_LIST, &self.tables.peaks, None);
        let notes = self.scene.as_ref().map_or(&[][..], |s| &s.notes);
        out.extend(
            notes
                .iter()
                .map(|n| field("f_ana_note", FieldValue::Info(n))),
        );
        if self.scene.is_none() && self.picture.shown != Shown::Part {
            out.push(field("f_ana_note", FieldValue::Info("ana_note_no_picture")));
        }
        if self.editing.is_none() {
            let enabled = self.scene.is_some();
            out.push(field(KEEP, FieldValue::Button { enabled }));
            if !self.kept.is_empty() {
                out.push(field("f_ana_kept", FieldValue::Text));
            }
        }
    }

    /// What the picture can be refined with.
    fn refinement_rows(&self, out: &mut Vec<Field>) {
        let (shows, scene) = (self.shows(), self.scene.as_ref());
        let over_time = self.picture.step > 0;
        let filling = self.filling;
        out.extend(more_rows(&self.picture, shows, scene, filling, over_time));
        let solved = self.solved.as_ref().filter(|_| self.picture.axes.is_none());
        if let Some(s) = solved.filter(|_| self.picture.shown.is_component()) {
            directions::push_rows(self.picture.system, &s.reference, out);
        }
        push_table(out, cuts::PICTURED, &self.tables.through, None);
        push_table(out, inside::INSIDE, &self.tables.inside, None);
        self.others.push_rows(&self.picture, out);
        push_table(out, PAIRS, &self.tables.pairs, None);
        if shows.moves() {
            self.movement.push_rows(out);
        }
    }

    /// A face was clicked while a selection box waits for one.
    fn fill(&mut self, cx: &Cx, item: &SelItem) -> bool {
        let Some(mut support) = support_of(cx, item) else {
            return false;
        };
        support.edge = None;
        match self.filling {
            Filling::None => return false,
            Filling::Plane => {
                // Only a flat face has a plane.
                let Some(cut) = self.plane_of(&support) else {
                    return false;
                };
                self.picture.cut = cut.kept();
                self.filling = Filling::None;
            }
            Filling::Axes => {
                self.picture.axes = Some(support);
                self.picture.system = None;
                self.filling = Filling::None;
            }
            Filling::Faces => {
                let faces = &mut self.picture.faces;
                match faces.iter().position(|f| f.is_same(&support)) {
                    Some(i) => {
                        faces.remove(i);
                    }
                    None => faces.push(support),
                }
            }
        }
        true
    }

    /// A selection box was clicked: it waits for faces, or is emptied.
    fn set_box(&mut self, key: &str, value: FieldValue) -> bool {
        let own = match key {
            AXES => Filling::Axes,
            FACES => Filling::Faces,
            CUT_FACE => Filling::Plane,
            _ => return false,
        };
        let FieldValue::Slot { filled, .. } = value else {
            return false;
        };
        if filled.is_none() {
            match own {
                Filling::Axes => self.picture.axes = None,
                Filling::Faces => self.picture.faces.clear(),
                Filling::Plane | Filling::None => {}
            }
        }
        // A second click on the box: clicks read values again.
        let emptied = filled.is_none() && self.filling == own;
        self.filling = if emptied { Filling::None } else { own };
        true
    }
}

impl Command for Results {
    fn id(&self) -> &'static str {
        "ana_results"
    }

    fn prompt(&self) -> &'static str {
        match self.filling {
            Filling::None => "prompt_ana_results",
            Filling::Axes => "prompt_ana_axes_face",
            Filling::Faces => "prompt_ana_on_faces",
            Filling::Plane => "prompt_ana_cut_face",
        }
    }

    fn request(&self) -> Request {
        // A click on the part reads the value there, or fills a box.
        let readable = self.scene.as_ref().is_some_and(Scene::is_coloured);
        let picks = readable || self.filling != Filling::None;
        Request {
            pick: picks.then_some(SelFilter::Face),
            point: false,
            dialog: true,
        }
    }

    /// Also a picture without values, which no click reads.
    fn needs_view(&self) -> bool {
        true
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let first = solved(a, &cx.analysis).ok_or("err_ana_no_result")?;
        let edited = cx.analysis.edit.take();
        self.cases = Cases::of(cx, |s| current_solution(a, s, &cx.analysis).is_some());
        self.cases.choose(first);
        self.picture.step = first_step(cx, self.cases.chosen());
        if let Some(id) = edited {
            self.load(cx, id);
        }
        self.read(cx);
        if self.editing.is_none() {
            // A shape says more beside the part as designed.
            self.picture.outline = self.shows().swings();
            self.show_known(cx);
        } else if self.solution.is_none() {
            return Err("err_ana_no_result");
        }
        self.draw(cx);
        Ok(Flow::Continue)
    }

    // The part changed while the dialog is open: the values leave with the
    // state they were computed from.
    fn sync(&mut self, cx: &mut Cx) {
        let before = self.solution.take();
        let looks = (self.format, self.on);
        self.read(cx);
        if self.solution != before || (self.format, self.on) != looks {
            self.draw(cx);
        }
    }

    fn reframes_preview(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let mut out = Vec::new();
        if self.editing.is_some() {
            out.push(field(NAME, FieldValue::Edit));
        } else {
            self.cases.push_field(&mut out);
        }
        let Some(solution) = &self.solution else {
            out.push(field("f_ana_status", FieldValue::Info("err_ana_no_result")));
            return out;
        };
        match &solution.values {
            Values::Static(v) => self.static_rows(v, &mut out),
            Values::Heat(v) => self.heat_rows(v, &mut out),
            Values::Fatigue(v) => self.fatigue_rows(v, &mut out),
            Values::Buckling(v) => self.buckling_rows(v, &mut out),
            Values::Rotor(v) => self.rotor_rows(v, &mut out),
            Values::Response(v) => self.response_rows(v, &mut out),
            Values::Nonlinear(v) => self.nonlinear_rows(v, &mut out),
            Values::Impact(v) => self.impact_rows(v, &mut out),
            Values::Flow(v) => self.flow_rows(v, &mut out),
            Values::Form(v) => self.form_rows(v, &mut out),
            Values::Frequency(_) => {
                let step = Some(self.picture.step);
                push_table(&mut out, MODES, &self.tables.modes, step);
                out.push(field("f_ana_mass", FieldValue::Text));
            }
        }
        self.away_rows(&mut out);
        out.push(field("f_ana_elements", FieldValue::Text));
        if !solution.notes.is_empty() {
            out.push(field("f_ana_remarks", FieldValue::Text));
        }
        self.picture_rows(&mut out);
        out.push(more_heading());
        // The numbers above say what the wide tables do in short.
        self.high_table(&mut out);
        push_table(&mut out, BODIES, &self.tables.bodies, None);
        push_table(&mut out, EFFECTIVE, &self.tables.effective, None);
        match &solution.values {
            Values::Static(v) => self.static_tables(v, &mut out),
            _ => {
                self.connection_tables(&mut out);
                self.finer_meshes(&mut out);
            }
        }
        push_table(&mut out, HEAT_FLOWS, &self.tables.heat_flows, None);
        push_table(&mut out, TERMINALS, &self.tables.terminals, None);
        if self.solved.is_some() {
            self.refinement_rows(&mut out);
        }
        out
    }

    /// The limits are of the value the picture shows.
    fn field_quantity(&self, key: &str) -> Option<Q> {
        if !is_of_value(key) {
            return self.movement.quantity(key);
        }
        let step = self.solved.as_ref()?.fields.steps.get(self.picture.step)?;
        let shown = self.picture.shown.quantity();
        Some(shown.map_or(Q::Real, |q| q.measures(step)))
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            CASES => self.cases.rows(),
            compare::WITH => self.others.rows(),
            directions::SYSTEM => {
                let solved = self.solved.as_ref();
                solved.map_or_else(Vec::new, |s| directions::rows(&s.reference, self.lang))
            }
            TREND => (self.tables.trend.iter().cloned()).map(text_row).collect(),
            key => self.table(key).map_or_else(Vec::new, Table::list),
        }
    }

    fn chart(&self, key: &str) -> Chart {
        match key {
            rotor::WHIRL_CHART => self.tables.whirl.clone(),
            rotor::MAP_CHART => self.tables.map.clone(),
            rotor::TWIST_CHART => self.tables.twist_chart.clone(),
            fatigue::OVER_LOAD
            | response::RESPONSE_CHART
            | nonlinear::LOAD_CURVE
            | impact::ENERGIES
            | flow::ROUNDS_CHART => self.tables.curve.clone(),
            flow::COURSE | impact::FORCES => self.tables.course.clone(),
            flow::SPECTRUM => self.tables.spectrum.clone().unwrap_or_default(),
            nonlinear::CREEP_CURVE => self.tables.creep.clone().unwrap_or_default(),
            nonlinear::TENSIONS => self.tables.tensions.clone().unwrap_or_default(),
            OVER_LOAD | OVER_TIME => self.tables.rooms.clone().unwrap_or_default(),
            TREND_CHART => self.tables.trend_chart.clone().unwrap_or_default(),
            key => self.form_chart(key),
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        self.table(key).map_or_else(Vec::new, |t| t.heads.clone())
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        let steps = self.solved.as_ref().map_or(0, |s| s.fields.steps.len());
        match (key, row) {
            (CASES, _) => {
                self.cases.select(row);
                self.picture.step = first_step(cx, self.cases.chosen());
                self.picture.against = None;
                self.picture.bodies.clear();
                cx.analysis.current = self.cases.chosen();
            }
            (MODES | MOMENTS | CRITICALS | STATES | BLOW_MOMENTS | FLOW_MOMENTS, Some(i))
                if i < steps =>
            {
                self.picture.step = i
            }
            (key, Some(i)) if i < steps && self.is_of_steps(key) => self.picture.step = i,
            (BODIES, Some(i)) => {
                self.turn_body(i);
                self.read(cx);
                self.draw(cx);
                return;
            }
            (directions::SYSTEM, Some(i)) => {
                let Some(solved) = &self.solved else { return };
                directions::choose(&mut self.picture.system, &solved.reference, i);
                self.draw(cx);
                return;
            }
            (compare::WITH, Some(i)) => {
                self.others.choose(&mut self.picture, i);
                self.read(cx);
                self.draw(cx);
                return;
            }
            _ => return,
        }
        self.show_step(cx);
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        if self.movement.set(key, value) {
            self.follow(cx);
            self.place();
            return;
        }
        let shows = self.shows();
        let own = self.set_box(key, value)
            || own::set(&mut self.picture, key, value, shows)
            || self.others.set(&mut self.picture, key, value)
            || directions::set(&mut self.picture.system, key, value);
        let Some(solved) = &self.solved else { return };
        let scene = self.scene.as_ref();
        if own || picture_rows::set(&mut self.picture, solved, scene, key, value, shows) {
            self.draw(cx);
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            "f_ana_probes_clear" => {
                self.probes.clear();
                self.draw(cx);
            }
            "f_ana_probes_save" => {
                cx.file_request = Some(self.tables.probes.save("values"));
            }
            "f_ana_probes_keep" => {
                // Points hold no formula.
                if self.picture.shown == Shown::Own {
                    return Err("err_ana_own_points");
                }
                let solved = self.solved.as_ref().ok_or("err_ana_no_result")?;
                let step = &solved.fields.steps[self.picture.step];
                let skin = &solved.fields.skin;
                let at = |p: &Probe| p.place(skin, step).at.to_array();
                let points = PointValues {
                    shown: self.picture.shown,
                    step: self.picture.step,
                    at: self.probes.iter().map(at).collect(),
                    system: self.picture.system,
                };
                let kept = self.keep(cx, KeptResult::Points(points));
                self.kept = kept.unwrap_or_default();
            }
            form::SAVE_FILE => {
                let a = cx.doc.analysis().ok_or("err_ana_only")?;
                let study = self.cases.chosen().and_then(|id| a.study(id));
                let name = study.map_or("", |s| s.name.as_str());
                cx.file_request = self.form_file(name);
            }
            FACES_DONE => self.filling = Filling::None,
            KEEP => {
                let kept = self.keep(cx, KeptResult::Picture(self.picture.clone()));
                self.kept = kept.unwrap_or_default();
            }
            key => {
                self.movement.press(key);
                self.place();
            }
        }
        Ok(Flow::Continue)
    }

    fn play(&self, seconds: f64) -> Option<(&'static str, FieldValue)> {
        self.movement.play(seconds)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.filling != Filling::None {
            if self.fill(cx, item) {
                self.draw(cx);
            }
            return Flow::Continue;
        }
        let found = match (item, cx.pick_at, &self.solved) {
            (SelItem::Sub { .. }, Some(at), Some(s)) => {
                let step = s.fields.steps.get(self.picture.step);
                step.and_then(|step| Probe::nearest(&s.fields.skin_at(step), at))
            }
            _ => None,
        };
        if let Some(probe) = found {
            self.probes.push(probe);
            self.draw(cx);
        }
        Flow::Continue
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            NAME => {
                return self
                    .editing
                    .as_ref()
                    .map_or_else(String::new, |e| e.1.clone())
            }
            "f_ana_kept" => return tr(lang, "ana_kept_as").replacen("{}", &self.kept, 1),
            _ => {}
        }
        if let Some(own) = self.own_text(key, lang) {
            return own;
        }
        let Some(s) = &self.solution else {
            return String::new();
        };
        match (&s.values, key) {
            (_, "f_ana_remarks") => s.notes.join("; "),
            (_, WISHED_ERROR) => self.tables.wished_error.clone().unwrap_or_default(),
            (_, AWAY | SAFETY_AWAY) => self.away_text(key),
            (_, "f_ana_elements") => format!("{} / {}", s.elements, s.nodes),
            (Values::Static(v), key) => self.static_text(key, v),
            (Values::Heat(v), key) => self.heat_text(key, v),
            (Values::Fatigue(v), key) => self.fatigue_text(key, v),
            (Values::Rotor(v), key) => self.rotor_text(key, v),
            (Values::Response(v), key) => self.response_text(key, v),
            (Values::Nonlinear(v), key) => self.nonlinear_text(key, v),
            (Values::Impact(v), key) => self.impact_text(key, v),
            (Values::Flow(v), key) => self.flow_text(key, v),
            (Values::Form(v), key) => self.form_text(key, v),
            (Values::Buckling(v), key) => self.buckling_text(key, v),
            (Values::Frequency(v), "f_ana_mass") => self.format.result(Q::Mass, v.mass),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if own::set_text(&mut self.picture, key, text)? {
            self.draw(cx);
            return Ok(());
        }
        if let (NAME, Some(editing)) = (key, &mut self.editing) {
            if text.trim().is_empty() {
                return Err("err_ana_no_name");
            }
            text.trim().clone_into(&mut editing.1);
        }
        Ok(())
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.drawn.part.clone()
    }

    fn preview_replaces(&self, _cx: &Cx) -> Option<FeatureId> {
        self.drawn.part.as_ref().and(self.body)
    }

    fn preview_replaces_all(&self) -> bool {
        self.solved.as_ref().is_some_and(|s| s.parts.len() > 1)
    }

    fn overlay(&self) -> Overlay {
        self.drawn.overlay.clone()
    }

    /// A kept picture takes over what was changed.
    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some((id, name)) = &self.editing {
            let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
            let mut all = next.studies.iter_mut().flat_map(|s| &mut s.kept);
            if let Some(kept) = all.find(|k| k.id == *id) {
                kept.name.clone_from(name);
                kept.what = KeptResult::Picture(self.picture.clone());
            }
            write(cx, next);
        }
        Ok(Flow::Finish)
    }
}
