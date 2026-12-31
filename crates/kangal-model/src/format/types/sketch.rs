// SPDX-License-Identifier: AGPL-3.0-or-later
//! Format types: Sketches: supports, elements, names of faces, constraints.

use super::super::{f, fields, opt, req, unit, value, Shape, Ty, TypeDef};
use super::{NUM, REF, VEC2};

pub(super) const SKETCH: &[TypeDef] = &[
    TypeDef {
        name: "Sketch",
        doc: "A 2D sketch: elements and constraints in the frame of its support. Coordinates are millimetres in that frame.",
        shape: Shape::Object(&[
            req("support", Ty::Obj("Support"), "What the sketch lies on. It gives the frame: its normal, the origin (the part origin (0, 0, 0) projected onto it) and H and V. On an origin plane or a reference plane H and V are the plane's own axes (`x`, `y`) as its definition builds them: an offset or parallel copy keeps its base plane's axes, an Angle/Normal plane has H along the rotation axis, a plane through points or lines H along the first direction, a plane tangent to a curved face H along the surface's axis. On an axis system plane the frame is the plane's. On a planar face V is always the face normal (out of the material) cross H: a cap of a pad or pocket (`StartCap`, `EndCap`) takes its profile sketch's H, and that sketch's origin projected onto the face as origin; a side swept by a sketch line (`Side`) has H along that line from its start, which is the origin; any other face (and a reference plane copied from a face) has the projected part origin, and H the x axis projected onto it when its normal is within 45 degrees of z, else z cross normal (so V is up)."),
            opt("positioning", Ty::Obj("Positioning"), "A positioned sketch: its origin and axes chosen instead of the implicit ones. Absent: sliding."),
            req("elements", Ty::Arr(&Ty::Obj("Element")), "The geometry, in creation order."),
            req("next_element", Ty::Uint, "The id the next element gets; ids are never reused within the sketch."),
            req("constraints", Ty::Arr(&Ty::Obj("Constraint")), "Geometric and dimensional constraints."),
            req("next_constraint", Ty::Uint, "The id the next constraint gets; never reused."),
            opt("links", Ty::Arr(&Ty::Obj("Link")), "The elements that follow 3D geometry (Project / Intersect 3D Elements, and the projections a snap to the solid makes), at most one link per element. Absent when there is none."),
        ]),
    },
    TypeDef {
        name: "Positioning",
        doc: "What a positioned sketch says about its frame, applied to the frame its support gives.",
        shape: Shape::Object(&[
            opt("origin", Ty::Obj("Reference"), "A point (its foot on the support), a line (where it pierces the support) or a circular edge or sphere (its centre) giving the origin."),
            opt("along", Ty::Obj("Reference"), "A line, edge or axis, a plane (its normal) or a point H points to from the origin; projected onto the support."),
            opt("along_v", Ty::Bool, "`along` gives V instead of H. Default false."),
            opt("origin_middle", Ty::Bool, "The origin is the middle of `origin`, an edge, line or arc. Default false."),
            opt("origin_cross", Ty::Obj("Reference"), "A line: the origin is where it crosses the line `origin`, both seen square to the support."),
            opt("along_trace", Ty::Bool, "`along` is a plane and gives the line it cuts the support in, not its normal. Default false."),
            opt("origin_centre", Ty::Bool, "The origin is the centre of area of the face `origin`. Default false."),
            opt("along_normal", Ty::Bool, "`along` is a face and gives its normal at its point nearest the origin, not its axis. Default false."),
            opt("fixed", Ty::Arr(&Ty::Vec3), "An isolated sketch: its origin, H and V in the part (three vectors). The sketch then follows nothing, and the other members have no effect."),
            opt("swap", Ty::Bool, "H and V are exchanged. Default false."),
            opt("reverse_h", Ty::Bool, "H is reversed. Default false."),
            opt("reverse_v", Ty::Bool, "V is reversed. Default false."),
        ]),
    },
    TypeDef {
        name: "Link",
        doc: "A sketch element made from 3D geometry and kept associative to it: the update recomputes its curve from `source` at the sketch's place in the update order and writes it into the element; the element is fixed for the solver. When the source cannot be found, the element keeps its stored curve and the sketch reports the failure. Isolate removes the link (the element stays as ordinary geometry).",
        shape: Shape::Object(&[
            req("element", Ty::Uint, "Id of the element of this sketch the link drives; it exists in `elements` and no other link names it."),
            req("kind", Ty::Obj("LinkKind"), "How the element follows the source."),
            req("source", Ty::Obj("Reference"), "The 3D element: an edge or vertex (Projection), a face or edge (Intersection), a face (Silhouette) of the bodies before the sketch, by topological name; or a reference point, line or plane, or an origin plane, by id."),
        ]),
    },
    TypeDef {
        name: "LinkKind",
        doc: "How a linked sketch element follows its source.",
        shape: Shape::Choice(&[
            unit("Projection", "The source projected along the sketch plane's normal: a straight edge or reference line gives a line (a point when it is normal to the plane), a vertex or reference point a point, a circular edge parallel to the plane a circle or arc."),
            unit("Intersection", "Where the source meets the sketch plane: a planar face gives the line across it, a plane a line 200 mm long centred on its point nearest the sketch origin, a cylindrical face whose axis is normal to the plane its circle or arc, a straight edge or reference line a point."),
            unit("Silhouette", "The outlines of a curved face seen along the sketch plane's normal, hidden or not: lines of a cylinder or cone, circles of a sphere or torus, else a spline within 0.001 mm. A face with several outlines has one link for each."),
        ]),
    },
    TypeDef {
        name: "Support",
        doc: "What a sketch lies on, or a limit goes up to.",
        shape: Shape::Choice(&[
            value("Plane", Ty::Uint, "A plane feature, by feature id: an origin plane, or a reference plane."),
            value("Face", Ty::Obj("FaceName"), "A planar face of a feature's result, by topological name. The sketch follows the face when upstream edits move it."),
            fields(
                "Frame",
                &[
                    req("system", Ty::Uint, "Id of an `AxisSystem` feature."),
                    req("part", Ty::Obj("FramePart"), "`Xy`, `Yz` or `Zx`."),
                ],
                "A plane of an axis system.",
            ),
            fields(
                "TangentAt",
                &[
                    req("face", Ty::Obj("FaceName"), "The face, curved or planar, by topological name."),
                    f("at", Ty::Vec3, true, "mm", "Where the face was picked. The plane touches the face at the point of it nearest `at`, recomputed at every update, so it follows the face when upstream edits move or bend it."),
                ],
                "The plane tangent to a face at a point: its normal is the face's normal out of the material there, and a sketch on it has its origin at that point (H and V as on any other planar face). A hole clicked on a curved face puts its positioning sketch on it.",
            ),
        ]),
    },
    TypeDef {
        name: "FaceName",
        doc: "The topological name of a face (docs/design/naming.md): the feature that made it, the role it plays, and the sketch element it comes from.",
        shape: Shape::Object(&[
            req("feature", Ty::Uint, "Id of the pad, pocket, shaft, groove, hole, chamfer or edge fillet that made the face; for a face of a copy, the pattern or mirror that made the copy (see `instance`)."),
            req("role", Ty::Obj("Role"), "Which face of the feature."),
            req("element", Ty::Uint, "For a `Side`, the id of the sketch element that swept it; for a cap, the smallest element id of the outer boundary of its region (1 for a hole's and a Multi-sections Solid's caps); for a `Chamfer` or `Fillet` face, 1 + the index in `objects` of the object its edge was selected through (0 for an edge added by propagation); 0 for a `Corner` or `FilletCorner`."),
            opt("piece", Ty::Uint, "Which piece of the face this is when a boolean split it into several, numbered 0, 1, ... in a geometric order. Default 0 (whole); written only when not 0."),
            opt("instance", Ty::Obj("Instance"), "A face of a copy made by a pattern or a mirror: `feature` is then the pattern, `role` and `element` those of the original face. Absent for every other face."),
            opt("seen", Ty::Obj("Seen"), "Of a face that was picked: what it was then. `piece` (and the number of a `Facet` and of a face a graph gave) tells apart faces of the same name. The number is given anew when the faces change, so a reader finds the face by this first, and by the number only while the faces are as many as they were. Absent: the name alone says which it is."),
        ]),
    },
    TypeDef {
        name: "Seen",
        doc: "What a face, an edge or a vertex was when it was picked, in the coordinates of the part (docs/design/naming.md, Picks that rest on a number).",
        shape: Shape::Object(&[
            req("kind", Ty::Obj("SeenKind"), "Its kind."),
            f("at", Ty::Vec3, true, "mm", "The middle of a face's outline or of an edge; a vertex's place."),
            opt("dir", Ty::Vec3, "The outward normal of a plane, the axis of a round face or a circle, the direction of a line, of length 1. Absent: none."),
            f("radius", Ty::Num, false, "mm", "Of a round face (a torus: the small one) or a circle; negative for a hollow face. Absent: none."),
            f("size", Ty::Num, true, "mm", "The length of a face's outline, measured over four chords an edge, or of an edge; from a vertex to the nearest other of its name."),
            req("of", Ty::Uint, "How many elements had the same name but for the number. 1: a whole face; a feature that works on faces takes all pieces of one that was cut since."),
            req("alike", Ty::Uint, "How many of them had its kind, direction and radius."),
            opt("made", Ty::Uint, "Of a face: how many faces its feature had made with its role. Where that has changed, a face with the same name but for `element` that is just as this one was is the one meant. Absent: not known."),
        ]),
    },
    TypeDef {
        name: "SeenKind",
        doc: "The kind of a picked element.",
        shape: Shape::Choice(&[
            unit("Plane", "A flat face."),
            unit("Cylinder", "A cylindrical face."),
            unit("Cone", "A conical face."),
            unit("Sphere", "A spherical face."),
            unit("Torus", "A toroidal face."),
            unit("Free", "Any other face."),
            unit("Line", "A straight edge."),
            unit("Circle", "A circle or an arc."),
            unit("Curve", "Any other edge."),
            unit("Corner", "A vertex."),
        ]),
    },
    TypeDef {
        name: "Instance",
        doc: "What a face of a pattern's copy was copied from.",
        shape: Shape::Object(&[
            req("of", Ty::Uint, "Id of the feature that made the original face."),
            req("number", Ty::Uint, "The instance number, 2 or more (1 is the original, whose faces keep their names). Rectangular: `1 + i + j N1`, along the first direction first (`i`, `j` from 0, `N1` the first direction's count); circular: `1 + k` for the copy turned `k` angular spacings; a mirror's copy: 2."),
        ]),
    },
    TypeDef {
        name: "Role",
        doc: "The role of a face for the feature that made it.",
        shape: Shape::Choice(&[
            unit("StartCap", "The cap at the second limit (on the sketch, for a one-sided extrusion); for a partial revolution, the cap at the second angle."),
            unit("EndCap", "The cap at the first limit: a pad's top, a pocket's floor; for a partial revolution, the cap at the first angle."),
            unit("Side", "A face swept by one sketch element (extruded or revolved)."),
            unit("Chamfer", "The chamfer face of an edge (planar or conical). Collinear pieces of one chain of edges give one face."),
            unit("Corner", "The triangle of a chamfer where three chamfered edges meet, or the step where a chamfer with `Minimal` propagation stops."),
            unit("Fillet", "The fillet face of an edge (cylindrical for a straight edge, toroidal for a circle or arc). Collinear pieces of one chain of edges give one face."),
            unit("FilletCorner", "The sphere patch of an edge fillet where three filleted edges meet."),
            unit("OtherSide", "A face swept by the second thickness side of one sketch element (a stiffener `FromTop`; the first side is `Side`)."),
            unit("Extracted", "A face of an `Extract`'s sheet (and the name of a curve of its wire or one of its points): `element` is 1 + the index of the extract's element it copies."),
            unit("Imported", "A face of an imported dead solid (`DatumSolid`): `element` is 1 + the index of the face in the stored solid, which never changes."),
            unit("Bend", "A face of the bend of a sheet metal Wall On Edge: `element` 1 the inner (concave) face, 2 the outer face, 3 and 4 the flat ends."),
            unit("Facet", "A planar face of a Convert to Solid made of mesh triangles: `element` is 1 + its index among the solid's facets, in the order of their first triangle."),
        ]),
    },
    TypeDef {
        name: "Element",
        doc: "One piece of sketch geometry.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Id within the sketch, never reused; constraints and topological names refer to it."),
            req("curve", Ty::Obj("Curve2"), "The geometry."),
            opt("role", Ty::Obj("ElementRole"), "What the element is for. Default `\"Standard\"`."),
            opt("infinite", Ty::Bool, "An infinite line: `curve` is a `Line` whose two points lie 100 m either side of where it was made; it has no end points, its constraints refer to its curve only, and it is never part of a profile. Default `false`."),
        ]),
    },
    TypeDef {
        name: "ElementRole",
        doc: "What a sketch element is for.",
        shape: Shape::Choice(&[
            unit("Standard", "Part of the profile that features use."),
            unit("Construction", "Helper geometry, not part of the profile."),
            unit("Axis", "The sketch's axis (a line, at most one per sketch); revolutions use it."),
        ]),
    },
    TypeDef {
        name: "Curve2",
        doc: "A 2D curve. Points are `[x, y]` in millimetres in the sketch frame.",
        shape: Shape::Choice(&[
            fields("Line", &[req("a", Ty::Vec2, "Start point."), req("b", Ty::Vec2, "End point.")], "A line segment."),
            fields("Circle", &[req("center", Ty::Vec2, "Centre."), f("radius", Ty::Num, true, "mm", "Radius, greater than 0.")], "A full circle."),
            fields(
                "Arc",
                &[
                    req("center", Ty::Vec2, "Centre."),
                    req("start", Ty::Vec2, "Start point; its distance from the centre is the radius."),
                    req("end", Ty::Vec2, "End point, at the same distance from the centre. The arc runs counter-clockwise from `start` to `end`; its sweep is greater than 0 and less than 2 pi."),
                ],
                "A circular arc.",
            ),
            fields("Point", &[req("p", Ty::Vec2, "The point.")], "An isolated point; never part of a profile."),
            fields(
                "Spline",
                &[
                    req("points", Ty::Arr(VEC2), "The interpolation points, at least 2 (3 when closed), in order. The curve is the cubic B-spline through them with chord-length parameters; two consecutive points never coincide."),
                    opt("closed", Ty::Bool, "The curve runs on from the last point back to the first, smoothly. Default `false`."),
                    opt("start_tangent", Ty::Vec2, "An open spline's direction at its first point (a unit vector), set by a Tangency on that end. Absent: free (natural end)."),
                    opt("end_tangent", Ty::Vec2, "An open spline's direction at its last point, as `start_tangent`."),
                    opt("shape", Ty::Obj("SplineShape"), "What the points mean and the handles on them. Absent: the curve runs through them."),
                ],
                "An interpolating spline. Its points are the `Start`, `Through` and `End` parts of a `Ref`.",
            ),
            fields(
                "Ellipse",
                &[
                    req("center", Ty::Vec2, "Centre."),
                    req("major", Ty::Vec2, "From the centre to the end of the first semi-axis; its length is that semi-axis (the semimajor axis), greater than 0."),
                    f("minor", Ty::Num, true, "mm", "The other semi-axis (the semiminor axis), a quarter turn counter-clockwise from `major`, greater than 0. Neither semi-axis has to be the longer."),
                    opt("arc", Ty::Arr(VEC2), "An elliptic arc: its two ends, on the ellipse; it runs counter-clockwise from the first to the second. Absent: the whole ellipse."),
                ],
                "An ellipse or elliptic arc. Its centre is the `Center` part of a `Ref`, an arc's ends its `Start` and `End`.",
            ),
        ]),
    },
    TypeDef {
        name: "Constraint",
        doc: "A geometric or dimensional constraint of a sketch.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Id within the sketch, never reused."),
            req("kind", Ty::Obj("ConstraintKind"), "What the constraint says."),
            opt("label", Ty::Opt(&Ty::Obj("Label")), "Where the user put a dimension's value, relative to the geometry it measures, so it moves with it (before, a point in sketch coordinates); `null` or absent lets the viewer choose."),
            opt("mode", Ty::Obj("ConstraintMode"), "Driving (absent) or a reference dimension whose value follows the geometry."),
            opt("deactivated", Ty::Bool, "Kept in the sketch but not solved. Default `false`."),
            opt("number", Ty::Uint, "The number of the constraint's name (`Radius.13`), from the part-wide `Constraint` counter. Absent or 0: not numbered yet; a reader numbers it after the highest."),
            opt("tolerance", Ty::Obj("Tolerance"), "How far a dimension may be off its value when the part is made; the geometry is at the value. Absent: none given."),
        ]),
    },
    TypeDef {
        name: "Tolerance",
        doc: "The limits of a dimension as deviations from its value: mm, or radians for an angle.",
        shape: Shape::Object(&[
            f("upper", Ty::Num, true, "mm or rad", "The largest deviation."),
            f("lower", Ty::Num, true, "mm or rad", "The smallest deviation, negative when below the value."),
        ]),
    },
    TypeDef {
        name: "ConstraintMode",
        doc: "Whether a constraint drives the geometry.",
        shape: Shape::Choice(&[
            unit("Driving", "Solved: the geometry follows the constraint."),
            unit("Reference", "A driven dimension: not solved; its value is measured on the solved geometry and shown in brackets."),
        ]),
    },
    TypeDef {
        name: "Label",
        doc: "Where a dimension's value sits, relative to what it measures.",
        shape: Shape::Choice(&[
            fields(
                "Linear",
                &[
                    f("along", Ty::Num, true, "mm", "Along the measured direction, from the middle of the two measured points (a length: the line's ends; a distance: its two points, or a point and its foot on the line, or the middle of a line and its foot on the other; a directed distance: along H or V; an offset: across the first copy)."),
                    f("across", Ty::Num, true, "mm", "Across it, positive to the left of the measured direction."),
                ],
                "A length, distance, directed distance or offset.",
            ),
            fields(
                "Radial",
                &[
                    f("angle", Ty::Num, true, "rad", "From the circle's reference direction (an arc's middle; +X for a circle), counter-clockwise."),
                    f("beyond", Ty::Num, true, "mm", "Beyond the rim (negative inside the circle)."),
                ],
                "A radius or diameter.",
            ),
            fields(
                "Angular",
                &[
                    f("radius", Ty::Num, true, "mm", "From the apex (where the lines meet)."),
                    req("at", Ty::Num, "Where between the lines, as a fraction of the angle swept from line `a` to line `b` (0 on `a`, 1 on `b`)."),
                ],
                "An angle.",
            ),
        ]),
    },
    TypeDef {
        name: "SplineShape",
        doc: "How a spline is made of its points.",
        shape: Shape::Object(&[
            opt("form", Ty::Obj("SplineForm"), "What the points are. Default `\"Through\"`."),
            opt("handles", Ty::Arr(&Ty::Obj("SplineHandle")), "Directions and curvatures given at points, by rising point; `Through` only."),
            opt("weights", Ty::Arr(&Ty::Num), "How strongly each control point pulls the curve, by the index in `points`; above 0; `Control` only. Absent: 1 for every one."),
        ]),
    },
    TypeDef {
        name: "SplineForm",
        doc: "What the points of a spline are.",
        shape: Shape::Choice(&[
            unit("Through", "The curve runs through them."),
            fields("Control", &[req("degree", Ty::Uint, "The degree, 2 to 5; lower where there are too few points.")], "They are the control points of a uniform B-spline; an open one starts at the first and ends at the last."),
            fields("Conic", &[f("rho", Ty::Num, true, "", "Above 0 and below 1: under 0.5 a piece of an ellipse, 0.5 a parabola, over it a hyperbola.")], "Three points, the ends and between them the point where the tangents at the ends meet: a piece of a conic."),
        ]),
    },
    TypeDef {
        name: "SplineHandle",
        doc: "The direction of a spline at one of its points.",
        shape: Shape::Object(&[
            req("point", Ty::Uint, "The point, by its index in `points`."),
            req("tip", Ty::Vec2, "The curve leaves the point towards this one; three times the distance is its speed there."),
            opt("curvature", Ty::Num, "The curvature at the point, 1/mm, positive to the left. Absent: free."),
        ]),
    },
    TypeDef {
        name: "PatternCopy",
        doc: "One copy of a pattern of sketch elements.",
        shape: Shape::Object(&[
            req("elements", Ty::Arr(&REF), "The copies of the pattern's elements, in their order."),
            req("step", Ty::Arr(&Ty::Int), "Two numbers: how many steps it stands from the original along each direction (around the centre: the first)."),
        ]),
    },
    TypeDef {
        name: "PatternLayout",
        doc: "How the copies of a pattern of sketch elements are laid out.",
        shape: Shape::Choice(&[
            fields("Rows", &[req("directions", Ty::Arr(&Ty::Obj("PatternAlong")), "The two directions.")], "Rows and columns with one step each. The steps have no value here: dimensions between the original and its neighbours hold them."),
            fields(
                "Circle",
                &[
                    req("center", REF, "The centre, a point."),
                    f("value", Ty::Num, true, "rad", "The angle from one copy to the next, counter-clockwise."),
                    req("turned", Ty::Bool, "The copies turn with their place; otherwise they stay upright."),
                ],
                "Around a point. The constraint is a dimension: the angle.",
            ),
            fields(
                "Curve",
                &[
                    req("curve", REF, "The curve: a line, circle, arc, ellipse or spline of the sketch."),
                    req("step", Ty::Obj("CurveStep"), "How far it is from one copy to the next."),
                    opt("reversed", Ty::Bool, "Against the curve's direction. Default `false`."),
                    req("turned", Ty::Bool, "The copies turn with the curve; otherwise they stay upright."),
                    opt("inset", Ty::Bool, "The original is held as well: one step from the curve's start, reversed from its end. Default `false`."),
                ],
                "At even steps along a curve, measured on it, from its point nearest to the original's first point.",
            ),
        ]),
    },
    TypeDef {
        name: "CurveStep",
        doc: "How far it is from one copy to the next along a curve.",
        shape: Shape::Choice(&[
            value("Share", Ty::Int, "This many equal steps fill what the curve has from the original on, or the whole of a closed or `inset` one."),
            value("Length", Ty::Num, "This length of the curve; mm."),
        ]),
    },
    TypeDef {
        name: "PatternAlong",
        doc: "One direction of a pattern in rows.",
        shape: Shape::Object(&[
            opt("line", REF, "The line or axis it runs along. Absent: free to turn."),
            opt("reversed", Ty::Bool, "Against the line's direction. Default `false`."),
        ]),
    },
    TypeDef {
        name: "Ref",
        doc: "A point or curve of the sketch, as a constraint sees it.",
        shape: Shape::Object(&[
            req("geom", Ty::Obj("Geom"), "Which geometry."),
            req("part", Ty::Obj("Part"), "Which part of it."),
        ]),
    },
    TypeDef {
        name: "Geom",
        doc: "Sketch geometry a constraint can refer to.",
        shape: Shape::Choice(&[
            value("Element", Ty::Uint, "A sketch element, by id."),
            unit("Origin", "The sketch origin (fixed)."),
            unit("HAxis", "The sketch's horizontal axis (fixed)."),
            unit("VAxis", "The sketch's vertical axis (fixed)."),
        ]),
    },
    TypeDef {
        name: "Part",
        doc: "Which part of the geometry a `Ref` means.",
        shape: Shape::Choice(&[
            unit("Start", "A line's or an arc's start point; a spline's first point; the origin itself for `Origin`; the point itself for a point element."),
            unit("End", "A line's or an arc's end point; an open spline's last point."),
            unit("Center", "A circle's or an arc's centre."),
            unit("Curve", "The curve itself: a line, an axis, a circle, an arc or a spline."),
            value("Through", Ty::Uint, "A spline's interpolation point by its index in `points`, from 1: every point except the first (`Start`) and an open spline's last (`End`)."),
            value("Handle", Ty::Uint, "The tip of a spline's handle at the point with this index."),
            unit("FarSide", "The side of a circle or an arc away from what a `Distance` is measured to; `Curve` is then the side towards it. On a line of an `Angle`: the line run backwards, for the sector beside."),
        ]),
    },
    TypeDef {
        name: "ConstraintKind",
        doc: "The kinds of constraint. Members named `side`, `reversed` or `ccw` record which of two solutions the constraint was created on, so a solver keeps to it and the sketch never flips to the other. Lengths are mm, angles radians.",
        shape: Shape::Choice(&[
            fields("Coincident", &[req("a", REF, "A point."), req("b", REF, "A point, or a line or circle the point `a` lies on.")], "Two points coincide, or a point lies on a line or circle."),
            fields("Horizontal", &[req("line", REF, "A line.")], "The line is horizontal."),
            fields("Vertical", &[req("line", REF, "A line.")], "The line is vertical."),
            fields("Parallel", &[req("a", REF, "A line."), req("b", REF, "A line."), req("reversed", Ty::Bool, "Opposite directions instead of the same.")], "Two lines are parallel."),
            fields("Perpendicular", &[req("a", REF, "A line."), req("b", REF, "A line."), req("ccw", Ty::Bool, "`b` is `a` turned +90 degrees when true, -90 when false.")], "Two lines are perpendicular."),
            fields(
                "Tangent",
                &[
                    req("a", REF, "A line or circle."),
                    req("b", REF, "A circle or arc."),
                    req("side", Ty::Int, "Line and circle: +1 the circle is left of the line, -1 right. Two circles: +1 outside each other, -1 `b` inside `a`, -2 `a` inside `b`."),
                ],
                "A line or circle touches a circle or arc.",
            ),
            fields("Concentric", &[req("a", REF, "A circle or arc."), req("b", REF, "A circle or arc.")], "Same centre."),
            fields("Equal", &[req("a", REF, "A line, circle or arc."), req("b", REF, "Same kind as `a`.")], "Equal lengths (lines) or radii (circles, arcs)."),
            fields("Midpoint", &[req("point", REF, "A point."), req("line", REF, "A line.")], "The point is at the middle of the line."),
            fields(
                "Symmetric",
                &[
                    req("a", REF, "A point, or a whole curve."),
                    req("b", REF, "A point, or a whole curve of the kind of `a`."),
                    req("axis", REF, "A line, or an axis."),
                    req("ccw", Ty::Bool, "Which way the segment from `a` to `b` turns from the axis."),
                ],
                "Two points, or two curves of a kind, are mirror images across a line.",
            ),
            fields(
                "Equidistant",
                &[
                    req("point", REF, "A point."),
                    req("a", REF, "A point or a line."),
                    req("b", REF, "Same kind as `a`."),
                    req("side", Ty::Int, "Two lines: +1 the signed distances from them agree, -1 they are opposite."),
                ],
                "The point is as far from `a` as from `b`.",
            ),
            fields(
                "Focus",
                &[
                    req("point", REF, "A point."),
                    req("ellipse", REF, "An ellipse or elliptic arc (its curve)."),
                    opt("second", Ty::Bool, "The focus away from the end of the longer semi-axis. Default `false`: the one towards it."),
                ],
                "The point is at a focus of the ellipse.",
            ),
            fields(
                "SameCurvature",
                &[
                    req("end", REF, "The end of a spline through points."),
                    req("other", REF, "The curve it meets there with an end of its own (its curve, or that end of a spline)."),
                ],
                "The spline runs on from the other curve where the two ends meet: in its direction and with its curvature.",
            ),
            fields(
                "Fix",
                &[
                    req("geom", REF, "The geometry that stays."),
                    req("values", Ty::Arr(NUM), "The values of its unknowns in solver order: a point 2 numbers (x, y), a line 4 (ax, ay, bx, by), a circle 3 (cx, cy, r), an arc 7 (cx, cy, r, sx, sy, ex, ey); mm."),
                ],
                "The geometry stays where it was.",
            ),
            fields(
                "Distance",
                &[
                    req("a", REF, "A point."),
                    req("b", REF, "A point, or a line (point to line) or a parallel line. Either may be the side of a circle or an arc (`Curve` near, `FarSide` far)."),
                    f("value", Ty::Num, true, "mm", "The distance."),
                    req("side", Ty::Int, "For point to line: +1 the point is left of the line, -1 right; otherwise 0. From the side of a circle: 2 instead of 1 where the circle reaches over what it is measured to."),
                ],
                "A dimension.",
            ),
            fields(
                "DirectedDistance",
                &[
                    req("a", REF, "A point."),
                    req("b", REF, "A point."),
                    f("value", Ty::Num, true, "mm", "The distance along `dir`, as a magnitude (0 means the points are aligned across `dir`)."),
                    req("side", Ty::Int, "+1 when `a` is on the positive side of `b` along `dir` (right for Horizontal, above for Vertical) when the dimension was made, -1 otherwise, so the points keep their order."),
                    req("dir", Ty::Obj("Measure"), "The measure direction."),
                ],
                "A dimension: the distance between two points measured along the sketch H or V direction.",
            ),
            fields("Length", &[req("line", REF, "A line, or a circular arc."), f("value", Ty::Num, true, "mm", "The length; of an arc, its length along the curve.")], "A dimension."),
            fields(
                "Angle",
                &[
                    req("a", REF, "A line; its `FarSide` is the line run backwards."),
                    req("b", REF, "A line, or its `FarSide` as for `a`."),
                    f("value", Ty::Num, true, "rad", "The angle from `a` to `b`, counter-clockwise, 0 or more (the sense is the order of `a` and `b`, never the sign; 2 pi minus the angle is the same pair of lines turned the other way)."),
                ],
                "A dimension.",
            ),
            fields("Radius", &[req("circle", REF, "A circle or arc."), f("value", Ty::Num, true, "mm", "The radius.")], "A dimension."),
            fields("Diameter", &[req("circle", REF, "A circle or arc."), f("value", Ty::Num, true, "mm", "The diameter.")], "A dimension."),
            fields("SemiMajor", &[req("ellipse", REF, "An ellipse or elliptic arc."), f("value", Ty::Num, true, "mm", "The length of its first semi-axis (`major`).")], "A dimension."),
            fields("SemiMinor", &[req("ellipse", REF, "An ellipse or elliptic arc."), f("value", Ty::Num, true, "mm", "Its second semi-axis (`minor`).")], "A dimension."),
            fields(
                "Offset",
                &[
                    req("links", Ty::Arr(&Ty::Obj("OffsetLink")), "The sources and their copies, in the order the chain is travelled (one link for a single element)."),
                    f("value", Ty::Num, true, "mm", "The offset distance, one value for every copy (positive)."),
                ],
                "A dimension: every copy of an offset stays at `value` from its source. A line copy is parallel at that distance, an arc or circle copy concentric with its radius `value` larger or smaller; the copies' ends are where the offset puts them (see `OffsetJoint`).",
            ),
            fields(
                "FixTogether",
                &[
                    req("elements", Ty::Arr(&REF), "The elements of the set, each by its curve (`Curve` part)."),
                    req("values", Ty::Arr(&Ty::Arr(&Ty::Num)), "For each element, in the same order, its unknowns when the set was made, as `Fix.values` holds them: the shape the set keeps."),
                ],
                "Fix Together: the elements form one rigid set that keeps its shape and may move and turn as a whole (three freedoms). Constraints between elements of the set that do not say where it lies or how it is turned (all but Horizontal, Vertical, Fix and the directed distances) are held by the set and not solved on their own.",
            ),
            fields(
                "Pattern",
                &[
                    req("source", Ty::Arr(&REF), "The elements of the original, each by its curve (`Curve` part)."),
                    req("copies", Ty::Arr(&Ty::Obj("PatternCopy")), "The copies."),
                    req("layout", Ty::Obj("PatternLayout"), "How they are laid out."),
                ],
                "The copies follow the original: each is the original moved (or turned) by its steps.",
            ),
            fields(
                "ArcAngle",
                &[
                    req("arc", REF, "A circular arc (its curve)."),
                    f("value", Ty::Num, true, "rad", "The angle the arc spans from its start counter-clockwise to its end, above 0 and at most 2 pi."),
                ],
                "A dimension: Angle on one arc.",
            ),
            fields(
                "ChainLength",
                &[
                    req("elements", Ty::Arr(&REF), "The elements of the chain, each by its curve (`Curve` part): lines, arcs and open splines that run from end to end."),
                    f("value", Ty::Num, true, "mm", "Their length together."),
                ],
                "A dimension: the length of a chain (a belt, a wire).",
            ),
        ]),
    },
    TypeDef {
        name: "OffsetLink",
        doc: "One element of an `Offset` constraint.",
        shape: Shape::Object(&[
            req("source", REF, "The source curve: a line, circle or arc."),
            req("copy", REF, "The copy: the same kind of curve."),
            req("reversed", Ty::Bool, "The chain travels the source and its copy from their end to their start."),
            req("side", Ty::Int, "Line: +1 the copy is left of the source's direction, -1 right. Circle or arc: +1 outside (larger radius), -1 inside."),
            req("next", Ty::Obj("OffsetJoint"), "How the copy meets the copy of the next link (the first after the last when the chain is closed)."),
        ]),
    },
    TypeDef {
        name: "OffsetJoint",
        doc: "How the copy of one link of an `Offset` meets the copy of the next.",
        shape: Shape::Choice(&[
            unit("Open", "It does not: the copy ends square to its source's end (the last link of an open chain)."),
            unit("Smooth", "The sources meet without a kink: the copies meet on the common normal."),
            unit("Corner", "The sources meet in a corner: the copies meet where their carriers cross."),
        ]),
    },
    TypeDef {
        name: "Measure",
        doc: "The direction a `DirectedDistance` is measured along.",
        shape: Shape::Choice(&[
            unit("Horizontal", "Along the sketch H axis (the x difference of the two points)."),
            unit("Vertical", "Along the sketch V axis (the y difference of the two points)."),
        ]),
    },
];
