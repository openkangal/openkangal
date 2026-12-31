// SPDX-License-Identifier: AGPL-3.0-or-later
//! Format types: Generative Texture (docs/design/implicit-core.md).

use super::super::{f, opt, req, unit, value, Shape, Ty, TypeDef};

pub(super) const TEXTURE: &[TypeDef] = &[
    TypeDef {
        name: "ImplicitBody",
        doc: "A Generative Texture implicit body (docs/design/implicit-core.md §11): an `kangal-implicit` expression whose leaves `in0`, `in1`, ... are the inputs (a part body is its exact B-rep distance, an implicit feature its own expression) and whose numbers may be named parameters. The update makes the expression and a preview mesh, neither stored.",
        shape: Shape::Object(&[
            req("generator", Ty::Obj("ImplicitGenerator"), "What wrote the expression; the dialog that edits it."),
            opt("inputs", Ty::Arr(&Ty::Uint), "Ids of the features bound to the leaves `in0`, `in1`, ...: bodies or implicit features. Default empty."),
            opt("params", Ty::Arr(&Ty::Obj("ImplicitParam")), "The named numbers of the expression, parameters of the feature (`TPMS Fill.1\\Cell`). A fill may have rules among them, each absent or 0 when not used: `Share` (percent of the room that is solid; the wall follows), `OneSide`, `Round` and `RoundEven` (cells in a turn round an axis; growing outwards), `Ends` (1 loose struts left out, 2 joined by a net), `Flat` and `Bridge` (struts flatter than an angle left out unless shorter); a texture `Turn`, `Once`, `MiddleU`, `MiddleV`, `Inverted`. Default empty."),
            req("graph", Ty::Str, "The expression: an `kangal-implicit` JSON document, where a number may be `{\"param\": name}` naming one of `params`."),
            opt("cell", Ty::Num, "The cell size of the preview mesh, mm; 0 chooses half the thinnest wall parameter. Default 0. Parameter `PreviewCell`."),
            opt("grading", Ty::Obj("ImplicitGrading"), "How a fill's wall or strut radius and its cell change over the part (docs/design/implicit-core.md §12). Absent: constant."),
            opt("keep_out", Ty::Obj("KeepOut"), "Where a TPMS or lattice fill stays solid (docs/design/implicit-core.md §13): within parameter `Sleeve` mm of the faces and of the bodies. Absent: nowhere."),
            opt("surface", Ty::Obj("SurfaceMap"), "A surface texture's mapping and image (docs/design/surface-texture.md); its faces are `grading.faces`, its mapping direction `grading.direction`. Absent: Face UV, no image."),
            opt("grids", Ty::Arr(&Ty::Obj("StoredGrid")), "Voxel grids kept in the part, read by the expression as the leaves `grid0`, `grid1`, ... (docs/design/voxel-grid.md). Default empty."),
            opt("origin", Ty::Obj("GridOrigin"), "Where the grids were worked out. Absent: not known, or sampled in the part."),
            opt("support", Ty::Obj("SupportRecipe"), "How the grid was made when it is supports for the printer (docs/design/additive.md); they are made anew only when asked. Absent: it is none, or was made before this was kept."),
        ]),
    },
    TypeDef {
        name: "SupportRecipe",
        doc: "How supports for the printer were made (docs/design/additive.md). Lengths in mm, angles in rad.",
        shape: Shape::Object(&[
            req("body", Ty::Uint, "Id of the body they hold up."),
            req("up", Ty::Vec3, "The way up in the part, unit length."),
            req("form", Ty::Obj("SupportForm"), "What they are made of."),
            req("angle", Ty::Num, "What is flatter than this from the horizontal is held."),
            req("pitch", Ty::Num, "From one wall, branch or strut to the next."),
            req("thick", Ty::Num, "The thickness of a wall, a strut or a branch before it joins others."),
            req("neck", Ty::Num, "Across a neck where it touches the part."),
            req("neck_height", Ty::Num, "Along a neck."),
            req("gap", Ty::Num, "Between the supports and the part beside them."),
            opt("above", Ty::Num, "Free between a support and the part above it, as asked; whole layers are left. Default 0: necks touch it."),
            opt("below", Ty::Num, "Free between the part and a support that stands on it. Default 0."),
            opt("layer", Ty::Num, "The height of a layer. Default 0: the gaps are left as asked."),
            opt("plate_only", Ty::Bool, "Supports stand on the plate only. Default false: on the part too."),
            opt("keep_free", Ty::Arr(&Ty::Obj("FaceName")), "Faces no support holds or stands on. Default empty."),
            opt("marks", Ty::Arr(&Ty::Obj("SupportMark")), "Supports put on faces or taken from them by hand; the last one on a place decides. Default empty."),
            req("made_for", Ty::Arr(&Ty::Num), "What the body was like when they were made: the numbers of its faces and corners, the sums of the corners and of their squares, the box round it, the sum of the squares of the middles of its edges."),
        ]),
    },
    TypeDef {
        name: "SupportForm",
        doc: "What supports are made of.",
        shape: Shape::Choice(&[
            unit("Walls", "Thin walls that cross."),
            unit("Trees", "Branches that join on their way down."),
            unit("Lattice", "Struts that lean by 45 degrees."),
        ]),
    },
    TypeDef {
        name: "SupportMark",
        doc: "Supports put on a face, or taken from it, by hand.",
        shape: Shape::Object(&[
            req("add", Ty::Bool, "Put there (true) or taken away (false)."),
            req("face", Ty::Obj("FaceName"), "The face."),
            opt("spot", Ty::Obj("SupportSpot"), "Only round a place on it. Absent: the whole face."),
        ]),
    },
    TypeDef {
        name: "SupportSpot",
        doc: "A place on a face with a radius.",
        shape: Shape::Object(&[
            req("at", Ty::Vec2, "The two parameters of the surface of the face there."),
            req("radius", Ty::Num, "mm."),
        ]),
    },
    TypeDef {
        name: "StoredGrid",
        doc: "A voxel grid kept in the part, in the part's coordinates (docs/design/voxel-grid.md).",
        shape: Shape::Object(&[
            req("kind", Ty::Obj("GridKind"), "What its numbers are."),
            req("data", Ty::Str, "Its bytes, base64 (RFC 4648, padded): distances in the form `OXVG`, a field in the form `OXVF`; at most 48 MB before base64."),
        ]),
    },
    TypeDef {
        name: "GridKind",
        doc: "What the numbers of a kept voxel grid are.",
        shape: Shape::Choice(&[
            unit("Distance", "Signed distances from a surface in mm, below zero inside."),
            unit("Field", "A number at every place, such as a wall thickness in mm."),
        ]),
    },
    TypeDef {
        name: "GridOrigin",
        doc: "The analysis a kept grid is a result of; shown, and compared where that analysis is open.",
        shape: Shape::Object(&[
            req("document", Ty::Str, "The document it came from."),
            req("study", Ty::Str, "The study in it."),
            req("stamp", Ty::Str, "What the result depended on, as the analysis writes it."),
        ]),
    },
    TypeDef {
        name: "SurfaceMap",
        doc: "How a surface texture lays its pattern on the faces.",
        shape: Shape::Object(&[
            opt("map", Ty::Obj("TextureMap"), "The mapping. Default `\"FaceUv\"`."),
            opt("image", Ty::Obj("StoredImage"), "The picture of an Image Texture, kept in the part. Absent: none (an Image Texture then fails with a hint)."),
        ]),
    },
    TypeDef {
        name: "TextureMap",
        doc: "The texture coordinates of a surface texture.",
        shape: Shape::Choice(&[
            unit("FaceUv", "From the first chosen face's surface: across a plane's normal; round a cylinder's or cone's axis, with a whole number of cells around."),
            unit("Planar", "Projected along `grading.direction` (absent: the part's Z)."),
            unit("Cylindrical", "Round `grading.direction` through the faces' centre (absent: the part's Z), with a whole number of cells around."),
        ]),
    },
    TypeDef {
        name: "StoredImage",
        doc: "A picture kept in the part: a PNG file read as its brightness.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "The file's name as it was loaded."),
            req("png", Ty::Str, "The PNG file's bytes, base64 (RFC 4648, padded)."),
        ]),
    },
    TypeDef {
        name: "SurfacePattern",
        doc: "The pattern of a surface texture.",
        shape: Shape::Choice(&[
            unit("KnurlDiamond", "Diamond knurl: two crossed sets of V grooves at 45 degrees, cut in."),
            unit("KnurlStraight", "Straight knurl: V grooves along the second texture direction, cut in."),
            unit("Dimples", "Spherical dimples on a hexagonal packing, cut in; `Size` is their diameter over the cell."),
            unit("Bumps", "Spherical bumps on a hexagonal packing, standing out."),
            unit("Grooves", "Parallel round-bottomed grooves, cut in; `Size` is their width over the cell."),
            unit("Ribs", "Parallel rounded ribs, standing out."),
            unit("Voronoi", "Grooves along the walls of seeded Voronoi cells (`Seed`), cut in."),
            unit("Image", "The stored image: white stands out by `Depth`, black stays; `Cell` is the image's width."),
        ]),
    },
    TypeDef {
        name: "KeepOut",
        doc: "The keep-out zones of a fill: the expression unites, inside the input, the band within `Sleeve` of the faces (leaf `keepf`) and of each body (leaves `keep0`, `keep1`, ...).",
        shape: Shape::Object(&[
            opt("faces", Ty::Arr(&Ty::Obj("FaceName")), "Faces of the input body kept solid around (bolt bores, mating faces). Default empty."),
            opt("bodies", Ty::Arr(&Ty::Uint), "Ids of other bodies of the part kept solid around, each grown by the sleeve. Default empty."),
            opt("open", Ty::Arr(&Ty::Obj("FaceName")), "Faces of the input body without a skin: the fill shows there (leaf `skinf`, the distance from the other faces). Default empty."),
        ]),
    },
    TypeDef {
        name: "ImplicitGrading",
        doc: "The grading of a TPMS or lattice fill. The update works out the grading direction and the input's extent along it, and gives them to the expression as the parameters `@dx`, `@dy`, `@dz` (the direction), `@ox`, `@oy`, `@oz` (the input's lowest point along it) and `@length`; with cells turned or moved (the parameters `TurnX`, `TurnY`, `TurnZ` in rad and `ShiftX`, `ShiftY`, `ShiftZ` in mm) also the rotation `@qx` to `@qw`, its inverse `@bx` to `@bw`, the shift back `@mx` to `@mz` and the grading line in the cells' axes `@cdx` to `@cdz`, `@cox` to `@coz`; the distance from the faces is the leaf `faces0`.",
        shape: Shape::Object(&[
            opt("thickness", Ty::Obj("ImplicitGrade"), "How the wall (`Wall`) or strut radius (`Radius`) changes: `Linear` goes to `WallEnd` / `RadiusEnd` at the input's far end along the direction; `Faces` goes from the value on the faces to `WallFar` / `RadiusFar` at `Range` mm from them. Default `\"Constant\"`."),
            opt("cell", Ty::Obj("ImplicitGrade"), "How a TPMS's cell changes: `Constant` or `Linear` (to `CellEnd`); a lattice's cell stays. Default `\"Constant\"`."),
            opt("direction", Ty::Opt(&Ty::Obj("Reference")), "The grading direction: a plane (its normal), a line, a straight edge or an axis. `null` or absent: the part's Z."),
            opt("faces", Ty::Arr(&Ty::Obj("FaceName")), "The faces of the input body a `Faces` grade measures from. Default empty: the far value everywhere."),
        ]),
    },
    TypeDef {
        name: "ImplicitGrade",
        doc: "How a value of a fill changes over the part.",
        shape: Shape::Choice(&[
            unit("Constant", "The same everywhere."),
            unit("Linear", "Linear along the grading direction over the input's extent, constant beyond."),
            unit("Faces", "Linear in the distance from the chosen faces over `Range`, constant beyond."),
            unit("Stored", "The field kept as the first of `grids` (mm), held between the value and `WallMost` / `RadiusMost`; walls and struts only."),
        ]),
    },
    TypeDef {
        name: "ImplicitGenerator",
        doc: "What wrote an implicit body's expression. A built-in generator writes it again when its dialog changes it.",
        shape: Shape::Choice(&[
            unit("Shell", "A wall of parameter `Thickness` inside the boundary of `in0` moved out by `Offset`."),
            unit("Offset", "`in0` grown by `Offset` (shrunk when negative)."),
            value("TpmsFill", Ty::Obj("Tpms"), "The surface of `Cell` and `Wall` inside `in0`, with a skin of `Skin` when that is more than 0."),
            value("LatticeFill", Ty::Obj("Lattice"), "A beam lattice of `Cell` and strut `Radius` inside `in0`, its nodes blended by `Blend` and with a skin of `Skin` when those are more than 0."),
            value("Boolean", Ty::Obj("FieldOp"), "`in0` and `in1` combined, blended by `Blend` when that is more than 0."),
            unit("Graph", "An expression written by hand or by a graph, kept as it is. A member `infill` of its document names the pattern of an Infill."),
            value("SurfaceTexture", Ty::Obj("SurfacePattern"), "The pattern of `Depth`, `Cell`, `Size` and `Seed` on the chosen faces of `in0` (leaf `tex0`), fading in over `Falloff` from their borders."),
            unit("VoronoiFill", "Walls of `Wall` between the Voronoi cells of seeded points (`Cell`, `Seed`; leaf `vor0`) inside `in0`, with a skin of `Skin` when that is more than 0."),
            unit("VoxelGrid", "`in0` sampled into voxels of side `Voxel` that hold its distances up to `Band` from the surface (0: four voxels), evened out over `Smooth` mm when that is there; of a mesh, holes up to `Holes` are closed (0: all) and pieces with less than `Pieces` percent of the area of the largest left out. Or the first of `grids` when there is one (leaf `grid0`)."),
        ]),
    },
    TypeDef {
        name: "Tpms",
        doc: "A triply periodic minimal surface.",
        shape: Shape::Choice(&[
            unit("Gyroid", "The gyroid."),
            unit("SchwarzP", "Schwarz P."),
            unit("Diamond", "Schwarz D (diamond)."),
            unit("Iwp", "Schoen I-WP."),
            unit("Neovius", "Neovius."),
            unit("Frd", "Schoen F-RD."),
        ]),
    },
    TypeDef {
        name: "Lattice",
        doc: "The unit cell of a beam lattice, periodic in its cell size on the three axes.",
        shape: Shape::Choice(&[
            unit("Cubic", "Struts along the cell's edges."),
            unit("Bcc", "Body-centred cubic: struts from the corners to the centre."),
            unit("Fcc", "Face-centred cubic: struts along the face diagonals."),
            unit("Octet", "Octet truss: the face diagonals and the links between face centres."),
            unit("Kelvin", "Kelvin cell: the edges of the truncated octahedron."),
        ]),
    },
    TypeDef {
        name: "FieldOp",
        doc: "A boolean of two implicit fields.",
        shape: Shape::Choice(&[
            unit("Union", "Both."),
            unit("Subtract", "The first minus the second."),
            unit("Intersect", "What both hold."),
        ]),
    },
    TypeDef {
        name: "ImplicitParam",
        doc: "A named number of an implicit expression.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "The name the expression refers to (`Cell`)."),
            req("value", Ty::Num, "Its value; a length in mm for the built-in names."),
        ]),
    },
    TypeDef {
        name: "MeshConversion",
        doc: "Convert to Mesh: an implicit feature meshed for export. The mesh is made on update, not stored; it is checked for a closed 2-manifold and its distance from the surface is measured.",
        shape: Shape::Object(&[
            req("source", Ty::Opt(&Ty::Uint), "Id of the implicit feature meshed; `null`: the feature fails."),
            req("tolerance", Ty::Num, "The largest distance of the triangles from the surface asked for, mm, more than 0; the cell size is twice it. Parameter `Tolerance`."),
            opt("method", Ty::Obj("MeshMethod"), "How vertices are placed. Default `\"DualContouring\"`."),
        ]),
    },
    TypeDef {
        name: "MeshMethod",
        doc: "How a Convert to Mesh places its vertices.",
        shape: Shape::Choice(&[
            unit("DualContouring", "On the tangent planes of the surface: sharp edges and corners kept."),
            unit("SurfaceNets", "At the mean of the edge crossings: smooth, edges rounded by about a cell."),
        ]),
    },
    TypeDef {
        name: "SolidConversion",
        doc: "Convert to Solid: a Generative Texture result (an implicit feature, a Convert to Mesh or a classic feature made on a texture) rebuilt as a B-rep solid and added to the body like a Close Surface. The solid is made on update, not stored: the result is meshed at the tolerance; every triangle is traced to the input face, plane or sphere that makes the surface there, and the triangles of one such face at one level become one exact face (the input face moved by the level: a skin's inner face, a sleeve's bore). The rest become planar facets, merged until the face budget is met as long as they stay within the tolerance of the mesh. Face names: an exact face is its input face copied by this feature (copy number 1 for a skin's inner wall, as Shell names it; 2, 3, ... for its other levels nearest the face first, 2 the face itself), a facet `Facet.<n>`, a plane or sphere of the expression itself `Side.<n>`.",
        shape: Shape::Object(&[
            req("source", Ty::Opt(&Ty::Uint), "Id of the Generative Texture result converted; `null`: the feature fails."),
            f("tolerance", Ty::Num, true, "mm", "The largest distance of the solid from the texture's surface asked for, more than 0; the mesh cell is twice it (parameter `Tolerance`)."),
            f("face_budget", Ty::Uint, true, "", "The most faces wanted, at least 1 (parameter `FaceBudget`). A budget the tolerance cannot hold leaves more faces and warns."),
            opt("exact", Ty::Bool, "Rebuild exact faces from the input faces, planes and spheres; `false`: facets only. Default `true`."),
        ]),
    },
];
