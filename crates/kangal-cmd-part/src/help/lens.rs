// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of module `lens`.

use super::{en, Dev, ToolHelp};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "lens",
        summary: en("Makes lenses from the rows a designer writes down: for each surface its radius, the way to the next one, the glass and the diameter. Every piece of glass is a solid in a body of its own, with its material."),
        when: en("To draw a lens of a catalogue or a book, to start one from a single lens, a cemented pair or three lenses, and to make it better before it is held, warmed or judged by a Light Path study."),
        steps: &[
            en("Click Lens Row and choose what to start from. The lens is shown at once."),
            en("Type the focal length: the whole lens grows or shrinks to it. Or type the surfaces into the table, one row each, from the front to the back."),
            en("Under More say which light goes through, the diameter of its beam and the angle to the edge of the picture, and press Improve: radii and distances change for the smallest spots, the focal length stays. Fit Diameters makes each face as large as that light needs."),
            en("Select a plane to stand the lens on it, and a point for its axis; without them it stands at the origin and the light goes along Z."),
            en("Press OK (Enter) or Cancel (Esc). Then add a Light Path study to see spots, contrast and what errors of making cost."),
        ],
        inputs: &[
            en("Radius: in the middle of the face, positive when its centre lies behind it; 0 is flat."),
            en("To the next: along the axis, through the glass or the air. Behind it: air, a glass of the list, or one by its index and Abbe number, which can then be typed."),
            en("Diameter: of the clear face. Where the two faces of a lens differ, a flat ring goes from the smaller one out to the rim. Glass past the faces: more of it for the holder."),
            en("Conic constant: 0 a sphere, -1 a parabola, below it a hyperbola."),
            en("Surface that is the stop: its rim limits the beam; Improve and Fit Diameters go by it."),
            en("Add Surface puts a flat one behind the row chosen; two lenses are cemented when they share a surface."),
            en("More > Faces may leave the sphere: Improve may change the conic constants too. Other glasses may be tried: each piece tries its five nearest glasses of the list, one piece at a time, and keeps what makes the spots smaller. Search widely: many other lenses are tried first."),
        ],
        creates: en("Lens.1 with the row and, in bodies of their own, a Lens for every further piece of glass, which follow it. Radii, distances and diameters are parameters a formula can drive. One undo step."),
        shortcuts: en("Double-click any piece in the tree to change the whole lens."),
        tips: en("Improve goes down from the lens it is given: start from a form near what is wanted, with as many lenses as its angle and its opening need. A lens that lost a piece of glass keeps the body of it with a note: delete it."),
        dev: Dev {
            code: "commands::lens (LensCommand; table, better); lens (Lens, tool, solid::solid); kangal_optics::lens::{rows, improve}",
            files: &[
                "crates/kangal-cmd-part/src/commands/lens/mod.rs",
                "crates/kangal-cmd-part/src/commands/lens/table.rs",
                "crates/kangal-cmd-part/src/commands/lens/better.rs",
                "crates/kangal-model/src/lens/mod.rs",
                "crates/kangal-model/src/lens/solid.rs",
                "crates/kangal-optics/src/lens/rows.rs",
                "crates/kangal-optics/src/lens/improve.rs",
                "crates/kangal-optics/src/lens/exchange.rs",
            ],
            events: "run; set_field f_lens_form (Choice), f_lens_focal, f_lens_stop, f_lens_margin; set_field_text f_lens_rows[row, column] (`f_lens_rows[#0, Radius]`); f_lens_add, f_lens_remove, f_lens_improve, f_lens_fit (buttons); click_feature / click_sub for f_lens_plane, f_lens_center; ok / cancel",
            data: "FeatureKind::Lens(Lens { row: LensRow, piece, of, margin, plane, center, reversed })",
            kernel: "revolve of the outline of each piece: planes and spheres exact, conics as cubic splines; check_solid",
            tests: &[
                "crates/kangal-commands/tests/part/session_lens_tests.rs::a_cemented_pair_is_two_bodies_of_glass",
                "crates/kangal-commands/tests/part/session_lens_tests.rs::the_whole_lens_follows_its_row",
            ],
            notes: &["docs/design/optics.md"],
        },
    },
];
