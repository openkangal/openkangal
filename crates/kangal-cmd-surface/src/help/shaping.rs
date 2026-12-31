// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entries of the shape tools.

use super::{en, Dev, ToolHelp};

const NOTES: &[&str] = &[
    "docs/design/surface-options.md",
    "docs/design/ducts-and-edits.md",
];

const fn dev(
    code: &'static str,
    files: &'static [&'static str],
    data: &'static str,
    kernel: &'static str,
    tests: &'static [&'static str],
) -> Dev {
    Dev {
        code,
        files,
        events: "run, pick, set_field, ok",
        data,
        kernel,
        tests,
        notes: NOTES,
    }
}

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "gsd_corner",
        summary: en("Rounds a corner with an arc that touches two curves of a plane, of a surface or in space, or rounds every corner of one curve."),
        when: en("To round the outline of a part in space, the path of a cable or a frame drawn as straight pieces."),
        steps: &[
            en("Click Corner in WIREFRAME."),
            en("Click a curve with corners and set the Radius: all its corners are rounded. For another radius at one of them set Corner to its number and type Corner radius; 0 leaves it sharp. For one arc between two curves click the second curve too."),
            en("Where several arcs touch both curves, step through them with Solution. Uncheck a Trim row to keep that curve out of the result, and press OK."),
            en("For two curves that pass each other in space click a direction into Seen along: seen from there the corner is an arc of the radius, and it goes over in height from the one curve to the other."),
        ],
        inputs: &[
            en("First curve; Second curve (optional): sketches, sketch elements, edges, curves, in one plane or on one surface."),
            en("Surface (optional): the surface or face the curves lie on, for curves in no plane. The corner then runs on it, everywhere the radius away from one place of it in a straight line."),
            en("Radius; Solution (1 is the arc nearest where the curves meet); Trim first and second curve. One curve alone: Corner and Corner radius."),
            en("Bend grows evenly: the corner is no arc but a curve whose bend starts from nothing and goes back to nothing, for a path a tool or a cable follows without a jerk; the Radius is the least it has. Between straight curves."),
        ],
        creates: en("A Corner feature whose result is a wire. One undo step."),
        shortcuts: en("Double-click Corner.1 to redefine it. The radius is a parameter."),
        tips: en("An arc that does not fit names the corner it fails at; make the radius smaller. A corner in space is tighter than it looks: Least radius in space tells how tight, and says so when it is under half of the radius typed. A bend that grows evenly takes more of the curves than an arc: at a right angle 1.8 times the radius."),
        dev: dev(
            "commands::shaping::ShapingCommand; shaping::corner",
            &[
                "crates/kangal-model/src/shaping/corner.rs",
                "crates/kangal-kernel/src/gsd_wire/corner.rs",
                "crates/kangal-kernel/src/gsd_wire/corner_on.rs",
                "crates/kangal-cmd-surface/src/commands/shaping.rs",
            ],
            "FeatureKind::Corner(Corner { first, second, support, radius, solution, trim_first, trim_second, own, seen, soft })",
            "gsd_wire::corner::{corners, rounded_by}; gsd_wire::corner_on::{corners_on, rounded_on}; gsd_wire::corner_seen; gsd_wire::corner_soft",
            &[
                "crates/kangal-commands/tests/surface/session_shaping_tests.rs::a_corner_rounds_two_curves_and_every_corner_of_one",
                "crates/kangal-commands/tests/surface/session_space_curve_tests.rs::a_corner_in_space_tells_its_least_radius",
            ],
        ),
    },
    ToolHelp {
        id: "gsd_network",
        summary: en("Makes one smooth surface through two families of curves that cross each other."),
        when: en("For a shell given by curves both ways: a helmet, a controller, the upper of a slipper. Multi-sections Surface needs its sections one way and guides that touch them; here both ways count the same."),
        steps: &[
            en("Click Network Surface in SURFACES."),
            en("Click the curves one way in order, side by side; click the box Curves across and click the others. Each curve must meet every curve of the other family. Press OK."),
        ],
        inputs: &[
            en("Curves one way, Curves across: two or more smooth curves each. A click on a curve in the box takes it out."),
            en("Curves may miss each other by (0.01 mm by default): curves that pass each other within this are taken as crossing; the surface runs through the middle between them."),
            en("Tangent to (optional): faces, surfaces or planes. Where an outer curve lies on one of them the net leaves it in its tangent plane; the other curves must end there tangent to it themselves."),
        ],
        creates: en("A Network feature whose result is a sheet. One undo step."),
        shortcuts: en("Double-click Network.1 to redefine it."),
        tips: en("The note under the rows names the two curves that miss each other and by how much. Curves of two planes meet surely when the points of one sketch are laid on the curves of the other."),
        dev: dev(
            "commands::shaping::ShapingCommand; shaping::network",
            &[
                "crates/kangal-model/src/shaping/network.rs",
                "crates/kangal-kernel/src/gsd_surface/network.rs",
                "crates/kangal-cmd-surface/src/commands/shaping.rs",
            ],
            "FeatureKind::Network(Network { first, second, supports, tolerance })",
            "gsd_surface::network_within",
            &["crates/kangal-commands/tests/surface/session_shaping_tests.rs::a_network_goes_through_curves_both_ways"],
        ),
    },
    ToolHelp {
        id: "gsd_near",
        summary: en("Keeps the piece of a result nearest an element."),
        when: en("When an intersection, a projection or a split gives several pieces and the model shall go on with one of them, whichever number it has after a change."),
        steps: &[
            en("Click Near in OPERATIONS."),
            en("Click the element of several pieces, then the point, curve, plane or surface the piece lies near, and press OK."),
        ],
        inputs: &[
            en("Element of several pieces: a curve or surface result. Near to: a point, a curve, a plane or a surface."),
            en("Furthest piece instead."),
        ],
        creates: en("A Near feature, a wire or a sheet. One undo step."),
        shortcuts: en("Double-click Near.1 to redefine it."),
        tips: en("Disassemble keeps a piece by its number; Near keeps it by its place, which holds when the pieces change."),
        dev: dev(
            "commands::shaping::ShapingCommand; shaping::near",
            &[
                "crates/kangal-model/src/shaping/piece.rs",
                "crates/kangal-cmd-surface/src/commands/shaping.rs",
            ],
            "FeatureKind::Near(Near { element, near, furthest })",
            "sew::disassemble",
            &["crates/kangal-commands/tests/surface/session_shaping_tests.rs::near_keeps_the_piece_by_a_point"],
        ),
    },
    ToolHelp {
        id: "gsd_untrim",
        summary: en("Gives faces without their holes, or the whole surfaces they were cut from."),
        when: en("To close the holes of a face before an offset or a mould surface, or to get back what a split or a trim took away."),
        steps: &[
            en("Click Untrim in OPERATIONS."),
            en("Click a face, or several; again takes one out. Check Only the holes to keep the outer borders, and press OK."),
        ],
        inputs: &[en("Faces: faces of any bodies, or surfaces, each of whose faces counts. Only the holes.")],
        creates: en("An Untrim feature: a sheet with a face for each one picked, not joined. One undo step."),
        shortcuts: en("Double-click Untrim.1 to redefine it."),
        tips: en("A plane or a cylinder has no end: it is given as far as the face reached both ways. A free-form surface comes back whole."),
        dev: dev(
            "commands::shaping::ShapingCommand; shaping::untrim",
            &[
                "crates/kangal-model/src/shaping/piece.rs",
                "crates/kangal-cmd-surface/src/commands/shaping.rs",
            ],
            "FeatureKind::Untrim(Untrim { element, more, holes_only })",
            "body::surface_patch, body::extract_faces",
            &["crates/kangal-commands/tests/surface/session_shaping_tests.rs::untrim_closes_the_holes_of_a_plate"],
        ),
    },
    ToolHelp {
        id: "gsd_deform",
        summary: en("Bends, twists, tapers, stretches, shears or softly pulls a surface, a curve or the skin of a body, or sets it onto a curve."),
        when: en("To give a finished shape its curve: a flat grip bent to the hand, a headband twisted a little, a cover pushed out at one spot, without drawing it again."),
        steps: &[
            en("Click Deform in OPERATIONS."),
            en("Click the element, choose the Shape and set its value; the preview follows. Without an Axis the element is taken along its longest side."),
            en("For Soft pull click the point to pull at and set Distance and Reach. Press OK."),
            en("For Flow onto a curve click the curve it goes onto. It is taken from its axis, or from the curve in From curve: so a shape drawn along one curve is laid along another."),
        ],
        inputs: &[
            en("Shape: Bend, Twist, Taper, Stretch, Shear, Soft pull, Flow onto a curve, Size along each axis, Flow onto a surface, Cage, Raised area, Curves onto curves, Tool for corners that close, Bulge. Element: a surface, a curve, a sketch, a face or an edge; Whole skin of the body with a face."),
            en("Axis (optional): a line or straight edge; As long as the element, or as long as the axis is. Direction (optional): where a bend, a shear or a pull goes."),
            en("Angle, Factor at the end, Distance, Reach; Reverse; From the middle to both sides."),
            en("Flow: Onto curve, From curve (optional). Direction is up along both; without it the normal of the plane the curve lies in. Spread over the whole curve, or lengths kept."),
            en("Flow onto a surface: Onto face, From face (optional). Without a From face the element is taken from the rectangle it stands on, seen along Direction or where it is thinnest, and spread over all of the face; heights stay. With one it keeps its share of the way across both faces. Reverse lays it on the other side."),
            en("Cage: the 27 points of the box round the element. Drag one in the view, or click it (or type its number in Cage point) and set Move along X, Y and Z; the element follows softly. Points along X, Y and Z make it finer; with more than four a point can move only what is near it. Box along the plane turns it. Borders that stay: edges held in place, slope or bend, the change growing from them within Reach."),
            en("Raised area: Outline on a face, a closed curve without corners; Distance off the face, or against it with Reverse; Width of the soft edge, which runs up inside the outline without a crease or a jump of the bend."),
            en("Bulge: a surface of one face goes out by Distance in its middle, along the Direction or off the face; its border keeps its place, slope and bend. Of a trimmed face the border of the whole surface beneath stays, and the dialog says so; Untrim shows that surface."),
            en("Curves onto curves: From curves and as many To curves in the same order. Each goes onto its partner and the element with them; Only near the curves lets the change fade out within Reach."),
            en("Tool for corners that close: for a part of plies. A laminate shrinks more through its thickness than along it, so its corners come out tighter than the tool. Type how it grows along and through, by how much it cools and what the resin shrinks, or the closing of a right angle you measured; the result is the skin of the tool, each bend opened by what it closes, radii and lengths corrected. The Face that is held stays in its place. Reverse gives the part that comes out of a tool."),
            en("Size along each axis: a factor along X, Y and Z about the Point, or the part origin; round faces become oval ones."),
        ],
        creates: en("A Deform feature: the element's faces and edges with their new shape. One undo step."),
        shortcuts: en("Double-click Deform.1 to redefine it. Angle, factor, distance and reach are parameters."),
        tips: en("For a solid deform its whole skin and turn it into a solid again with Close Surface. A bend keeps the length of the axis. Beyond the ends of a shorter axis the shape goes on as between them. A curve to flow onto must have no corner and no jump of its curvature (a line that runs into an arc has one): Curve Smooth takes them away. The tool for corners is exact for flat faces and bends that run through from border to border, without rubbing on the tool; the growth has to be that of the laminate through its thickness, not of its resin or fibres alone."),
        dev: dev(
            "commands::shaping::ShapingCommand; shaping::deform",
            &[
                "crates/kangal-model/src/shaping/deform.rs",
                "crates/kangal-model/src/shaping/flow.rs",
                "crates/kangal-model/src/shaping/flow_surface.rs",
                "crates/kangal-model/src/shaping/cage.rs",
                "crates/kangal-model/src/shaping/raise.rs",
                "crates/kangal-model/src/shaping/bulge.rs",
                "crates/kangal-kernel/src/deform/bulge.rs",
                "crates/kangal-cmd-surface/src/commands/shaping/bulge.rs",
                "crates/kangal-cmd-surface/src/commands/shaping/slots.rs",
                "crates/kangal-model/src/shaping/carry.rs",
                "crates/kangal-kernel/src/deform/raised.rs",
                "crates/kangal-kernel/src/deform/carry.rs",
                "crates/kangal-model/src/shaping/cure.rs",
                "crates/kangal-kernel/src/closing.rs",
                "crates/kangal-cmd-surface/src/commands/shaping/cure.rs",
                "crates/kangal-cmd-surface/src/commands/shaping/cage.rs",
                "crates/kangal-kernel/src/deform/local.rs",
                "crates/kangal-kernel/src/deform/mod.rs",
                "crates/kangal-kernel/src/deform/fit.rs",
                "crates/kangal-cmd-surface/src/commands/shaping.rs",
            ],
            "FeatureKind::Deform(Deform { element, skin, kind, axis, to_ends, reversed, from_middle, direction, center, angle, factor, distance, radius, onto, base, stretch, sizes, cage, cage_sides, cage_local, cage_frame, held, hold, outline, soft, from, to, fades, cure })",
            "deform::deformed, deform::deformed_by, deform::raised, deform::bulged, deform::Carried, closing::changed",
            &[
                "crates/kangal-commands/tests/surface/session_shaping_tests.rs::a_sheet_is_bent_twisted_and_pulled",
                "crates/kangal-commands/tests/surface/session_bulge_tests.rs::a_panel_bulges_and_keeps_its_border",
                "crates/kangal-commands/tests/surface/session_flow_tests.rs::a_strip_flows_onto_a_circle",
                "crates/kangal-commands/tests/surface/session_flow_tests.rs::a_wall_goes_from_one_arc_to_another",
                "crates/kangal-commands/tests/surface/session_flow_tests.rs::half_a_tube_becomes_an_oval_one",
                "crates/kangal-commands/tests/surface/session_flow_tests.rs::a_plate_is_laid_on_a_tube",
                "crates/kangal-commands/tests/surface/session_flow_tests.rs::a_skin_goes_from_one_face_to_another",
                "crates/kangal-commands/tests/surface/session_flow_tests.rs::a_sheet_follows_its_cage",
                "crates/kangal-commands/tests/surface/session_free_edit_tests.rs::an_area_is_raised",
                "crates/kangal-commands/tests/surface/session_free_edit_tests.rs::a_tube_is_carried_by_its_rims",
                "crates/kangal-commands/tests/surface/session_free_edit_tests.rs::a_finer_cage_keeps_a_border",
                "crates/kangal-commands/tests/surface/session_closing_tests.rs::the_tool_of_an_angle_is_opened",
            ],
        ),
    },
    ToolHelp {
        id: "gsd_pattern",
        summary: en("Repeats a surface or a curve in rows, round an axis, at points or along a curve, as one feature."),
        when: en("For the vents of a housing, the slots of a grille, the ribs round a knob, before they cut or thicken."),
        steps: &[
            en("Click Surface Pattern in OPERATIONS."),
            en("Click the element, then the direction of a row (or choose Round an axis and click the axis). Set Instances and Spacing."),
            en("For several rows click the box Second direction and a direction, and set Rows and Row spacing."),
            en("At points: click the points; the element stands at the first one, or at the point in Anchor, and a copy comes to each. Along a curve: click the curve; the copies go from its start by the spacing, or spread over all of it, and turn with it when asked."),
            en("Click the ring of a copy to leave it out, again to take it in. Press OK."),
        ],
        inputs: &[
            en("Element: a surface or curve, or a sketch. Direction, Second direction: a line, an edge, a plane's normal, an axis. Axis: a line, an edge, a round face."),
            en("Instances (the element counted), Spacing or Angular spacing, Reverse; Spread over the whole turn; Rows, Row spacing, Every other row by half a step."),
            en("Points: reference points, vertices, points of a repetition; points at one place count once. Curve: a curve, an edge or a sketch in one chain. Turn with the curve. Left out: the numbers of the copies left out."),
        ],
        creates: en("A SurfacePattern feature: one sheet or wire of separate pieces. One undo step."),
        shortcuts: en("Double-click Surface Pattern.1 to redefine it. Its values are parameters."),
        tips: en("Take one copy out of the result with Near or Disassemble. Copies that touch are not joined; use Join. Translate with Repeat object after OK makes each copy a feature of its own."),
        dev: dev(
            "commands::shaping::ShapingCommand; shaping::surface_pattern",
            &[
                "crates/kangal-model/src/shaping/pattern.rs",
                "crates/kangal-cmd-surface/src/commands/shaping.rs",
                "crates/kangal-cmd-surface/src/commands/shaping/pattern.rs",
            ],
            "FeatureKind::SurfacePattern(SurfacePattern { element, round, direction, reversed, count, spacing, angle, whole_turn, direction2, count2, spacing2, staggered, by, points, anchor, curve, turning, left_out })",
            "transform::Transform; brep::Solid::side_by_side",
            &[
                "crates/kangal-commands/tests/surface/session_shaping_tests.rs::a_vent_is_repeated_in_rows_and_round",
                "crates/kangal-commands/tests/surface/session_pattern_places_tests.rs::ribs_go_along_an_arc_and_one_is_left_out",
            ],
        ),
    },
];
