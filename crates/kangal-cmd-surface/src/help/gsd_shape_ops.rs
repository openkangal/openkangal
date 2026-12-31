// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Offset, Variable Offset, Rough Offset, Extrapolate and
//! Blend of Surface Design
//! (docs/design/gsd-offset-extrapolate-blend.md).

use super::{en, Dev, ToolHelp};

const FILES: &[&str] = &[
    "crates/kangal-cmd-surface/src/commands/surface_ops.rs",
    "crates/kangal-model/src/surface_ops.rs",
    "crates/kangal-kernel/src/gsd_ops/mod.rs",
];

const NOTES: &[&str] = &[
    "docs/design/gsd-offset-extrapolate-blend.md",
    "docs/design/match-and-fill.md",
];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "gsd_offset",
        summary: en("Makes a surface at a constant distance from another along its normals, on one side or both, optionally with faces left out."),
        when: en("For the inner skin of a moulded housing, a clearance surface, the second wall of a thin part drawn as surfaces."),
        steps: &[
            en("Choose Surface Design in the workbench switcher, open the Offsets menu in SURFACES and click Offset. The Offset Surface Definition dialog opens at once with its Surface box."),
            en("Click the surface (a click on one of its faces takes the whole surface). Type the Offset; check Reverse direction for the other side, or Both sides for two results. Optionally click the Sub-elements to remove box and the faces to leave out. Press OK."),
        ],
        inputs: &[
            en("Surface: a surface result, a face of a solid or a sheet, with or without sharp edges between its faces."),
            en("Offset (mm), Reverse direction, Both sides. Sub-elements to remove: faces of the surface; what is left must stay in one piece."),
        ],
        creates: en("A SurfaceOffset feature (Offset.1, ...) whose result is a sheet, in the geometrical set in work, else the last set, else a new one. One undo step."),
        shortcuts: en("Double-click Offset.1 to redefine it. Offset is a parameter."),
        tips: en("Planes, cylinders, cones, spheres and tori are offset exactly; free-form faces are refitted within a tenth of the modelling tolerance. The offset must stay smaller than the smallest radius of curvature on the concave side, else the surface would fold; nor may it run into another part of itself. The faces in the way are drawn highlighted, the worst place gets a point, the note says about how large an offset goes, and Leave these faces out takes them out of the result. At a sharp edge the moved faces run on, or are cut back, to where they meet; where they do not meet any more the offset is refused."),
        dev: Dev {
            code: "commands::surface_ops::SurfaceOpCommand (SurfaceOp::Offset(OffsetMode::Offset)); surface_ops::offset",
            files: FILES,
            events: "run, pick, set_field, press f_offset_leave_out, ok",
            data: "FeatureKind::SurfaceOffset(GsdOffset { mode, surface, distance, reversed, both_sides, removed, parts, deviation })",
            kernel: "gsd_ops::offset_sheet (FaceOffset::Constant); gsd_ops::folds; shell::offset_surface; bspline approximate",
            tests: &[
                "crates/kangal-commands/tests/surface/session_surface_ops_tests.rs::an_offset_housing_skin_with_a_face_removed",
                "crates/kangal-commands/tests/surface/session_cut_pieces_tests.rs::faces_an_offset_cannot_follow_are_left_out_by_one_press",
                "crates/kangal-kernel/src/gsd_ops/tests_folds.rs::a_wave_is_marked_beyond_its_least_radius_and_not_before",
                "crates/kangal-kernel/src/gsd_ops/tests.rs::an_offset_housing_skin_keeps_its_distance",
                "crates/kangal-commands/tests/surface/session_surface_ops_tests.rs::a_box_of_walls_is_offset_with_its_corners",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_variable_offset",
        summary: en("Offsets a surface by distances that change from face to face: faces with their own offset, the faces between them following smoothly."),
        when: en("For a skin thicker on one wall than another, with the blend faces between them carrying the change."),
        steps: &[
            en("Open the Offsets menu in SURFACES and click Variable Offset. The Variable Offset Definition dialog opens with its Surface box."),
            en("Click the surface, type the Offset every face gets by default, then click the Variable faces box and the faces that differ. For each face (Face number), uncheck Variable and type its Face offset, or leave it Variable so it follows its neighbours. Press OK."),
        ],
        inputs: &[
            en("Surface: a surface result or a sheet, tangent continuous. Offset (mm): the faces not listed. Variable faces: faces of the surface, each Variable or with its own Face offset."),
            en("Along curve (optional): the offset changes along this curve instead of from face to face. It runs from Offset at the curve's start to Offset at the end, evenly or as an S, or as a Law feature giving a length says. Every place of the surface takes the offset of the nearest place of the curve."),
            en("Over the plies of (optional): a Layup on this surface, clicked in the tree. The offset is then a smooth face over its plies: it bends as little as it can and goes through the middle of every step, half a ply off at most. Offset comes on top. Lay the next layup on this face, as the upper skin of a sandwich on its core. For surfaces of one face that do not close round."),
        ],
        creates: en("A SurfaceOffset feature (VarOffset.1, ...) in the Variable mode, a sheet. One undo step."),
        shortcuts: en("Double-click VarOffset.1 to redefine it. Offset and the offset at the end are parameters."),
        tips: en("A variable face takes, at every point, the distances of the fixed faces around it weighted by how near their edges are, so it meets each neighbour at that neighbour's offset. A variable face must touch a fixed one, and two fixed faces with different offsets must not meet. Variable faces are refitted within a tenth of the modelling tolerance."),
        dev: Dev {
            code: "commands::surface_ops::SurfaceOpCommand (SurfaceOp::Offset(OffsetMode::Variable)); surface_ops::offset",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "FeatureKind::SurfaceOffset(GsdOffset { mode: Variable, parts: [OffsetPart { face, variable, distance }], along: OffsetLaw { along, law, end, by }, over })",
            kernel: "gsd_ops::offset_sheet (FaceOffset::Variable), offset_sheet_by; kangal_layup::top::Top; bspline approximate",
            tests: &[
                "crates/kangal-commands/tests/surface/session_surface_ops_tests.rs::a_variable_offset_and_a_rough_offset",
                "crates/kangal-kernel/src/gsd_ops/tests.rs::a_variable_offset_follows_its_fixed_neighbours",
                "crates/kangal-kernel/src/gsd_ops/tests.rs::an_offset_follows_a_distance_of_the_place",
                "crates/kangal-commands/tests/surface/session_curve_options_tests.rs::an_offset_grows_along_an_edge",
                "crates/kangal-commands/tests/surface/session_ply_groups_tests.rs::a_second_layup_lies_on_the_first_one",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_rough_offset",
        summary: en("Offsets a surface approximately, within a deviation: faces are refitted and sewn again, so sharp edges and small details do not stop it."),
        when: en("For a clearance or tooling surface where a few tenths do not matter, or a skin with sharp edges a plain Offset refuses."),
        steps: &[
            en("Open the Offsets menu in SURFACES and click Rough Offset. The Rough Offset Surface Definition dialog opens with its Surface box."),
            en("Click the surface, type the Offset and the Deviation (mm), check Reverse direction or Both sides if needed. Press OK."),
        ],
        inputs: &[
            en("Surface: a surface result, a face of a solid or a sheet. Offset (mm), Deviation (mm, more than zero), Reverse direction, Both sides."),
        ],
        creates: en("A SurfaceOffset feature (RoughOffset.1, ...) in the Rough mode, a sheet. One undo step."),
        shortcuts: en("Double-click RoughOffset.1 to redefine it. Offset and Deviation are parameters."),
        tips: en("Every face is offset on its own and the pieces are sewn back within the gap they leave (capped at the largest join distance); at a sharp convex edge the pieces part, which a rough offset closes only within that cap. The result stays within the deviation of the exact offset where an exact offset exists."),
        dev: Dev {
            code: "commands::surface_ops::SurfaceOpCommand (SurfaceOp::Offset(OffsetMode::Rough)); surface_ops::offset",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "FeatureKind::SurfaceOffset(GsdOffset { mode: Rough, deviation, .. })",
            kernel: "gsd_ops::offset_sheet (deviation); heal::heal",
            tests: &[
                "crates/kangal-commands/tests/surface/session_surface_ops_tests.rs::a_variable_offset_and_a_rough_offset",
                "crates/kangal-kernel/src/gsd_ops/tests.rs::a_rough_offset_stays_within_its_deviation",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_extrapolate",
        summary: en("Grows a surface past its boundary edges, or a curve past its end, by a length or up to a plane or a surface, tangent or curvature continuous."),
        when: en("To make a surface overlap another before a trim or split, to run a curve on until it meets a plane, to extend a draft wall past a parting line."),
        steps: &[
            en("Choose Surface Design, click Extrapolate in OPERATIONS. The Extrapolate Definition dialog opens with its Boundary box."),
            en("Click the boundary edges of the surface (the Extrapolated box takes the surface) or the end point of a curve and then the curve. Choose the Limit type: Length and type it, or Up to element and click a plane. Choose the Continuity, the Extremities and Assemble result. Press OK."),
        ],
        inputs: &[
            en("Boundary: free edges of a surface (several at once), or a point at an end of a curve. Extrapolated: the surface or curve."),
            en("Limit type: Length (mm) or Up to element (a plane, a planar face or a surface, which must reach past the extension on both sides). Continuity: Tangency or Curvature. Bend, with Curvature: As at the boundary, Fading to straight, or As it goes on by itself. Extremities: Tangent or Normal. Assemble result."),
        ],
        creates: en("An Extrapolate feature (Extrapol.1, ...) whose result is a sheet or a wire, in the geometrical set in work. One undo step."),
        shortcuts: en("Double-click Extrapol.1 to redefine it. Length is a parameter."),
        tips: en("With Tangency the surface goes on straight along its tangent across the edge; with Curvature it follows the normal curvature at the edge: along a circular arc, with a bend that fades out over the length, or as the surface goes on by itself (a free-form one only by a third of its last span). Assemble result joins the extension to the input as one surface; unchecked, the result is the extension alone. A curve is extended along its tangent line, or its osculating circle with Curvature. A curved face of a surface stands for the whole surface."),
        dev: Dev {
            code: "commands::surface_ops::SurfaceOpCommand (SurfaceOp::Extrapolate); surface_ops::extrapolate",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "FeatureKind::Extrapolate(GsdExtrapolate { boundary, extrapolated, limit, length, up_to, continuity, bend, normal_extremities, assemble })",
            kernel: "gsd_ops::{extrapolate_sheet, extrapolate_curve}; sew::join",
            tests: &[
                "crates/kangal-commands/tests/surface/session_surface_ops_tests.rs::extrapolate_a_surface_edge_and_a_curve_end",
                "crates/kangal-kernel/src/gsd_ops/tests.rs::extrapolating_a_sheet_by_length_and_up_to_a_plane",
                "crates/kangal-kernel/src/gsd_ops/tests.rs::a_curve_extrapolated_tangent_and_by_curvature",
                "crates/kangal-kernel/src/gsd_ops/tests_up_to.rs::a_wall_goes_up_to_a_vault",
                "crates/kangal-kernel/src/gsd_ops/tests_run_on.rs::a_bend_that_fades_out",
                "crates/kangal-kernel/src/gsd_ops/tests_run_on.rs::a_free_surface_goes_on_by_itself",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_blend",
        summary: en("Makes the surface between two curves, each optionally on a support surface it leaves with point, tangency or curvature continuity."),
        when: en("For the shoulder between a bottle body and its neck, a transition between two surface edges, a bridge across a gap."),
        steps: &[
            en("Choose Surface Design, click Blend in SURFACES. The Blend Definition dialog opens with its boxes."),
            en("Click the First curve, then its First support (optional), the Second curve and the Second support. An edge of a surface brings that surface as its support: two edges fill all four boxes. Choose each side's Continuity and Tension; check Reverse first or second side if the blend leaves the wrong way. For closed curves, optionally click the closing points. Press OK."),
        ],
        inputs: &[
            en("First and Second curve: edges, curves or sketches, both open or both closed. Supports (optional): surfaces the curves lie on; needed for Tangency and Curvature."),
            en("Continuity per side: Point, Tangency, Curvature. Tension per side (more than zero, 1 by default); along the curve it is Constant, or runs Linear or S type to the tension at the end, on closed curves there and back. Reverse side. Closing points on closed curves."),
            en("Rate of curvature (with Curvature): the change of the bend goes over without a break as well, for highlights without a kink in their flow. Bulge: 0 as the tension gives it; more, and the blend runs on longer before it turns, less, and it turns at once. Start and End along the border: the blend's border goes on along the one its support has at that end instead of leaving square to the curve."),
            en("First and Second coupled points (optional): a point of one curve, then the point of the other it is joined to, as many pairs as needed. The clicks go from one box to the other."),
            en("Trim first support, Trim second support: the support loses its part on the blend's side of the curve, and what is left becomes one surface with the blend. The curve must run from border to border of the support, or be closed."),
        ],
        creates: en("A Blend feature (Blend.1, ...) whose result is a sheet, in the geometrical set in work. A support it trims is hidden. One undo step."),
        shortcuts: en("Double-click Blend.1 to redefine it. First tension, Second tension and both bulges are parameters."),
        tips: en("The curves are coupled by length ratio, starting at the closing points on closed curves; coupled points override it and the surface runs smoothly between them. With Tangency the blend leaves each support across the curve, inside the support's tangent plane; with Curvature it also takes the support's normal curvature there. A larger tension pulls the blend longer along the support before it turns. Not offered yet: couplings found by themselves at vertices or corners."),
        dev: Dev {
            code: "commands::surface_ops::SurfaceOpCommand (SurfaceOp::Blend); surface_ops::blend",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "FeatureKind::Blend(GsdBlend { first, second: BlendEnd { curve, support, continuity, tension, flip, closing, trim, coupled, tension_law, tension_end, rate, bulge, led } })",
            kernel: "gsd_ops::{blend, blend_trimmed}; gsd_surface::grid_sheet",
            tests: &[
                "crates/kangal-commands/tests/surface/session_surface_ops_tests.rs::a_blend_from_bottle_shoulder_to_neck",
                "crates/kangal-commands/tests/surface/session_blend_trim_tests.rs::a_spout_blended_into_a_tank_takes_the_disc_out",
                "crates/kangal-kernel/src/gsd_ops/tests_blend_trim.rs::a_blend_round_a_hole_takes_the_discs_out",
                "crates/kangal-kernel/src/gsd_ops/tests.rs::a_bottle_shoulder_blend_meets_both_supports",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_draft_analysis",
        summary: en("Colours surfaces and solids by their draft angle to a pulling direction: enough draft one way, enough the other way, too little between."),
        when: en("Before making a mould or a casting pattern: to see which walls release from the tool and which need more draft."),
        steps: &[
            en("Choose Surface Design, open the Analyses menu in ANALYSIS and click Draft Analysis. The dialog opens with its Elements box."),
            en("Click the surfaces or bodies to analyse (a second click takes one out). Optionally click the Pulling direction box and a plane, planar face or line; check Reverse direction. Type the Draft angle the walls need. Read the smallest and largest draft; close with OK or Cancel."),
        ],
        inputs: &[
            en("Elements: surfaces, curves or bodies (a click on a face takes its whole element). Pulling direction: the z axis when empty. Draft angle: the angle a wall needs."),
        ],
        creates: en("Nothing: the colours show while the dialog is open (green: at least the draft angle along the pull, blue: at least that against it, red: between). With Keep in the tree OK adds a SurfaceCheck feature that holds what is looked at and how; it is drawn all the time and follows every change unless Show while the shape changes is off. Hide/Show turns the drawing off and on; double-click it to change it."),
        shortcuts: en("Esc closes the analysis."),
        tips: en("The draft at a point is the angle between the surface and the pulling direction, signed by the side the surface faces. The colours are computed at the corners of the display mesh, so a band edge is as fine as the mesh. Rest the cursor on the surface to read the draft there, exact and not from the mesh."),
        dev: Dev {
            code: "commands::surface_analysis::AnalysisCommand (Analysis::Draft)",
            files: &["crates/kangal-cmd-surface/src/commands/surface_analysis.rs", "crates/kangal-kernel/src/gsd_ops/analysis.rs"],
            events: "run, pick, set_field, ok",
            data: "kept: FeatureKind::SurfaceCheck(SurfaceCheck); shown: Overlay (shaded)",
            kernel: "gsd_ops::analysis::draft_angle",
            tests: &[
                "crates/kangal-commands/tests/surface/session_surface_ops_tests.rs::the_analyses_read_a_drafted_housing",
                "crates/kangal-commands/tests/surface/session_analysis_values_tests.rs::an_analysis_is_kept_in_the_tree",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_curvature_analysis",
        summary: en("Colours surfaces by their curvature and draws the curvature comb (porcupine) of curves."),
        when: en("To check the smoothness of a styled surface, find flat or saddle areas, see where a curve's bending changes."),
        steps: &[
            en("Open the Analyses menu in ANALYSIS and click Curvature Analysis. Click the surfaces, curves or bodies. Choose the Type; for curves set the Comb scale and Comb density. Read the smallest radius; close with OK or Cancel."),
        ],
        inputs: &[
            en("Elements: surfaces, curves or bodies. Type: Gaussian, Mean, Minimum, Maximum; Smallest radius allowed (red where the surface bends more than the Radius allowed, for a ball cutter or a sheet that must not crack); Saddles (blue where it bends both ways); Waves (the smaller of both bends: nothing along a tube, so small waves of it show). Own range of the scale: the values at blue and red, to compare surfaces by the same colours. Comb scale (percent) and Comb density (teeth per curve)."),
        ],
        creates: en("Nothing: the colour map (blue lowest, red highest over the elements shown) and the combs show while the dialog is open. With Keep in the tree OK adds a SurfaceCheck feature that holds what is looked at and how; it is drawn all the time and follows every change unless Show while the shape changes is off. Hide/Show turns the drawing off and on; double-click it to change it."),
        shortcuts: en("Esc closes the analysis."),
        tips: en("The principal curvatures come from the first and second derivatives of each surface at the display mesh's corners, signed by the face's outward side. The smallest radius is searched for on the surfaces themselves, so it does not hang on how fine they are shown; a point marks its place. On curves the places bent most have their radius beside them and the places where the bend turns over have a point; both are counted. A face drawn together into a point has no value there, and faces of very many pieces are not searched to the end: both are counted where they occur. A comb's teeth point away from the bend, their length proportional to the curvature. Rest the cursor on the surface to read the curvature and the smallest radius there."),
        dev: Dev {
            code: "commands::surface_analysis::AnalysisCommand (Analysis::Curvature)",
            files: &["crates/kangal-cmd-surface/src/commands/surface_analysis.rs", "crates/kangal-kernel/src/gsd_ops/analysis.rs"],
            events: "run, pick, set_field, ok",
            data: "kept: FeatureKind::SurfaceCheck(SurfaceCheck); shown: Overlay (shaded, coloured)",
            kernel: "gsd_ops::analysis::{curvatures, porcupine}; gsd_ops::most_bent; curve_marks; bspline::shape::comb_lines",
            tests: &[
                "crates/kangal-commands/tests/surface/session_surface_ops_tests.rs::the_analyses_read_a_drafted_housing",
                "crates/kangal-kernel/src/gsd_ops/tests.rs::the_curvatures_of_a_cylinder_and_a_sphere",
                "crates/kangal-kernel/src/gsd_ops/tests_most_bent.rs::a_narrow_ripple_is_found",
                "crates/kangal-commands/tests/surface/session_analysis_values_tests.rs::the_most_bent_places_are_marked",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_connect_checker",
        summary: en("Checks how surfaces meet along their free edges: the largest distance, angle and jump of curvature between edges that come within a maximum gap."),
        when: en("Before a Join or a Sew: to find gaps, overlaps and kinks between surfaces that should meet."),
        steps: &[
            en("Open the Analyses menu in ANALYSIS and click Connect Checker. Click one surface (its own free edges are paired) or several (edges of different surfaces are paired). Type the Maximum gap. Check Internal edges for the edges faces of one element share, after a Join. Read the connections, the largest distance, angle and curvature jump; close with OK or Cancel."),
        ],
        inputs: &[
            en("Elements: surfaces or bodies. Maximum gap (mm): edges further apart are not a connection. Internal edges."),
            en("Show: Distance, Angle or Curvature jump, the reading the edges are coloured and labelled by. Show from: connections whose largest reading is below this are left out and not counted, so the bad ones stand alone. Limits: the most a joint may have of each reading; Joints over a limit counts those that have more, or that have a stretch out of reach."),
        ],
        creates: en("Nothing: each connection's edge is drawn in colour (blue at zero, red at the maximum gap, at 0.5 degree or at a jump of 100 %, or at its limit), its largest reading marked and labelled. With Keep in the tree OK adds a SurfaceCheck feature that holds what is looked at and how; it is drawn all the time and follows every change unless Show while the shape changes is off. Hide/Show turns the drawing off and on; double-click it to change it."),
        shortcuts: en("Esc closes the analysis."),
        tips: en("The angle is by how much the surface turns on its way across the edge: 0 where it goes straight on, 90 at the edge of a box, 180 where a sheet lies folded back on its neighbour, whichever way the normals point. Both ends of an edge are read, and the largest value is closed in on between the readings. Where two edges run beside each other further apart than the maximum gap, the stretch is drawn in pink with its length and widest gap; edges that touch only at a corner are no joint. The curvature jump is the difference of the curvatures across it over the larger one, 100 % where a flat face meets a round one. Not offered yet: an overlap check."),
        dev: Dev {
            code: "commands::surface_analysis::AnalysisCommand (Analysis::Connect)",
            files: &["crates/kangal-cmd-surface/src/commands/surface_analysis_connect.rs", "crates/kangal-kernel/src/gsd_ops/joints.rs"],
            events: "run, pick, set_field, ok",
            data: "kept: FeatureKind::SurfaceCheck(SurfaceCheck); shown: Overlay (coloured, lines, labels)",
            kernel: "gsd_ops::joints::{connections, joints}",
            tests: &[
                "crates/kangal-commands/tests/surface/session_surface_ops_tests.rs::the_analyses_read_a_drafted_housing",
                "crates/kangal-kernel/src/gsd_ops/tests.rs::a_gap_between_two_walls_is_found",
                "crates/kangal-kernel/src/gsd_ops/tests.rs::the_joints_of_a_sheet_read_their_angle_and_curvature",
                "crates/kangal-kernel/src/gsd_ops/tests_joints.rs::a_sheet_turned_about_an_edge_reads_by_how_much",
                "crates/kangal-commands/tests/surface/session_analysis_values_tests.rs::joints_are_held_against_limits",
            ],
            notes: NOTES,
        },
    },
];
