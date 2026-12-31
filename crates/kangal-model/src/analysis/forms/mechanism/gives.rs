// SPDX-License-Identifier: AGPL-3.0-or-later
//! What comes out of a Mechanism study.

use super::Q;
use crate::analysis::forms::{ChartForm, FieldForm, FieldId, TableForm};
use crate::analysis::gives::{told, Gives};
use crate::analysis::Shown;

/// How fast each place of the parts goes, with its direction.
pub(super) static SPEED: FieldForm = FieldForm {
    id: "speed_of_motion",
    name: "ana_mec_speed_field",
    quantity: Q::Velocity,
    is_size: true,
    is_directed: true,
    small_is_bad: false,
};

pub(super) static GIVES: Gives = Gives {
    numbers: &[
        told(
            "drive_torque",
            "ana_mec_drive_torque",
            "Largest Drive Torque",
            Q::Moment,
        ),
        told(
            "drive_force",
            "ana_mec_drive_force",
            "Largest Drive Force",
            Q::Force,
        ),
        told(
            "drive_power",
            "ana_mec_drive_power",
            "Largest Drive Power",
            Q::Power,
        ),
        told(
            "joint_force",
            "ana_mec_joint_force",
            "Largest Joint Force",
            Q::Force,
        ),
        told("free", "ana_mec_free_motions", "Free Motions", Q::Real),
        told("lasted", "ana_mec_lasted", "Motion Lasted", Q::Time),
        told(
            "imbalance",
            "ana_mec_imbalance",
            "Energy Not Accounted",
            Q::Real,
        ),
        told(
            "slowest_swing",
            "ana_mec_slowest_swing",
            "Slowest Swing about Rest",
            Q::Frequency,
        ),
        told("bent", "ana_mec_bent", "Largest Bending", Q::Length),
    ],
    fields: &[Shown::Displacement, Shown::Form(FieldId(&SPEED))],
    step: Some(("ana_mec_moment", Q::Time)),
};

const NAME: (&str, Q) = ("ana_mec_col_name", Q::Real);
const AT: (&str, Q) = ("ana_mec_col_at", Q::Time);

pub(super) const TABLES: &[TableForm] = &[
    TableForm {
        id: "drives",
        name: "ana_mec_table_drives",
        columns: &[
            NAME,
            ("ana_mec_col_torque", Q::Moment),
            ("ana_mec_col_mean_torque", Q::Moment),
            ("ana_mec_col_force", Q::Force),
            ("ana_mec_col_mean_force", Q::Force),
            ("ana_mec_col_power", Q::Power),
            AT,
        ],
        of_steps: false,
    },
    TableForm {
        id: "joints",
        name: "ana_mec_table_joints",
        columns: &[
            NAME,
            ("ana_mec_col_across", Q::Force),
            ("ana_mec_col_along", Q::Force),
            AT,
            ("ana_mec_col_moment", Q::Moment),
        ],
        of_steps: false,
    },
    TableForm {
        id: "parts",
        name: "ana_mec_table_parts",
        columns: &[
            NAME,
            ("ana_mec_col_mass", Q::Mass),
            ("ana_mec_col_speed", Q::Velocity),
            ("ana_mec_col_faster", Q::Acceleration),
            AT,
        ],
        of_steps: false,
    },
    TableForm {
        id: "teeth",
        name: "ana_mec_table_teeth",
        columns: &[
            NAME,
            ("ana_mec_col_on_line", Q::Force),
            AT,
            ("ana_mec_col_across", Q::Force),
            ("ana_mec_col_apart", Q::Force),
            ("ana_mec_col_along", Q::Force),
            ("ana_mec_col_stiffness", Q::Real),
            ("ana_mec_col_frequency", Q::Frequency),
        ],
        of_steps: false,
    },
    TableForm {
        id: "belts",
        name: "ana_mec_table_belts",
        columns: &[
            NAME,
            ("ana_mec_col_most_pull", Q::Force),
            AT,
            ("ana_mec_col_least_pull", Q::Force),
            ("ana_mec_col_slides", Q::Velocity),
        ],
        of_steps: false,
    },
    TableForm {
        id: "cams",
        name: "ana_mec_table_cams",
        columns: &[
            NAME,
            ("ana_mec_col_most_push", Q::Force),
            AT,
            ("ana_mec_col_least_push", Q::Force),
            ("ana_mec_col_lean", Q::Angle),
            ("ana_mec_col_sharpest", Q::Length),
        ],
        of_steps: false,
    },
    TableForm {
        id: "wear",
        name: "ana_mec_table_wear",
        columns: &[
            NAME,
            ("ana_mec_col_slid", Q::Length),
            ("ana_mec_col_worn", Q::Real),
            ("ana_mec_col_worn_hour", Q::Real),
        ],
        of_steps: false,
    },
    TableForm {
        id: "rest",
        name: "ana_mec_table_rest",
        columns: &[
            NAME,
            ("ana_mec_axis_angle", Q::Angle),
            ("ana_mec_axis_way", Q::Length),
        ],
        of_steps: false,
    },
    TableForm {
        id: "swings",
        name: "ana_mec_table_swings",
        columns: &[
            ("ana_mec_col_swing", Q::Real),
            ("ana_mec_col_frequency", Q::Frequency),
            ("ana_mec_col_damping", Q::Real),
            ("ana_mec_col_moves", Q::Real),
        ],
        of_steps: false,
    },
];

const TIME: (&str, Q) = ("ana_mec_axis_time", Q::Time);

/// `y` over the time.
const fn course(id: &'static str, name: &'static str, y: (&'static str, Q)) -> ChartForm {
    ChartForm {
        id,
        name,
        x: TIME,
        y,
        logarithmic: [false; 2],
    }
}

pub(super) const CHARTS: &[ChartForm] = &[
    course(
        "drive_torque",
        "ana_mec_chart_torque",
        ("ana_mec_axis_torque", Q::Moment),
    ),
    course(
        "drive_force",
        "ana_mec_chart_force",
        ("ana_mec_axis_force", Q::Force),
    ),
    course(
        "drive_power",
        "ana_mec_chart_power",
        ("ana_mec_axis_power", Q::Power),
    ),
    course(
        "joint_force",
        "ana_mec_chart_joints",
        ("ana_mec_axis_force", Q::Force),
    ),
    course(
        "passed",
        "ana_mec_chart_passed",
        ("ana_mec_axis_force", Q::Force),
    ),
    course(
        "belts",
        "ana_mec_chart_belts",
        ("ana_mec_axis_force", Q::Force),
    ),
    course(
        "angle",
        "ana_mec_chart_angle",
        ("ana_mec_axis_angle", Q::Angle),
    ),
    course("way", "ana_mec_chart_way", ("ana_mec_axis_way", Q::Length)),
    course(
        "turning",
        "ana_mec_chart_turning",
        ("ana_mec_axis_turning", Q::AngularVelocity),
    ),
    course(
        "sliding",
        "ana_mec_chart_sliding",
        ("ana_mec_axis_sliding", Q::Velocity),
    ),
    course(
        "energy",
        "ana_mec_chart_energy",
        ("ana_mec_axis_energy", Q::Energy),
    ),
    course(
        "bent",
        "ana_mec_chart_bent",
        ("ana_mec_axis_bent", Q::Length),
    ),
];
