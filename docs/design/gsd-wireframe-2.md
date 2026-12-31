# GSD Wireframe, second set

Code: `crates/kangal-kernel/src/gsd_wire/` (geometry),
`crates/kangal-model/src/gsd_wire.rs` (features: data, build, failure keys),
`crates/kangal-cmd-surface/src/commands/gsd_wire.rs` (one dialog for all eight),
`crates/kangal-cmd-surface/src/modules/gsd_wire_ops.rs` (ribbon, text),
`crates/kangal-cmd-surface/src/help/gsd_wire_ops.rs` (tool help). Intersection lists
are in `crates/kangal-cmd-surface/src/commands/wireframe/mod.rs` and curve-curve
intersection in `crates/kangal-model/src/wireframe.rs`.

All are geometry features in a geometrical set; the curve tools make a
wire, Extremum and Extremum Polar a point. One `FeatureKind` per tool. The
dialogs follow docs/design/features.md §11: the dialog opens with its
selection boxes, an empty box never errors, OK names what is missing, a
reason the values cannot make the feature shows in the note row.

## Ribbon

SURFACE tab, WIREFRAME group (in families):

- Spline family: Spline, Helix, **Spiral**, **Spine**;
- Curve Offsets: Parallel Curve, **3D Curve Offset**;
- Combine and Reflect: **Combine**, **Reflect Line**;
- **Isoparametric Curve** (single button);
- Extremum Points: **Extremum**, **Extremum Polar**.

## Tools

**3D Curve Offset.** Every point moves by the distance along
`pull x tangent`, so it keeps its height along the pulling direction. Lines
stay lines; other curves are refitted (cubic B-spline through offset
points, within the modelling tolerance). At a corner the offsets of the two
pieces are joined: on the outer side by an arc about the pulling direction
through the corner (radius = distance), on the inner side by trimming both
where they meet (`curve_curve_in`). Refused: a curve running along the pull
somewhere, a distance larger than a radius of curvature on the inner side
(fold), inner offsets that do not meet.

**Combine.** The curve where the extrusion of the first curve along its
direction crosses the extrusion of the second. Normal (no directions) takes
each curve's plane normal; Along directions takes the two direction boxes.
Computed by sectioning one extrusion with the other (`wireframe::section`).

**Reflect Line.** On every face of the support, the zero set of
`n . d - cos(angle)` (or `sin` for the Tangent reference) is traced on a
grid of the face's parameters, its points moved onto the exact level set
by Newton steps, and fitted. A cylinder
seen along a direction square to its axis gives its two silhouette
generators at 90 degrees.

**Spine.** Stations: a planar section gives its centroid and plane normal
(oriented along the march); a plane gives the point nearest the previous
station and its normal. The spine is a cubic Hermite chain through the
stations with those tangents, so it meets every section square.

**Isoparametric Curve.** The face's u (or v, swapped) curve through the
parameters of the point's projection, cut to the face's parameter box; a
whole revolution gives a closed curve.

**Spiral.** Archimedean: the radius changes evenly with the angle turned.
Types Angle & Radius (revolutions + end angle, end radius), Angle & Pitch
(revolutions + end angle, pitch per turn), Radius & Pitch (end radius,
pitch). Clockwise reverses the turn about the plane's normal; angle 0 is
the reference direction (else the plane's first axis). Fitted within the
modelling tolerance.

**Extremum.** The candidates are vertices, the local maxima of edges
(refined by golden section) and of faces (refined by Newton steps); the furthest (or least
far) along the first direction, ties within 1e-6 mm settled by the second
and third directions. Still several apart: refused with a note asking for
another direction (none is picked by chance; a choice by accident is worse here).

**Extremum Polar.** On a planar contour: radius from the origin (default
the plane's origin) or angle from the reference direction (default the
plane's first axis, counter-clockwise about the normal, 0 to 360 degrees),
maximum or minimum.

**Intersection lists.** A new Intersection takes two lists; OK makes one
Intersection feature per pair in one undo step.
Curve-curve intersections give crossing points, or the overlapping
part as a wire.
