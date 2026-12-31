// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands in a Fatigue study: its load events and the faces its verdict
//! goes by (docs/design/study-kinds.md, "Fatigue").

use super::rows::RowsForm;
use super::{always, Line, LoadForm, Setting, Symbol, Takes};
use crate::analysis::kinds::{Repeats, StudyKind};
use crate::analysis::{FacesNeeded, Load};
use crate::units::Quantity as Q;

const EVENT: &str = "load_event";

/// The cases an event can be made of: the first, the second, the third and
/// the fourth of the study.
pub const EVENT_CASES: usize = 4;

/// Something that comes so many times in one repeat: states of the part one
/// after the other, each as many times each case.
pub static LOAD_EVENT: LoadForm = LoadForm {
    id: EVENT,
    base: "Load Event",
    command: "ana_load_event",
    faces: FacesNeeded::None,
    settings: &[Setting {
        id: "times",
        key: "f_ana_event_times",
        takes: Takes::Number {
            quantity: Q::Real,
            usual: 1.0,
            least: 1e-6,
            most: 1e12,
        },
        when: always,
    }],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_events",
};

/// The faces the verdict goes by, or those it leaves out.
pub static JUDGED_FACES: LoadForm = LoadForm {
    id: "judged_faces",
    base: "Judged Faces",
    command: "ana_judged_faces",
    faces: FacesNeeded::Some,
    settings: &[
        Setting {
            id: "how",
            key: "f_ana_judged_how",
            takes: Takes::Choice {
                ids: &["only", "without"],
                keys: &["ana_judged_only", "ana_judged_without"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "around",
            key: "f_ana_judged_around",
            takes: Takes::Number {
                quantity: Q::Length,
                usual: 0.0,
                least: 0.0,
                most: 1e4,
            },
            when: always,
        },
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_fatigue",
};

/// One line for each case that takes part, over the states.
fn drawn(rows: &[Vec<f64>]) -> Vec<Line> {
    const NAMES: [&str; EVENT_CASES] = ["First case", "Second case", "Third case", "Fourth case"];
    let used = |c: &usize| rows.iter().any(|r| r[*c] != 0.0);
    (0..EVENT_CASES)
        .filter(used)
        .map(|c| {
            let points = rows.iter().enumerate().map(|(i, r)| [(i + 1) as f64, r[c]]);
            (NAMES[c].to_owned(), points.collect())
        })
        .collect()
}

pub(super) static ROWS: &[RowsForm] = &[RowsForm {
    of: EVENT,
    key: "f_ana_event_rows",
    columns: EVENT_CASES,
    when: always,
    holds: |_| true,
    rising: false,
    least: 2,
    axes: ["ana_axis_event_state", "ana_axis_times"],
    lines: drawn,
}];

impl StudyKind {
    /// Do its loads come as Load Events?
    pub fn takes_events(self) -> bool {
        matches!(self, StudyKind::Fatigue(r) if r.comes == Repeats::Events)
    }
}

/// Can `load`, when it is one of this file, stand in a study of `kind`?
pub(super) fn taken_by(kind: StudyKind, load: &Load) -> Option<bool> {
    if load.is_form(EVENT) {
        return Some(kind.takes_events());
    }
    let judges = matches!(kind, StudyKind::Fatigue(_));
    load.is_form(JUDGED_FACES.id).then_some(judges)
}

#[cfg(test)]
mod tests {
    use super::super::Filled;
    use super::*;
    use crate::analysis::Repeating;

    #[test]
    fn an_event_stands_only_where_events_are_asked_for() {
        let usual = StudyKind::Fatigue(Repeating::USUAL);
        let events = StudyKind::Fatigue(Repeating {
            comes: Repeats::Events,
            ..Repeating::USUAL
        });
        let [event, faces] = [&LOAD_EVENT, &JUDGED_FACES].map(|f| Load::Form(Filled::usual(f)));
        assert_eq!(taken_by(events, &event), Some(true));
        assert_eq!(taken_by(usual, &event), Some(false));
        assert_eq!(taken_by(usual, &faces), Some(true));
        assert_eq!(taken_by(StudyKind::Static, &faces), Some(false));
        assert_eq!(taken_by(usual, &Load::Pressure(1.0)), None);
        assert!(events.has_loads() && !usual.has_loads());
    }

    #[test]
    fn an_event_has_two_states_or_more() {
        let event = Load::Form(Filled::usual(&LOAD_EVENT));
        let [first, then] = [vec![0.0; 4], vec![1.0, -0.5, 0.0, 0.0]];
        assert!(event.takes_rows(&[first.clone(), then.clone()]));
        assert!(!event.takes_rows(&[then.clone()]));
        assert!(!event.takes_rows(&[vec![0.0; 3], vec![1.0; 3]]));
        let lines = drawn(&[first, then]);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].1, [[1.0, 0.0], [2.0, -0.5]]);
    }
}
