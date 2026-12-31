// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Mould Holes feature in the file (docs/design/mould-details.md).

use super::super::{f, opt, unit, Shape, Ty, TypeDef};

pub(super) const MOULD_HOLES: &[TypeDef] = &[
    TypeDef {
        name: "MouldHoles",
        doc: "Mould Holes: drilled lines for water, holes for ejector pins, or the pins for such holes. Its faces are `Side`: 16 times the number of the hole (from 0), and 1 to 3 the hole or the pin (wall, the end behind, the end in front), 4 to 6 the wider part behind, 7 to 9 a pin behind the body, 10 to 12 its foot, 13 to 15 its flat side.",
        shape: Shape::Object(&[
            opt("makes", Ty::Obj("HolesFor"), "What is made. Absent: `Water`."),
            opt("places", Ty::Arr(&Ty::Obj("Reference")), "For `Water` sketches, lines or edges, all of them straight; for `Pins` points or sketches of points."),
            opt("pull", Ty::Obj("Reference"), "The way the pins push: a line, an edge, an axis or a plane (its normal). Absent: z."),
            opt("reversed", Ty::Bool, "The other way. Absent: `false`."),
            f("diameter", Ty::Num, true, "mm", "Of the hole for water, or of the pin (parameter `Diameter`). `PinBodies` take that of their holes."),
            opt("from", Ty::Obj("DrilledFrom"), "With `Water`: the ends of the lines that are carried on to the outside. Absent: `Start`."),
            f("wall", Ty::Num, true, "mm", "With `Water`: the least wall to the faces of the body that are no holes (parameter `Wall`). Less is a warning."),
            f("apart", Ty::Num, true, "mm", "The least wall to other holes, for `Pins` to every face (parameter `Apart`). Less is a warning."),
            f("play", Ty::Num, false, "mm", "With `Pins`: the hole beyond the pin, on the diameter (parameter `Play`). Absent: 0."),
            f("guided", Ty::Num, false, "mm", "With `Pins`: how far behind the face the hole fits the pin; 0: all through (parameter `Guided`). Absent: 0."),
            f("relief", Ty::Num, false, "mm", "With `Pins`: how much wider the hole is behind that, on the diameter (parameter `Relief`). Absent: 0."),
            opt("of", Ty::Uint, "With `PinBodies`: the id of the Mould Holes of kind `Pins` they are for."),
            f("behind", Ty::Num, false, "mm", "With `PinBodies`: how far they stand out at the back (parameter `Behind`). Absent: 0."),
            f("foot_diameter", Ty::Num, false, "mm", "With `PinBodies`: of the foot (parameter `FootDiameter`). Absent: 0."),
            f("foot_height", Ty::Num, false, "mm", "With `PinBodies`: of the foot; 0: no foot (parameter `FootHeight`). Absent: 0."),
            opt("flat", Ty::Bool, "With `PinBodies`: the foot has a flat side, so that a leaning head cannot turn. Absent: `false`."),
        ]),
    },
    TypeDef {
        name: "HolesFor",
        doc: "What Mould Holes make.",
        shape: Shape::Choice(&[
            unit("Water", "Holes along lines, taken out of the body."),
            unit("Pins", "Holes through the body for ejector pins, taken out of it."),
            unit("PinBodies", "The pins for the holes of `of`, added to the body, their heads cut to the face they push."),
        ]),
    },
    TypeDef {
        name: "DrilledFrom",
        doc: "The ends of the lines that are carried on to the outside of the body.",
        shape: Shape::Choice(&[
            unit("Start", "Where each line starts."),
            unit("End", "Where each line ends."),
            unit("Both", "Both ends."),
            unit("Drawn", "None: the lines are as long as they are drawn."),
        ]),
    },
];
