// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entries of the curve laws.

use super::{en, Dev, ToolHelp};

const FILES: &[&str] = &[
    "crates/kangal-model/src/law/mod.rs",
    "crates/kangal-cmd-surface/src/commands/curve_laws/mod.rs",
    "crates/kangal-cmd-surface/src/modules/curve_laws.rs",
];

const NOTES: &[&str] = &["docs/design/curve-laws.md"];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "know_law",
        summary: en("A named formula of a parameter t, or the distance between two curves, that other tools follow."),
        when: en("For an offset or a shape that varies along a curve, such as a Parallel Curve whose distance grows from one end to the other."),
        steps: &[
            en("Open Tools > Law, or Law in the Repetition and Law menu of WIREFRAME."),
            en("Choose what t is (Real: 0 to 1 along the curve; Angle: a full turn) and what the law gives, type the formula of t, for example 2mm + 3mm * t, and press OK. Pick the law in a Parallel Curve's Law box."),
            en("To draw the law instead, set Law from to Two curves, click a straight line and then the curve: at each place along the line the law is the curve's distance from it."),
        ],
        inputs: &[
            en("Parameter t: Real or Angle. Law gives: Length, Angle or Real."),
            en("Two curves: the Reference line, run from its start to its end, and the Definition curve, which must reach beside all of it. Scaling: the value per mm of distance (mm, degrees or a number); a parameter."),
            en("Formula of t: numbers with units, parameters by name, functions (sin, cos, sqrt, ...)."),
        ],
        creates: en("A Law feature (Law.1, ...). One undo step. It makes no geometry of its own."),
        shortcuts: en("Double-click Law.1 to edit it."),
        tips: en("The formula follows the parameters it reads: change one and everything using the law updates. A parameter that is deleted marks the law as failed."),
        dev: Dev {
            code: "commands::curve_laws::LawCommand; law::Law, LawExpr",
            files: FILES,
            events: "run, set_field, set_field_text, ok",
            data: "FeatureKind::Law(Law { formal, output, body, curves })",
            kernel: "intersect::curve_surface_in for a law from curves",
            tests: &["crates/kangal-commands/tests/surface/session_curve_law_tests.rs::a_parallel_curve_follows_a_law_and_its_parameter", "crates/kangal-commands/tests/surface/session_curve_options_tests.rs::a_law_is_read_from_two_curves"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_repetition",
        summary: en("Makes many points at once: evenly along a curve, or from X, Y and Z formulas of an index t."),
        when: en("For a cam, a trochoid or any curve known by its equations: repeat the formula point, then run a closed Spline through the result."),
        steps: &[
            en("Open the Repetition and Law menu in WIREFRAME and click Points Repetition."),
            en("On curve: click the curve and type Instances, or choose Spacing and type the distance along the curve. Formula point: type Instances, the range of t and X, Y, Z, for example e*cos(3*t) + R*cos(t). Press OK."),
            en("Start Spline, click Points Repetition.1 in the tree, check Close spline and press OK. In a sketch, Project 3D Elements takes the spline onto a parallel plane, ready for a Pad or a Pocket."),
        ],
        inputs: &[
            en("Place by: Instances spreads that many points evenly; Spacing sets one every so many mm from the first end on, as many as the curve holds (With end points: from the end itself)."),
            en("Repetition type. Curve, Instances, With end points, Reverse, Create normal planes (On curve; when it is made)."),
            en("Instances, Parameter t (Angle or Real), First t, Last t, Point at last t, X, Y, Z (Formula point)."),
        ],
        creates: en("A PointRepetition feature (Points Repetition.1, ...) whose result is its points; with Create normal planes also a hidden Point and a Plane square to the curve per place. One undo step."),
        shortcuts: en("Double-click Points Repetition.1 to redefine it. Instances, First and Last are parameters."),
        tips: en("Leave Point at last t off for a closed curve: the last point would repeat the first. The points follow the parameters the formulas read."),
        dev: Dev {
            code: "commands::curve_laws::RepetitionCommand; law::repetition",
            files: FILES,
            events: "run, pick, set_field, set_field_text, ok",
            data: "FeatureKind::PointRepetition(PointRepetition { mode, curve, count, spacing, formal, first, last, x, y, z })",
            kernel: "body::point_body",
            tests: &["crates/kangal-commands/tests/surface/session_curve_law_tests.rs::a_wankel_housing_bore_follows_its_eccentricity"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "gsd_connect",
        summary: en("Joins two curves with a curve continuous with both."),
        when: en("To bridge a gap between two wires with a smooth transition: a cable path, a spout, a fairing."),
        steps: &[
            en("Click Connect Curve in WIREFRAME."),
            en("Click the first curve, then the second; the nearest ends are joined, or pick a point on each. Set Continuity and Tension at each end, check Reverse if a curve leaves the wrong way, and press OK. A tension can also be dragged by the ring at its end."),
        ],
        inputs: &[
            en("First and second curve; optional points on them."),
            en("Continuity (Point, Tangency, Curvature, Curvature rate: the curvature also changes at the same rate), Tension and Reverse per end."),
            en("Base curve (optional): the connect takes the shape of the part of it between the two ends, moved onto them; it must be smooth."),
            en("Trim elements: the curves are cut at the connect and joined to it into one wire."),
        ],
        creates: en("A ConnectCurve feature (Connect.1, ...) whose result is a wire: one Bezier curve (a B-spline with a base curve), with the curves it joins when they are trimmed. One undo step."),
        shortcuts: en("Double-click Connect.1 to redefine it. The tensions are parameters."),
        tips: en("Tension says how far the curve keeps each end's direction, as a multiple of the gap (of the base curve's length with one). A point in the middle of a curve leaves along the curve's direction."),
        dev: Dev {
            code: "commands::curve_laws::ConnectCommand; law::connect",
            files: FILES,
            events: "run, pick, set_field, ok",
            data: "FeatureKind::ConnectCurve(ConnectCurve { first, second, trim, base })",
            kernel: "bspline::BsplineCurve::bezier; gsd_wire::fitted with a base curve",
            tests: &["crates/kangal-commands/tests/surface/session_curve_law_tests.rs::a_connect_curve_keeps_tangency_and_curvature", "crates/kangal-commands/tests/surface/session_curve_options_tests.rs::a_connect_takes_the_shape_of_a_base_curve", "crates/kangal-commands/tests/surface/session_shaping_tests.rs::a_connect_runs_on_with_the_rate_of_the_curvature"],
            notes: NOTES,
        },
    },
];
