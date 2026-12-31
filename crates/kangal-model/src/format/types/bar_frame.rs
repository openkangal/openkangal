// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Frame feature in the file (docs/design/frame.md).

use super::super::{f, fields, opt, req, unit, value, Shape, Ty, TypeDef};
use super::UINT;

const REF_TO: Ty = Ty::Obj("Reference");
/// The key of a bar or a plate.
const KEY: Ty = Ty::Arr(UINT);

pub(super) const BAR_FRAME: &[TypeDef] = &[
    TypeDef {
        name: "BarFrame",
        doc: "Bars of one profile along straight lines, cut where they meet. A bar has a key: the number of its line in `lines` and, of a sketch or a curve, the number of the element or edge after it. The key of a plate is 0 and its number.",
        shape: Shape::Object(&[
            req("lines", Ty::Arr(&Ty::Obj("FrameLine")), "What the bars run along."),
            req("section", Ty::Obj("FrameSection"), "The profile of the bars and how it stands."),
            opt("others", Ty::Arr(&Ty::Obj("FrameOwnSection")), "Bars with a section of their own. Absent: none."),
            opt("up", REF_TO, "The height of the sections points along this. Absent: Z, of a bar along Z X."),
            req("two", Ty::Obj("FrameCornerKind"), "How two bars meet."),
            req("more", Ty::Obj("FrameCornerKind"), "How three or more bars meet."),
            opt("corners", Ty::Arr(&Ty::Obj("FrameCorner")), "Corners made in another way. Absent: none."),
            f("gap", Ty::Num, false, "mm", "Between the bars where they meet (parameter `Gap`). Absent: 0."),
            opt("flat", Ty::Bool, "`true`: bars are cut flat also where they end on something round. Absent: they are cut to its shape."),
            opt("parted", Ty::Bool, "`true`: lines that follow each other straight are a bar each. Absent: one bar together, with the key of the first."),
            opt("plates", Ty::Arr(&Ty::Obj("FramePlate")), "The plates on its ends and in its corners. Absent: none."),
            opt("own", KEY, "The key of the bar the body of the frame keeps. Absent: the first one."),
            opt("bodies", Ty::Arr(&KEY), "The keys of the bars and plates that were given a body, also of those whose body was deleted since. Absent: none."),
        ]),
    },
    TypeDef {
        name: "FrameLine",
        doc: "What bars of a frame run along.",
        shape: Shape::Object(&[
            req("id", *UINT, "Its number in this frame, greater than 0; it stays while others come and go."),
            req("of", REF_TO, "A sketch or a curve (all its straight lines), a reference line, a line of a sketch or a straight edge."),
        ]),
    },
    TypeDef {
        name: "FrameSection",
        doc: "A profile and how it stands on its line.",
        shape: Shape::Object(&[
            req("profile", Ty::Obj("FrameProfile"), "The profile."),
            opt("at", Ty::Obj("FrameOnLine"), "The point of the section that lies on the line. Absent: `Middle`."),
            f("offset", Ty::Vec2, false, "mm", "That point lies beside the line by so much, along the width and the height of the section. Absent: `[0, 0]`."),
            f("turn", Ty::Num, false, "rad", "Turned about the line (parameter `Turn`). Absent: 0."),
            opt("mirrored", Ty::Bool, "`true`: left and right of the section are changed over. Absent: `false`."),
        ]),
    },
    TypeDef {
        name: "FrameProfile",
        doc: "Where the profile of a bar comes from.",
        shape: Shape::Choice(&[
            value("Library", Ty::Obj("StandardChoice"), "A profile of the standard library, without length."),
            value("Drawn", *UINT, "The one closed outline of the sketch with this id."),
        ]),
    },
    TypeDef {
        name: "FrameOnLine",
        doc: "A point of a section: of its box, or its centre of mass.",
        shape: Shape::Choice(&[
            unit("Mass", "The centre of mass."),
            unit("Middle", "The middle of the box."),
            unit("Top", "The middle of its upper side."),
            unit("Bottom", "The middle of its lower side."),
            unit("Left", "The middle of its left side."),
            unit("Right", "The middle of its right side."),
            unit("TopLeft", "A corner of the box."),
            unit("TopRight", "A corner of the box."),
            unit("BottomLeft", "A corner of the box."),
            unit("BottomRight", "A corner of the box."),
        ]),
    },
    TypeDef {
        name: "FrameOwnSection",
        doc: "A bar with a section of its own.",
        shape: Shape::Object(&[
            req("bar", KEY, "The key of the bar."),
            req("section", Ty::Obj("FrameSection"), "Its section."),
        ]),
    },
    TypeDef {
        name: "FrameCornerKind",
        doc: "How bars end where they meet.",
        shape: Shape::Choice(&[
            unit("Mitre", "Each is cut half way to the others."),
            unit("InTurn", "The first runs to the far side of the others, each other one ends on those before it."),
        ]),
    },
    TypeDef {
        name: "FrameCorner",
        doc: "A corner that is not made by the rule of the frame.",
        shape: Shape::Object(&[
            req("bar", KEY, "It is where this bar begins."),
            opt("end", Ty::Bool, "`true`: where it ends. Absent: `false`."),
            req("kind", Ty::Obj("FrameCornerKind"), "How it is made."),
            opt("order", Ty::Arr(&KEY), "The bars that go before the others, the first one first. Absent: as the lines were picked."),
        ]),
    },
    TypeDef {
        name: "FramePlate",
        doc: "A plate on an end or in a corner of a frame.",
        shape: Shape::Object(&[
            req("id", *UINT, "Its number in this frame, greater than 0."),
            req("bar", KEY, "It is where this bar begins."),
            opt("end", Ty::Bool, "`true`: where it ends. Absent: `false`."),
            req("kind", Ty::Obj("FramePlateKind"), "Which plate."),
            f("thickness", Ty::Num, true, "mm", "Its thickness (parameter `Plate.<id>\\Thickness`)."),
        ]),
    },
    TypeDef {
        name: "FramePlateKind",
        doc: "The plates of a frame.",
        shape: Shape::Choice(&[
            unit("Cap", "The outline of the bar on its end; the bar gets shorter by it."),
            fields("Inside", &[
                f("room", Ty::Num, true, "mm", "Between the plate and the wall."),
            ], "Inside a closed profile, flush with its end."),
            fields("Foot", &[
                f("border", Ty::Num, true, "mm", "It stands out over the box of the section by so much."),
                f("hole", Ty::Num, true, "mm", "Diameter of the holes at its four corners; 0: none."),
                f("edge", Ty::Num, true, "mm", "From the middle of a hole to the edges."),
            ], "A rectangle on the end; the bar gets shorter by it."),
            fields("Gusset", &[
                req("other", KEY, "The bar it joins this one to."),
                f("legs", Ty::Vec2, true, "mm", "Its length along this bar and along the other one, from the corner between them. Of another one that passes, a negative length goes against its direction."),
                f("clear", Ty::Num, true, "mm", "Its inner corner is cut off by so much along both."),
            ], "A triangle in the corner between two bars, in their middle."),
        ]),
    },
];
