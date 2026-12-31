// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a Flow Network found over time goes into the loads of other studies
//! (docs/design/network.md, "Into other studies"): the speed of a shaft, the
//! pressure and the temperature of a point, the temperature of a metal part.
//! Each goes to one load, or to a table a described kind asks for. A load can
//! take several, one of each quantity.

use super::course_rows;
use super::forms::{CourseForm, FormCell, FormValues, NETWORK};
use super::graph::{Feed, FeedChoice, Moment};
use super::{Input, Item, ItemId, Load, Study, StudyKind, Values};
use serde::{Deserialize, Serialize};

/// A line of a chart over time.
pub const COURSE: &str = "course";

/// 0 °C, K.
const ZERO: f64 = 273.15;
/// °C at which a part is free of stress when nothing else is said.
const ROOM: f64 = 20.0;
const HOUR: f64 = 3600.0;

/// For every kind with loads that can follow one.
pub(super) const COURSE_FEED: Feed = Feed {
    what: COURSE,
    name: "ana_feed_course",
    row: "f_ana_feed_course",
    needed: None,
    from: |s| s.kind.form().is_some_and(|f| f.of.id == NETWORK.id),
    same_mesh: false,
    adds_up: true,
    choice: FeedChoice::Moment,
};

/// Which line it is, and where it goes besides [`Input::to`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CourseFrom {
    /// The chart of the other study and the name of the line in it.
    pub chart: String,
    pub line: String,
    /// The setting of this study whose table it gives; absent: it goes to a
    /// load.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub into: Option<String>,
}

/// What a line measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CourseQuantity {
    /// K.
    Temperature,
    /// MPa against vacuum.
    Pressure,
    /// 1/min.
    Speed,
    /// kg/s.
    Flow,
}

/// A line that can be taken.
#[derive(Clone, Debug, PartialEq)]
pub struct CourseLine {
    pub chart: &'static str,
    pub line: String,
}

impl CourseQuantity {
    pub const ALL: [CourseQuantity; 4] = [
        CourseQuantity::Temperature,
        CourseQuantity::Pressure,
        CourseQuantity::Speed,
        CourseQuantity::Flow,
    ];

    /// Where its lines are: the chart, and for a settled state the table and
    /// its column.
    fn places(self) -> &'static [(&'static str, &'static str, usize)] {
        match self {
            CourseQuantity::Temperature => &[("temperature", "points", 2), ("metal", "metal", 1)],
            CourseQuantity::Pressure => &[("pressure", "points", 1)],
            CourseQuantity::Speed => &[("speed", "shafts", 1)],
            CourseQuantity::Flow => &[("flow", "flows", 1)],
        }
    }

    pub fn of_chart(chart: &str) -> Option<CourseQuantity> {
        let mut all = CourseQuantity::ALL.into_iter();
        all.find(|q| q.places().iter().any(|p| p.0 == chart))
    }

    /// The lines of it study values `v` have.
    pub fn lines(self, v: &Values) -> Vec<CourseLine> {
        let Values::Form(v) = v else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (chart, table, _) in self.places() {
            let names: Vec<String> = match v.charts.get(*chart) {
                Some(lines) => lines.iter().map(|l| l.0.clone()).collect(),
                None => named_rows(v, table).map(|r| r.0.to_owned()).collect(),
            };
            let names = names.into_iter();
            out.extend(names.map(|line| CourseLine {
                chart: *chart,
                line,
            }));
        }
        out
    }
}

/// The rows of a table that begin with a name.
fn named_rows<'a>(
    v: &'a FormValues,
    table: &str,
) -> impl Iterator<Item = (&'a str, &'a [FormCell])> {
    let rows = v.tables.get(table).into_iter().flatten();
    rows.filter_map(|r| match r.first() {
        Some(FormCell::Text(name)) => Some((name.as_str(), r.as_slice())),
        _ => None,
    })
}

/// The points of `course` in what a study found: s and the units of
/// [`CourseQuantity`]. One point: a settled state. `None`: it is not there.
pub fn course_points(v: &Values, course: &CourseFrom) -> Option<Vec<[f64; 2]>> {
    let Values::Form(v) = v else { return None };
    let quantity = CourseQuantity::of_chart(&course.chart)?;
    let mut places = quantity.places().iter();
    let (chart, table, column) = places.find(|p| p.0 == course.chart)?;
    let points = match v.charts.get(*chart) {
        Some(lines) => lines.iter().find(|l| l.0 == course.line)?.1.clone(),
        None => {
            let row = named_rows(v, table).find(|r| r.0 == course.line)?.1;
            match row.get(*column)? {
                FormCell::Number(n) => vec![[0.0, *n]],
                FormCell::Text(_) => return None,
            }
        }
    };
    (!points.is_empty()).then_some(points)
}

/// The pressure around the network of study `from`, MPa: a wall feels only
/// what is over it.
pub fn around(from: &Study) -> f64 {
    let form = from.kind.form().filter(|f| f.of.id == NETWORK.id);
    form.map_or(0.0, |f| f.settings.get("around"))
}

/// Does load `l` follow a course from end to end in a study of `kind`? Else
/// it has its value at one moment.
pub fn runs_along(kind: StudyKind, l: &Load) -> bool {
    (kind.about().over_time && l.changes_over_time()) || course_rows::has_schedule(kind, l)
}

/// The value of `points` at `moment`: straight between them, the first
/// before and the last behind them; at a jump that behind it.
pub fn course_at(points: &[[f64; 2]], moment: Moment) -> Option<f64> {
    let last = points.last()?;
    let Moment::At(t) = moment else {
        return Some(last[1]);
    };
    let next = points.iter().position(|p| p[0] > t);
    Some(match next {
        None => last[1],
        Some(0) => points[0][1],
        Some(i) => {
            let ([t0, a], [t1, b]) = (points[i - 1], points[i]);
            a + (b - a) * (t - t0) / (t1 - t0)
        }
    })
}

/// What load `l` can take from a network. One that follows a table of its
/// film keeps its temperature.
pub fn courses_of_load(l: &Load) -> &'static [CourseQuantity] {
    match l {
        Load::FixedTemperature(_)
        | Load::Convection {
            film_over_time: false,
            ..
        }
        | Load::StillAir { .. }
        | Load::Radiation { .. }
        | Load::Temperature(_) => &[CourseQuantity::Temperature],
        Load::Pressure(_) => &[CourseQuantity::Pressure],
        Load::Rotation { .. } => &[CourseQuantity::Speed],
        l => course_rows::quantities(l),
    }
}

/// What the table `of` a described kind can take: temperatures for heat,
/// speeds for a speed, speeds and pressures for how much of the loads acts.
pub fn courses_of_table(of: &CourseForm) -> &'static [CourseQuantity] {
    if of.is_warmth() {
        &[CourseQuantity::Temperature]
    } else if of.is_speed() {
        &[CourseQuantity::Speed]
    } else {
        &[CourseQuantity::Speed, CourseQuantity::Pressure]
    }
}

/// `v` as load `l` keeps it.
fn kept(l: &Load, v: f64, free_at: Option<f64>) -> f64 {
    match l {
        Load::Temperature(_) => v - ZERO - free_at.unwrap_or(ROOM),
        Load::Pressure(_) | Load::Rotation { .. } => v,
        _ => v - ZERO,
    }
}

fn set(l: &mut Load, v: f64) {
    match l {
        Load::Temperature(own) | Load::Pressure(own) => *own = v,
        Load::Rotation { speed, .. } => *speed = v,
        l => *l = l.with_value(v),
    }
}

/// `points` as the table `of`: in its unit of time, as °C, as a speed, or as how many
/// times the loads act that are whole at `full`. The stresses of turning go
/// with the square of the speed.
fn as_table(
    of: &CourseForm,
    quantity: CourseQuantity,
    points: &[[f64; 2]],
    full: f64,
) -> Vec<[f64; 2]> {
    let unit = match of.axes[0] {
        "ana_axis_creep_hours" => HOUR,
        _ => 1.0,
    };
    let own = |v: f64| match quantity {
        CourseQuantity::Temperature => v - ZERO,
        CourseQuantity::Speed if of.is_speed() => v,
        CourseQuantity::Speed => (v / full).powi(2),
        _ => v / full,
    };
    points.iter().map(|p| [p[0] / unit, own(p[1])]).collect()
}

impl Input {
    /// Line `line` of `chart` of study `from`, for load `to`.
    pub fn course(from: ItemId, chart: &str, line: &str, to: Option<ItemId>) -> Input {
        let course = CourseFrom {
            chart: chart.to_owned(),
            line: line.to_owned(),
            into: None,
        };
        Input {
            to,
            course: Some(course),
            ..Input::new(from, COURSE)
        }
    }

    pub fn course_quantity(&self) -> Option<CourseQuantity> {
        CourseQuantity::of_chart(&self.course.as_ref()?.chart)
    }

    fn table_given(&self) -> Option<&str> {
        self.course.as_ref()?.into.as_deref()
    }
}

impl Study {
    /// The courses load `id` takes.
    pub fn courses_to(&self, id: ItemId) -> impl Iterator<Item = &Input> {
        let own = move |i: &&Input| i.to == Some(id) && i.course.is_some();
        self.inputs.iter().filter(own)
    }

    /// The course the table of `setting` comes from.
    pub fn course_into(&self, setting: &str) -> Option<&Input> {
        let mut all = self.inputs.iter();
        all.find(|i| i.table_given() == Some(setting))
    }

    /// Load `id` takes `courses` from now on, and no others.
    pub fn give_courses(&mut self, id: ItemId, courses: impl IntoIterator<Item = Input>) {
        self.inputs
            .retain(|i| i.to != Some(id) || i.course.is_none());
        let own = courses.into_iter().map(|i| Input { to: Some(id), ..i });
        self.inputs.extend(own);
    }

    /// Does `input` go to a load or a table that takes such a course, and no
    /// other one of its sort goes there?
    pub(super) fn takes_course(&self, input: &Input) -> bool {
        let Some(quantity) = input.course_quantity() else {
            return false;
        };
        let place = |i: &Input| (i.to, i.table_given().map(str::to_owned));
        let alike = |i: &&Input| {
            place(i) == place(input)
                && (i.to.is_none() || i.course_quantity() == Some(quantity))
                && i.course.is_some()
        };
        let takes = match (input.to, input.table_given()) {
            (Some(id), None) => {
                let load = self.loads.iter().find(|l| l.id == id);
                load.is_some_and(|l| courses_of_load(&l.what).contains(&quantity))
            }
            (None, Some(setting)) => {
                let asked = self.kind.courses().find(|c| c.setting == setting);
                asked.is_some_and(|c| courses_of_table(c).contains(&quantity)) && input.factor > 0.0
            }
            _ => false,
        };
        takes && self.inputs.iter().filter(alike).count() == 1
    }

    /// Puts what `input` brings where it goes; `around`: the pressure around
    /// the network, MPa. A load of a study that runs through time follows it,
    /// another one has its value at the moment chosen.
    pub fn follow_course(
        &mut self,
        input: &Input,
        points: &[[f64; 2]],
        around: f64,
    ) -> Result<(), String> {
        let name = self.name.clone();
        let gone = || format!("{name}: a course has no place there");
        let quantity = input.course_quantity().ok_or_else(gone)?;
        if let Some(setting) = input.table_given() {
            let of = self.kind.courses().find(|c| c.setting == setting);
            let of = of.ok_or_else(gone)?;
            let table = as_table(of, quantity, &over(points, quantity, around), input.factor);
            if !of.takes(&table) {
                return Err(format!(
                    "{name}: the course of {} makes no table over time: let the network run through time",
                    input.course.as_ref().map_or("", |c| c.line.as_str())
                ));
            }
            self.courses.insert(setting.to_owned(), table);
            return Ok(());
        }
        let kind = self.kind;
        let Some(l) = self.loads.iter_mut().find(|l| Some(l.id) == input.to) else {
            return Err(gone());
        };
        let runs = runs_along(kind, &l.what);
        if !matches!(l.what, Load::Form(_)) {
            follow(l, input, &over(points, quantity, around), runs);
            return Ok(());
        }
        // A fluid beside a wall is as dense as its whole pressure makes it.
        match course_rows::follow(l, quantity, points, input.moment, runs) {
            true => Ok(()),
            false => Err(format!(
                "{name}: {} cannot follow {}, which reaches values it cannot have",
                l.name,
                input.course.as_ref().map_or("", |c| c.line.as_str())
            )),
        }
    }
}

/// Pressures over `around`; what is no pressure stays.
fn over(points: &[[f64; 2]], quantity: CourseQuantity, around: f64) -> Vec<[f64; 2]> {
    let less = match quantity {
        CourseQuantity::Pressure => around,
        _ => 0.0,
    };
    points.iter().map(|p| [p[0], p[1] - less]).collect()
}

fn follow(l: &mut Item<Load>, input: &Input, points: &[[f64; 2]], runs: bool) {
    let own = |v: f64| kept(&l.what, v, input.free_at);
    if runs && points.len() > 1 {
        l.over_time = points.iter().map(|p| [p[0], own(p[1])]).collect();
        return;
    }
    if let Some(v) = course_at(points, input.moment).map(own) {
        set(&mut l.what, v);
        l.over_time.clear();
    }
}

#[cfg(test)]
#[path = "course_feeds_tests.rs"]
mod tests;
