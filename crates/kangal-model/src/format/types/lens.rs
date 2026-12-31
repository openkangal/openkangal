// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Lens Row feature in the file (docs/design/optics.md, "Lens Row").

use super::super::{f, opt, req, Shape, Ty, TypeDef};
use super::NUM;

pub(super) const LENS: &[TypeDef] = &[
    TypeDef {
        name: "Lens",
        doc: "One piece of glass of a row of lenses, turned about the axis and added to its body. The first piece keeps the row, the others name it in `of`. Its faces are `Side`: 1 front, 2 the flat ring around it, 3 rim, 4 the ring around the back, 5 back.",
        shape: Shape::Object(&[
            opt("row", Ty::Obj("LensRow"), "The surfaces. Without a meaning where `of` is given; absent: none."),
            opt("piece", Ty::Uint, "Which piece of glass of the row, from 0 on. Absent: 0."),
            opt("of", Ty::Uint, "Id of the lens that keeps the row and the place. Absent: this one."),
            opt("margin", Ty::Num, "How far the glass goes past the larger of its two faces in mm (parameter `Margin`). Absent: 0."),
            opt("plane", Ty::Obj("Reference"), "The plane the first surface touches on the axis; the light goes along its normal. Absent: the XY plane."),
            opt("center", Ty::Obj("Reference"), "A point on the axis. Absent: the point of the plane closest to the origin."),
            opt("reversed", Ty::Bool, "The light goes against the normal of the plane. Absent: `false`."),
        ]),
    },
    TypeDef {
        name: "LensRow",
        doc: "Surfaces of lenses on one axis, from the front to the back.",
        shape: Shape::Object(&[
            req("rows", Ty::Arr(&Ty::Obj("LensSurface")), "The surfaces."),
            opt("stop", Ty::Uint, "The surface whose rim limits the beam, from 0 on. Absent: 0."),
        ]),
    },
    TypeDef {
        name: "LensSurface",
        doc: "A surface of a lens and what follows it. Its height over the radius r is that of a conic with `radius` and `conic`, and `terms`.",
        shape: Shape::Object(&[
            f("radius", Ty::Num, true, "mm", "Radius in the middle, positive when the centre lies behind the surface; 0: a plane (parameter `Surface.<n>\\Radius`)."),
            f("distance", Ty::Num, true, "mm", "Along the axis to the next surface; of the last one to the image, 0: looked for (parameter `Surface.<n>\\Distance`)."),
            opt("glass", Ty::Str, "What lies behind the surface: a glass by its name, or index and Abbe number as `1.52/64`. Absent: air."),
            f("diameter", Ty::Num, true, "mm", "Of the clear face (parameter `Surface.<n>\\Diameter`)."),
            opt("conic", Ty::Num, "0 a sphere, -1 a parabola (parameter `Surface.<n>\\Conic`). Absent: 0."),
            opt("terms", Ty::Arr(NUM), "The factors of r^4, r^6 and so on in mm. Absent: none."),
        ]),
    },
];
