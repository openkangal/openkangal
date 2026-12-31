// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: the checks of finished skins (docs/design/judge-skins.md).

use super::{en, Dev, Text, ToolHelp};

const FILES: &[&str] = &[
    "crates/kangal-cmd-surface/src/commands/skin_check.rs",
    "crates/kangal-cmd-surface/src/commands/skin_check_read.rs",
    "crates/kangal-cmd-surface/src/commands/skin_check_heights.rs",
    "crates/kangal-cmd-surface/src/commands/skin_check_rows.rs",
    "crates/kangal-model/src/skin_check.rs",
    "crates/kangal-core/src/session/standing.rs",
];

const NOTES: &[&str] = &["docs/design/judge-skins.md"];

const KEPT: Text = en("Nothing, unless Keep in the tree is on: then OK adds a SurfaceCheck feature. With Show while the shape changes it is drawn all the time and follows every change; Hide/Show turns the drawing off and on. While something it looks at is missing the last picture stays, grey.");

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "gsd_distance_analysis",
        summary: en("Colours how far surfaces lie from others, with the side, and closes in on the largest distance."),
        when: en("To compare a rebuilt or lighter skin with the one it stands for, a scan with its surface, or the gap between two parts."),
        steps: &[
            en("Open the Analyses menu in ANALYSIS and click Distance Analysis. The dialog opens with its Elements box."),
            en("Click the surfaces to look at, click the Compared with box and the surfaces to measure from. Type the Distance allowed. Read the result; close with OK or Cancel."),
        ],
        inputs: &[
            en("Elements and Compared with: surfaces or bodies. Distance allowed: green up to it, red above it on the side the normal points to, blue on the other. Farthest that counts: places farther away are grey. From both sides looks from the second skin too. Spikes draw every distance so many times as long."),
        ],
        creates: KEPT,
        shortcuts: en("Esc closes the analysis."),
        tips: en("Largest found is a value of the surfaces, Nowhere above what no place can exceed: Passed needs the second one within the limit. Places past the edge of the other skin are grey, have no value and are told as a part of the area."),
        dev: Dev {
            code: "commands::skin_check::SkinCheckCommand",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "kept: FeatureKind::SurfaceCheck(SurfaceCheck { skin, .. }); shown: Overlay",
            kernel: "judge::apart::distances",
            tests: &[
                "crates/kangal-kernel/src/judge/tests.rs::two_balls_are_as_far_apart_as_their_middles_say",
                "crates/kangal-commands/tests/surface/session_skin_check_tests.rs::a_distance_is_held_against_a_limit",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_light_lines",
        summary: en("Draws lines of light on surfaces: places of the same angle to the light, or straight lamps seen in the surface."),
        when: en("To judge by eye how skins run into each other: a line that jumps shows a kink, a line with a corner a jump of the curvature."),
        steps: &[
            en("Open the Analyses menu in ANALYSIS and click Light Lines. The dialog opens with its Elements box."),
            en("Click the surfaces. Choose the Lines. Optionally click a direction, a point for the lamp and one for the eye. Read the result; close with OK or Cancel."),
        ],
        inputs: &[
            en("Lines: Same angle to the light (every so many degrees from the Direction, the z axis when empty); Straight lamps over the surface (where the normal meets the lamp); Straight lamps mirrored (where the eye sees it). Lamps run along the Direction, the x axis when empty, side by side with the Spacing."),
        ],
        creates: KEPT,
        shortcuts: en("Esc closes the analysis."),
        tips: en("The lines are followed on the surfaces themselves, not on the triangles shown. They do not move with the view: give the eye a point."),
        dev: Dev {
            code: "commands::skin_check::SkinCheckCommand",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "kept: FeatureKind::SurfaceCheck(SurfaceCheck { skin, .. }); shown: Overlay",
            kernel: "judge::light::light_lines",
            tests: &[
                "crates/kangal-kernel/src/judge/tests.rs::isophotes_of_a_ball_are_its_circles",
                "crates/kangal-commands/tests/surface/session_skin_check_tests.rs::light_and_cuts_are_drawn_and_kept",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_section_combs",
        summary: en("Cuts surfaces by a row of planes and draws the curvature of every cut as a comb."),
        when: en("To see waves of a skin along its frames, and whether they run evenly from cut to cut."),
        steps: &[
            en("Open the Analyses menu in ANALYSIS and click Section Combs. The dialog opens with its Elements box."),
            en("Click the surfaces. Optionally click a plane or a line for the direction of the cuts. Type Spacing and Number. Read the result; close with OK or Cancel."),
        ],
        inputs: &[
            en("Direction: the normal of the cuts, the z axis when empty; the middle cut lies in a picked plane, else in the middle of the surfaces. Offset moves all. Tooth for a curvature of 1/mm is one length for all cuts, so they can be compared. Comb density: teeth of one cut."),
        ],
        creates: KEPT,
        shortcuts: en("Esc closes the analysis."),
        tips: en("The curvature is that of the exact cut, read from the surface. Where a plane only grazes the skin there is no tooth."),
        dev: Dev {
            code: "commands::skin_check::SkinCheckCommand",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "kept: FeatureKind::SurfaceCheck(SurfaceCheck { skin, .. }); shown: Overlay",
            kernel: "judge::cuts::cut",
            tests: &[
                "crates/kangal-kernel/src/judge/tests.rs::the_bend_of_a_cut_is_that_of_the_curve",
                "crates/kangal-commands/tests/surface/session_skin_check_tests.rs::light_and_cuts_are_drawn_and_kept",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_skin_checklist",
        summary: en("Holds surfaces against a list of rules and shows every place that breaks one."),
        when: en("Before a skin is given on: gaps, angles, short edges, narrow faces and tight radii in one look."),
        steps: &[
            en("Open the Analyses menu in ANALYSIS and click Skin Checklist. The dialog opens with its Elements box."),
            en("Click the surfaces. Switch the rules on and type their limits. Step through the places with Fault shown. Read the result; close with OK or Cancel."),
        ],
        inputs: &[
            en("Joints: Gap, Angle, Jump of curvature. Open edges: how many there may be. Short edges, Narrow faces (twice the area over the border), Least radius. Inner lines and Degree of a patch. The limits are a start and no norm."),
        ],
        creates: KEPT,
        shortcuts: en("Esc closes the analysis."),
        tips: en("The result is Passed only when every rule that is on was read everywhere. Edges of two surfaces within ten times the gap allowed, at least 0.1 mm, count as a joint. A joint that is meant sharp fails the angle: check its sides apart."),
        dev: Dev {
            code: "commands::skin_check::SkinCheckCommand",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "kept: FeatureKind::SurfaceCheck(SurfaceCheck { skin, .. }); shown: Overlay",
            kernel: "judge::rules::judge",
            tests: &[
                "crates/kangal-kernel/src/judge/tests.rs::planted_faults_are_found_and_nothing_else",
                "crates/kangal-commands/tests/surface/session_skin_check_tests.rs::a_list_tells_what_fails_and_where",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_height_lines",
        summary: en("Draws lines of equal height over surfaces, bodies and meshes, with their numbers."),
        when: en("To read the shape of a panel, a dished floor or a scan as on a map: how high it is where, where it is flat, where it falls steeply."),
        steps: &[
            en("Open the Analyses menu in ANALYSIS and click Height Lines. The dialog opens with its Elements box."),
            en("Click the surfaces, bodies or meshes. Optionally click a plane, a planar face or a line for the way up. Type the Spacing. Read the lines; close with OK or Cancel."),
        ],
        inputs: &[
            en("Direction: the way up, the z axis when empty. Heights are counted from a picked plane, else from the part origin. Spacing: from one line to the next."),
        ],
        creates: KEPT,
        shortcuts: en("Esc closes the analysis."),
        tips: en("Every fifth line is red. Up to twelve lines each has its height beside it, more only every fifth. On surfaces the lines are those of the exact shape, on a mesh those of its triangles. Over 500 lines are refused. A drawing does not show them: Intersection with planes makes curves of them."),
        dev: Dev {
            code: "commands::skin_check::SkinCheckCommand",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "kept: FeatureKind::SurfaceCheck(SurfaceCheck { skin, .. }); shown: Overlay",
            kernel: "judge::heights::height_lines",
            tests: &[
                "crates/kangal-kernel/src/judge/heights.rs::tests::a_ball_has_circles_of_known_radius",
                "crates/kangal-commands/tests/surface/session_height_lines_tests.rs::a_roof_and_a_scan_have_lines_of_equal_height",
            ],
            notes: NOTES,
        },
    },
];
