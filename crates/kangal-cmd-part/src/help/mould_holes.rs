// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Mould Holes (docs/design/mould-details.md).

use super::{en, Dev, ToolHelp};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "mould_holes",
    summary: en("Drills a mould along straight lines for its cooling water, makes the holes of its ejector pins, or the pins themselves with heads cut to the face they push; it measures the walls that are left and says where they are too thin."),
    when: en("On the cavity or the core of a mould, once its shape is settled: to cool it, and to push the part off."),
    steps: &[
        en("Work in the body of the cavity or the core. Draw the lines of the water, or points where pins shall push, in sketches or as lines and points in space."),
        en("Click Mould Holes, choose what it makes, and select the lines or points."),
        en("Type the diameter. For water choose the end the drill comes from: that end is carried on to the outside."),
        en("Read the thinnest walls. Places thinner than asked for are marked in the view with their wall; move the lines, or press OK all the same."),
        en("For the pins run it again, choose The pins for such holes and select the holes in the tree. They come as a body of their own."),
    ],
    inputs: &[
        en("Least wall to the part and to other holes: one and a half diameters and half a diameter are proposed. They are proposals, not a standard."),
        en("For ejector pins: the way they push (z if empty). Under More the play of the hole, how far it fits the pin, and how much wider it is behind."),
        en("For the pins: how far they stand out at the back, their foot, and a flat side on it against turning."),
    ],
    creates: en("A Mould Holes feature: the holes are taken out of the body in work, or the pins begin a body named Pins. They follow the part, the lines and each other."),
    shortcuts: en("Double-click it in the tree to change it. Selected holes for pins are taken when the command starts."),
    tips: en("Ways of the water counts the circuits: lines that meet are one. A circuit needs one opening in and one out; the others are plugged, with Thread/Tap or a plug of the library. Sizes for even cooling and the force on the pins: Mould Numbers on the tab Manufacturing."),
    dev: Dev {
        code: "commands::mould_holes (MouldHolesCommand); mould_holes (MouldHoles, made); kangal_mould::tool (between, network)",
        files: &[
            "crates/kangal-cmd-part/src/commands/mould_holes.rs",
            "crates/kangal-model/src/mould_holes/mod.rs",
            "crates/kangal-model/src/mould_holes/ways.rs",
            "crates/kangal-model/src/mould_holes/room.rs",
            "crates/kangal-model/src/mould_holes/making.rs",
            "crates/kangal-mould/src/tool/lines.rs",
        ],
        events: "run; set_field f_mh_makes, f_mh_from (Choice); click for f_mh_places, f_mh_points, f_mh_pull, f_mh_of (Slot); f_mh_diameter, f_mh_wall, f_mh_apart, f_mh_play, f_mh_guided, f_mh_relief, f_mh_behind, f_mh_foot_diameter, f_mh_foot_height (Length); f_mh_flip, f_mh_flat (Bool); ok / cancel",
        data: "FeatureKind::MouldHoles(MouldHoles { makes, places, pull, reversed, diameter, from, wall, apart, play, guided, relief, of, behind, foot_diameter, foot_height, flat })",
        kernel: "make_cylinder, boolean; SolidDistance::{crossings, nearest_on_faces} for the walls",
        tests: &[
            "crates/kangal-commands/tests/part/session_mould_holes_tests.rs::water_runs_through_a_block",
            "crates/kangal-commands/tests/part/session_mould_holes_tests.rs::pins_get_heads_of_the_face_they_push",
        ],
        notes: &["docs/design/mould-details.md"],
    },
}];
