// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `gsd_shape_ops`: Offset (with Variable Offset and Rough Offset),
//! Extrapolate and Blend of Surface Design
//! (docs/design/gsd-offset-extrapolate-blend.md). Offset and Blend sit in
//! the SURFACES group of the SURFACE tab (the
//! Offset family and Blend); Extrapolate joins the OPERATIONS group.

use crate::commands::surface_analysis::{Analysis, AnalysisCommand};
use crate::commands::surface_ops::{SurfaceOp, SurfaceOpCommand};
use crate::registry::{Cmd, Factory, FeatureHooks, Group, Place, Registrar};
use crate::surface_ops::OffsetMode;
use crate::workbench::{Family, WorkbenchId::PartDesign as PD};

pub fn register(r: &mut Registrar) {
    let tools: [(&str, Factory); 5] = [
        ("gsd_offset", |_| {
            Box::new(SurfaceOpCommand::new(SurfaceOp::Offset(OffsetMode::Offset)))
        }),
        ("gsd_variable_offset", |_| {
            Box::new(SurfaceOpCommand::new(SurfaceOp::Offset(
                OffsetMode::Variable,
            )))
        }),
        ("gsd_rough_offset", |_| {
            Box::new(SurfaceOpCommand::new(SurfaceOp::Offset(OffsetMode::Rough)))
        }),
        ("gsd_blend", |_| {
            Box::new(SurfaceOpCommand::new(SurfaceOp::Blend))
        }),
        ("gsd_extrapolate", |_| {
            Box::new(SurfaceOpCommand::new(SurfaceOp::Extrapolate))
        }),
    ];
    for (id, factory) in tools {
        r.command(Cmd::new(id).on(PD).create(factory).order(1244));
    }
    // After Multi-sections Surface come the Offset family,
    // then Blend.
    r.item("tb_surfaces", 80, "gsd_offset");
    r.item("tb_surfaces", 81, "gsd_variable_offset");
    r.item("tb_surfaces", 82, "gsd_rough_offset");
    r.item("tb_surfaces", 90, "gsd_blend");
    r.family(
        "tb_surfaces",
        Family {
            name: "fam_gsd_offset",
            commands: &["gsd_offset", "gsd_variable_offset", "gsd_rough_offset"],
        },
    );
    // The operations end with the Extrapolate family.
    r.item("tb_gsd_operations", 45, "gsd_extrapolate");
    for (kind, command) in [
        ("SurfaceOffset", "gsd_offset"),
        ("Extrapolate", "gsd_extrapolate"),
        ("Blend", "gsd_blend"),
        ("SurfaceCheck", "gsd_draft_analysis"),
    ] {
        r.feature(FeatureHooks {
            kind,
            command: Some(command),
            tree_icon: command,
        });
    }
    // The analyses: one family, a group of its
    // own at the end of the SURFACE tab.
    let analyses: [(&str, Factory); 3] = [
        ("gsd_draft_analysis", |_| {
            Box::new(AnalysisCommand::new(Analysis::Draft))
        }),
        ("gsd_curvature_analysis", |_| {
            Box::new(AnalysisCommand::new(Analysis::Curvature))
        }),
        ("gsd_connect_checker", |_| {
            Box::new(AnalysisCommand::new(Analysis::Connect))
        }),
    ];
    for (id, factory) in analyses {
        r.command(Cmd::new(id).on(PD).create(factory).order(1250));
    }
    r.group(Group {
        name: "tb_gsd_analysis",
        place: Place::Ribbon(PD, "tab_surface"),
        order: 200,
        large: &["fam_gsd_analysis"],
        small: &[],
    });
    r.item("tb_gsd_analysis", 10, "gsd_draft_analysis");
    r.item("tb_gsd_analysis", 20, "gsd_curvature_analysis");
    r.item("tb_gsd_analysis", 30, "gsd_connect_checker");
    super::skin_check::register(r);
    r.family(
        "tb_gsd_analysis",
        Family {
            name: "fam_gsd_analysis",
            commands: &[
                "gsd_draft_analysis",
                "gsd_curvature_analysis",
                "gsd_connect_checker",
                "gsd_distance_analysis",
                "gsd_light_lines",
                "gsd_section_combs",
                "gsd_skin_checklist",
                "gsd_height_lines",
            ],
        },
    );
    r.help(crate::help::gsd_shape_ops::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, second language)`: English in both columns until there
/// is a translation.
const TEXT: &[(&str, &str, &str)] = &[
    ("tb_gsd_analysis", "ANALYSIS", "ANALYSIS"),
    ("fam_gsd_analysis", "Analyses", "Analyses"),
    ("gsd_draft_analysis", "Draft Analysis", "Draft Analysis"),
    (
        "gsd_draft_analysis_title",
        "Draft Analysis",
        "Draft Analysis",
    ),
    (
        "gsd_curvature_analysis",
        "Curvature Analysis",
        "Curvature Analysis",
    ),
    (
        "gsd_curvature_analysis_title",
        "Curvature Analysis",
        "Curvature Analysis",
    ),
    ("gsd_connect_checker", "Connect Checker", "Connect Checker"),
    (
        "gsd_connect_checker_title",
        "Connect Checker",
        "Connect Checker",
    ),
    ("f_an_elements", "Elements", "Elements"),
    ("f_an_direction", "Pulling direction", "Pulling direction"),
    ("f_an_reverse", "Reverse direction", "Reverse direction"),
    ("f_an_draft_limit", "Draft angle", "Draft angle"),
    ("f_an_draft_min", "Smallest draft", "Smallest draft"),
    ("f_an_draft_max", "Largest draft", "Largest draft"),
    ("f_an_curvature_type", "Type", "Type"),
    ("opt_an_gaussian", "Gaussian", "Gaussian"),
    ("opt_an_mean", "Mean", "Mean"),
    ("opt_an_minimum", "Minimum", "Minimum"),
    ("opt_an_maximum", "Maximum", "Maximum"),
    ("f_an_comb_scale", "Comb scale (%)", "Comb scale (%)"),
    ("f_an_comb_density", "Comb density", "Comb density"),
    ("f_an_min_radius", "Smallest radius", "Smallest radius"),
    ("f_an_max_gap", "Maximum gap", "Maximum gap"),
    ("f_an_connections", "Connections", "Connections"),
    ("f_an_gap_max", "Largest distance", "Largest distance"),
    ("f_an_angle_max", "Largest angle", "Largest angle"),
    (
        "f_an_jump_max",
        "Largest curvature jump (%)",
        "Largest curvature jump (%)",
    ),
    ("f_an_internal", "Internal edges", "Internal edges"),
    ("f_an_show", "Show", "Show"),
    ("opt_an_distance", "Distance", "Distance"),
    ("opt_an_angle", "Angle", "Angle"),
    ("opt_an_jump", "Curvature jump", "Curvature jump"),
    ("an_none", "-", "-"),
    (
        "prompt_an_elements",
        "Select the surfaces, curves or bodies to analyse (a second click takes one out)",
        "Select the surfaces, curves or bodies to analyse (a second click takes one out)",
    ),
    (
        "prompt_an_direction",
        "Select the pulling direction: a plane, a planar face or a line (the z axis when empty)",
        "Select the pulling direction: a plane, a planar face or a line (the z axis when empty)",
    ),
    (
        "prompt_an_connect",
        "Select the surfaces whose connections to check: one for its own edges, or several",
        "Select the surfaces whose connections to check: one for its own edges, or several",
    ),
    ("f_an_keep", "Keep in the tree", "Keep in the tree"),
    (
        "f_an_shown",
        "Show while the shape changes",
        "Show while the shape changes",
    ),
    (
        "err_an_keep_empty",
        "Select what the kept analysis looks at",
        "Select what the kept analysis looks at",
    ),
    ("fam_gsd_offset", "Offsets", "Offsets"),
    ("gsd_offset", "Offset", "Offset"),
    (
        "gsd_offset_title",
        "Offset Surface Definition",
        "Offset Surface Definition",
    ),
    ("gsd_variable_offset", "Variable Offset", "Variable Offset"),
    (
        "gsd_variable_offset_title",
        "Variable Offset Definition",
        "Variable Offset Definition",
    ),
    ("gsd_rough_offset", "Rough Offset", "Rough Offset"),
    (
        "gsd_rough_offset_title",
        "Rough Offset Surface Definition",
        "Rough Offset Surface Definition",
    ),
    ("f_offset_surface", "Surface", "Surface"),
    (
        "f_offset_removed",
        "Sub-elements to remove",
        "Sub-elements to remove",
    ),
    ("f_offset_faces", "Variable faces", "Variable faces"),
    ("f_offset_distance", "Offset", "Offset"),
    ("f_offset_along", "Along curve", "Along curve"),
    ("f_offset_by", "Law feature", "Law feature"),
    ("f_offset_over", "Over the plies of (optional)", ""),
    ("prompt_offset_over", "Select a layup on this surface in the tree: the offset is a smooth face over its plies", ""),
    ("err_offset_over", "Select a Layup in the tree", ""),
    ("f_offset_law", "Runs", "Runs"),
    ("f_offset_end", "Offset at the end", "Offset at the end"),
    ("f_offset_deviation", "Deviation", "Deviation"),
    ("f_offset_part", "Face", "Face"),
    (
        "f_offset_part_variable",
        "Variable (follows its neighbours)",
        "Variable (follows its neighbours)",
    ),
    ("f_offset_part_distance", "Face offset", "Face offset"),
    ("f_offset_reverse", "Reverse direction", "Reverse direction"),
    ("f_offset_both", "Both sides", "Both sides"),
    ("opt_offset_constant", "Constant", "Constant"),
    ("opt_offset_variable", "Variable", "Variable"),
    ("opt_offset_rough", "Rough", "Rough"),
    (
        "prompt_offset_surface",
        "Select the surface to offset",
        "Select the surface to offset",
    ),
    (
        "prompt_offset_removed",
        "Select the faces to leave out (a second click takes one out)",
        "Select the faces to leave out (a second click takes one out)",
    ),
    (
        "prompt_offset_faces",
        "Select the faces whose offset varies or is set apart",
        "Select the faces whose offset varies or is set apart",
    ),
    (
        "prompt_offset_along",
        "Select the curve the offset changes along (optional)",
        "Select the curve the offset changes along (optional)",
    ),
    (
        "err_offset_along",
        "The offset can change only along one joined curve",
        "The offset can change only along one joined curve",
    ),
    (
        "err_offset_not_surface",
        "The input is not a surface: select a surface or a face",
        "The input is not a surface: select a surface or a face",
    ),
    (
        "err_offset_removed_face",
        "A sub-element to remove is not a face of the surface",
        "A sub-element to remove is not a face of the surface",
    ),
    (
        "err_offset_all_removed",
        "Every face is removed: nothing is left to offset",
        "Every face is removed: nothing is left to offset",
    ),
    (
        "err_offset_removed_split",
        "Removing these faces leaves the surface in pieces: offset each piece on its own",
        "Removing these faces leaves the surface in pieces: offset each piece on its own",
    ),
    (
        "err_offset_part_face",
        "A variable face is not a face of the surface",
        "A variable face is not a face of the surface",
    ),
    (
        "err_offset_value",
        "The offset is zero or not a number",
        "The offset is zero or not a number",
    ),
    (
        "err_offset_deviation",
        "The deviation must be more than zero",
        "The deviation must be more than zero",
    ),
    (
        "err_offset_sharp",
        "The surface has a sharp edge between faces: with a variable face it cannot be offset. Give every face a fixed offset, or remove a face",
        "The surface has a sharp edge between faces: with a variable face it cannot be offset. Give every face a fixed offset, or remove a face",
    ),
    (
        "err_offset_corners",
        "The surface has sharp edges, and moved this far its faces do not meet along all of them: take a smaller offset, or remove the faces in the way",
        "",
    ),
    (
        "err_offset_jump",
        "Two faces with different fixed offsets meet: make one of them variable",
        "Two faces with different fixed offsets meet: make one of them variable",
    ),
    (
        "err_offset_isolated",
        "A variable face touches no face with a fixed offset",
        "A variable face touches no face with a fixed offset",
    ),
    (
        "err_offset_curvature",
        "The offset folds: it is larger than a radius of the surface, or runs into another part of it",
        "The offset folds: it is larger than a radius of the surface, or runs into another part of it",
    ),
    (
        "offset_folds_goes",
        "the largest offset that goes is about",
        "the largest offset that goes is about",
    ),
    (
        "warn_offset_meets",
        "The offset runs into another part of itself",
        "The offset runs into another part of itself",
    ),
    (
        "f_offset_leave_out",
        "Leave these faces out",
        "Leave these faces out",
    ),
    ("gsd_extrapolate", "Extrapolate", "Extrapolate"),
    (
        "gsd_extrapolate_title",
        "Extrapolate Definition",
        "Extrapolate Definition",
    ),
    ("f_extrapolate_boundary", "Boundary", "Boundary"),
    ("f_extrapolate_extrapolated", "Extrapolated", "Extrapolated"),
    ("f_extrapolate_limit", "Limit type", "Limit type"),
    ("f_extrapolate_length", "Length", "Length"),
    ("f_extrapolate_up_to", "Up to", "Up to"),
    ("f_extrapolate_continuity", "Continuity", "Continuity"),
    ("f_extrapolate_bend", "Bend", ""),
    ("opt_extrapolate_bend_even", "As at the boundary", ""),
    ("opt_extrapolate_bend_fading", "Fading to straight", ""),
    ("opt_extrapolate_bend_own", "As it goes on by itself", ""),
    (
        "err_extrapolate_too_far",
        "A free-form shape goes on by itself for a short way only: a third of its last span, and not where it bends much more there. Take a shorter length, or let the bend fade out",
        "",
    ),
    ("f_extrapolate_extremities", "Extremities", "Extremities"),
    (
        "f_extrapolate_assemble",
        "Assemble result",
        "Assemble result",
    ),
    ("opt_extrapolate_length", "Length", "Length"),
    ("opt_extrapolate_up_to", "Up to element", "Up to element"),
    ("opt_extremities_tangent", "Tangent", "Tangent"),
    ("opt_extremities_normal", "Normal", "Normal"),
    (
        "prompt_extrapolate_boundary",
        "Select the boundary edges of the surface, or the end point of the curve",
        "Select the boundary edges of the surface, or the end point of the curve",
    ),
    (
        "prompt_extrapolate_extrapolated",
        "Select the surface or curve to extrapolate",
        "Select the surface or curve to extrapolate",
    ),
    (
        "prompt_extrapolate_up_to",
        "Select the plane, face or surface to extrapolate up to",
        "Select the plane, face or surface to extrapolate up to",
    ),
    (
        "err_extrapolate_not_boundary",
        "A boundary edge is not a free edge of the surface",
        "A boundary edge is not a free edge of the surface",
    ),
    (
        "err_extrapolate_unreached",
        "The extrapolation does not reach the Up to element",
        "The extrapolation does not reach the Up to element",
    ),
    (
        "err_extrapolate_no_end",
        "The curve has no free end: it is closed",
        "The curve has no free end: it is closed",
    ),
    (
        "err_extrapolate_length",
        "The length must be more than zero",
        "The length must be more than zero",
    ),
    (
        "err_extrapolate_up_to",
        "The Up to element is not a plane, a face or a surface",
        "The Up to element is not a plane, a face or a surface",
    ),
    (
        "err_extrapolate_one_end",
        "A curve is extrapolated from one end point at a time",
        "A curve is extrapolated from one end point at a time",
    ),
    (
        "err_extrapolate_boundary",
        "Select boundary edges of the surface, or a point at an end of the curve",
        "Select boundary edges of the surface, or a point at an end of the curve",
    ),
    ("gsd_blend", "Blend", "Blend"),
    ("gsd_blend_title", "Blend Definition", "Blend Definition"),
    ("f_blend_curve1", "First curve", "First curve"),
    ("f_blend_support1", "First support", "First support"),
    ("f_blend_curve2", "Second curve", "Second curve"),
    ("f_blend_support2", "Second support", "Second support"),
    (
        "f_blend_closing1",
        "First closing point",
        "First closing point",
    ),
    (
        "f_blend_closing2",
        "Second closing point",
        "Second closing point",
    ),
    (
        "f_blend_coupled1",
        "First coupled points",
        "First coupled points",
    ),
    (
        "f_blend_coupled2",
        "Second coupled points",
        "Second coupled points",
    ),
    (
        "f_blend_continuity1",
        "First continuity",
        "First continuity",
    ),
    (
        "f_blend_continuity2",
        "Second continuity",
        "Second continuity",
    ),
    ("f_blend_tension1", "First tension", "First tension"),
    ("f_blend_tension2", "Second tension", "Second tension"),
    (
        "f_blend_tension_law1",
        "First tension along the curve",
        "First tension along the curve",
    ),
    (
        "f_blend_tension_law2",
        "Second tension along the curve",
        "Second tension along the curve",
    ),
    (
        "f_blend_end_tension1",
        "First tension at the end",
        "First tension at the end",
    ),
    (
        "f_blend_end_tension2",
        "Second tension at the end",
        "Second tension at the end",
    ),
    (
        "f_blend_rate1",
        "First rate of curvature",
        "First rate of curvature",
    ),
    (
        "f_blend_rate2",
        "Second rate of curvature",
        "Second rate of curvature",
    ),
    (
        "f_blend_bulge1",
        "First bulge",
        "First bulge",
    ),
    (
        "f_blend_bulge2",
        "Second bulge",
        "Second bulge",
    ),
    (
        "f_blend_led_start1",
        "First start along the border",
        "First start along the border",
    ),
    (
        "f_blend_led_start2",
        "Second start along the border",
        "Second start along the border",
    ),
    (
        "f_blend_led_end1",
        "First end along the border",
        "First end along the border",
    ),
    (
        "f_blend_led_end2",
        "Second end along the border",
        "Second end along the border",
    ),
    (
        "err_blend_no_border",
        "The support has no border at that end of the curve to go on along, or it runs within 20 degrees of the curve",
        "The support has no border at that end of the curve to go on along, or it runs within 20 degrees of the curve",
    ),
    ("f_blend_flip1", "Reverse first side", "Reverse first side"),
    (
        "f_blend_flip2",
        "Reverse second side",
        "Reverse second side",
    ),
    ("f_blend_trim1", "Trim first support", "Trim first support"),
    (
        "f_blend_trim2",
        "Trim second support",
        "Trim second support",
    ),
    (
        "err_blend_trim_support",
        "A support to be trimmed is missing",
        "A support to be trimmed is missing",
    ),
    (
        "err_blend_trim_ends",
        "The curve ends inside its support: to trim it, the curve must run from border to border",
        "The curve ends inside its support: to trim it, the curve must run from border to border",
    ),
    (
        "err_blend_trim_cut",
        "The support cannot be cut along the curve",
        "The support cannot be cut along the curve",
    ),
    (
        "err_blend_trim_join",
        "The blend and what is left of its supports do not join",
        "The blend and what is left of its supports do not join",
    ),
    ("opt_cont_point", "Point", "Point"),
    ("opt_cont_tangent", "Tangency", "Tangency"),
    ("opt_cont_curvature", "Curvature", "Curvature"),
    (
        "prompt_blend_curve",
        "Select the curve the blend starts from: an edge, a curve or a sketch",
        "Select the curve the blend starts from: an edge, a curve or a sketch",
    ),
    (
        "prompt_blend_support",
        "Select the support surface the curve lies on (optional)",
        "Select the support surface the curve lies on (optional)",
    ),
    (
        "prompt_blend_closing",
        "Select the closing point on the closed curve (optional)",
        "Select the closing point on the closed curve (optional)",
    ),
    (
        "prompt_blend_coupled",
        "Select a point of the first curve, then the point of the second it is joined to",
        "Select a point of the first curve, then the point of the second it is joined to",
    ),
    (
        "err_blend_coupled_count",
        "Every coupled point needs its partner: as many points on one curve as on the other",
        "Every coupled point needs its partner: as many points on one curve as on the other",
    ),
    (
        "err_blend_coupling",
        "The coupled points cross: along both curves they must come in the same order",
        "The coupled points cross: along both curves they must come in the same order",
    ),
    (
        "err_blend_support",
        "Tangency and curvature continuity need a support surface",
        "Tangency and curvature continuity need a support surface",
    ),
    (
        "err_blend_off_support",
        "The curve does not lie on its support",
        "The curve does not lie on its support",
    ),
    (
        "err_blend_mixed",
        "One curve is closed and the other open: both must be closed or both open",
        "One curve is closed and the other open: both must be closed or both open",
    ),
    (
        "err_blend_tension",
        "A tension must be more than zero",
        "A tension must be more than zero",
    ),
    (
        "err_blend_degenerate",
        "The two curves touch or the blend folds: move a curve or change a tension",
        "The two curves touch or the blend folds: move a curve or change a tension",
    ),
    (
        "err_blend_curve",
        "A blend curve must be a curve: a wire, an edge or a sketch",
        "A blend curve must be a curve: a wire, an edge or a sketch",
    ),
];
