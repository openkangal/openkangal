// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of module `tube`.

use super::{en, Dev, ToolHelp};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "tube",
        summary: en("Makes a tube or bar along a path from its size alone: round, rectangular or a steel profile from stock. No sketch of the section is needed."),
        when: en("For pipes, oil lines, handrails, frames of hollow sections and bent bars. For a section you draw yourself use Rib."),
        steps: &[
            en("Click Tube or Bar and select the path: a sketch, a curve or an edge. Or type points into the box, one to a line."),
            en("Choose the section and its sizes, or a size from stock. The preview follows."),
            en("Choose what happens at the corners. Press OK (Enter) or Cancel (Esc)."),
        ],
        inputs: &[
            en("Path: a sketch whose curves join end to end, a curve of the surface workbenches, a line or an edge. Empty, the points count: x; y; z in mm, one point to a line, also pasted from a table. Points twice in one place or on a straight line are left out, and the row Length, Section says how many."),
            en("Section: Round by its outer diameter and either the wall or the inner diameter; Rectangular by width, height, wall and corner radius; From Stock by the steel profiles of the standard library. A wall of 0 is a full bar."),
            en("Corners: Cut on the Mitre joins two pieces at half the angle; Bent puts an arc of the bend radius there; Several Cuts goes round such an arc in pieces. A round tube starts with a bend of twice its diameter, any other section with the mitre."),
            en("Carry the Ends On to the Material: an end that stops short of the body goes on until it meets it, and takes its shape there."),
            en("Hollow at the Body: ends at the body, or opens the first wall (for flow into a tank), or everything ahead."),
            en("More: Turned about Its Path (at 0 the height of the section points up); Longer at the Start and at the End (below 0 shorter); Size at the End for a horn, or a curve that leads the size and the turn."),
            en("Save Templates for the Cuts (round tubes with cut corners): a drawing in true size, one curve for each different corner. Print it at 100 %, check the 100 mm line, wrap it round the tube and cut along the line."),
        ],
        creates: en("A feature named Tube.N, a rib whose section has no sketch. Its sizes are parameters (OuterDiameter, InnerDiameter, Width, Height, Wall, CornerRadius, BendRadius, Cuts, StartAngle, LongerAtStart, LongerAtEnd). One undo step."),
        shortcuts: en("Double-click the tube, or Definition... in its context menu, to change it."),
        tips: en("When a piece is too short for its bends the message says which one. A closed path in space with cut corners can come back with its section turned; such a path is refused: bend its corners and type a Twist in a Rib. For the table of a bending machine use Manufacturing Check with the way Tube."),
        dev: Dev {
            code: "commands::tube (TubeCommand); commands::{tube_section, sweep_rows}; rib::{tool, joined, facts}; rib::section::outline; kernel rib::{with_corners, through, lengthened, sweep}",
            files: &[
                "crates/kangal-cmd-part/src/commands/tube.rs",
                "crates/kangal-cmd-part/src/commands/tube_section.rs",
                "crates/kangal-cmd-part/src/commands/sweep_rows.rs",
                "crates/kangal-model/src/doc/tube.rs",
                "crates/kangal-model/src/rib.rs",
                "crates/kangal-model/src/rib/open.rs",
                "crates/kangal-model/src/rib/section.rs",
                "crates/kangal-model/src/rib/template.rs",
                "crates/kangal-kernel/src/rib/corner.rs",
                "crates/kangal-kernel/src/rib/mitre.rs",
                "crates/kangal-kernel/src/rib/grow.rs",
            ],
            events: "run; click / click_sub for the path (SelFilter::CenterCurve); set_field_text f_tube_points; set_field f_tube_section, f_sweep_corner, f_tube_hollow, f_tube_family, f_tube_size (Choice), f_tube_outer, f_tube_inner, f_tube_round_wall, f_tube_width, f_tube_height, f_tube_wall, f_tube_radius, f_sweep_radius, f_tube_longer1, f_tube_longer2 (Length), f_sweep_cuts (Integer), f_sweep_end_size (Number), f_tube_turn (Angle), f_tube_closed, f_tube_merge_ends (Bool), f_sweep_guide (Slot); press f_tube_template; ok / cancel; activate to redefine",
            data: "FeatureKind::Rib(Rib { more: RibMore { section: Some(BarSection), corner, points, closed, turn, end_size, guide, longer, hollow } })",
            kernel: "kangal_kernel::rib::sweep with SweepSpec::{mitre, grow}; kangal_kernel::boolean::intersect for the cut of a leg",
            tests: &[
                "crates/kangal-kernel/src/rib/tests_corners.rs::a_square_goes_over_corners_with_its_area_times_the_length",
                "crates/kangal-commands/tests/part/session_tube_tests.rs::a_frame_of_hollow_section_closes",
                "crates/kangal-commands/tests/part/session_tube_tests.rs::a_pipe_opens_the_wall_of_a_tank",
                "crates/kangal-model/src/rib/template.rs::the_curve_of_a_45_degree_corner",
            ],
            notes: &["docs/design/tubes.md", "docs/design/rib_slot.md"],
        },
    },
];
