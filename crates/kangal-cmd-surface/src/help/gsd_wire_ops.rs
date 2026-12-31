// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: the second wireframe set of Surface Design
//! (3D Curve Offset, Combine, Reflect Line, Spine, Isoparametric Curve,
//! Spiral, Extremum, Extremum Polar; docs/design/gsd-wireframe-2.md) and
//! Part Design's Sew Surface (docs/design/sew-surface.md).

use super::{en, Dev, ToolHelp};

const FILES: &[&str] = &[
    "crates/kangal-cmd-surface/src/commands/gsd_wire.rs",
    "crates/kangal-model/src/gsd_wire.rs",
    "crates/kangal-kernel/src/gsd_wire/mod.rs",
];

const NOTES: &[&str] = &["docs/design/gsd-wireframe-2.md"];

const SEW_FILES: &[&str] = &[
    "crates/kangal-cmd-surface/src/commands/sew_surface.rs",
    "crates/kangal-model/src/sew_surface.rs",
    "crates/kangal-kernel/src/sew_surface/mod.rs",
    "crates/kangal-kernel/src/sew_surface/skin.rs",
];

const SEW_NOTES: &[&str] = &["docs/design/sew-surface.md"];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "gsd_curve_offset_3d",
        summary: en("Moves a curve sideways by a distance square to a pulling direction, keeping its height along it."),
        when: en("For the second edge of a flange or a lip that follows a 3D curve at a set width seen from the mould's pulling direction."),
        steps: &[
            en("Choose Surface Design in the workbench switcher, open the Curve Offsets menu in WIREFRAME and click 3D Curve Offset. The dialog opens with its Curve box."),
            en("Click the curve (a click on one of its edges takes the whole curve), then the pulling direction: a line, an edge, a plane (its normal) or an axis. Type the Offset; check Reverse direction for the other side. Press OK."),
        ],
        inputs: &[
            en("Curve: a curve result, an edge or a sketch, in one piece."),
            en("Direction: a line, an edge, a plane or an axis. Offset (mm), Reverse direction."),
        ],
        creates: en("A CurveOffset3D feature (3D Curve Offset.1, ...) whose result is a wire, in the geometrical set in work, else the last set, else a new one. One undo step."),
        shortcuts: en("Double-click 3D Curve Offset.1 to redefine it. Offset is a parameter."),
        tips: en("Every point moves along the pulling direction crossed with the curve's tangent, so the offset keeps its height. Outer corners get an arc of the offset's radius, inner corners are trimmed where the offsets meet. The offset must stay smaller than the curve's radius of curvature seen along the direction on the inner side; a curve running along the direction is refused."),
        dev: Dev {
            code: "commands::gsd_wire::GsdWireCommand (WireTool::CurveOffset); gsd_wire::curve_offset",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "FeatureKind::CurveOffset3D(CurveOffset3D { curve, direction, distance, reversed })",
            kernel: "gsd_wire::curve_offset_3d; wireframe fit; intersect::curve_curve_in",
            tests: &[
                "crates/kangal-commands/tests/surface/session_gsd_wire_tests.rs::a_duct_centre_line_offset_in_3d_and_combined",
                "crates/kangal-kernel/src/gsd_wire/tests.rs::the_duct_centre_line_offset_outward_keeps_its_distance",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_combine",
        summary: en("Makes the 3D curve whose view along one direction is the first curve and along another the second."),
        when: en("For a duct or a cable path drawn as a top view and a side view: the combined curve runs in space through both."),
        steps: &[
            en("Open the Combine and Reflect menu in WIREFRAME and click Combine. The dialog opens with its Curve 1 box."),
            en("Click the first curve, then the second. With Combine type Normal each curve is extruded square to its own plane; choose Along directions to give each curve its direction box. Press OK."),
        ],
        inputs: &[
            en("Curve 1, Curve 2: curves (results, edges, sketches); planar for the Normal type."),
            en("Direction 1, Direction 2 (Along directions): lines, edges, planes or axes, not parallel."),
        ],
        creates: en("A Combine feature (Combine.1, ...) whose result is a wire. One undo step."),
        shortcuts: en("Double-click Combine.1 to redefine it."),
        tips: en("The result is where the two extrusions cross; when the views do not overlap along their common direction, nothing is made and the note says so."),
        dev: Dev {
            code: "commands::gsd_wire::GsdWireCommand (WireTool::Combine); gsd_wire::combine",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "FeatureKind::Combine(Combine { first, second, first_direction, second_direction })",
            kernel: "gsd_wire::combine; wireframe::section",
            tests: &[
                "crates/kangal-commands/tests/surface/session_gsd_wire_tests.rs::a_duct_centre_line_offset_in_3d_and_combined",
                "crates/kangal-kernel/src/gsd_wire/tests.rs::a_combined_duct_rises_with_its_side_view",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_reflect_line",
        summary: en("Makes the curves of a surface where its normal (or its tangent plane) makes a given angle with a direction."),
        when: en("For the silhouette of a bottle seen along a direction (90 degrees from the normal), the draft limit of a moulded part, or highlight lines on a styled surface."),
        steps: &[
            en("Open the Combine and Reflect menu in WIREFRAME and click Reflect Line. The dialog opens with its Support box."),
            en("Click the surface or a face, then the direction. Type the Angle and choose the Angle reference: Normal (from the surface's normal) or Tangent (from its tangent plane). Press OK."),
        ],
        inputs: &[
            en("Support: a surface or a face, planar faces giving nothing."),
            en("Direction: a line, an edge, a plane or an axis. Or from a point: a lamp or an eye there; the direction is then the way from each place of the surface to it. Angle (0 to 180 degrees), Angle reference."),
        ],
        creates: en("A ReflectLine feature (Reflect Line.1, ...) whose result is a wire of one or more curves. One undo step."),
        shortcuts: en("Double-click Reflect Line.1 to redefine it. Angle is a parameter."),
        tips: en("The curves are traced on a grid of the face's parameters and fitted within the modelling tolerance; closed lines on a cylinder or a sphere come out as closed curves."),
        dev: Dev {
            code: "commands::gsd_wire::GsdWireCommand (WireTool::ReflectLine); gsd_wire::reflect_line",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "FeatureKind::ReflectLine(ReflectLine { support, direction, source, angle, tangent })",
            kernel: "gsd_wire::reflect_lines, reflect_lines_from",
            tests: &[
                "crates/kangal-commands/tests/surface/session_gsd_wire_tests.rs::reflect_lines_and_an_isoparametric_curve_on_a_bottle",
                "crates/kangal-commands/tests/surface/session_gsd_wire_tests.rs::a_reflect_line_from_a_point",
                "crates/kangal-kernel/src/gsd_wire/tests.rs::reflect_lines_on_a_bottle_body_are_its_generators",
                "crates/kangal-kernel/src/gsd_wire/tests.rs::a_tube_is_seen_from_a_point",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_spine",
        summary: en("Makes a curve that passes through a list of planar sections (or planes) square to each."),
        when: en("As the spine of a Multi-sections Surface or a Sweep through tilted sections, such as the neck of a bottle."),
        steps: &[
            en("Open the Spline menu in WIREFRAME and click Spine. The dialog opens with its Sections or planes box."),
            en("Click the sections (planar curves) or planes in order; a second click takes one out. Press OK."),
        ],
        inputs: &[
            en("Sections or planes: two or more planar curves or planes, in order."),
        ],
        creates: en("A Spine feature (Spine.1, ...) whose result is a wire. One undo step."),
        shortcuts: en("Double-click Spine.1 to redefine it."),
        tips: en("The spine goes through the middle of each section and leaves it along the section plane's normal; for a plane it goes through the point of the plane nearest the previous section."),
        dev: Dev {
            code: "commands::gsd_wire::GsdWireCommand (WireTool::Spine); gsd_wire::spine",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "FeatureKind::Spine(Spine { sections })",
            kernel: "gsd_wire::spine",
            tests: &[
                "crates/kangal-commands/tests/surface/session_gsd_wire_tests.rs::a_spine_through_bottle_neck_sections",
                "crates/kangal-kernel/src/gsd_wire/tests.rs::a_spine_through_the_neck_sections_meets_them_square",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_isoparametric",
        summary: en("Makes the curve of a face along which one surface parameter stays constant, through a point."),
        when: en("For a construction line running along or around a curved face: a generator of a cylinder, a ring around a bottle."),
        steps: &[
            en("Click Isoparametric Curve in WIREFRAME. The dialog opens with its Support box."),
            en("Click the face, then the point it runs through (the nearest point of the face is taken), or several for a curve through each; a point again takes it out. Check Swap direction for the other parameter. Press OK."),
        ],
        inputs: &[
            en("Support: a face or a one-face surface."),
            en("Point: any points; Swap direction."),
        ],
        creates: en("An IsoCurve feature (Isoparametric Curve.1, ...) whose result is a wire, cut to the face. One undo step."),
        shortcuts: en("Double-click Isoparametric Curve.1 to redefine it."),
        tips: en("On a face of a whole revolution the curve around it is closed."),
        dev: Dev {
            code: "commands::gsd_wire::GsdWireCommand (WireTool::IsoCurve); gsd_wire::iso_curve",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "FeatureKind::IsoCurve(IsoCurve { support, point, swapped, more })",
            kernel: "gsd_wire::isoparametric",
            tests: &[
                "crates/kangal-commands/tests/surface/session_gsd_wire_tests.rs::reflect_lines_and_an_isoparametric_curve_on_a_bottle",
                "crates/kangal-kernel/src/gsd_wire/tests.rs::an_isoparametric_curve_on_the_bottle_runs_round_or_up",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_spiral",
        summary: en("Makes a planar spiral about a centre whose radius changes steadily with the angle."),
        when: en("For a cam track, a flat spring or a scroll profile."),
        steps: &[
            en("Open the Spline menu in WIREFRAME and click Spiral. The dialog opens with its Support box."),
            en("Click the plane, then the centre point; optionally a reference direction for angle 0. Choose the Type: Angle & Radius (revolutions, end angle, end radius), Angle & Pitch (revolutions, end angle, pitch) or Radius & Pitch (end radius, pitch). Type the Start radius and the values, check Clockwise for the other way. Press OK."),
        ],
        inputs: &[
            en("Support: a plane or planar face. Center: a point (projected onto the plane). Reference direction (optional): angle 0."),
            en("Start radius, End radius (mm), Revolutions, End angle, Pitch (mm per turn), Clockwise."),
        ],
        creates: en("A Spiral feature (Spiral.1, ...) whose result is a wire. One undo step."),
        shortcuts: en("Double-click Spiral.1 to redefine it. Its radii, revolutions, end angle and pitch are parameters."),
        tips: en("The radius grows (or shrinks) evenly with the angle turned, an Archimedean spiral; a spiral whose radius does not change is refused."),
        dev: Dev {
            code: "commands::gsd_wire::GsdWireCommand (WireTool::Spiral); gsd_wire::spiral",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "FeatureKind::Spiral(Spiral { support, center, reference, mode, start_radius, end_radius, revolutions, end_angle, pitch, clockwise })",
            kernel: "gsd_wire::spiral",
            tests: &[
                "crates/kangal-commands/tests/surface/session_gsd_wire_tests.rs::a_cam_track_spiral_and_its_polar_extremes",
                "crates/kangal-kernel/src/gsd_wire/tests.rs::a_cam_track_spiral_grows_with_the_angle",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_extremum",
        summary: en("Makes the point of a curve, a surface or a body furthest (or least far) along a direction, with up to two more directions to choose among ties."),
        when: en("For the highest point of a housing, the lowest point of a duct, the corner of a part to place a datum on."),
        steps: &[
            en("Open the Extremum Points menu in WIREFRAME and click Extremum. The dialog opens with its Element box."),
            en("Click the element, then the direction and choose Max or Min. When several points are extreme alike, fill Direction 2 (and 3) with their Max or Min. Press OK."),
        ],
        inputs: &[
            en("Element: a curve, a surface, a solid's face or skin, or points."),
            en("Direction, Direction 2 and 3 (optional): lines, edges, planes or axes, each Max or Min."),
        ],
        creates: en("An Extremum feature (Extremum.1, ...) whose result is a point. One undo step."),
        shortcuts: en("Double-click Extremum.1 to redefine it."),
        tips: en("When the directions still leave several points apart, the note asks for another direction instead of picking one at random."),
        dev: Dev {
            code: "commands::gsd_wire::GsdWireCommand (WireTool::Extremum); gsd_wire::extremum",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "FeatureKind::Extremum(Extremum { element, first, second, third })",
            kernel: "gsd_wire::extremum",
            tests: &[
                "crates/kangal-commands/tests/surface/session_gsd_wire_tests.rs::the_extremum_of_a_housing",
                "crates/kangal-kernel/src/gsd_wire/tests.rs::the_housing_extremum_follows_the_directions",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_extremum_polar",
        summary: en("Makes the point of a planar contour with the largest or smallest radius or angle about a centre."),
        when: en("For the lift point of a cam or the tip of a spiral."),
        steps: &[
            en("Open the Extremum Points menu in WIREFRAME and click Extremum Polar. The dialog opens with its Type choice and Contour box."),
            en("Choose Max radius, Min radius, Max angle or Min angle. Click the contour, then its plane; optionally the origin (else the plane's origin) and the reference direction (else the plane's first axis). Press OK."),
        ],
        inputs: &[
            en("Contour: a planar curve. Support: its plane."),
            en("Origin, Reference direction: optional."),
        ],
        creates: en("An ExtremumPolar feature (Extremum Polar.1, ...) whose result is a point. One undo step."),
        shortcuts: en("Double-click Extremum Polar.1 to redefine it."),
        tips: en("Angles count counter-clockwise about the support's normal from the reference direction, from 0 to 360 degrees."),
        dev: Dev {
            code: "commands::gsd_wire::GsdWireCommand (WireTool::ExtremumPolar); gsd_wire::extremum_polar",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "FeatureKind::ExtremumPolar(ExtremumPolar { kind, contour, support, origin, reference })",
            kernel: "gsd_wire::extremum_polar",
            tests: &[
                "crates/kangal-commands/tests/surface/session_gsd_wire_tests.rs::a_cam_track_spiral_and_its_polar_extremes",
                "crates/kangal-kernel/src/gsd_wire/tests.rs::a_cam_profile_polar_extremes",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "pd_sew_surface",
        summary: en("Makes a surface part of the body's boundary, adding the material between them or removing it."),
        when: en("For a dome or a raised logo pad on a housing lid, a dent or a scoop in a wall, a boss on a shaft whose skin is a styled surface."),
        steps: &[
            en("In the SOLID tab open the SURFACE-BASED menu and click Sew Surface. The Sew Surface Definition dialog opens with its Object to sew box."),
            en("Click the surface (a click on one of its faces takes the whole surface). The preview shows the changed body; for a surface that cuts the body through, check Keep the other side to keep the other part. Press OK."),
        ],
        inputs: &[
            en("Object to sew: an open surface whose boundary lies on faces of the body, flat or curved, or runs outside the body all round."),
        ],
        creates: en("A SewSurface feature (SewSurface.1, ...) at the end of the body; the surface's faces are copied by the feature. One undo step."),
        shortcuts: en("Double-click SewSurface.1 to redefine it."),
        tips: en("A surface outside the body adds the material it closes off, one inside removes it, and one that crosses the skin adds in one place and removes in another. Its boundary may cross smooth edges of the body; over a sharp edge only a flat surface is sewn. Where the boundary runs round the body, the side the surface's normal points to stays, or the other. Its boundary must lie on the body's faces within a thousandth of a millimetre; a boundary floating inside the body or partly off it is refused with a note. A surface lying on the body's faces changes nothing."),
        dev: Dev {
            code: "commands::sew_surface (SewSurfaceCommand); sew_surface::sew",
            files: SEW_FILES,
            events: "run, pick, set_field, ok",
            data: "FeatureKind::SewSurface(SewSurface { surface, other_side })",
            kernel: "sew_surface::sew_surface; surface_solid::close; gsd_ops::extrapolate_sheet; boolean unite, subtract, split",
            tests: &[
                "crates/kangal-commands/tests/surface/session_gsd_wire_tests.rs::a_dome_sewn_on_a_housing_lid",
                "crates/kangal-kernel/src/sew_surface/tests.rs::a_dome_sewn_on_a_housing_lid_adds_the_cap",
                "crates/kangal-kernel/src/sew_surface/tests.rs::a_round_boss_with_a_flat_top_is_sewn_on_a_shaft",
                "crates/kangal-kernel/src/sew_surface/tests.rs::a_sheet_over_and_under_the_lid_adds_and_removes",
            ],
            notes: SEW_NOTES,
        },
    },
];
