// SPDX-License-Identifier: AGPL-3.0-or-later
//! Format types: the notes on the faces of a part.

use super::super::{f, fields, opt, req, Shape, Ty, TypeDef};

pub(super) const PART_NOTES: &[TypeDef] = &[
    TypeDef {
        name: "PartNotes",
        doc: "Sizes, tolerances and texts on the faces of the part, and the planes they are written in.",
        shape: Shape::Object(&[
            opt("planes", Ty::Arr(&Ty::Obj("PartNotePlane")), "The planes. One no note is written in is dropped."),
            opt("notes", Ty::Arr(&Ty::Obj("PartNote")), "The notes, in the order they were made."),
            req("last", Ty::Uint, "The id the last note or plane got; ids are never reused."),
            opt("facing", Ty::Bool, "The view shows only the notes whose plane it looks at, up to 45 degrees off. Default: false."),
        ]),
    },
    TypeDef {
        name: "PartNotePlane",
        doc: "A plane notes are written in. Its axes have length 1 and are square to each other.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id."),
            req("name", Ty::Str, "Its name: `xy`, `yz`, `zx` or `Face`."),
            f("origin", Ty::Vec3, true, "mm", "A point of it. A note lies parallel to it, through the point it is about."),
            req("x", Ty::Vec3, "The reading direction."),
            req("y", Ty::Vec3, "Up."),
        ]),
    },
    TypeDef {
        name: "PartNote",
        doc: "A note on faces of the part.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id."),
            req("kind", Ty::Obj("PartNoteKind"), "What it says."),
            req("targets", Ty::Arr(&Ty::Obj("Reference")), "The faces it is about, by lasting names. When one is gone the note stays and is shown as lost."),
            req("plane", Ty::Uint, "The id of its plane."),
            f("offset", Ty::Vec2, true, "mm", "From the point it is about to its letters, along the axes of the plane."),
            f("anchor", Ty::Vec3, true, "mm", "The point it was put on; it is about the point of the face nearest to it."),
            f("height", Ty::Num, false, "mm", "The height of its letters on the part. Absent: the same on the screen at every zoom."),
            opt("hidden", Ty::Bool, "It is not shown. Default: false."),
            opt("stays", Ty::Bool, "It stays in the part: a drawing is not offered it. Default: false."),
        ]),
    },
    TypeDef {
        name: "PartNoteKind",
        doc: "What a note says.",
        shape: Shape::Choice(&[
            fields("Size", &[
                f("upper", Ty::Num, false, "mm", "The upper deviation. Absent: none said."),
                f("lower", Ty::Num, false, "mm", "The lower deviation, not above the upper one. Absent: none said."),
                opt("class", Ty::Str, "A class of ISO 286 (`H7`) in place of the two. Default: none."),
            ], "The diameter of a round face or the distance of two faces. The value is measured, never stored."),
            fields("Frame", &[
                req("characteristic", Ty::Str, "`Straightness`, `Flatness`, `Roundness`, `Cylindricity`, `LineProfile`, `SurfaceProfile`, `Parallelism`, `Perpendicularity`, `Angularity`, `Position`, `Concentricity`, `Symmetry`, `CircularRunout` or `TotalRunout`."),
                opt("diameter_zone", Ty::Bool, "The zone is a cylinder. Default: false."),
                req("value", Ty::Str, "The tolerance as written (`0.05`), mm."),
                opt("modifier", Ty::Str, "`M` (maximum material) or `L` (least). Default: none."),
                opt("datums", Ty::Arr(&Ty::Str), "The datums in their order (`A`, `A-B`, `A(M)`). Default: none."),
            ], "A tolerance frame."),
            fields("Datum", &[
                req("letter", Ty::Str, "Its letter."),
            ], "A datum feature."),
            fields("Roughness", &[
                f("value", Ty::Num, true, "µm", "The mean roughness Ra."),
            ], "A surface texture."),
            fields("Text", &[
                req("text", Ty::Str, "The text; a line break starts a new line."),
            ], "A text."),
        ]),
    },
];
