// SPDX-License-Identifier: AGPL-3.0-or-later
//! A force, pressure or torque on a mechanism whose size is typed as a table
//! over the time, the place or the speed of a joint
//! (docs/design/motion.md, "Forces by table").

use super::{always, number, LoadForm, Setting, Symbol, Takes, Q};
use crate::analysis::forms::rows::RowsForm;
use crate::analysis::forms::{Line, Settings};
use crate::analysis::FacesNeeded;

const ID: &str = "mechanism_table_force";

fn on_faces(s: &Settings) -> bool {
    s.chosen("acts") == "force"
}

/// Does it have to know a joint?
fn of_joint(s: &Settings) -> bool {
    s.chosen("acts") == "joint" || s.chosen("over") != "time"
}

pub static TABLE_FORCE: LoadForm = LoadForm {
    id: ID,
    base: "Force by Table",
    command: "ana_mechanism_force",
    // In a joint it stands on none.
    faces: FacesNeeded::Bodies,
    settings: &[
        Setting {
            id: "acts",
            key: "f_ana_mec_table_acts",
            takes: Takes::Choice {
                ids: &["force", "pressure", "joint"],
                keys: &[
                    "ana_mec_table_force",
                    "ana_mec_table_pressure",
                    "ana_mec_table_joint",
                ],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "toward",
            key: "f_ana_mec_table_toward",
            takes: Takes::Choice {
                ids: &["in", "x", "y", "z", "-x", "-y", "-z"],
                keys: &[
                    "ana_mec_into_faces",
                    "ana_toward_x",
                    "ana_toward_y",
                    "ana_toward_z",
                    "ana_mec_down_x",
                    "ana_mec_down_y",
                    "ana_mec_down_z",
                ],
                usual: 0,
            },
            when: on_faces,
        },
        Setting {
            id: "over",
            key: "f_ana_mec_table_over",
            takes: Takes::Choice {
                ids: &["time", "place", "speed"],
                keys: &[
                    "ana_mec_over_time",
                    "ana_mec_over_place",
                    "ana_mec_over_speed",
                ],
                usual: 0,
            },
            when: always,
        },
        Setting {
            id: "joint",
            key: "f_ana_mec_table_of_joint",
            takes: Takes::Count {
                usual: 1,
                least: 1,
                most: 999,
            },
            when: of_joint,
        },
        Setting {
            id: "repeats",
            key: "f_ana_mec_table_repeats",
            takes: Takes::Switch(false),
            when: |s| s.chosen("over") != "speed",
        },
        number("times", "f_ana_mec_table_times", Q::Real, [1.0, -1e9, 1e9]),
    ],
    idle_without: &["times"],
    symbol: Symbol::Into,
    no_study: "err_ana_no_mechanism_case",
};

fn drawn(rows: &[Vec<f64>]) -> Vec<Line> {
    vec![(String::new(), rows.iter().map(|r| [r[0], r[1]]).collect())]
}

/// Where: s, degrees or mm, 1/min or mm/s. How much: N, MPa, or N·m in a
/// joint that turns.
pub static ROWS: &[RowsForm] = &[RowsForm {
    of: ID,
    key: "f_ana_mec_table_rows",
    columns: 2,
    when: always,
    holds: |_| true,
    rising: true,
    least: 1,
    axes: ["ana_mec_axis_table_at", "ana_mec_axis_table_size"],
    lines: drawn,
}];

#[cfg(test)]
mod tests {
    use super::super::MECHANISM;
    use super::*;
    use crate::analysis::forms::Filled;
    use crate::analysis::{Load, StudyKind};

    #[test]
    fn it_asks_for_a_joint_only_where_one_counts() {
        let usual = Filled::usual(&TABLE_FORCE);
        let asks = |f: &Filled<LoadForm>, id: &str| f.settings.asked().any(|(s, _)| s.id == id);
        assert!(asks(&usual, "toward") && !asks(&usual, "joint"));
        let turned = usual.with("over", 1.0).unwrap();
        assert!(asks(&turned, "joint") && asks(&turned, "repeats"));
        let driven = usual.with("acts", 2.0).unwrap();
        assert!(asks(&driven, "joint") && !asks(&driven, "toward"));
    }

    #[test]
    fn its_table_only_goes_forward() {
        let load = Load::Form(Filled::usual(&TABLE_FORCE));
        assert!(load.takes_rows(&[vec![-30.0, 1.0], vec![0.0, 2.0], vec![0.0, -2.0]]));
        assert!(!load.takes_rows(&[vec![1.0, 1.0], vec![0.0, 2.0]]));
        assert!(!load.takes_rows(&[vec![1.0, 1.0, 1.0]]));
    }

    /// A file saved before rest could be looked for has its motion up to
    /// date.
    #[test]
    fn what_came_later_is_silent_until_it_is_used() {
        let usual = Filled::usual(&MECHANISM);
        let of = |f| (MECHANISM.kind.settings)(StudyKind::Form(f));
        assert!(!of(usual).contains("rest"));
        assert!(of(usual.with("rest", 1.0).unwrap()).ends_with("rest 1 small 6 "));
    }
}
