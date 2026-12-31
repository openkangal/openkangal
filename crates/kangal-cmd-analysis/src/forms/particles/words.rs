// SPDX-License-Identifier: AGPL-3.0-or-later
//! The texts, help and icons of what the two kinds that follow particles
//! have in common. The Bulk Flow study, which stands first, brings them in.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

/// Grains that fall on a slope with an arrow away.
pub(in crate::forms) const OUTLET: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.1, 0.12), (0.38, 0.5), (0.38, 0.66)]),
    Stroke::Line(Plain, &[(0.9, 0.12), (0.62, 0.5), (0.62, 0.66)]),
    Stroke::Arrow(Accent, (0.5, 0.42), (0.5, 0.94)),
];

/// A belt over two rollers.
pub(in crate::forms) const MOVING: &[Stroke] = &[
    Stroke::Circle(Plain, (0.22, 0.62), 0.14),
    Stroke::Circle(Plain, (0.78, 0.62), 0.14),
    Stroke::Line(Plain, &[(0.22, 0.76), (0.78, 0.76)]),
    Stroke::Line(Plain, &[(0.22, 0.48), (0.78, 0.48)]),
    Stroke::Arrow(Accent, (0.2, 0.28), (0.82, 0.28)),
];

/// A slide drawn out of its frame.
pub(in crate::forms) const GATE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.36, 0.1), (0.36, 0.42)]),
    Stroke::Line(Plain, &[(0.36, 0.62), (0.36, 0.92)]),
    Stroke::Closed(
        Accent,
        &[(0.3, 0.46), (0.72, 0.46), (0.72, 0.58), (0.3, 0.58)],
    ),
    Stroke::Arrow(Accent, (0.72, 0.52), (0.96, 0.52)),
];

pub(in crate::forms) const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/particles.rs",
    "crates/kangal-cmd-analysis/src/forms/particles/mod.rs",
    "crates/kangal-particles/src/walls/mod.rs",
];

pub(in crate::forms) const OUTLET_HELP: ToolHelp = ToolHelp {
    id: "ana_particle_outlet",
    summary: en("Says through which faces grains or liquid leave: what touches them is taken away and counted."),
    when: en("Under a hopper, at the end of a belt, at the drain of a tank: the mass flow is read there. Without an outlet what falls beside the parts is counted instead."),
    steps: &[en("Click Outlet, pick the faces, and click OK. The faces may belong to a body that is there only for this, such as a plate below the opening.")],
    inputs: &[
        en("Case: which case it goes into; asked for only when there are several."),
        en("Faces: whatever touches them is gone."),
    ],
    creates: en("Outlet.n in the loads of the case; one undo step."),
    shortcuts: NONE,
    tips: en("Leave a little way between the opening and the plate that takes away, so that it does not pull at what is still inside. Each outlet has its own line in the chart of the mass."),
    dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
};

pub(in crate::forms) const MOVING_HELP: ToolHelp = ToolHelp {
    id: "ana_wall_motion",
    summary: en("Lets a part move while grains or liquid are on it: a belt, a drum, a mixer, a screw, a pusher, a shaker."),
    when: en("Whenever something carries, turns, pushes or shakes the grains or the liquid. The torque or force it takes is among the results."),
    steps: &[
        en("Click Moving Wall and pick a face of the part: for a turning part a round face whose axis it turns about, for a belt its upper side."),
        en("Choose how it moves, type how fast, and click OK."),
    ],
    inputs: &[
        en("Case: which case it goes into; asked for only when there are several."),
        en("Faces: a belt runs only there; everything else moves the whole body the faces belong to."),
        en("It: runs like a belt (the part stays, its surface goes along), turns, slides, or shakes to and fro. A part that swings hangs on the axis and is moved by its own weight and by the grains: a flap, an idler, a bucket. Its weight comes from its material; only grains move it, not a liquid."),
        en("Along: the direction; a belt runs along the part of it that lies in its face, so a belt that rises needs no direction of its own."),
        en("Turns about: the axis of the picked round face, or a line along X, Y or Z through the middle of the picked faces."),
        en("Speed, turns, way to each side and frequency: below 0 goes the other way."),
        en("Swings at most, Slowed by its hinge: for a part that swings. It stops there to both sides without bouncing."),
        en("From: until then it stands still."),
    ],
    creates: en("Moving Wall.n in the loads of the case; one undo step."),
    shortcuts: NONE,
    tips: en("Parts that move do not push each other: whether they collide is a question for a mechanism. A body moves one way only."),
    dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); forms::particles::scene -> kangal_particles::Motion", FILES, "Study::loads (Load::Form)"),
};

pub(in crate::forms) const GATE_HELP: ToolHelp = ToolHelp {
    id: "ana_gate",
    summary: en("Takes a body away at a time: a slide that opens, a wall of a dam that is pulled."),
    when: en("To let a heap or a filled hopper come to rest first and start the flow afterwards, or to release a liquid at once."),
    steps: &[en("Click Gate, pick a face of the body that opens, type when, and click OK.")],
    inputs: &[
        en("Case: which case it goes into; asked for only when there are several."),
        en("Faces: one face of the body is enough; all of the body goes."),
        en("Opens at: the time, counted from the start of the case."),
    ],
    creates: en("Gate.n in the loads of the case; one undo step."),
    shortcuts: NONE,
    tips: en("It goes in an instant. For one that opens slowly use Moving Wall with Slides and a start."),
    dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
};

pub(in crate::forms) const TEXT: &[(&str, &str, &str)] = &[
    ("ana_particle_outlet", "Outlet", ""),
    ("ana_wall_motion", "Moving Wall", ""),
    ("ana_gate", "Gate", ""),
    (
        "err_ana_no_particle_case",
        "Add a Bulk Flow study or a Splashing study first",
        "",
    ),
    ("f_ana_moving_how", "It", ""),
    ("ana_moving_runs", "Runs like a belt", ""),
    ("ana_moving_turns", "Turns", ""),
    ("ana_moving_slides", "Slides", ""),
    ("ana_moving_shakes", "Shakes", ""),
    ("ana_moving_swings", "Swings: the grains move it", ""),
    (
        "f_ana_moving_swing",
        "Swings at most, degrees to each side",
        "",
    ),
    (
        "f_ana_moving_slows",
        "Slowed by its hinge, N\u{b7}m\u{b7}s",
        "",
    ),
    ("f_ana_moving_along", "Along", ""),
    ("ana_moving_x", "X", ""),
    ("ana_moving_y", "Y", ""),
    ("ana_moving_z", "Z", ""),
    ("f_ana_moving_about", "Turns about", ""),
    ("ana_moving_face", "The axis of the round face", ""),
    ("f_ana_moving_speed", "Speed of the wall", ""),
    ("f_ana_moving_turns", "Turns of the part", ""),
    ("f_ana_moving_way", "Way to each side", ""),
    ("f_ana_moving_frequency", "To and fro", ""),
    ("f_ana_gate_opens", "Opens at", ""),
    ("f_ana_particles_start", "Begins at", ""),
    ("f_ana_particles_stop", "Ends at (0: never)", ""),
    ("f_ana_particles_time", "Time followed", ""),
    ("f_ana_particles_measured", "Results measured from", ""),
    ("f_ana_particles_pictures", "Pictures kept", ""),
    (
        "f_ana_particles_tile",
        "Walls told in pieces of (0: proposed)",
        "",
    ),
    ("f_ana_fill_height", "Filled up to, % of its height", ""),
    ("f_ana_particles_parts", "Parts", ""),
    ("ana_col_push_x", "Mean force along X", ""),
    ("ana_col_push_y", "Mean force along Y", ""),
    ("ana_col_push_z", "Mean force along Z", ""),
    ("ana_col_push_most", "Hardest push", ""),
    ("ana_col_drive_torque", "Torque to turn it", ""),
    ("ana_col_worn", "Worn off at most", ""),
    ("ana_axis_particles_time", "Time after the start", ""),
    ("ana_axis_mass", "Mass, all together", ""),
    ("ana_axis_push", "Force on the part", ""),
    ("f_ana_particles_force_chart", "Forces on the parts", ""),
    ("ana_drive_torque", "Torque that drives it", ""),
    ("ana_feed_mean_push", "Push of particles, mean", ""),
    ("f_ana_feed_mean_push", "Mean push of grains or liquid", ""),
    (
        "ana_feed_hardest_push",
        "Push of particles, hardest moment",
        "",
    ),
    (
        "f_ana_feed_hardest_push",
        "Hardest push of grains or liquid",
        "",
    ),
];
