// SPDX-License-Identifier: AGPL-3.0-or-later
//! Format types: Boolean operations, patterns, holes, transformations and the references they
//! share.

use super::super::{f, fields, opt, req, unit, value, Shape, Ty, TypeDef};
use super::{LIMIT, MEET, UINT};

pub(super) const PLACED: &[TypeDef] = &[
    TypeDef {
        name: "BodyOperation",
        doc: "The data of a boolean feature (Add, Remove, Intersect, Assemble). The feature lies in the target body; the operated body is shown under it in the tree and not on its own.",
        shape: Shape::Object(&[
            req("body", Ty::Uint, "Id of the operated body: a body other than the main body, operated by this feature only, and not one the target body is operated into."),
        ]),
    },
    TypeDef {
        name: "RectPattern",
        doc: "A rectangular pattern: instance `(i, j)` (0-based) is the object moved by `i - (first.row - 1)` spacings along the first direction and `j - (second.row - 1)` along the second; the original is instance 1, the other cells are numbered 2, 3, .. in order, the first direction first.",
        shape: Shape::Object(&[
            req("first", Ty::Obj("PatternDirection"), "The first direction."),
            req("second", Ty::Obj("PatternDirection"), "The second direction; one instance leaves it off."),
            req("objects", Ty::Arr(UINT), "Ids of the features to copy (pads, pockets, shafts, grooves, holes of the pattern's body), each re-applied with its own tool at every instance; empty: the current solid of the body is copied and united."),
            req("skipped", Ty::Arr(UINT), "Instance numbers (2 or more, up to the count) that are not made."),
            opt("keep_specs", Ty::Bool, "Keep specifications: every instance of a pad or pocket in `objects` is built again with the feature's limits resolved at its place (Up to Next / Last / Plane / Surface may then give each instance its own length) instead of copying its shape; shafts and grooves are copied; a hole, or an empty `objects`, fails. Default `false`; written only when `true`."),
            f("rotation", Ty::Num, false, "rad", "Both directions turned in their plane, right-handed from the first to the second (parameter `RotationAngle`); both then need a `reference`. Default 0."),
            opt("stagger", Ty::Obj("Stagger"), "Every other row of the second direction, the second, fourth, ... of the grid, moved along the first direction. Default none."),
            opt("rules", Ty::Obj("CopyRules"), "Sizes that change from copy to copy, and what a copy that misses the part does. Default: all copies equal, misses counted."),
        ]),
    },
    TypeDef {
        name: "Stagger",
        doc: "How far every other row of a rectangular pattern is moved.",
        shape: Shape::Choice(&[
            unit("Half", "Half the spacing of the first direction."),
            value("Step", Ty::Num, "This many mm along the first direction."),
        ]),
    },
    TypeDef {
        name: "PatternDirection",
        doc: "One direction of a rectangular pattern. At most 1000 instances in all.",
        shape: Shape::Object(&[
            req("mode", Ty::Obj("SpacingMode"), "Which two values give the instances."),
            req("instances", Ty::Uint, "The count, the original included, 1 or more (`InstancesSpacing`, `InstancesLength`; kept in the other mode)."),
            f("spacing", Ty::Num, true, "mm", "Between two instances, greater than 0 (`InstancesSpacing`, `SpacingLength`)."),
            f("length", Ty::Num, true, "mm", "From the first instance to the last (`InstancesLength`, `SpacingLength`)."),
            opt("reference", Ty::Opt(&Ty::Obj("Reference")), "What gives the direction, as for a translation: a plane or planar face (its normal), a straight edge or sketch line (start to end), a cylindrical or conical face (its axis). Also a curve (a sketch or an element of one, a curve feature, a curved edge with those tangent to it): the instances are then counted by length along it, from the place next to the middle of the object. Needed when the direction has more than one instance. Default `null`."),
            req("reversed", Ty::Bool, "The instances go the other way."),
            opt("row", Ty::Uint, "Position of Object in Pattern: the row of this direction the original lies in, 1 to the count; the others are laid on both sides of it. A row past the count fails the pattern. Default 1 (the first: every copy on the side of the direction); written only when not 1."),
            f("steps", Ty::Arr(&Ty::Num), false, "mm", "`Unequal`: the spacing from each instance to the next, greater than 0; one past the end of the list is `spacing`. Default empty."),
            opt("follow", Ty::Bool, "Along a curve: the copies turn with it. Default `false`, they only move."),
            opt("stretch", Ty::Obj("Stretch"), "`InstancesSpacing`: `spacing` is the first one and changes from one instance to the next. Default none."),
        ]),
    },
    TypeDef {
        name: "Stretch",
        doc: "How the spacings of a direction change. No spacing may become 0 or less.",
        shape: Shape::Choice(&[
            value("By", Ty::Num, "Every spacing this many mm longer than the one before."),
            value("Times", Ty::Num, "Every spacing this many times the one before, more than 0."),
        ]),
    },
    TypeDef {
        name: "CopyRules",
        doc: "What the copies of a pattern may do besides being equal.",
        shape: Shape::Object(&[
            opt("sizes", Ty::Arr(&Ty::Obj("Growth")), "Sizes that change from copy to copy; the tool of such a copy is made anew. Default none."),
            opt("on_miss", Ty::Obj("OnMiss"), "What is done with a copy that changes nothing of the part. Default `Count`."),
        ]),
    },
    TypeDef {
        name: "Growth",
        doc: "A size that changes from copy to copy.",
        shape: Shape::Object(&[
            req("feature", Ty::Uint, "Id of the feature that has the size: one of the objects, or its sketch."),
            req("path", Ty::Str, "The parameter of the feature, as a formula names it."),
            req("way", Ty::Obj("GrowWay"), "How it changes."),
            opt("columns", Ty::Bool, "Counted along the first direction only. Default `false`: every copy counts, the first direction first."),
        ]),
    },
    TypeDef {
        name: "GrowWay",
        doc: "The value of a size at copy `k`, counted from the original (0), `v0` being the original's. Lengths in mm, angles in radians.",
        shape: Shape::Choice(&[
            value("By", Ty::Num, "`v0 + k d`."),
            value("Times", Ty::Num, "`v0 q^k`."),
            value("List", Ty::Arr(&Ty::Num), "One value for each copy; the last one holds for all after it."),
            value("Formula", Ty::Str, "A formula of `k`, `n` (the count), `i` and `j` (along the two directions) and `v0`."),
        ]),
    },
    TypeDef {
        name: "OnMiss",
        doc: "What is done with a copy that changes nothing of the part.",
        shape: Shape::Choice(&[
            unit("Count", "The feature says how many there are."),
            unit("Name", "Each is named with its share of what the original did, also those only partly there."),
            unit("Remove", "It is not made."),
            unit("Fail", "The pattern fails."),
        ]),
    },
    TypeDef {
        name: "Places",
        doc: "Places of a user pattern that no feature gives.",
        shape: Shape::Choice(&[
            value("Fill", Ty::Obj("FillPlaces"), "A flat face filled with copies."),
            value("Table", Ty::Obj("TablePlaces"), "A table of places."),
        ]),
    },
    TypeDef {
        name: "FillPlaces",
        doc: "A flat face filled with copies. A copy is made where it keeps the border to every edge of the face; holes and feet of the copied features themselves do not count. Copies are numbered from the middle outwards, so they keep their numbers when the face grows.",
        shape: Shape::Object(&[
            opt("face", Ty::Opt(&Ty::Obj("Reference")), "The face. `null`: none yet."),
            opt("kind", Ty::Obj("FillKind"), "How the places lie. Default `Square`."),
            f("step", Ty::Num, true, "mm", "From one place to the next, greater than 0."),
            f("border", Ty::Num, true, "mm", "What stays free along every edge, 0 or more."),
            opt("to_middle", Ty::Bool, "The border is measured to the middle of the copies, not to their edge. Default `false`."),
            f("angle", Ty::Num, false, "rad", "How far the rows are turned in the face. Default 0."),
            opt("centred", Ty::Bool, "Laid evenly on the face. Default `false`: one place is where the object is."),
        ]),
    },
    TypeDef {
        name: "FillKind",
        doc: "How places lie on a filled face.",
        shape: Shape::Choice(&[
            unit("Square", "In rows and columns."),
            unit("Hexagon", "In rows `sqrt(3) / 2` steps apart, every other one moved by half a step."),
            unit("Rings", "On rings a step apart, `floor(2 pi m)` places on ring `m`."),
        ]),
    },
    TypeDef {
        name: "TablePlaces",
        doc: "Places from a table. Row `n` below the header makes copy `n + 1`.",
        shape: Shape::Object(&[
            req("text", Ty::Str, "The table: a header with `x` and `y` (or `u`, `v`), and if wanted `angle`, `name`, `on` and sizes by the names of their parameters, then a row for each place. A unit in brackets in the header holds for the column; else mm and degrees."),
            opt("file", Ty::Str, "Where it was read from. Absent: typed."),
            opt("plane", Ty::Obj("Reference"), "The plane or flat face `x` and `y` lie in. Absent: the xy plane."),
        ]),
    },
    TypeDef {
        name: "SpacingMode",
        doc: "How a direction of a rectangular pattern gives its instances.",
        shape: Shape::Choice(&[
            unit("InstancesSpacing", "`instances` and `spacing`."),
            unit("InstancesLength", "`instances` and `length`: the spacing is `length / (instances - 1)`."),
            unit("SpacingLength", "`spacing` and `length`: as many instances as fit, `floor(length / spacing) + 1`."),
            unit("Unequal", "`instances` and `steps`: a spacing of its own between every two."),
            unit("WholeCurve", "`instances`, spread evenly over the whole curve `reference` names: from its start to its end, or round a closed one."),
        ]),
    },
    TypeDef {
        name: "CircPattern",
        doc: "A circular pattern: copy `k` is the object turned `k - (row - 1)` angular spacings about the axis, right-handed about the axis direction. A copy that lands on the original or an earlier copy is not made.",
        shape: Shape::Object(&[
            req("mode", Ty::Obj("AngularMode"), "Which values give the instances."),
            req("instances", Ty::Uint, "The count, the original included, 1 to 1000 (all modes but `AngleTotal`)."),
            f("angle", Ty::Num, true, "rad", "Between two instances, greater than 0 (`InstancesAngle`, `AngleTotal`)."),
            f("total", Ty::Num, true, "rad", "From the first instance to the last (`InstancesTotal`, `AngleTotal`)."),
            opt("axis", Ty::Opt(&Ty::Obj("Reference")), "The axis, as for a rotation: a straight edge, a sketch line, or a cylindrical or conical face. Default `null` (the pattern then fails)."),
            req("reversed", Ty::Bool, "The instances turn the other way."),
            req("objects", Ty::Arr(UINT), "As for a rectangular pattern."),
            req("skipped", Ty::Arr(UINT), "As for a rectangular pattern."),
            opt("crown", Ty::Obj("Crown"), "The crown definition. Default: one circle (`{\"circles\": 1, \"mode\": \"CircleSpacing\", \"spacing\": 20, \"thickness\": 20, \"radial_alignment\": true}`); written only when not the default."),
            opt("keep_specs", Ty::Bool, "As for a rectangular pattern. Default `false`."),
            opt("row", Ty::Uint, "Position of Object in Pattern, Row in angular direction: the angular instance the original is, 1 to the count; the others turn both ways from it. Default 1; written only when not 1."),
            opt("axial", Ty::Obj("AxialRows"), "All of it repeated in rows along the axis: the cell of angular instance `k` on circle `c` of row `a` is `k + (c + a circles) n`. Absent: one row."),
            opt("rules", Ty::Obj("CopyRules"), "As for a rectangular pattern."),
            f("steps", Ty::Arr(&Ty::Num), false, "rad", "`Unequal`: the angle from each instance to the next, greater than 0; one past the end of the list is `angle`. Default empty."),
        ]),
    },
    TypeDef {
        name: "AxialRows",
        doc: "Rows of a circular pattern along its axis.",
        shape: Shape::Object(&[
            req("rows", Ty::Uint, "The number of rows, the original's included; 1: no more."),
            f("spacing", Ty::Num, true, "mm", "Along the axis from one row to the next; not 0, negative goes against it."),
            opt("outward", Ty::Num, "mm away from the axis from one row to the next (a cone). Default 0."),
            opt("staggered", Ty::Bool, "Every other row is turned by half an angular spacing. Default `false`."),
        ]),
    },
    TypeDef {
        name: "AngularMode",
        doc: "How a circular pattern gives its instances.",
        shape: Shape::Choice(&[
            unit("InstancesAngle", "`instances` and `angle`."),
            unit("InstancesTotal", "`instances` and `total`: the angle is `total / (instances - 1)`."),
            unit("CompleteCrown", "`instances` spread over a full turn: the angle is `2 pi / instances`."),
            unit("AngleTotal", "`angle` and `total`: as many instances as fit, `floor(total / angle) + 1`."),
            unit("Unequal", "`instances` and `steps`: an angle of its own between every two."),
        ]),
    },
    TypeDef {
        name: "Mirror",
        doc: "A mirror: the object and its image in a plane; the copy is instance 2.",
        shape: Shape::Object(&[
            req("element", Ty::Obj("Reference"), "The mirroring element: a plane feature or a planar face."),
            req("objects", Ty::Arr(UINT), "As for a rectangular pattern."),
            opt("sheet", Ty::Bool, "Of a sheet metal body, with no `objects`: the image is made of the sheet's walls and bends, and both halves are one sheet. Default `false`: the image of the solid."),
        ]),
    },
    TypeDef {
        name: "ChamferObject",
        doc: "What a chamfer or an edge fillet is applied to, by topological name in the body before the feature.",
        shape: Shape::Choice(&[
            value("Edge", MEET, "An edge, named as in `SubName`: the names of the faces that meet there, sorted (feature, role, element, piece), numbered when several edges lie between the same faces."),
            value("Face", Ty::Obj("FaceName"), "A face: all its edges except seams."),
            value("Between", Ty::Obj("Between"), "All the edges between two features."),
            unit("All", "Every edge at which the faces of the body meet at an angle, found anew at each update; not those of the faces earlier rounds and chamfers made."),
            value("Except", MEET, "An edge that is left out with the edges that go on tangentially, whichever other object it belongs to. It stands behind the others, whose faces are numbered by their places."),
        ]),
    },
    TypeDef {
        name: "Between",
        doc: "All the edges at which a face made by one feature meets a face made by the other, found anew at each update, so edges a later change adds count too. The copies a pattern makes of a feature are that feature's, and all copies of a pattern are the pattern's. A face both features made (they lie flush) has no edge between them.",
        shape: Shape::Object(&[
            req("one", *UINT, "The id of one feature, the smaller one."),
            req("other", *UINT, "The id of the other feature."),
        ]),
    },
    TypeDef {
        name: "ChamferMode",
        doc: "How a chamfer is dimensioned.",
        shape: Shape::Choice(&[
            unit("LengthAngle", "`length1` and `angle`."),
            unit("TwoLengths", "`length1` and `length2`."),
            unit("ChordAngle", "`length1` is the width of the chamfer face, from face to face, as the faces stand at the edge; and `angle`."),
            unit("HeightAngle", "`length1` is the distance from the edge straight down to the chamfer face; and `angle`."),
        ]),
    },
    TypeDef {
        name: "Propagation",
        doc: "Which edges a chamfer takes besides its objects.",
        shape: Shape::Choice(&[
            unit("Tangency", "Edges that continue a selected edge tangentially (and share a face with it) too."),
            unit("Minimal", "Only the selected edges. OpenKangal refuses the chamfer, with a message, when a selected edge continues tangentially into another."),
        ]),
    },
    TypeDef {
        name: "Hole",
        doc: "A hole: a profile revolved a full turn about an axis normal to the plane of the positioning sketch, through the sketch's first `Point` element, removed from the body. The hole goes against the sketch normal (into the material of a face), along it when `reversed`. Its faces are named `Side` 1 (the wall), `Side` 2 (the wider cylinder of a head), `Side` 3 (a counterbore's shoulder), `Side` 4 (a countersink or counterdrill cone), `EndCap` 1 (the bottom), `StartCap` 1 (the disc on the sketch plane). When the hole is concentric to a circular edge, the sketch also holds a `Construction` circle or arc linked to that edge (`links`, kind `Projection`) and a `Coincident` constraint between its centre and the point; the update recomputes the circle and the solver moves the point with it, so the hole follows the edge.",
        shape: Shape::Object(&[
            req("sketch", Ty::Uint, "Id of the positioning sketch, which the hole owns: on the face or plane the hole starts at, holding the point that is its centre."),
            req("kind", Ty::Obj("HoleType"), "The type."),
            f("diameter", Ty::Num, true, "mm", "The diameter (at the top, for a tapered hole)."),
            req("limit", LIMIT, "Which limit it has. `Dimension` is Blind: `length` is the depth from the sketch plane to the end of the wall (a V bottom's tip lies beyond). The up-to types and `offset` as for a pocket, measured along the hole."),
            req("bottom", Ty::Obj("HoleBottom"), "The bottom of a blind hole, and of an up-to one with `own_bottom`."),
            f("bottom_angle", Ty::Num, true, "rad", "The full point angle of a `V` bottom."),
            f("taper", Ty::Num, true, "rad", "`Tapered`: the angle between the wall and the axis; the hole narrows with the depth."),
            f("head_diameter", Ty::Num, true, "mm", "`Counterbored`, `Countersunk`, `Counterdrilled`: the diameter at the top, greater than `diameter`."),
            f("head_depth", Ty::Num, true, "mm", "`Counterbored`, `Counterdrilled`: the depth of the wider cylinder."),
            f("head_angle", Ty::Num, true, "rad", "`Countersunk`, `Counterdrilled`: the full angle of the cone from the head down to the hole."),
            req("reversed", Ty::Bool, "Reverse: the hole goes along the sketch normal."),
            req("thread", Ty::Obj("Thread"), "The thread definition, data only (no geometry)."),
            opt("anchor_middle", Ty::Bool, "`Counterbored`: Anchor Point Middle, the positioning point at the floor of the counterbore (the head stands out of the face); the depth still counts from the top. Default `false` (Extreme)."),
            opt("direction", Ty::Obj("Reference"), "Direction: a line, a straight edge, a sketch line or a plane or planar face (its normal) the hole runs along from the point instead of normal to the sketch plane; `reversed` flips it. The hole is a full cylinder about that axis, its top disc normal to it; the depth and up-to limits count along it. Absent: Normal to surface."),
            opt("all_points", Ty::Bool, "A hole at every `Point` element of the sketch but the construction ones, not at the first only; the others are copies of the feature numbered by their point's id. A sketch without points that holds only circles counts by their centres. Default `false`."),
            opt("screw", Ty::Str, "The screw size that set the diameters (`\"M8\"`); it counts only while they are that size's. Absent: no size was chosen."),
            opt("own_bottom", Ty::Bool, "An up-to hole ends with its `bottom` where its axis meets the limit, as a blind hole of that depth. Default `false`: the limit trims it and the bottom has the limit's shape."),
            f("end_diameter", Ty::Num, false, "mm", "`Tapered`: the diameter where the axis meets the depth or the limit; it sets the taper, and `taper` is not used. Absent: `taper` does."),
            opt("tolerance", Ty::Obj("HoleTolerance"), "How far the finished diameter may be off; the hole is cut at `diameter`. Absent: none."),
            opt("more", Ty::Obj("HoleMore"), "A recess at the far end, the head under the face, ground cleared flat. Absent: none of them."),
        ]),
    },
    TypeDef {
        name: "HoleMore",
        doc: "What a hole has beside its everyday values (docs/design/hole-extras.md).",
        shape: Shape::Object(&[
            opt("far", Ty::Obj("FarHead"), "The recess where the axis leaves the material; not with a `Dimension` limit. Its faces are `Side` 7 (wall or cone), `Side` 8 (shoulder) and `EndCap` 2. Absent: none."),
            f("under", Ty::Num, false, "mm", "How far the head of the screw lies under the face: the recess at the mouth is deeper by this, 0 or more; before a countersink a cylinder of its diameter (parameter `Under`). Absent: 0."),
            f("flat", Ty::Num, false, "mm", "The diameter of the ground cleared flat round the mouth, square to the axis, at the lowest place of the ground inside it; the depths count from the flat (parameter `FlatDiameter`). Its faces are `Side` 5 (wall) and `Side` 6 (the flat). Absent: not cleared."),
            opt("own_thread", Ty::Str, "The row of the part's own thread table (`HoleRules`) the thread was taken from; it counts only while the thread has the row's values."),
        ]),
    },
    TypeDef {
        name: "FarHead",
        doc: "The recess at the far end of a hole through the material.",
        shape: Shape::Choice(&[
            fields("Bore", &[
                f("diameter", Ty::Num, true, "mm", "The diameter, greater than the hole's (parameter `Far\\Diameter`)."),
                f("depth", Ty::Num, true, "mm", "The depth from the far face (parameter `Far\\Depth`)."),
            ], "A wider cylinder."),
            fields("Sink", &[
                f("diameter", Ty::Num, true, "mm", "The diameter at the far face, greater than the hole's (parameter `Far\\Diameter`)."),
                f("angle", Ty::Num, true, "rad", "The full angle of the cone (parameter `Far\\Angle`)."),
            ], "A cone."),
        ]),
    },
    TypeDef {
        name: "HoleRules",
        doc: "What all holes of a part share (docs/design/hole-extras.md).",
        shape: Shape::Object(&[
            f("play", Ty::Num, false, "mm", "What a printer makes holes too small by: every hole without a thread, a tolerance or a taper, and every recess, is cut this much wider than its values say. Absent: 0."),
            opt("threads", Ty::Arr(&Ty::Obj("OwnThread")), "The part's own threads. Absent: none."),
        ]),
    },
    TypeDef {
        name: "OwnThread",
        doc: "A thread that is in no table of the program.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "Its name; no two of a part have the same."),
            f("diameter", Ty::Num, true, "mm", "The major diameter."),
            f("pitch", Ty::Num, true, "mm", "The pitch, less than half the diameter."),
            f("drill", Ty::Num, false, "mm", "The diameter drilled before tapping. Absent: the major diameter less the pitch."),
            opt("fifty_five", Ty::Bool, "The flanks stand at 55 degrees, not at 60. Default `false`."),
        ]),
    },
    TypeDef {
        name: "HoleTolerance",
        doc: "The tolerance of a hole's diameter, said and not modelled.",
        shape: Shape::Choice(&[
            fields("Deviations", &[
                f("upper", Ty::Num, true, "mm", "The upper deviation from the diameter."),
                f("lower", Ty::Num, true, "mm", "The lower deviation; not above `upper`."),
            ], ""),
            value("Class", Ty::Str, "A tolerance class of ISO 286 for holes (`\"H7\"`)."),
        ]),
    },
    TypeDef {
        name: "HoleType",
        doc: "The type of a hole. Members of `Hole` a type does not use are kept but ignored.",
        shape: Shape::Choice(&[
            unit("Simple", "A cylinder."),
            unit("Tapered", "A cone narrowing with the depth (`taper`)."),
            unit("Counterbored", "A wider cylinder at the top (`head_diameter`, `head_depth`)."),
            unit("Countersunk", "A cone at the top (`head_diameter`, `head_angle`)."),
            unit("Counterdrilled", "A wider cylinder, then a cone down to the hole (`head_diameter`, `head_depth`, `head_angle`)."),
        ]),
    },
    TypeDef {
        name: "HoleBottom",
        doc: "The bottom of a blind hole, or of an up-to hole with `own_bottom`.",
        shape: Shape::Choice(&[
            unit("Flat", "A plane at the depth."),
            unit("V", "A cone of `bottom_angle` below the depth (a drill point)."),
        ]),
    },
    TypeDef {
        name: "Thread",
        doc: "A thread definition, stored as data only: it makes no geometry.",
        shape: Shape::Object(&[
            req("threaded", Ty::Bool, "The hole is threaded."),
            f("diameter", Ty::Num, true, "mm", "The nominal (major) diameter of the thread."),
            f("depth", Ty::Num, true, "mm", "How deep the thread goes from the top of the hole."),
            f("pitch", Ty::Num, true, "mm", "The pitch."),
            opt("standard", Ty::Obj("ThreadStandard"), "The table `diameter` and `pitch` were picked from. Default `\"Custom\"`."),
            opt("left_handed", Ty::Bool, "A left-hand thread. Default `false`."),
        ]),
    },
    TypeDef {
        name: "ThreadStandard",
        doc: "Where a thread's size came from (a hole's `Thread`, a `ThreadTap`). Informational: `diameter` and `pitch` are always stored, so a reader needs no table.",
        shape: Shape::Choice(&[
            unit("Custom", "Typed values, no table."),
            unit("MetricCoarse", "A size of the ISO metric coarse series (ISO 261 diameters, ISO 262 pitches, M1.6 to M64): `diameter` is the nominal diameter and `pitch` the coarse pitch of that size. The hole's own `diameter` was set to the tap drill, nominal minus pitch, when the size was picked, and may have been changed since. For a `ThreadTap` on a shaft `diameter` is the size's external minor diameter instead (nominal - 1.226869 x pitch, ISO 724)."),
            unit("MetricFine", "A size of the ISO metric fine series (ISO 261 fine pitches, M1.6x0.2 to M64x4); `diameter` and `pitch` as for `MetricCoarse`."),
            unit("UnifiedCoarse", "A size of the Unified coarse series (UNC, ASME B1.1), No. 1 to 2 inches, in mm."),
            unit("UnifiedFine", "A size of the Unified fine series (UNF), No. 0 to 1 1/2 inches, in mm."),
            unit("PipeParallel", "A size of the parallel pipe thread G (ISO 228-1), 1/16 to 4: `diameter` is the thread's major diameter."),
            unit("PipeTaper", "A size of the pipe thread with a taper of 1 in 16 (ISO 7-1), R1/16 to R2: `diameter` is the major diameter at the gauge plane."),
        ]),
    },
    TypeDef {
        name: "Translation",
        doc: "A translation of the body's solid. Every face keeps its topological name.",
        shape: Shape::Object(&[
            req("mode", Ty::Obj("TranslationMode"), "How the vector is given."),
            opt("direction", Ty::Opt(&Ty::Obj("Reference")), "`Direction`: a plane or planar face (its normal, out of the material for a face), a straight edge (from its start to its end) or a sketch line (from `a` to `b`). Default `null`; kept but unused in the other modes."),
            f("distance", Ty::Num, true, "mm", "`Direction`: the length of the move along the direction; negative goes the other way."),
            f("vector", Ty::Vec3, true, "mm", "`Coordinates`: the move."),
            opt("points", Ty::Arr(&Ty::Obj("Reference")), "`PointToPoint`: the start point and the end point (a point, a vertex, a sketch point, an axis system's origin); the move goes from the first to the second. Default empty."),
        ]),
    },
    TypeDef {
        name: "TranslationMode",
        doc: "How a translation gives its vector.",
        shape: Shape::Choice(&[
            unit("Direction", "A direction element and a distance."),
            unit("Coordinates", "The vector's X, Y and Z."),
            unit("PointToPoint", "From a start point to an end point (`points`)."),
        ]),
    },
    TypeDef {
        name: "Rotation",
        doc: "A rotation of the body's solid about an axis. Every face keeps its topological name.",
        shape: Shape::Object(&[
            opt("mode", Ty::Obj("RotationMode"), "How the axis and the angle are given. Default `AxisAngle`; written only when not the default."),
            opt("axis", Ty::Opt(&Ty::Obj("Reference")), "`AxisAngle`, `AxisTwoElements`: a straight edge, a sketch line, or a cylindrical or conical face (its axis); directed as for a translation's direction, a face's axis along the surface frame's z. `null` or absent in `ThreePoints` (optional)."),
            f("angle", Ty::Num, true, "rad", "`AxisAngle`: the turn, right-handed about the axis direction. Kept but unused in the other modes."),
            opt("elements", Ty::Arr(&Ty::Obj("Reference")), "`AxisTwoElements`: the first and the second element, each a point (a point, vertex, sketch point: the direction from the axis to it), a straight edge or line (its direction) or a plane or planar face (its normal), seen in the plane normal to the axis; the turn about the axis takes the first to the second. `ThreePoints`: three points; the turn is about the axis through the second, normal to their plane, by the angle from the first to the third (less than a half turn). Default empty."),
        ]),
    },
    TypeDef {
        name: "RotationMode",
        doc: "How a rotation gives its axis and angle.",
        shape: Shape::Choice(&[
            unit("AxisAngle", "An axis and an angle."),
            unit("AxisTwoElements", "An axis and two elements (`elements`)."),
            unit("ThreePoints", "Three points (`elements`)."),
        ]),
    },
    TypeDef {
        name: "Symmetry",
        doc: "The body's solid replaced by its symmetric image. Every face keeps its topological name.",
        shape: Shape::Object(&[
            req("reference", Ty::Obj("Reference"), "A plane or planar face (a mirror), a vertex or sketch point (symmetry about the point), a straight edge or sketch line (a half turn about it)."),
        ]),
    },
    TypeDef {
        name: "Reference",
        doc: "Geometry a transformation or a pattern refers to, by persistent name; resolved again at every update, at the feature's place in the update order.",
        shape: Shape::Choice(&[
            value("Plane", Ty::Uint, "A plane feature, by feature id; also a reference Point, Line or Plane feature."),
            value("Sub", Ty::Obj("SubName"), "A face, edge or vertex of the body as it is just before the feature (for a reference element: of the body that holds it, at the element's place in the update order), by topological name."),
            fields(
                "Element",
                &[req("sketch", Ty::Uint, "Id of a sketch before the feature."), req("element", Ty::Uint, "Id of a `Line` or `Point` element of that sketch.")],
                "An element of a sketch, in the sketch's plane.",
            ),
            value("Frame", Ty::Obj("FrameRef"), "A part of an axis system, or an arrow (or the origin point) of the part origin: a point, an axis or a plane."),
        ]),
    },
    TypeDef {
        name: "SubName",
        doc: "The topological name of a face, edge or vertex. An edge or a vertex is named by the faces that meet there, sorted by (`feature`, `role`, `element`, `piece`); a seam edge lists its face twice. When several edges (or vertices) lie between the same faces, the name is numbered (`NumberedMeet`); otherwise it is the plain list of faces.",
        shape: Shape::Choice(&[
            value("Face", Ty::Obj("FaceName"), "A face."),
            value("Edge", MEET, "An edge: the faces on its two sides."),
            value("Vertex", MEET, "A vertex: the faces around it."),
        ]),
    },
    TypeDef {
        name: "ExternalLink",
        doc: "Where an external reference comes from (design in context): the product it was made in and the element of another component it copies. While that product is open, the reference follows its source; when the source is gone the reference fails until it is isolated.",
        shape: Shape::Object(&[
            req("product", Ty::Str, "The permanent id of the product document."),
            req("instance", Ty::Arr(&Ty::Uint), "The edited part's instance: component ids from the product down, through the product documents it holds."),
            req("source", Ty::Arr(&Ty::Uint), "The source's instance, the same way."),
            req("document", Ty::Str, "The permanent id of the source's part document."),
            req("feature", Ty::Uint, "The feature of the source part whose result holds the element (a body, or a feature with a result of its own)."),
            opt("element", Ty::Obj("SubName"), "The face, edge or vertex, by topological name in the source part. Absent: the feature itself, a plane, line or point, or the plane of a sketch."),
            opt("offer", Ty::Obj("OfferRef"), "The offered element that was taken: it is found by this first, also in another part put in the source's place. Absent: found by `feature` and `element`."),
            opt("frozen", Ty::Bool, "`true`: the copy keeps its place when the source moves. Absent: it follows."),
            opt("taken", Ty::Str, "The day the copy was last taken from its source, `2027-01-31`. Absent: not known."),
        ]),
    },
    TypeDef {
        name: "OfferRef",
        doc: "An offered element of another part, as a link took it.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its number there; it stays when the element gets a new name."),
            req("name", Ty::Str, "Its name there when it was taken."),
        ]),
    },
    TypeDef {
        name: "Offers",
        doc: "The elements a part offers to others by a name (docs/design/in-context.md).",
        shape: Shape::Object(&[
            opt("list", Ty::Arr(&Ty::Obj("Offer")), "The elements, in the order they were offered. Absent: none."),
            opt("only", Ty::Bool, "`true`: others take nothing but these from the part. Absent: anything."),
            opt("next", Ty::Uint, "The number of the next one. Absent: 0."),
        ]),
    },
    TypeDef {
        name: "Offer",
        doc: "An element with a name for others.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its number, never used again in the part."),
            req("name", Ty::Str, "Its name; no two of a part have the same."),
            req("feature", Ty::Uint, "The feature whose result holds it."),
            opt("element", Ty::Obj("SubName"), "The face, edge or vertex. Absent: the feature itself."),
            opt("note", Ty::Str, "What it is for. Absent: nothing said."),
        ]),
    },
    TypeDef {
        name: "NumberedMeet",
        doc: "An edge or vertex name among several between the same faces, or an edge name with the faces at its ends. The edges (vertices) between those faces are ordered by their midpoints (positions) along the world axis on which these spread the most, then along the next axes in the cycle x, y, z (as the pieces of a split face are numbered); `k` is the place in that order, from 1. The number holds while dimensions change, as long as the edges do not pass each other.",
        shape: Shape::Object(&[
            req("faces", Ty::Arr(&Ty::Obj("FaceName")), "The faces that meet there, sorted as for a plain name."),
            opt("k", Ty::Uint, "The number, from 1; absent when the name is not numbered."),
            opt("ends", Ty::Arr(&Ty::Arr(&Ty::Obj("FaceName"))), "An edge's two ends: at each end vertex the other faces that meet there (besides `faces`), sorted, the ends in sorted order. When a later feature splits the edge, the name stands for every piece of it that runs between a vertex matching one end and a vertex matching the other (docs/design/naming.md, Edges that split). Absent for a closed edge, or an end with no other face."),
            opt("seen", Ty::Obj("Seen"), "Of an edge or a vertex that was picked: what it was then. When others lay between faces of the same names but for the numbers it is found by this first; else it says where it lay when it is lost."),
        ]),
    },
];
