// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Cam from a Lift.

use super::{en, Dev, ToolHelp, STICKY};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "sketch_cam",
    summary: en("Draws the outline of a cam from a table of how far its follower is lifted over a turn."),
    when: en("For the cam of a valve, a press or a feeder, when what the follower is to do is known and the cam is wanted."),
    steps: &[
        en("Click Cam from a Lift in a sketch across the axis of the cam."),
        en("Type or paste the rows, an angle of the cam and the lift there, and choose how it goes between them."),
        en("Type the base radius and choose the follower: a roller with its radius, or a flat plate."),
        en("Read the least radius and how far the push leans, click where the axis lies, and OK."),
    ],
    inputs: &[
        en("Lift over a turn: angles that rise within one turn. A last row at the end of the turn may be left out."),
        en("Between the rows: rests at every row (dwells and steps), goes through without going beyond them, or goes through without a jerk."),
        en("Base radius: that of the cam where the lift is 0."),
        en("Its way beside the axis: how far to the side of the axis of the cam the roller goes up and down."),
        en("Axis H and V; Turned by: where the follower stands, 0 for along V; Cam turns clockwise."),
        en("Keep the table: the cam is a feature with its rows; a double-click on it in the tree opens them again, and the sketch and all made of it follow. Its base radius, the roller and its way beside are parameters. Without it: Allowed error and Hold its shape."),
    ],
    creates: en("A Cam feature beside the sketch and one closed spline in the sketch that follows it. Without the table one closed spline only; held, it keeps its shape and can be moved and turned as a whole. One undo step."),
    shortcuts: STICKY,
    tips: en("The cam is drawn as it stands at an angle of 0. It is refused where it would come to a point or the roller could not follow, for there the lift would be lost."),
    dev: Dev {
        code: "commands::cam::Cam (Command); table_curve::CamLift; kangal_motion::{table, CamOutline}; kangal_sketch::formula_curve::through",
        files: &[
            "crates/kangal-cmd-sketch/src/commands/cam.rs",
            "crates/kangal-cmd-sketch/src/edit_feature.rs",
            "crates/kangal-model/src/table_curve/cam.rs",
            "crates/kangal-motion/src/outline.rs",
            "crates/kangal-motion/src/table.rs",
        ],
        events: "run; set_field_text(f_cam_table); set_field(f_cam_*); press(f_cam_add, f_cam_remove); point; ok",
        data: "FeatureKind::TableCurve(TableCurve { cam: Some(CamLift) }); SketchEntity::Spline; ConstraintKind::FixTogether",
        kernel: "",
        tests: &["crates/kangal-commands/tests/sketch/session_cam_tests.rs::a_cam_lifts_its_follower_as_the_table_says", "crates/kangal-commands/tests/sketch/session_cam_tests.rs::a_kept_cam_follows_its_table"],
        notes: &["docs/design/sketch-options.md", "docs/design/table-curve.md", "docs/design/motion.md"],
    },
}];
