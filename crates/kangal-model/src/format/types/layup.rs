// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Layup feature in the file (docs/design/composites.md).

use super::super::{f, opt, req, unit, Shape, Ty, TypeDef};
use super::NUM;

const PAIR: Ty = Ty::Arr(NUM);
const RULE: &str = "In place of `contour`: where it lies, `tube(0,0,0; 0,0,1; 30) and not slab(0,0,0; 1,0,0; 20)`, numbers in mm. `ball(point; radius)`, `tube(point; direction; radius)`, `slab(point; direction; width)` with the point in its middle, joined by `and`, `or`, `not` and brackets. Absent: by `contour`.";

pub(super) const LAYUP: &[TypeDef] = &[
    TypeDef {
        name: "Layup",
        doc: "Plies laid on a surface. The solid of the plies, with steps where they end, is added to the body. Its faces are `StartCap` (on the surface), `EndCap` (over the plies) and `Side`.",
        shape: Shape::Object(&[
            opt("surface", Ty::Opt(&Ty::Obj("Reference")), "The whole surface that is laid on. `null` until one is picked."),
            req("flip", Ty::Bool, "`true`: laid on the side against the normal of the surface."),
            opt("direction", Ty::Opt(&Ty::Obj("Reference")), "The direction of 0 degrees: a line, an edge, an axis. `null` until one is picked."),
            opt("follow", Ty::Bool, "`true`: `direction` holds curves, and 0 degrees at a place is the direction of the curve at its nearest point. Absent: `false`."),
            opt("zero", Ty::Obj("ZeroBy"), "`round` and `radial`: `direction` holds an axis (`radial`: or a point), and 0 degrees goes round it or away from it. Absent: `direction`."),
            opt("turns", Ty::Arr(&Ty::Obj("LayupTurn")), "By how much 0 degrees is turned at places; between them the directions are mixed by the square of the distance. Absent: none."),
            opt("stacks", Ty::Arr(&Ty::Obj("NamedStack")), "Laminates with names, which written ones may use. Absent: none."),
            f("slant", Ty::Num, false, "deg", "Between the edges of a core within a contour and the surface. In degrees. Absent: 0, upright edges."),
            req("materials", Ty::Arr(&Ty::Obj("PlyMaterial")), "The materials the plies are cut from."),
            req("plies", Ty::Arr(&Ty::Obj("PlyRow")), "The plies in the order they are laid, the first one on the surface."),
            opt("zones", Ty::Arr(&Ty::Obj("LayupZone")), "Zones with a laminate each. When there are any, the plies are made from them and `plies` is not used. Absent: none."),
            opt("net", Ty::Obj("LayupNet"), "Curves over the surface whose cells are zones. Absent: none."),
            opt("out_of", Ty::Obj("LayupOutOf"), "The plies are those that fill a solid; `plies` and `zones` are not used then. Absent: they are not."),
            opt("table", Ty::Arr(&Ty::Obj("LayupTableRow")), "The plies told by the zones they lie in, the first one on the surface. When there are any, `laminate` of the zones is not used. Absent: none."),
            opt("borders", Ty::Arr(&Ty::Obj("LayupBorder")), "Borders of two zones at which the plies end in a way of their own. Absent: all end as `slope` says, the inner ones first and two in one place."),
            opt("keep_free", Ty::Obj("Reference"), "Closed curves on the surface, each around a field in which no ply should end and no seam lies. Absent: none."),
            f("keep_margin", Ty::Num, false, "mm", "How much wider these fields are taken. Absent: 0."),
            opt("seams", Ty::Obj("LayupSeams"), "Plies without cuts of their own that are wider than their roll are divided along their fibres. Absent: they are not."),
            req("slope", Ty::Num, "Length over height of the steps between zones (parameter `Slope`). With `out_of` what the ends of the plies are held against."),
            opt("mirrored", Ty::Obj("LayupMirrored"), "It is the picture of another layup and follows it; only `solid` counts beside. Absent: it is a layup of its own."),
            req("solid", Ty::Bool, "`false`: the plies leave the body as it is."),
            f("border", Ty::Num, false, "mm", "What is cut around every ply and trimmed off after curing. Absent: 0."),
            f("joint", Ty::Num, false, "mm", "How far the pieces of a ply lie on each other where they meet; below 0 the gap between them. Absent: 0."),
            f("stagger", Ty::Num, false, "mm", "How far the straight cuts (`cut_angles`) of plies cut at the same angle are moved apart, in turn. Absent: 0."),
            opt("places", Ty::Uint, "Over so many places these cuts are spread, 2 to 50. Absent: 3."),
        ]),
    },
    TypeDef {
        name: "LayupMirrored",
        doc: "The layup and the plane it is mirrored in. Angles, measured from the mirrored direction, have the opposite sign; the order of the plies stays, counted from the surface.",
        shape: Shape::Object(&[
            req("layup", Ty::Uint, "Id of a layup before this one that is no picture itself."),
            req("plane", Ty::Obj("Reference"), "A plane or a flat face."),
        ]),
    },
    TypeDef {
        name: "LayupOutOf",
        doc: "Plies that fill a solid from the surface on. A ply covers the places over which the solid stands high enough for it.",
        shape: Shape::Object(&[
            opt("solid", Ty::Opt(&Ty::Uint), "Id of the body whose shape is wanted. `null` until one is picked."),
            req("laminate", Ty::Str, "The layers from the surface up, laid over and over: `[45/-45/0/90]`."),
            req("inside", Ty::Num, "How much of its thickness has to lie in the solid for a ply to reach a place: 1 all of it, 0.5 its middle, 0 nothing, so that the solid is filled."),
            f("smallest", Ty::Num, true, "mm", "Pieces of plies narrower than this are left out."),
            opt("covered", Ty::Bool, "`true`: the plies that reach farther lie over those that end sooner. Absent: `false`, under them."),
            opt("squeeze", Ty::Num, "How much a ply may be thinner or thicker so that a whole number of them comes out, as a share. Used where the solid is equally thick everywhere. Absent: 0."),
            f("left", Ty::Num, false, "mm", "Thickness on the far side that is laid from there. Absent: 0."),
            opt("core", Ty::Obj("LayupCore"), "A core in the middle. Absent: none."),
        ]),
    },
    TypeDef {
        name: "LayupCore",
        doc: "A core between the plies on the surface and those of the other side.",
        shape: Shape::Object(&[
            req("under", Ty::Uint, "Plies between the surface and the core. Further ones lie only where there is no core."),
            f("least", Ty::Num, true, "mm", "The core ends where it would be thinner."),
            opt("body", Ty::Bool, "`true`: the feature makes the core in place of the plies. Absent: `false`."),
        ]),
    },
    TypeDef {
        name: "PlyRow",
        doc: "One ply.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "Its name in the ply book."),
            req("material", Ty::Uint, "Which one of `materials`, from 0."),
            f("angle", Ty::Num, true, "deg", "From the direction of the layup to the fibres, anticlockwise seen from the top. In degrees, unlike the angles of geometry."),
            opt("contour", Ty::Obj("Reference"), "Closed curves on the surface: the ply lies within the largest one and outside of the others. Absent: the whole surface."),
            opt("cut", Ty::Obj("Reference"), "Curves on the surface, each from edge to edge of the ply, along which it is cut into pieces. Absent: none."),
            opt("cut_angles", Ty::Arr(NUM), "More such cuts, straight over the surface through the start of the ply: degrees from the direction of the layup there. Absent: none."),
            opt("rule", Ty::Str, RULE),
            f("back", Ty::Num, false, "mm", "How far it is cut back from its contour all round; below 0 let out. Absent: 0."),
        ]),
    },
    TypeDef {
        name: "LayupNet",
        doc: "Curves over the surface in two directions, such as ribs and spars.",
        shape: Shape::Object(&[
            req("curves", Ty::Arr(&Ty::Opt(&Ty::Obj("Reference"))), "Two entries, one for each direction: curves that each run from edge to edge and do not cross those of their own direction, or `null`."),
        ]),
    },
    TypeDef {
        name: "LayupTableRow",
        doc: "A ply told by the zones it lies in.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "Its name in the ply book."),
            req("material", Ty::Uint, "Which one of `materials`, from 0."),
            f("angle", Ty::Num, true, "deg", "From the direction of the layup to the fibres, as in `PlyRow`."),
            req("zones", Ty::Arr(&Ty::Uint), "Which of `zones` it lies in, from 0, rising."),
        ]),
    },
    TypeDef {
        name: "LayupBorder",
        doc: "How plies end from one zone into its neighbour.",
        shape: Shape::Object(&[
            req("zones", Ty::Arr(&Ty::Uint), "The two of `zones`, from 0, the smaller number first."),
            req("order", Ty::Obj("PlyEnding"), "Which plies end first."),
            req("single", Ty::Bool, "`true`: every ply ends alone. `false`: two end in one place."),
            req("slope", Ty::Num, "Length over height of the steps."),
            opt("lengths", Ty::Arr(NUM), "From one end to the next in mm, in place of the slope; the last one counts for all that follow. Absent: the slope."),
        ]),
    },
    TypeDef {
        name: "PlyEnding",
        doc: "Which plies end first between two zones.",
        shape: Shape::Choice(&[
            unit("inner", "Those nearest to the middle, so that the outer ones cover all ends."),
            unit("outer", "Those farthest from the middle."),
            unit("alternating", "In turn from the middle down and from the top in."),
        ]),
    },
    TypeDef {
        name: "LayupSeams",
        doc: "What the seams of plies wider than their roll keep.",
        shape: Shape::Object(&[
            f("apart", Ty::Num, true, "mm", "Between seams of plies in the same direction."),
            f("least", Ty::Num, true, "mm", "No piece is narrower than this."),
            f("per_seam", Ty::Num, false, "mm", "With rolls of several widths: a seam counts as so much width of cloth. Absent: 0."),
        ]),
    },
    TypeDef {
        name: "LayupZone",
        doc: "A part of the surface with the same laminate all over.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "Its name."),
            opt("contour", Ty::Obj("Reference"), "Closed curves on the surface. Absent: the whole surface."),
            req("laminate", Ty::Str, "The angles from the surface up, `[45/-45/0_2/90]s`, all of the first material; stacks of `stacks` may stand in it by their names: `[skin/0/skin@90]`."),
            opt("rule", Ty::Str, RULE),
            opt("cell", Ty::Arr(&Ty::Uint), "A cell of `net` in place of a contour: how many curves of the first and of the second direction lie before it. Absent: none."),
            opt("strip", Ty::Num, "A strip between two other zones, without a laminate of its own: the plies that end between those two end spread over it. The share of its width free of ends at both sides, 0 and more, below 0.5. Absent: it is none."),
        ]),
    },
    TypeDef {
        name: "ZeroBy",
        doc: "What 0 degrees is measured by.",
        shape: Shape::Choice(&[
            unit("direction", "One direction, or curves with `follow`."),
            unit("round", "Round an axis."),
            unit("radial", "Away from an axis or a point."),
        ]),
    },
    TypeDef {
        name: "LayupTurn",
        doc: "0 degrees turned at a place.",
        shape: Shape::Object(&[
            f("at", Ty::Arr(NUM), true, "mm", "Three coordinates."),
            f("angle", Ty::Num, true, "deg", "Anticlockwise seen from the top. In degrees."),
        ]),
    },
    TypeDef {
        name: "NamedStack",
        doc: "A laminate with a name.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "Letters and digits, a letter first."),
            req("laminate", Ty::Str, "As that of a zone."),
        ]),
    },
    TypeDef {
        name: "PlyMaterial",
        doc: "A layer of composite material. 1 is the direction of the fibres, 2 lies across them in the layer, 3 goes through it.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "Its name."),
            opt("kind", Ty::Obj("PlyKind"), "Absent: `one_direction`."),
            f("thickness", Ty::Num, true, "mm", "Of one cured layer."),
            req("lamina", Ty::Obj("Lamina"), "Elasticity and expansion."),
            opt("density", Ty::Num, "kg/mm³. Absent: 0."),
            opt("strength", Ty::Obj("PlyStrength"), "Strengths. Absent: not known."),
            opt("strains", Ty::Obj("PlyStrains"), "Largest strains. Absent: the strengths over the moduli."),
            opt("toughness", PAIR, "Energy of a crack between the fibres in N/mm, pulled open and sheared. Absent: not known."),
            opt("core", Ty::Obj("PlyCore"), "Values of a core."),
            opt("width", Ty::Num, "Width of the roll in mm."),
            opt("more_widths", Ty::Arr(NUM), "Widths of the other rolls it comes on, mm. Absent: none."),
            opt("shear_limits", PAIR, "Change of the angle between the threads in degrees that is marked, and that is not to be passed. Absent: 15 and 30."),
            opt("cost", Ty::Num, "Money per mm²."),
            opt("source", Ty::Str, "Where the values come from, in words. Absent: not said."),
        ]),
    },
    TypeDef {
        name: "PlyKind",
        doc: "What a layer is made of.",
        shape: Shape::Choice(&[
            unit("one_direction", "Fibres along 1 only."),
            unit("fabric", "Threads along 1 and 2."),
            unit("core", "Light and thick, between two faces."),
            unit("even", "The same in every direction."),
        ]),
    },
    TypeDef {
        name: "Lamina",
        doc: "Elasticity of a layer in MPa.",
        shape: Shape::Object(&[
            req("e1", Ty::Num, "Young's modulus along 1."),
            req("e2", Ty::Num, "Young's modulus along 2."),
            req("nu12", Ty::Num, "Contraction along 2 when pulled along 1."),
            req("g12", Ty::Num, "Shear modulus in the layer."),
            req("g13", Ty::Num, "Shear modulus through the layer along 1."),
            req("g23", Ty::Num, "Shear modulus through the layer along 2."),
            opt("heat", PAIR, "Expansion per kelvin along 1 and 2. Absent: 0."),
            opt("moisture", PAIR, "Expansion per share of moisture along 1 and 2. Absent: 0."),
            opt("shrink", PAIR, "Strain along 1 and 2 when the resin hardens; shrinking is below 0. Absent: 0."),
        ]),
    },
    TypeDef {
        name: "PlyStrength",
        doc: "Strengths of a layer in MPa, all above 0.",
        shape: Shape::Object(&[
            req("pull1", Ty::Num, "Pulled along 1."),
            req("push1", Ty::Num, "Pushed along 1."),
            req("pull2", Ty::Num, "Pulled along 2."),
            req("push2", Ty::Num, "Pushed along 2."),
            req("shear12", Ty::Num, "Sheared in the layer."),
            opt("between", PAIR, "Shear between the layers, along the fibres and across them."),
        ]),
    },
    TypeDef {
        name: "PlyStrains",
        doc: "Largest strains of a layer, all above 0.",
        shape: Shape::Object(&[
            req("pull1", Ty::Num, "Pulled along 1."),
            req("push1", Ty::Num, "Pushed along 1."),
            req("pull2", Ty::Num, "Pulled along 2."),
            req("push2", Ty::Num, "Pushed along 2."),
            req("shear12", Ty::Num, "Sheared in the layer."),
        ]),
    },
    TypeDef {
        name: "PlyCore",
        doc: "What a core needs besides the values of a layer.",
        shape: Shape::Object(&[
            req("e3", Ty::Num, "Young's modulus through the thickness, MPa."),
            opt("cell", Ty::Num, "Width of a cell of a honeycomb in mm. Absent: no cells."),
        ]),
    },
];
