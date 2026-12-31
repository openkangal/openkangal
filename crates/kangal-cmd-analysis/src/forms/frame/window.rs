// SPDX-License-Identifier: AGPL-3.0-or-later
//! Frame study in the window: its command, words, help and icon.

use super::bodies::entries;
use super::FrameEngine;
use crate::analysis::{FRAME, GROUND, SEA_WAVES};
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &FRAME,
    engine: Engine::Own(&FrameEngine),
    entries: Some(entries),
    create: |_| study(&FRAME),
    loads: &[
        |_| load(FRAME.loads[0]),
        |_| load(&GROUND),
        |_| load(&SEA_WAVES),
    ],
    group: "tb_ana_frame",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_frame", CASE),
        ("ana_end_hinge", HINGE),
        ("ana_sea_waves", SEA),
        ("ana_ground", IN_GROUND),
    ],
};

/// Two posts, a beam on them and a strut, with their joints.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[(0.16, 0.9), (0.16, 0.18), (0.84, 0.18), (0.84, 0.9)],
    ),
    Stroke::Line(Accent, &[(0.16, 0.6), (0.56, 0.18)]),
    Stroke::Dot(Accent, (0.16, 0.18), 0.05),
    Stroke::Dot(Accent, (0.84, 0.18), 0.05),
    Stroke::Dot(Accent, (0.16, 0.6), 0.05),
    Stroke::Dot(Accent, (0.56, 0.18), 0.05),
];

/// A pile under the surface of the ground, and the soil that pushes back.
const IN_GROUND: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.3), (0.42, 0.3)]),
    Stroke::Line(Plain, &[(0.58, 0.3), (0.92, 0.3)]),
    Stroke::Closed(
        Accent,
        &[(0.42, 0.08), (0.58, 0.08), (0.58, 0.92), (0.42, 0.92)],
    ),
    Stroke::Arrow(Plain, (0.9, 0.44), (0.62, 0.44)),
    Stroke::Arrow(Plain, (0.84, 0.6), (0.62, 0.6)),
    Stroke::Arrow(Plain, (0.16, 0.8), (0.38, 0.8)),
];

/// A bar that ends at a pin on a wall.
const HINGE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.18, 0.12), (0.18, 0.88)]),
    Stroke::Line(Plain, &[(0.18, 0.5), (0.34, 0.5)]),
    Stroke::Dot(Accent, (0.42, 0.5), 0.09),
    Stroke::Line(Plain, &[(0.5, 0.46), (0.9, 0.3)]),
    Stroke::Line(Plain, &[(0.52, 0.56), (0.92, 0.4)]),
];

/// A pile, and the crest that comes to it.
const SEA: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.6, 0.08), (0.6, 0.92)]),
    Stroke::Line(Plain, &[(0.72, 0.08), (0.72, 0.92)]),
    Stroke::Line(Plain, &[(0.1, 0.92), (0.92, 0.92)]),
    Stroke::Line(
        Accent,
        &[
            (0.06, 0.46),
            (0.16, 0.4),
            (0.26, 0.28),
            (0.36, 0.24),
            (0.46, 0.3),
            (0.54, 0.42),
        ],
    ),
    Stroke::Arrow(Accent, (0.12, 0.64), (0.5, 0.64)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_frame", "Frame", ""),
    (
        "prompt_ana_case_frame",
        "Say what to look for in the bars and pipes, then OK",
        "",
    ),
    (
        "map_ask_frame",
        "How does a frame of bars or profiles bear its loads?",
        "",
    ),
    ("f_ana_flat_ends", "Ends of open profiles kept flat", ""),
    ("ana_flat_nowhere", "None", ""),
    ("ana_flat_clamped", "Those that are clamped", ""),
    ("ana_flat_all", "All (stiff end plates)", ""),
    ("f_ana_frame_bars", "Bars where their stress is largest", ""),
    ("ana_col_bar", "Bar", ""),
    ("ana_col_bar_place", "From its first end", ""),
    ("ana_col_bar_tension", "Tension", ""),
    ("ana_col_bar_moment", "Bending moment", ""),
    ("ana_col_bar_torque", "Torque", ""),
    ("ana_col_bar_stress", "Von Mises stress", ""),
    ("f_ana_frame_sections", "Sections found", ""),
    ("ana_col_bar_length", "Length", ""),
    ("ana_col_section_area", "Area", ""),
    (
        "ana_col_section_first",
        "Larger second moment, mm\u{2074}",
        "",
    ),
    (
        "ana_col_section_second",
        "Smaller second moment, mm\u{2074}",
        "",
    ),
    ("ana_col_section_twist", "Twist constant, mm\u{2074}", ""),
    ("f_ana_frame_stress", "Stress along the bars", ""),
    ("f_ana_frame_moment", "Bending moment along the bars", ""),
    ("ana_axis_bar", "Along the bar", ""),
    ("f_ana_bar_bodies", "Bodies", ""),
    ("f_ana_bar_section", "Its section", ""),
    ("ana_bar_drawn", "As drawn", ""),
    ("ana_bar_i", "I profile", ""),
    ("ana_bar_u", "Channel", ""),
    ("ana_bar_t", "Tee", ""),
    ("ana_bar_l", "Angle", ""),
    ("ana_bar_box", "Box", ""),
    ("ana_bar_tube", "Round tube", ""),
    ("ana_bar_flat", "Rectangle", ""),
    ("ana_bar_rod", "Round bar", ""),
    ("f_ana_bar_height", "Height", ""),
    ("f_ana_bar_width", "Width", ""),
    ("f_ana_bar_diameter", "Diameter", ""),
    ("f_ana_bar_wall", "Thickness of web or wall", ""),
    ("f_ana_bar_flange", "Thickness of flanges", ""),
    ("f_ana_bar_turned", "Turned about the line", ""),
    (
        "f_ana_bar_aside",
        "Middle beside the line, along the width",
        "",
    ),
    (
        "f_ana_bar_above",
        "Middle beside the line, along the height",
        "",
    ),
    ("ana_end_hinge", "End Hinge", ""),
    ("ana_sea_waves", "Sea Waves", ""),
    ("f_ana_sea_height", "Height, trough to crest", ""),
    ("f_ana_sea_period", "Period", ""),
    ("f_ana_sea_deep", "Depth of the water", ""),
    ("f_ana_sea_up", "Up", ""),
    ("f_ana_sea_level", "Still water at this height", ""),
    (
        "f_ana_sea_toward",
        "Runs toward, from X (up Z), Z (up Y), Y (up X)",
        "",
    ),
    ("f_ana_sea_crest", "Computed when", ""),
    ("ana_sea_push", "it pushes hardest", ""),
    ("ana_sea_tip", "it tips hardest about the ground", ""),
    ("ana_sea_typed", "its crest is at a place", ""),
    (
        "f_ana_sea_crest_at",
        "Crest along the wave from the origin",
        "",
    ),
    ("f_ana_sea_drag", "Drag number Cd", ""),
    ("f_ana_sea_inertia", "Inertia number Cm", ""),
    ("err_ana_no_frame_case", "Add a Frame study first", ""),
    ("f_ana_hinge_lets", "Lets the end", ""),
    ("ana_hinge_bends", "Bend freely, but not twist", ""),
    ("ana_hinge_about", "Turn about one direction", ""),
    ("ana_hinge_ball", "Turn every way", ""),
    ("ana_hinge_slides", "Slide along the bar", ""),
    ("f_ana_hinge_axis", "Direction it turns about", ""),
    (
        "f_ana_hinge_turning",
        "Stiffness against turning, N\u{b7}m per radian (0: free)",
        "",
    ),
    (
        "f_ana_hinge_sliding",
        "Stiffness against sliding, N/mm (0: free)",
        "",
    ),
    ("f_ana_frame_as", "Computed as", ""),
    ("ana_frame_as_bar", "Bar", ""),
    ("ana_frame_as_rope", "Rope: pulls only", ""),
    ("f_ana_rope_longer", "Longer than drawn, %", ""),
    ("f_ana_frame_ropes", "Ropes", ""),
    ("ana_col_rope_length", "Length without a pull", ""),
    ("ana_col_rope_first", "Pull at its first end", ""),
    ("ana_col_rope_last", "Pull at its second end", ""),
    ("ana_col_rope_sag", "Sag", ""),
    ("tb_ana_frame", "FRAME", ""),
    ("f_ana_pipes", "Pipes: bends and inner pressure", ""),
    ("f_ana_pipe_corners", "Where two pipes meet in a corner", ""),
    ("ana_corner_bent", "there is a bend", ""),
    ("ana_corner_stiff", "the corner is stiff", ""),
    (
        "f_ana_corner_radius",
        "Radius of the bends, in outer diameters",
        "",
    ),
    ("f_ana_pipe_ends", "Ends that nothing is joined to", ""),
    (
        "ana_pipe_closed",
        "are closed: the pressure pushes on them",
        "",
    ),
    ("ana_pipe_open", "go on or let the pressure out", ""),
    ("f_ana_pipe_stiffened", "Pressure makes bends stiffer", ""),
    ("f_ana_pipe_bends", "Bends of pipes", ""),
    ("ana_col_bend_radius", "Radius", ""),
    ("ana_col_bend_angle", "Angle", ""),
    ("ana_col_bend_soft", "Times softer than straight", ""),
    (
        "ana_col_bend_times",
        "Times the stress of a straight pipe",
        "",
    ),
    ("ana_ground", "Ground", ""),
    ("err_ana_no_frame", "Add a Frame study first", ""),
    ("f_ana_soil", "Soil", ""),
    ("ana_soil_even", "Even bed", ""),
    ("ana_soil_soft_clay", "Soft clay in water", ""),
    ("ana_soil_stiff_clay", "Stiff clay without free water", ""),
    (
        "f_ana_soil_bed",
        "Push per length for each mm sideways, N/mm\u{b2}",
        "",
    ),
    ("f_ana_soil_strength", "Strength without draining", ""),
    ("f_ana_soil_growth", "Strength gained by depth, kPa/m", ""),
    (
        "f_ana_soil_strain",
        "Strain at half the strength, % (0: by the strength)",
        "",
    ),
    (
        "f_ana_soil_weight",
        "Weight, in water less that of the water, kN/m\u{b3}",
        "",
    ),
    (
        "f_ana_soil_firm",
        "Share of the depth (soft 0.5, firm 0.25)",
        "",
    ),
    (
        "f_ana_soil_grip",
        "Hold along the bar for each mm, N/mm\u{b2}",
        "",
    ),
    ("f_ana_ground_up", "Up is along", ""),
    ("ana_ground_z", "Z", ""),
    ("ana_ground_y", "Y", ""),
    ("ana_ground_x", "X", ""),
    ("f_ana_ground_level", "Height of its surface", ""),
    ("f_ana_in_ground", "Bars in clay", ""),
    ("ana_col_ground_way", "Largest way sideways", ""),
    ("ana_col_ground_push", "Largest push, N/mm", ""),
    ("ana_col_ground_used", "Used of what the soil holds, %", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/frame.rs",
    "crates/kangal-model/src/analysis/forms/end_hinge.rs",
    "crates/kangal-model/src/analysis/forms/sea_waves.rs",
    "crates/kangal-cmd-analysis/src/forms/frame/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/frame/waves.rs",
    "crates/kangal-analysis/src/thin/bars/waves.rs",
    "crates/kangal-float/src/train.rs",
    "crates/kangal-cmd-analysis/src/forms/frame/bodies.rs",
    "crates/kangal-analysis/src/thin/bars/mod.rs",
    "crates/kangal-analysis/src/thin/bars/pipes.rs",
    "crates/kangal-analysis/src/thin/bars/ground.rs",
    "crates/kangal-shell/src/pipe.rs",
    "crates/kangal-shell/src/hinge.rs",
    "crates/kangal-shell/src/meshed.rs",
    "crates/kangal-shell/src/far/mod.rs",
];

const HELP: &[ToolHelp] = &[CASE_HELP, HINGE_HELP, GROUND_HELP, SEA_HELP];

const SEA_HELP: ToolHelp = ToolHelp {
    id: "ana_sea_waves",
    summary: en("Lets even waves pass the round bars of a Frame study and pushes each of them by the water that goes by."),
    when: en("For piles, jackets, piers and frames that stand in the sea or in a lake. For one pile the hand calculation Slender pile in waves gives the same whole push."),
    steps: &[
        en("Click Sea Waves in a Frame study and type height and period of the wave and the depth of the water."),
        en("Say which axis points up and how high the still water stands on it, then where the wave runs."),
        en("Click OK. All bars in the water are pushed, so no faces are picked."),
    ],
    inputs: &[
        en("Height from trough to crest, period, depth. A wave that would break is refused."),
        en("Still water at this height: along the axis that points up. The ground lies as deep below it as the water is."),
        en("Runs toward: the angle in the level plane."),
        en("Computed when: the moment at which all bars together are pushed hardest along the wave, or tipped hardest about the ground, or with the crest at a place you type."),
        en("Drag number: about 0.65 for smooth bars and 1.05 for rough ones. Inertia number: 2 for slow small waves, about 1.6 smooth and 1.2 rough where the drag rules. Take those of the rule you work by."),
        en("Density: 1025 kg/m\u{b3} for the sea, 1000 for a lake."),
    ],
    creates: en("Sea Waves.n in the loads of the case; one undo step. The notes of the solution tell the length of the wave, where its crest is, the whole push and the moment about the ground."),
    shortcuts: NONE,
    tips: en("Only round bars: others in the water are refused by name, and so are bars wider than a fifth of the wave. The wave is even and low; near the crest of a steep one more happens, and nothing is pushed above the still water. The weight of the water and its lift are not in it: add Liquid Pressure. No current, no growth on the bars, no slamming, and bars do not shelter each other. It is one moment at rest: a frame that swings nearly as slowly as the waves moves more."),
    dev: dev("commands::analysis_supports::OnFaces (Load::Form, SEA_WAVES); forms::frame::waves -> kangal_analysis::thin::bars::SeaWaves", FILES, "Study::loads (analysis::Load::Form)"),
};

const CASE_HELP: ToolHelp = ToolHelp {
    id: "ana_case_frame",
    summary: en("Adds a case that computes bars and pipes as beams: it finds the line and the sections of each body and needs no mesh."),
    when: en("For frames of profiles, racks, struts, long shafts at rest, runs of pipe with their bends, and piles. It takes a moment where a solid mesh takes minutes, and gives forces and moments along each bar."),
    steps: &[
        en("Draw each bar as a body of its own, for example profiles from the library, and let the analysis bond them where they touch."),
        en("Click Frame, choose what to look for, and click OK."),
        en("Hold ends of bars and load any of their faces, or give them weight."),
        en("Click Compute, then look at the sections that were found, the table of the bars and the charts along them."),
    ],
    inputs: &[
        en("Look for: stresses and displacements, natural frequencies, or how many times the loads can grow until a bar gives way sideways."),
        en("Number of frequencies, or of load factors: the lowest ones."),
        en("Ends of open profiles kept flat: an open profile such as a channel twists much less when its ends cannot warp. Say at which ends that is so; it does not matter for tubes and solid bars."),
        en("Bodies: choose one, then its section. As drawn takes it from the solid; the others take sizes that you type, for a profile that is only drawn roughly. Height points up where the bar lies, and to Y where it stands; Turned about the line turns the section. Middle beside the line moves the section off the line of the drawn body, as for a rail that sits on top of it."),
        en("Bends far: the loads grow in steps and the bars are followed as they turn and move by any amount. Take it for slender bars and springs, for frames that snap through, and for ropes. Largest step is the largest part of the loads a step may take."),
        en("Computed as, with Bends far: whether the chosen body is a bar or a rope. A rope bends freely, hangs through under its weight and never presses. Longer than drawn says how much longer it is than the drawn body; below 0 it is tight before there is a load."),
        en("Pipes, for round pipes: a corner in which the ends of two pipes of one size meet gets a bend of the radius you say, 1.5 outer diameters as a rule. A bend goes oval, so it gives way more than a straight pipe and carries several times its stress; the table Bends of pipes tells both. A bend may also be drawn, as a body of its own or in one body with the straight pipe. The pressure inside is a Pressure on the bore of each pipe: it stresses the wall, lengthens the pipe and pushes on closed ends and around bends. Ends that nothing is joined to are closed, or go on beyond the model. Pressure keeps bends rounder and so stiffer; switch that off for a pipe that gets warm before it is under pressure."),
        en("Ground, a load of this study: the soil beside a pile or a pipe in the ground."),
    ],
    creates: en("Frame.n with its restraints, loads, solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The ends of a straight bar of one section may be cut at an angle. A bar that is bent or tapered must end square to its line and be five times as long as wide; its notes say how it was found. Holes across, steps and lugs are refused with the name of the body. Two bodies bonded along their sides bend as one, each with its own material: so strips of two metals are computed. Joints are stiff unless an End Hinge lets a bar go, and have no size: the stress right at a joint needs a solid mesh. Where pipes meet in a corner and no bend is given, the result says that a real bend carries more than shown. The stress in a bend of a pipe is the real elastic one; pipe codes judge with factors of their own. The stress at a branch of a pipe needs a solid mesh. A side of a bar can lie on an elastic support, but is not clamped. Only bonds join bars, no bolts or contacts. A rope is held at its ends and loaded there, by its weight and by heat; cut it into two bodies where a load hangs. Bars that bend far stay elastic, and bars that touch on the way go through each other."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, FRAME); forms::frame -> kangal_analysis::thin::bars::{bar_of, compute_bars, compute_bars_modes, compute_bars_buckling, compute_bars_far}", FILES, "Analysis::studies (analysis::Study)"),
};

const HINGE_HELP: ToolHelp = ToolHelp {
    id: "ana_end_hinge",
    summary: en("Lets the end of a bar of a Frame study turn or slide against what it is joined to or held by: a pin, a ball joint, a slide, or a joint that gives way."),
    when: en("When a bar is held by one bolt, a pin or an eye, or when a joint is known to be soft. Without it every bond is as stiff as a weld."),
    steps: &[
        en("Click End Hinge in a Frame study, then the end faces of the bars to let go."),
        en("Choose what the ends may do, type a stiffness if the joint resists it, and click OK."),
    ],
    inputs: &[
        en("Supports (selection box): end faces of bars. Only the bars whose faces are picked are let go; the others at the same joint stay stiff with each other."),
        en("Lets the end: bend freely both ways but pass torque; turn about one direction, X, Y or Z, like a pin; turn every way, like a ball; or slide along the bar."),
        en("Stiffness: what the joint needs to turn by 1 radian, or to slide by 1 mm. 0 lets it go freely."),
    ],
    creates: en("End Hinge.n in the loads of the case; one undo step."),
    shortcuts: NONE,
    tips: en("At a joint leave one bar without a hinge: the joint then turns with it. A bar whose two ends both turn about its own line would spin and is refused: let one of them bend only. A slide and a turn can stand on the same end as two End Hinges. A load on the face of a hinged end acts on the bar, not on the joint. It holds for stresses, frequencies and buckling, not with Bends far."),
    dev: dev("commands::analysis_supports::OnFaces (Load::Form, END_HINGE); forms::frame::bodies -> kangal_analysis::thin::bars::EndHinge", FILES, "Study::loads (analysis::Load::Form)"),
};

const GROUND_HELP: ToolHelp = ToolHelp {
    id: "ana_ground",
    summary: en("Puts soil around a bar of a Frame study: it answers when the bar moves sideways or along."),
    when: en("For piles, posts and pipes in the ground. The ground can be all that holds the frame."),
    steps: &[
        en("Click a side of each bar that stands or lies in the ground."),
        en("Choose the soil and type its values."),
        en("Say which axis points up and how high along it the surface of the ground is, then click OK."),
    ],
    inputs: &[
        en("Case: which case it goes into; asked for only when there are several."),
        en("Faces: one face of a bar stands for the whole bar; what is above the surface stays free."),
        en("Soil: an even bed answers in proportion to the way. Clay follows a curve by its strength and gives way at last: soft clay under water, or stiff clay where no water stands."),
        en("Push per length for each mm sideways, for an even bed."),
        en("Strength without draining at the surface, about 0.01 to 0.05 MPa for soft and 0.05 to 0.2 MPa for stiff clay, and how much it gains by depth."),
        en("Strain at half the strength: from a test, or 0 for the usual one, 2 % below 0.05 MPa down to 0.4 % above 0.2 MPa."),
        en("Weight of the soil, under water less that of the water, and the share of the depth: how fast the clay holds more below the surface."),
        en("Hold along the bar: what the skin of the bar holds for each mm along it; 0: nothing, then a restraint must hold it along."),
    ],
    creates: en("Ground.n in the loads of the case; one undo step."),
    shortcuts: NONE,
    tips: en("Clay is followed for stresses without Bends Far; frequencies and buckling take an even bed. When the clay cannot hold the loads the study says how much of them it does. The curves are for one pile under a load that stays: piles behind others in a group get less, and loads that come again and again wear the soil down. Sand and layers are not there yet."),
    dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form, GROUND)); kangal_analysis::thin::bars::Ground", FILES, "Study::loads (Load::Form)"),
};
