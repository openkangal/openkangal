// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Cage Skin (docs/design/cage.md).

use super::{en, Dev, ToolHelp};

const FILES: &[&str] = &[
    "crates/kangal-cage/src/lib.rs",
    "crates/kangal-cage/src/fit.rs",
    "crates/kangal-mesh/src/coarse.rs",
    "crates/kangal-model/src/cage_skin.rs",
    "crates/kangal-model/src/cage_round.rs",
    "crates/kangal-cmd-surface/src/commands/cage.rs",
    "crates/kangal-cmd-surface/src/modules/cage.rs",
];

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "gsd_cage",
    summary: en("Shapes a smooth surface by pulling the faces, edges and points of a coarse cage round it, like clay."),
    when: en("For a handle, a housing, a toy, a bottle or any free shape that begins as an idea and not as curves; the result is exact and goes on into every other command."),
    steps: &[
        en("Click Cage Skin in SURFACES. A box with its smooth surface is there at once; choose under Begin with a box, a ball, a tube an outline drawn as straight lines, or a scan or body, and type its size. Round a scan or body the cage is made with Lay the cage round it."),
        en("Choose under Pick points, edges or faces, and drag a handle in the view. Click handles to pick several and drag one of them to move all."),
        en("Choose under Do what else is done to the things picked, set its value and press Apply: push faces out, cut a loop of new edges, sharpen edges, bridge two faces, close a hole, join points, delete faces."),
        en("Press OK. Close Surface makes a body of a closed one, Thick Surface a wall of an open one."),
    ],
    inputs: &[
        en("Begin with, and its sizes: only while nothing was shaped. Begin anew brings these rows back. An outline is read once; the cage does not follow it later."),
        en("Scan or body: a closed imported mesh or a solid body. The cage gets faces of four sides along the main axes of the shape, and its points are moved until the smooth surface lies on it. Size of a face: 0 takes an eighth of the longest side, or half of the thinnest wall. Within: smaller faces are tried, up to three times, until the surface lies that near everywhere. Read afterwards: the faces, how far the surface lies off on the whole and at the worst place, and the thinnest wall found."),
        en("Pick, and Picked: what the handles stand at, and the numbers of those picked, which can be typed too. Points near go along within: a move takes the points within this distance along, less and less."),
        en("Sharpness of an edge: 0 is smooth, up to 5 the rounding gets smaller, 5 is a sharp line. Corner on or off: a sharp line or a border has a corner at that point."),
        en("Surface through the points: the surface goes through the points of the cage instead of staying within them. Handles on the surface: the points are taken hold of where the surface is, and one dragged alone takes the surface along by just as much."),
        en("Mirror plane: the cage is one half, the other is its picture. Points of the border at the plane stay in it, and the halves run into each other smoothly, or with Sharp at the mirror plane in a line."),
        en("Finer patches round odd corners (0 to 4): an odd corner is a point where other than four edges meet. More rings make the angles between the patches there smaller, and more faces; 3 keeps them under half a degree on most shapes."),
    ],
    creates: en("A Cage Skin feature (Cage Skin.1, ...) whose result is a sheet, closed where the cage is, in the geometrical set in work, else the last set, else a new one. One undo step."),
    shortcuts: en("Double-click Cage Skin.1 to shape it on. One step back in the dialog takes the last pull or command back."),
    tips: en("Begin coarse and cut loops only where more shape is needed. Keep four edges at a point where you can: at odd corners the bend is not even, and reflections show it; prefer three or five edges to six and more, and put such points where the surface is flat. A flat part closed in by sharp edges becomes one plane face, so a box with all edges sharp is a true box. A box of only six faces cannot follow every pull with Surface through the points: cut a loop first. A cage round a scan is right for soft shapes; it rounds sharp edges off, so take a block or a turned part from the scan with Fit to Mesh instead. It is made once and does not follow the scan later. The cage has no parameters; a face keeps its name while the cage keeps its faces, so later features hold when points are pulled."),
    dev: Dev {
        code: "commands::cage::CageCommand; cage_skin::cage_skin; kangal_cage::skin",
        files: FILES,
        events: "run, pick, set_field, press, set_field_text, click_handle, drag_handle, ok",
        data: "FeatureKind::CageSkin(CageSkin { cage, mirror, sharp_middle, rounds, through })",
        kernel: "kangal_cage::{skin, push_out, cut_loop, bridge, fill, weld, delete, mirrored, through_points, drawn_to, off}; kangal_mesh::coarse::Coarse::net",
        tests: &[
            "crates/kangal-commands/tests/surface/session_cage_tests.rs::a_face_is_pushed_out_and_the_skin_becomes_a_body",
            "crates/kangal-commands/tests/surface/session_cage_tests.rs::half_a_cage_and_its_picture",
            "crates/kangal-commands/tests/surface/session_cage_tests.rs::an_outline_of_lines_begins_a_cage",
            "crates/kangal-commands/tests/surface/session_cage_tests.rs::a_cage_goes_round_a_scan",
            "crates/kangal-model/src/cage_round.rs::a_cage_round_a_ball",
            "crates/kangal-cage/src/tests.rs::the_patches_of_a_cube",
        ],
        notes: &["docs/design/cage.md"],
    },
}];
