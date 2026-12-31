// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a load, and of a table over time, that can follow what a Flow
//! Network found (docs/design/network.md, "Into other studies"): for each
//! quantity a list of the lines there are. They are left out while no
//! network has been computed.

use super::analysis_cases::text_row;
use super::analysis_values::What;
use super::study_feeds::{FREE_AT, ROOM, TIME, WHEN, WHENS};
use crate::analysis::{
    courses_of_load, courses_of_table, runs_along, Analysis, CourseForm, CourseQuantity, Input,
    ItemId, Load, Moment, Study, StudyKind, COURSE,
};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::command::{Field, FieldValue, ListRow};
use crate::i18n::{tr, Lang};

const FULL: &str = "f_ana_course_full";

fn row_of(q: CourseQuantity) -> &'static str {
    match q {
        CourseQuantity::Temperature => "f_ana_course_temperature",
        CourseQuantity::Pressure => "f_ana_course_pressure",
        CourseQuantity::Speed => "f_ana_course_speed",
        CourseQuantity::Flow => "f_ana_course_flow",
    }
}

/// The rows of a load whose values the course of `q` takes the place of.
fn replaces(q: CourseQuantity, key: &str) -> bool {
    let keys: &[&str] = match q {
        CourseQuantity::Temperature => &[
            "f_ana_degrees",
            "f_ana_around",
            "f_ana_warmer",
            "f_ana_turn_around",
            "f_ana_cooled_gas",
        ],
        CourseQuantity::Pressure => &["f_ana_pressure", "f_ana_wall_pressure"],
        CourseQuantity::Speed => &["f_ana_speed", "f_ana_turn_speed", "f_ana_gap_speed"],
        CourseQuantity::Flow => &["f_ana_turn_flow"],
    };
    keys.contains(&key)
}

/// A line of a study, and how a list calls it.
#[derive(Clone)]
struct Offered {
    from: ItemId,
    chart: String,
    line: String,
    said: String,
}

impl Offered {
    fn is(&self, i: &Input) -> bool {
        let same = |c: &crate::analysis::CourseFrom| c.chart == self.chart && c.line == self.line;
        self.from == i.from && i.course.as_ref().is_some_and(same)
    }

    fn input(&self) -> Input {
        Input::course(self.from, &self.chart, &self.line, None)
    }
}

/// The lines of `quantities` that study `to` can take, and the one it has.
fn offered(
    a: &Analysis,
    to: Option<ItemId>,
    quantities: &[CourseQuantity],
    chosen: Option<&Input>,
) -> Vec<Offered> {
    let circle = |s: &Study| to.is_some_and(|to| a.depends(s, to));
    let named = |s: &Study, chart: &str, line: String| Offered {
        from: s.id,
        chart: chart.to_owned(),
        said: format!("{}: {line}", s.name),
        line,
    };
    let mut out = Vec::new();
    for s in a.studies.iter().filter(|s| !circle(s)) {
        let Some(found) = &s.solution else { continue };
        for q in quantities {
            let lines = q.lines(&found.values).into_iter();
            out.extend(lines.map(|l| named(s, l.chart, l.line)));
        }
    }
    // One of a study that has to be computed again.
    let gone = chosen.filter(|i| !out.iter().any(|o| o.is(i)));
    let gone = gone.and_then(|i| Some((a.study(i.from)?, i.course.as_ref()?)));
    out.extend(gone.map(|(s, c)| named(s, &c.chart, c.line.clone())));
    out
}

fn list_field(key: &'static str, all: &[Offered], chosen: Option<&Input>) -> Field {
    let at = chosen.and_then(|i| all.iter().position(|o| o.is(i)));
    Field {
        key,
        value: FieldValue::List {
            rows: all.len() + 1,
            selected: Some(at.map_or(0, |i| i + 1)),
        },
    }
}

fn names(all: &[Offered], lang: Lang) -> Vec<ListRow> {
    let first = tr(lang, "ana_given_typed").to_owned();
    let names = all.iter().map(|o| o.said.clone());
    std::iter::once(first).chain(names).map(text_row).collect()
}

/// One quantity a load can take.
struct Taken {
    quantity: CourseQuantity,
    all: Vec<Offered>,
    input: Option<Input>,
}

/// What a load takes from networks.
#[derive(Default)]
pub(super) struct LoadCourses {
    taken: Vec<Taken>,
    /// As the load has them, until its study is known.
    kept: Vec<Input>,
    /// Does the load follow the whole course, not one moment of it?
    runs: bool,
    warmer: bool,
}

impl LoadCourses {
    pub(super) fn load(&mut self, study: &Study, id: ItemId) {
        self.kept = study.courses_to(id).cloned().collect();
    }

    /// Takes over what `made` can take in `study` now.
    pub(super) fn follow(&mut self, a: &Analysis, study: Option<&Study>, made: What) {
        self.kept
            .extend(self.taken.drain(..).filter_map(|t| t.input));
        let (Some(study), What::Load(l)) = (study, made) else {
            return;
        };
        let about = study.kind.about();
        if !about.feeds.iter().any(|f| f.what == COURSE) {
            return;
        }
        self.runs = runs_along(study.kind, &l);
        self.warmer = matches!(l, Load::Temperature(_));
        for quantity in courses_of_load(&l) {
            let is = |i: &Input| i.course_quantity() == Some(*quantity);
            let at = self.kept.iter().position(is);
            let input = at.map(|i| self.kept.remove(i));
            let all = offered(a, Some(study.id), &[*quantity], input.as_ref());
            // A study that is gone gives nothing.
            let input = input.filter(|i| all.iter().any(|o| o.is(i)));
            self.taken.push(Taken {
                quantity: *quantity,
                all,
                input,
            });
        }
    }

    /// For [`Study::give_courses`].
    pub(super) fn inputs(&self) -> Vec<Input> {
        self.taken.iter().filter_map(|t| t.input.clone()).collect()
    }

    pub(super) fn is_some(&self) -> bool {
        self.taken.iter().any(|t| t.input.is_some())
    }

    /// Does row `key` not count, because a course gives its value?
    pub(super) fn hides(&self, key: &str) -> bool {
        let mut given = self.taken.iter().filter(|t| t.input.is_some());
        given.any(|t| replaces(t.quantity, key))
    }

    pub(super) fn push_rows(&self, out: &mut Vec<Field>) {
        for t in self.taken.iter().filter(|t| !t.all.is_empty()) {
            out.push(list_field(row_of(t.quantity), &t.all, t.input.as_ref()));
        }
        let Some(input) = self.taken.iter().find_map(|t| t.input.as_ref()) else {
            return;
        };
        let mut row = |key, value| out.push(Field { key, value });
        if !self.runs {
            let selected = usize::from(input.moment != Moment::Last);
            let options = WHENS;
            row(WHEN, FieldValue::Choice { options, selected });
            if let Moment::At(time) = input.moment {
                row(TIME, FieldValue::Number(time));
            }
        }
        if self.warmer {
            let celsius = input.free_at.unwrap_or(ROOM);
            row(FREE_AT, FieldValue::Number(celsius + ZERO_CELSIUS));
        }
    }

    /// The rows of list `key`; `None`: it is none of these.
    pub(super) fn list(&self, key: &str, lang: Lang) -> Option<Vec<ListRow>> {
        let t = self.taken.iter().find(|t| row_of(t.quantity) == key)?;
        Some(names(&t.all, lang))
    }

    /// False when `key` is none of its lists.
    pub(super) fn select(&mut self, key: &str, row: Option<usize>) -> bool {
        let moment = self.inputs().first().map(|i| i.moment);
        let mut all = self.taken.iter_mut();
        let Some(t) = all.find(|t| row_of(t.quantity) == key) else {
            return false;
        };
        let chosen = row.and_then(|r| r.checked_sub(1));
        let chosen = chosen.and_then(|r| t.all.get(r)).map(Offered::input);
        t.input = chosen.map(|i| Input {
            moment: moment.unwrap_or_default(),
            free_at: t.input.as_ref().and_then(|old| old.free_at),
            ..i
        });
        true
    }

    /// False when `key` is no row of it. The moment is one for all of them.
    pub(super) fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        let number = match value {
            FieldValue::Number(v) if v.is_finite() => Some(*v),
            _ => None,
        };
        let inputs = self.taken.iter_mut().filter_map(|t| t.input.as_mut());
        match (key, number, value) {
            (WHEN, _, FieldValue::Choice { selected, .. }) => inputs.for_each(|i| {
                i.moment = match selected {
                    0 => Moment::Last,
                    _ => Moment::At(0.0),
                }
            }),
            (TIME, Some(v), _) if v >= 0.0 => inputs.for_each(|i| i.moment = Moment::At(v)),
            (FREE_AT, Some(v), _) => inputs.for_each(|i| {
                let celsius = v - ZERO_CELSIUS;
                i.free_at = (celsius != ROOM).then_some(celsius);
            }),
            _ => {}
        }
        [WHEN, TIME, FREE_AT].contains(&key)
    }
}

/// What the tables over time of a described kind take from networks.
#[derive(Default)]
pub(super) struct TableCourses(Vec<(&'static CourseForm, Vec<Offered>, Option<Input>)>);

impl TableCourses {
    pub(super) fn of(a: &Analysis, kind: StudyKind, own: Option<&Study>) -> TableCourses {
        let of = |c: &'static CourseForm| {
            let input = own.and_then(|s| s.course_into(c.setting)).cloned();
            let to = own.map(|s| s.id);
            let all = offered(a, to, courses_of_table(c), input.as_ref());
            (c, all, input)
        };
        TableCourses(CourseForm::all_of(kind).map(of).collect())
    }

    /// Those `kind` asks for with its settings as they are.
    pub(super) fn inputs(&self, kind: StudyKind) -> Vec<Input> {
        let asked = |c: &CourseForm| kind.courses().any(|own| own.setting == c.setting);
        let own = self.0.iter().filter(|t| asked(t.0));
        own.filter_map(|t| t.2.clone()).collect()
    }

    /// Does the table of `c` come from a network?
    pub(super) fn gives(&self, c: &CourseForm) -> bool {
        let mut all = self.0.iter();
        all.any(|t| t.0.setting == c.setting && t.2.is_some())
    }

    /// The rows above the table of `c`.
    pub(super) fn push_rows(&self, c: &CourseForm, out: &mut Vec<Field>) {
        let mut all = self.0.iter();
        let Some((c, all, input)) = all.find(|t| t.0.setting == c.setting && !t.1.is_empty())
        else {
            return;
        };
        out.push(list_field(c.from, all, input.as_ref()));
        if let Some(input) = input.as_ref().filter(|_| c.is_times()) {
            out.push(Field {
                key: FULL,
                value: FieldValue::Number(input.factor),
            });
        }
    }

    pub(super) fn list(&self, key: &str, lang: Lang) -> Option<Vec<ListRow>> {
        let t = self.0.iter().find(|t| t.0.from == key)?;
        Some(names(&t.1, lang))
    }

    pub(super) fn select(&mut self, key: &str, row: Option<usize>) -> bool {
        let Some((c, all, input)) = self.0.iter_mut().find(|t| t.0.from == key) else {
            return false;
        };
        let chosen = row.and_then(|r| r.checked_sub(1)).and_then(|r| all.get(r));
        let full = input.as_ref().map_or(1.0, |i| i.factor);
        *input = chosen.map(|o| {
            let mut own = o.input();
            own.factor = full;
            if let Some(from) = &mut own.course {
                from.into = Some(c.setting.to_owned());
            }
            own
        });
        true
    }

    pub(super) fn set(&mut self, key: &str, value: &FieldValue) {
        if let (FULL, FieldValue::Number(v)) = (key, value) {
            let loads = self.0.iter_mut().filter(|t| t.0.is_times());
            let inputs = loads.filter_map(|t| t.2.as_mut());
            if v.is_finite() && *v > 0.0 {
                inputs.for_each(|i| i.factor = *v);
            }
        }
    }
}
