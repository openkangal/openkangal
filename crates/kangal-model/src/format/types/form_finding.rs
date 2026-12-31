// SPDX-License-Identifier: AGPL-3.0-or-later
//! Format types: surfaces a net or a cage gives: Form Finding, Cage Skin.

use super::super::{f, opt, req, unit, Shape, Ty, TypeDef};

pub(super) const FORM_FINDING: &[TypeDef] = &[
    TypeDef {
        name: "FormFinding",
        doc: "A Form Finding (docs/design/form-finding.md): the surface that forces give between curves, a sheet through a net in balance.",
        shape: Shape::Object(&[
            opt("kind", Ty::Obj("FormKind"), "What gives the shape. Default `Film`."),
            opt("boundary", Ty::Arr(&Ty::Obj("Reference")), "One closed curve, or the first of two. Default empty: the feature fails."),
            opt("second", Ty::Arr(&Ty::Obj("Reference")), "The curve opposite the first; both open or both closed. Default empty."),
            opt("corners_only", Ty::Bool, "Without `second`: held at its four sharpest corners only, the edges between them free. Default `false`."),
            opt("direction", Ty::Obj("Reference"), "`Membrane`: along which `tension` acts. `Hanging`, `Standing`: what is up; absent: the part's Z axis."),
            f("tension", Ty::Num, false, "N/mm", "The tension of a film, or of a membrane along the direction (parameter `Tension`). Default 1."),
            f("across", Ty::Num, false, "N/mm", "The tension of a membrane across the direction (parameter `CrossTension`). Default 1."),
            f("pressure", Ty::Num, false, "MPa", "The pressure on one side of a film or a membrane, on the other when negative (parameter `Pressure`). Default 0."),
            f("cable", Ty::Num, false, "N", "The force in the cable along each free edge of a film or a membrane (parameter `Cable`). Default 500."),
            f("rise", Ty::Num, false, "mm", "`Hanging`, `Standing`: how far the net goes beyond its held curves (parameter `Rise`). Default 20."),
            opt("cells", Ty::Uint, "Steps of the net along the longest side, 8 to 64 (parameter `Cells`). Default 24."),
        ]),
    },
    TypeDef {
        name: "FormKind",
        doc: "What gives a `FormFinding` its shape.",
        shape: Shape::Choice(&[
            unit("Film", "The same tension in all directions."),
            unit("Membrane", "A tension along a direction and one across it."),
            unit("Hanging", "The own weight, all pulled."),
            unit("Standing", "The hanging net turned over, all pressed."),
        ]),
    },
    TypeDef {
        name: "CageSkin",
        doc: "A Cage Skin (docs/design/cage.md): the smooth surface of a coarse cage.",
        shape: Shape::Object(&[
            req("cage", Ty::Obj("Cage"), "The cage as it stands."),
            opt("mirror", Ty::Obj("Reference"), "A plane: the other half is the picture of the cage behind it. Absent: the cage is the whole."),
            opt("sharp_middle", Ty::Bool, "With `mirror`: a sharp line where the halves meet. Default `false`."),
            opt("rounds", Ty::Uint, "Rings of ever smaller patches round each corner where other than four edges meet, 0 to 4. Default 3."),
            opt("through", Ty::Bool, "The surface goes through the points of the cage instead of within them. Default `false`."),
        ]),
    },
    TypeDef {
        name: "Cage",
        doc: "Faces over points. An edge has one face or two that run against each other along it, and the faces at a point lie round it in one fan.",
        shape: Shape::Object(&[
            f("points", Ty::Arr(&Ty::Vec3), true, "mm", "The points."),
            req("faces", Ty::Arr(&Ty::Arr(&Ty::Uint)), "Each face: the indices of its three or more points, against the clock seen from outside."),
            opt("creases", Ty::Arr(&Ty::Obj("CageCrease")), "The edges that are not smooth. Default empty."),
            opt("corners", Ty::Arr(&Ty::Uint), "The indices of points where a sharp line or a border has a corner of its own. Default empty."),
        ]),
    },
    TypeDef {
        name: "CageCrease",
        doc: "How sharp an edge of a cage is.",
        shape: Shape::Object(&[
            req("edge", Ty::Arr(&Ty::Uint), "The indices of its two points."),
            req("sharp", Ty::Num, "0 smooth; up to 5 rounded over less and less of the faces beside it; 5 a sharp line."),
        ]),
    },
];
