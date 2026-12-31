// SPDX-License-Identifier: AGPL-3.0-or-later
//! Courses of a network in the running schedule of a described load
//! (docs/patterns/study-kinds.md, "Running schedules"): each takes the place
//! of one column, the others stay as typed.

use super::course_feeds::{course_at, CourseQuantity};
use super::graph::Moment;
use super::{Item, Load, StudyKind};
use CourseQuantity::{Flow, Pressure, Speed, Temperature};

/// A column behind the time: what can give it, and the setting that has it
/// when there is no schedule (none: 1).
struct Column {
    from: Option<CourseQuantity>,
    setting: Option<&'static str>,
}

const fn given(from: CourseQuantity, setting: &'static str) -> Column {
    Column {
        from: Some(from),
        setting: Some(setting),
    }
}

const fn typed(setting: &'static str) -> Column {
    Column {
        from: None,
        setting: Some(setting),
    }
}

/// The schedule of a load.
struct Schedule {
    of: &'static str,
    /// The setting `shape` stands at `bore` or not; `None`: it has none.
    bore: Option<bool>,
    columns: &'static [Column],
    quantities: &'static [CourseQuantity],
}

/// A new one is a line here. A schedule with fewer columns than these has
/// the first of them.
static SCHEDULES: &[Schedule] = &[
    Schedule {
        of: "turning_surface",
        bore: Some(false),
        columns: &[
            given(Speed, "speed"),
            given(Temperature, "around"),
            given(Pressure, "pressure"),
        ],
        quantities: &[Speed, Temperature, Pressure],
    },
    Schedule {
        of: "turning_surface",
        bore: Some(true),
        columns: &[
            given(Flow, "flow"),
            given(Temperature, "around"),
            given(Pressure, "pressure"),
        ],
        quantities: &[Flow, Temperature, Pressure],
    },
    // The temperature is that of the hot gas.
    Schedule {
        of: "cooled_wall",
        bore: None,
        columns: &[
            typed("gas_film"),
            given(Temperature, "gas"),
            typed("coolant"),
            typed("flux"),
        ],
        quantities: &[Temperature],
    },
    Schedule {
        of: "gap_turning",
        bore: None,
        columns: &[
            given(Speed, "speed"),
            Column {
                from: None,
                setting: None,
            },
        ],
        quantities: &[Speed],
    },
];

fn schedule(l: &Load) -> Option<&'static Schedule> {
    let Load::Form(f) = l else { return None };
    let is = |s: &&Schedule| {
        s.of == f.of.id
            && (s.bore).is_none_or(|bore| bore == (f.settings.chosen("shape") == "bore"))
    };
    SCHEDULES.iter().find(is)
}

/// What the schedule of `l` can take.
pub(super) fn quantities(l: &Load) -> &'static [CourseQuantity] {
    schedule(l).map_or(&[], |s| s.quantities)
}

/// Does `l` follow a schedule in a study of `kind`, whatever the kind says of
/// its own time? The gap of a machine is looked at along its run.
pub(super) fn has_schedule(kind: StudyKind, l: &Load) -> bool {
    schedule(l).is_some() && (kind.about().over_time || l.is_form("gap_turning"))
}

/// The value just before `time`, where it differs from the one behind a jump.
fn before(points: &[[f64; 2]], time: f64) -> Option<f64> {
    let first = points.iter().find(|p| p[0] == time)?;
    course_at(points, Moment::At(time)).filter(|v| *v != first[1])?;
    Some(first[1])
}

/// Puts `points` into the schedule of `l`, at every time it or they have a
/// row; without `runs` its one state is that at `moment`. False when it
/// cannot have them.
pub(super) fn follow(
    l: &mut Item<Load>,
    quantity: CourseQuantity,
    points: &[[f64; 2]],
    moment: Moment,
    runs: bool,
) -> bool {
    let (Some(schedule), Load::Form(form)) = (schedule(&l.what), &mut l.what) else {
        return false;
    };
    let mut columns = schedule.columns.iter();
    let Some(place) = columns.position(|c| c.from == Some(quantity)) else {
        return false;
    };
    let old: Vec<Vec<f64>> = match form.settings.is_on("over_time") {
        true => l.rows.clone(),
        false => {
            let own = |c: &Column| c.setting.map_or(1.0, |id| form.settings.get(id));
            let row = std::iter::once(0.0).chain(schedule.columns.iter().map(own));
            vec![row.collect()]
        }
    };
    let Some(follows) = form.settings.with("over_time", 1.0) else {
        return false;
    };
    form.settings = follows;
    let Some(table) = l.what.rows_form() else {
        return false;
    };
    // Each column over time by itself.
    let courses: Vec<Vec<[f64; 2]>> = (1..table.columns)
        .map(|c| match c == place + 1 {
            true => points.to_vec(),
            false => (old.iter())
                .filter_map(|r| Some([r[0], *r.get(c)?]))
                .collect(),
        })
        .collect();
    let state = |time: f64, at: &dyn Fn(&[[f64; 2]]) -> Option<f64>| -> Option<Vec<f64>> {
        let own = courses.iter().map(|c| at(c));
        std::iter::once(Some(time)).chain(own).collect()
    };
    let mut rows = Vec::new();
    if runs {
        let mut times: Vec<f64> = (courses.iter().flatten()).map(|p| p[0]).collect();
        times.sort_by(f64::total_cmp);
        times.dedup();
        for t in times {
            let now = |c: &[[f64; 2]]| course_at(c, Moment::At(t));
            if courses.iter().any(|c| before(c, t).is_some()) {
                rows.push(state(t, &|c| before(c, t).or_else(|| now(c))));
            }
            rows.push(state(t, &now));
        }
    } else {
        rows.push(state(0.0, &|c| course_at(c, moment)));
    }
    let Some(rows) = rows.into_iter().collect::<Option<Vec<Vec<f64>>>>() else {
        return false;
    };
    let fits = table.takes(&rows);
    if fits {
        l.rows = rows;
    }
    fits
}

#[cfg(test)]
#[path = "course_rows_tests.rs"]
mod tests;
