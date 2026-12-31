// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `gsd_wire_ops`: the second wireframe set of Surface Design
//! (docs/design/gsd-wireframe-2.md) and Part Design's Sew Surface
//! (docs/design/sew-surface.md).
//!
//! On the SURFACE tab the tools join the WIREFRAME group by
//! family: Spiral and Spine in the Spline family (module
//! generative_shape_design), Parallel Curve and 3D Curve Offset as the
//! curve offsets, Combine and Reflect Line, the isoparametric curve, and
//! Extremum with Extremum Polar. Sew Surface sits in SURFACE-BASED on the
//! SOLID tab, in the group's menu beside Thick Surface and Close Surface.

use crate::commands::gsd_wire::{GsdWireCommand, WireTool};
use crate::registry::{Cmd, Factory, FeatureHooks, Registrar};
use crate::workbench::{Family, WorkbenchId::PartDesign as PD};

pub fn register(r: &mut Registrar) {
    let tools: [(&str, Factory); 8] = [
        ("gsd_spiral", |_| {
            Box::new(GsdWireCommand::new(WireTool::Spiral))
        }),
        ("gsd_spine", |_| {
            Box::new(GsdWireCommand::new(WireTool::Spine))
        }),
        ("gsd_curve_offset_3d", |_| {
            Box::new(GsdWireCommand::new(WireTool::CurveOffset))
        }),
        ("gsd_combine", |_| {
            Box::new(GsdWireCommand::new(WireTool::Combine))
        }),
        ("gsd_reflect_line", |_| {
            Box::new(GsdWireCommand::new(WireTool::ReflectLine))
        }),
        ("gsd_isoparametric", |_| {
            Box::new(GsdWireCommand::new(WireTool::IsoCurve))
        }),
        ("gsd_extremum", |_| {
            Box::new(GsdWireCommand::new(WireTool::Extremum))
        }),
        ("gsd_extremum_polar", |_| {
            Box::new(GsdWireCommand::new(WireTool::ExtremumPolar))
        }),
    ];
    for (id, factory) in tools {
        r.command(Cmd::new(id).on(PD).create(factory).order(1246));
    }
    r.item("tb_wireframe", 25, "gsd_spiral");
    r.item("tb_wireframe", 25, "gsd_spine");
    r.item("tb_wireframe", 27, "gsd_curve_offset_3d");
    r.item("tb_wireframe", 42, "gsd_combine");
    r.item("tb_wireframe", 43, "gsd_reflect_line");
    r.item("tb_wireframe", 44, "gsd_isoparametric");
    r.item("tb_wireframe", 46, "gsd_extremum");
    r.item("tb_wireframe", 47, "gsd_extremum_polar");
    r.family(
        "tb_wireframe",
        Family {
            name: "fam_gsd_curve_offsets",
            commands: &["gsd_parallel", "gsd_curve_offset_3d"],
        },
    );
    r.family(
        "tb_wireframe",
        Family {
            name: "fam_gsd_combine",
            commands: &["gsd_combine", "gsd_reflect_line"],
        },
    );
    r.family(
        "tb_wireframe",
        Family {
            name: "fam_gsd_derived",
            commands: &["gsd_isoparametric", "gsd_develop", "gsd_curve_smooth"],
        },
    );
    r.family(
        "tb_wireframe",
        Family {
            name: "fam_gsd_extremum",
            commands: &["gsd_extremum", "gsd_extremum_polar"],
        },
    );
    // Sew Surface: after Close Surface among the surface-based features.
    r.command(
        Cmd::new("pd_sew_surface")
            .on(PD)
            .create(|_| Box::new(crate::commands::SewSurfaceCommand::default()))
            .order(948),
    );
    r.item("tb_surface_based", 40, "pd_sew_surface");
    for (kind, command) in [
        ("CurveOffset3D", "gsd_curve_offset_3d"),
        ("Combine", "gsd_combine"),
        ("ReflectLine", "gsd_reflect_line"),
        ("Spine", "gsd_spine"),
        ("IsoCurve", "gsd_isoparametric"),
        ("Spiral", "gsd_spiral"),
        ("Extremum", "gsd_extremum"),
        ("ExtremumPolar", "gsd_extremum_polar"),
        ("SewSurface", "pd_sew_surface"),
    ] {
        r.feature(FeatureHooks {
            kind,
            command: Some(command),
            tree_icon: command,
        });
    }
    r.help(crate::help::gsd_wire_ops::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, second language)`: English in both columns until there
/// is a translation.
const TEXT: &[(&str, &str, &str)] = &[
    ("fam_gsd_curve_offsets", "Curve Offsets", "Curve Offsets"),
    (
        "fam_gsd_combine",
        "Combine and Reflect",
        "Combine and Reflect",
    ),
    ("fam_gsd_derived", "Derived Curves", "Derived Curves"),
    ("fam_gsd_extremum", "Extremum Points", "Extremum Points"),
    ("gsd_curve_offset_3d", "3D Curve Offset", "3D Curve Offset"),
    (
        "gsd_curve_offset_3d_title",
        "3D Curve Offset Definition",
        "3D Curve Offset Definition",
    ),
    ("f_curve_offset_distance", "Offset", "Offset"),
    (
        "f_curve_offset_reverse",
        "Reverse direction",
        "Reverse direction",
    ),
    ("gsd_combine", "Combine", "Combine"),
    (
        "gsd_combine_title",
        "Combine Definition",
        "Combine Definition",
    ),
    ("f_combine_mode", "Combine type", "Combine type"),
    ("opt_combine_normal", "Normal", "Normal"),
    ("opt_combine_along", "Along directions", "Along directions"),
    ("f_combine_curve1", "Curve 1", "Curve 1"),
    ("f_combine_curve2", "Curve 2", "Curve 2"),
    ("f_combine_direction1", "Direction 1", "Direction 1"),
    ("f_combine_direction2", "Direction 2", "Direction 2"),
    ("gsd_reflect_line", "Reflect Line", "Reflect Line"),
    (
        "gsd_reflect_line_title",
        "Reflect Line Definition",
        "Reflect Line Definition",
    ),
    ("f_reflect_support", "Support", "Support"),
    ("f_reflect_source", "Or from a point", "Or from a point"),
    ("f_reflect_angle", "Angle", "Angle"),
    ("f_reflect_reference", "Angle reference", "Angle reference"),
    ("opt_reflect_normal", "Normal", "Normal"),
    ("opt_reflect_tangent", "Tangent", "Tangent"),
    ("gsd_spine", "Spine", "Spine"),
    ("gsd_spine_title", "Spine Definition", "Spine Definition"),
    (
        "f_spine_sections",
        "Sections or planes",
        "Sections or planes",
    ),
    (
        "gsd_isoparametric",
        "Isoparametric Curve",
        "Isoparametric Curve",
    ),
    (
        "gsd_isoparametric_title",
        "Isoparametric Curve Definition",
        "Isoparametric Curve Definition",
    ),
    ("f_iso_support", "Support", "Support"),
    ("f_iso_swap", "Swap direction", "Swap direction"),
    ("gsd_spiral", "Spiral", "Spiral"),
    (
        "gsd_spiral_title",
        "Spiral Curve Definition",
        "Spiral Curve Definition",
    ),
    (
        "f_spiral_reference",
        "Reference direction",
        "Reference direction",
    ),
    ("f_spiral_mode", "Type", "Type"),
    (
        "opt_spiral_angle_radius",
        "Angle & Radius",
        "Angle & Radius",
    ),
    ("opt_spiral_angle_pitch", "Angle & Pitch", "Angle & Pitch"),
    (
        "opt_spiral_radius_pitch",
        "Radius & Pitch",
        "Radius & Pitch",
    ),
    ("f_spiral_start_radius", "Start radius", "Start radius"),
    ("f_spiral_end_radius", "End radius", "End radius"),
    ("f_spiral_revolutions", "Revolutions", "Revolutions"),
    ("f_spiral_end_angle", "End angle", "End angle"),
    ("f_spiral_pitch", "Pitch", "Pitch"),
    ("f_spiral_clockwise", "Clockwise", "Clockwise"),
    ("gsd_extremum", "Extremum", "Extremum"),
    (
        "gsd_extremum_title",
        "Extremum Definition",
        "Extremum Definition",
    ),
    ("f_extremum_element", "Element", "Element"),
    ("f_extremum_direction1", "Direction", "Direction"),
    (
        "f_extremum_direction2",
        "Direction 2 (optional)",
        "Direction 2 (optional)",
    ),
    (
        "f_extremum_direction3",
        "Direction 3 (optional)",
        "Direction 3 (optional)",
    ),
    ("f_extremum_max1", "Extremum", "Extremum"),
    ("f_extremum_max2", "Extremum 2", "Extremum 2"),
    ("f_extremum_max3", "Extremum 3", "Extremum 3"),
    ("opt_extremum_max", "Max", "Max"),
    ("opt_extremum_min", "Min", "Min"),
    ("gsd_extremum_polar", "Extremum Polar", "Extremum Polar"),
    (
        "gsd_extremum_polar_title",
        "Polar Extremum Definition",
        "Polar Extremum Definition",
    ),
    ("f_polar_kind", "Type", "Type"),
    ("opt_polar_max_radius", "Max radius", "Max radius"),
    ("opt_polar_min_radius", "Min radius", "Min radius"),
    ("opt_polar_max_angle", "Max angle", "Max angle"),
    ("opt_polar_min_angle", "Min angle", "Min angle"),
    ("f_polar_contour", "Contour", "Contour"),
    ("f_polar_origin", "Origin (optional)", "Origin (optional)"),
    (
        "f_polar_reference",
        "Reference direction (optional)",
        "Reference direction (optional)",
    ),
    (
        "prompt_gsd_wire_curve",
        "Select a curve: a curve result, an edge or a sketch",
        "Select a curve: a curve result, an edge or a sketch",
    ),
    (
        "prompt_gsd_wire_surface",
        "Select the surface or face",
        "Select the surface or face",
    ),
    (
        "prompt_spine_sections",
        "Select the planar sections or planes, in order (a second click takes one out)",
        "Select the planar sections or planes, in order (a second click takes one out)",
    ),
    (
        "err_curve_offset_along",
        "The curve runs along the direction somewhere: pick another direction",
        "The curve runs along the direction somewhere: pick another direction",
    ),
    (
        "err_curve_offset_fold",
        "The offset is larger than a radius of curvature of the curve seen along the direction",
        "The offset is larger than a radius of curvature of the curve seen along the direction",
    ),
    (
        "err_curve_offset_corner",
        "The offsets of two pieces do not meet at an inner corner: use a smaller offset",
        "The offsets of two pieces do not meet at an inner corner: use a smaller offset",
    ),
    (
        "err_curve_offset_value",
        "The offset is zero or not a number",
        "The offset is zero or not a number",
    ),
    (
        "err_combine_parallel",
        "The two directions are parallel: the extrusions do not cross",
        "The two directions are parallel: the extrusions do not cross",
    ),
    (
        "err_combine_not_planar",
        "A curve is not planar: give its direction (Along directions)",
        "A curve is not planar: give its direction (Along directions)",
    ),
    (
        "err_gsd_not_planar",
        "The curves do not lie in a plane",
        "The curves do not lie in a plane",
    ),
    (
        "err_extremum_not_unique",
        "Several points are extreme alike: add a direction to choose among them",
        "Several points are extreme alike: add a direction to choose among them",
    ),
    (
        "err_extremum_unbounded",
        "A plane has no extremum: select a curve, a surface or points",
        "A plane has no extremum: select a curve, a surface or points",
    ),
    (
        "err_gsd_curve_input",
        "Select a curve: a curve result, an edge or a sketch",
        "Select a curve: a curve result, an edge or a sketch",
    ),
    (
        "err_gsd_surface_input",
        "Select a surface or a face",
        "Select a surface or a face",
    ),
    (
        "err_gsd_direction",
        "The direction is not a line, an edge, a plane or an axis",
        "The direction is not a line, an edge, a plane or an axis",
    ),
    (
        "err_gsd_reference_normal",
        "The reference direction is square to the support",
        "The reference direction is square to the support",
    ),
    (
        "err_reflect_angle",
        "The angle must be between 0 and 180 degrees",
        "The angle must be between 0 and 180 degrees",
    ),
    (
        "err_spine_two",
        "A spine needs two sections or planes at least",
        "A spine needs two sections or planes at least",
    ),
    (
        "err_spine_not_planar",
        "A section is not planar",
        "A section is not planar",
    ),
    (
        "err_spine_section",
        "A spine section is a planar curve or a plane",
        "A spine section is a planar curve or a plane",
    ),
    (
        "err_spiral_value",
        "The radii, angle or pitch do not make a spiral: the radius must change",
        "The radii, angle or pitch do not make a spiral: the radius must change",
    ),
    ("pd_sew_surface", "Sew Surface", "Sew Surface"),
    (
        "pd_sew_surface_title",
        "Sew Surface Definition",
        "Sew Surface Definition",
    ),
    ("f_pd_sew_surface", "Object to sew", "Object to sew"),
    (
        "f_pd_sew_other",
        "Keep the other side",
        "Keep the other side",
    ),
    ("f_pd_sew_state", "Note", "Note"),
    (
        "prompt_pd_sew_surface",
        "Select the surface to sew onto the body",
        "Select the surface to sew onto the body",
    ),
    (
        "err_sew_no_body",
        "Sew Surface needs a body with a solid",
        "Sew Surface needs a body with a solid",
    ),
    (
        "err_sew_no_surface",
        "Select the surface to sew",
        "Select the surface to sew",
    ),
    (
        "err_sew_closed",
        "The surface is closed: use Close Surface",
        "The surface is closed: use Close Surface",
    ),
    (
        "err_sew_partial",
        "The surface's boundary lies partly on the body and partly outside it",
        "The surface's boundary lies partly on the body and partly outside it",
    ),
    (
        "err_sew_inside",
        "The surface's boundary lies inside the body, not on its faces",
        "The surface's boundary lies inside the body, not on its faces",
    ),
    (
        "err_sew_on_faces",
        "The surface lies on the body's faces: there is nothing to add or remove",
        "The surface lies on the body's faces: there is nothing to add or remove",
    ),
    (
        "err_sew_parted",
        "The surface's boundary does not part the body's skin in two: it must close around a patch of it, or run round the body",
        "",
    ),
    (
        "err_sew_empty",
        "Sewing this surface leaves no material, or does not change the body",
        "Sewing this surface leaves no material, or does not change the body",
    ),
    (
        "err_sew_failed",
        "The surface could not be sewn onto the body",
        "The surface could not be sewn onto the body",
    ),
];
