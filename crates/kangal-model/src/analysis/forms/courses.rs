// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tables over time that go with a described kind: a setting that stands at
//! `table` asks for one ([`Study::courses`]). A new one is a line in
//! [`COURSES`].

use super::super::{Study, StudyKind};
use super::{
    StudyForm, BOARD, CRACK_GROWTH, CREEP_LIFE, FAST_WARMTH, MELTING, NONLINEAR_MOTION, PRINTING,
    UNBALANCE, WELD_FATIGUE,
};
use std::fmt;

/// What is chosen when a course comes from a table.
const TABLE: &str = "table";

/// The axis of a table of speeds, 1/min.
const SPEEDS: &str = "ana_axis_turns";

/// A size over time.
pub struct CourseForm {
    /// The form and its setting, whose name the course has in files.
    pub of: &'static StudyForm,
    pub setting: &'static str,
    /// The text keys of its row, its diagram and the axes.
    pub key: &'static str,
    pub chart: &'static str,
    pub axes: [&'static str; 2],
    /// The row that says where it comes from ([`super::super::COURSE`]).
    pub from: &'static str,
    /// Its sizes are above this.
    pub above: f64,
}

/// Every one there is.
pub static COURSES: &[CourseForm] = &[
    CourseForm {
        of: &CREEP_LIFE,
        setting: "loads",
        key: "f_ana_course_loads",
        chart: "f_ana_course_loads_chart",
        axes: ["ana_axis_creep_hours", "ana_axis_times"],
        from: "f_ana_course_loads_from",
        above: f64::MIN,
    },
    CourseForm {
        of: &CREEP_LIFE,
        setting: "heat",
        key: "f_ana_course_heat",
        chart: "f_ana_course_heat_chart",
        axes: ["ana_axis_creep_hours", "ana_axis_celsius"],
        from: "f_ana_course_heat_from",
        above: -273.15,
    },
    CourseForm {
        of: &WELD_FATIGUE,
        setting: "comes",
        key: "f_ana_course_weld",
        chart: "f_ana_course_weld_chart",
        axes: ["ana_axis_time", "ana_axis_times"],
        from: "f_ana_course_weld_from",
        above: f64::MIN,
    },
    CourseForm {
        of: &NONLINEAR_MOTION,
        setting: "loads",
        key: "f_ana_course_motion_loads",
        chart: "f_ana_course_motion_loads_chart",
        axes: ["ana_axis_time", "ana_axis_times"],
        from: "f_ana_course_motion_loads_from",
        above: f64::MIN,
    },
    CourseForm {
        of: &NONLINEAR_MOTION,
        setting: "supports",
        key: "f_ana_course_motion_supports",
        chart: "f_ana_course_motion_supports_chart",
        axes: ["ana_axis_time", "ana_axis_times"],
        from: "f_ana_course_motion_supports_from",
        above: f64::MIN,
    },
    CourseForm {
        of: &CRACK_GROWTH,
        setting: "loads",
        key: "f_ana_course_crack",
        chart: "f_ana_course_crack_chart",
        axes: ["ana_axis_time", "ana_axis_times"],
        from: "f_ana_course_crack_from",
        above: f64::MIN,
    },
    CourseForm {
        of: &FAST_WARMTH,
        setting: "power",
        key: "f_ana_course_power",
        chart: "f_ana_course_power_chart",
        axes: ["ana_axis_time", "ana_axis_times"],
        from: "f_ana_course_power_from",
        above: f64::MIN,
    },
    CourseForm {
        of: &PRINTING,
        setting: "oven",
        key: "f_ana_course_oven",
        chart: "f_ana_course_oven_chart",
        axes: ["ana_axis_creep_hours", "ana_axis_celsius"],
        from: "f_ana_course_oven_from",
        above: -273.15,
    },
    CourseForm {
        of: &MELTING,
        setting: "course",
        key: "f_ana_course_sinter",
        chart: "f_ana_course_sinter_chart",
        axes: ["ana_axis_creep_hours", "ana_axis_celsius"],
        from: "f_ana_course_sinter_from",
        above: -273.15,
    },
    CourseForm {
        of: &UNBALANCE,
        setting: "passes",
        key: "f_ana_course_run",
        chart: "f_ana_course_run_chart",
        axes: ["ana_axis_time", SPEEDS],
        from: "f_ana_course_run_from",
        // Standing still is a speed too.
        above: -f64::MIN_POSITIVE,
    },
    CourseForm {
        of: &BOARD,
        setting: "course",
        key: "f_ana_course_board",
        chart: "f_ana_course_board_chart",
        axes: ["ana_axis_creep_hours", "ana_axis_celsius"],
        from: "f_ana_course_board_from",
        above: -273.15,
    },
];

impl CourseForm {
    /// Two points or more by rising time; two at one time are a jump.
    pub fn takes(&self, course: &[[f64; 2]]) -> bool {
        let own =
            |p: &[f64; 2]| p.iter().all(|v| v.is_finite()) && p[0] >= 0.0 && p[1] > self.above;
        let rises = course.windows(2).all(|w| w[0][0] <= w[1][0]);
        let long = course.last().is_some_and(|p| p[0] > 0.0);
        course.len() > 1 && rises && long && course.iter().all(own)
    }
}

impl fmt::Debug for CourseForm {
    /// Its name: the rest is a constant table.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CourseForm({})", self.key)
    }
}

impl CourseForm {
    /// The ones a kind can ask for, whatever it is set to now.
    pub fn all_of(kind: StudyKind) -> impl Iterator<Item = &'static CourseForm> {
        let form = kind.form().map(|f| f.of.id);
        COURSES.iter().filter(move |c| form == Some(c.of.id))
    }

    /// Are its sizes temperatures, °C?
    pub fn is_warmth(&self) -> bool {
        self.axes[1] == "ana_axis_celsius"
    }

    /// Are its sizes speeds, 1/min?
    pub fn is_speed(&self) -> bool {
        self.axes[1] == SPEEDS
    }

    /// Are its sizes how many times the loads act?
    pub fn is_times(&self) -> bool {
        !self.is_warmth() && !self.is_speed()
    }
}

impl StudyKind {
    /// The tables it asks for with its settings as they are.
    pub fn courses(self) -> impl Iterator<Item = &'static CourseForm> {
        let form = self.form();
        COURSES.iter().filter(move |c| {
            form.is_some_and(|f| f.of.id == c.of.id && f.settings.chosen(c.setting) == TABLE)
        })
    }
}

impl Study {
    /// Lets the size of setting `of` follow `course`; false when it cannot.
    pub fn follow(&mut self, of: &CourseForm, course: &[[f64; 2]]) -> bool {
        let StudyKind::Form(form) = self.kind else {
            return false;
        };
        let own = of.of.settings.iter().find(|s| s.id == of.setting);
        let table = own.and_then(|s| match s.takes {
            super::Takes::Choice { ids, .. } => ids.iter().position(|id| *id == TABLE),
            _ => None,
        });
        let next = table.and_then(|i| form.with(of.setting, i as f64));
        let (Some(next), true) = (next, form.of.id == of.of.id && of.takes(course)) else {
            return false;
        };
        self.kind = StudyKind::Form(next);
        self.courses.insert(of.setting.to_owned(), course.to_vec());
        true
    }

    /// Lets the study take its course as `what` from another one, where a
    /// setting has to say so.
    pub fn heed(&mut self, what: &str) {
        if what != super::creep_life::COURSE_OF_HEAT {
            return;
        }
        if let StudyKind::Form(form) = self.kind {
            let own = super::creep_life::HEAT_FROM.iter();
            let study = own.enumerate().find(|(_, id)| **id == "study");
            let next = study.and_then(|(i, _)| form.with("heat", i as f64));
            self.kind = next.map_or(self.kind, StudyKind::Form);
        }
    }

    /// The table of setting `id`; empty: it has none.
    pub fn course(&self, id: &str) -> &[[f64; 2]] {
        self.courses.get(id).map_or(&[], Vec::as_slice)
    }

    /// Is it without a table it asks for?
    pub(in crate::analysis) fn lacks_course(&self) -> bool {
        self.kind
            .courses()
            .any(|c| self.course(c.setting).is_empty() && self.course_into(c.setting).is_none())
    }

    /// Can each of its tables be read, and does it ask for no other?
    pub(in crate::analysis) fn courses_are_usable(&self) -> bool {
        self.courses.iter().all(|(id, course)| {
            let mut asked = self.kind.courses();
            asked.any(|c| c.setting == id && c.takes(course))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::Filled;
    use super::*;
    use crate::analysis::Analysis;

    #[test]
    fn a_table_goes_with_the_setting_that_asks_for_it() {
        let usual = Filled::usual(&CREEP_LIFE);
        assert_eq!(StudyKind::Form(usual).courses().count(), 0);
        let kind = StudyKind::Form(usual.with("loads", 1.0).unwrap());
        let mut a = Analysis::with_static_case();
        let mesh = a.studies[0].mesh;
        let id = a.add_study(kind, mesh, None);
        let study = a.study_mut(id).unwrap();
        assert!(study.lacks_curve());
        let course = vec![[0.0, 0.0], [1.0, 1.0], [8.0, 1.0]];
        study.courses.insert("loads".into(), course.clone());
        assert!(!study.lacks_curve() && study.courses_are_usable());
        study.courses.insert("heat".into(), course);
        assert!(!study.courses_are_usable());
    }

    #[test]
    fn a_study_follows_a_table_it_did_not_ask_for() {
        let kind = StudyKind::Form(Filled::usual(&CREEP_LIFE));
        assert_eq!(CourseForm::all_of(kind).count(), 2);
        assert_eq!(CourseForm::all_of(StudyKind::Static).count(), 0);
        let mut a = Analysis::with_static_case();
        let mesh = a.studies[0].mesh;
        let id = a.add_study(kind, mesh, None);
        let study = a.study_mut(id).unwrap();
        assert!(!study.follow(&COURSES[0], &[[0.0, 1.0]]), "too short");
        assert!(study.follow(&COURSES[0], &[[0.0, 1.0], [9.0, 0.5]]));
        assert!(study.courses_are_usable() && study.kind.courses().count() == 1);
        assert!(!a.studies[0].follow(&COURSES[0], &[[0.0, 1.0], [9.0, 0.5]]));
    }

    #[test]
    fn a_table_runs_forward_and_stays_above_nothing() {
        let [loads, heat] = [&COURSES[0], &COURSES[1]];
        assert!(loads.takes(&[[0.0, 1.0], [5.0, 1.0], [5.0, -0.5], [9.0, 0.0]]));
        assert!(!loads.takes(&[[0.0, 1.0]]) && !loads.takes(&[[0.0, 1.0], [0.0, 2.0]]));
        assert!(!loads.takes(&[[1.0, 1.0], [0.5, 1.0]]));
        assert!(heat.takes(&[[0.0, 20.0], [2.0, 600.0]]));
        assert!(!heat.takes(&[[0.0, -300.0], [2.0, 600.0]]));
    }

    #[test]
    fn every_table_belongs_to_a_setting_that_can_ask_for_it() {
        for c in COURSES {
            let own = c.of.settings.iter().find(|s| s.id == c.setting).unwrap();
            let ids = match own.takes {
                super::super::Takes::Choice { ids, .. } => ids,
                other => panic!("{other:?}"),
            };
            assert!(ids.contains(&TABLE), "{}", c.setting);
        }
    }
}
