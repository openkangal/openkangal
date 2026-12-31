# GSD options, third set

Code: `crates/kangal-model/src/reference/mod.rs` (`PlaneDef::Between`,
`plane_between`), `crates/kangal-cmd-part/src/commands/planes_between.rs`
(Planes Between), `crates/kangal-cmd-part/src/commands/reference.rs` (plane type
Between), `crates/kangal-cmd-surface/src/commands/wireframe/mod.rs` (Translate / Rotate
modes, Repeat object after OK, Polyline corners),
`crates/kangal-model/src/wireframe.rs` (`Polyline::corners`). Tests:
`crates/kangal-commands/tests/surface/session_gsd_options_tests.rs`.

## Plane type Between

A reference plane between two planes (or planar faces) at a ratio from
the first (0 is the first, 1 the second).

- Parallel planes: the second plane's normal is turned to agree with the
  first's; the plane is the first moved along its normal by ratio times the
  gap. Its axes are the first plane's.
- Planes at an angle: the plane goes through their common line; its normal
  is the first's turned about the line by ratio times the angle between the
  (agreeing) normals. The line is its x axis; the origin is the first
  plane's origin projected on the line. Ratio 0.5 halves the angle.

The plane follows both inputs on every rebuild. Ratio outside 0..1 is
allowed.

## Planes Between

SURFACE tab, REFERENCE group, next to Axis System. Two plane boxes and an
instance count (1 to 1000). OK makes `n` reference planes of type Between
at ratios `i / (n + 1)`, all in one undo step, named Plane.n like any
plane. Each is an ordinary Between plane afterwards: redefining one shows
the plane dialog with type Between and its ratio. The same plane twice is
refused with a note (`err_pb_same_plane`); empty boxes never error, OK
names what is missing.

Planes Repetition (copies of an offset plane) is not built.

## Translate and Rotate modes

Translate shows three modes: Direction, distance,
Point to point (a start and an end point; no value rows) and Coordinates.
Rotate shows Axis-Angle, Axis and two elements (the angle runs
from the first element to the second about the axis; points, lines or
planes) and Three points (the second point is on the axis, which is normal
to the plane of the three points; the angle goes from the first to the
third). The build is `transformation::transform_of`. A GSD Translate is named Translat.n
(the Part Design body Translation keeps its own name).

## Repeat object after OK

A new Translate or Rotate has a "Repeat object after OK" check box; once
checked an instance count shows. OK makes the transformation and `n` more,
each moving the one before it with the same motion, in one undo step.
Each instance keeps its own copy of the motion but takes
the one before it as its element: redefining the first moves the whole
chain with it, the other steps stay. The check box is not shown when
redefining.

## Polyline corner radii

Beside the polyline's own radius, any corner can carry its own radius
(`corners: [{point, radius}]`, 0-based point index; a corner absent from
the list uses the polyline radius). The dialog has a Corner number
(1-based, corners of an open polyline are points 2 to n-1, of a closed one
all points) and the Corner radius for it. A radius too large for the runs
on either side is refused with the existing reason; NaN or negative is a
bad value.

## Stored form

`PlaneDef::Between { first, second, ratio }` and `Polyline.corners` (omitted
when empty).

## Not built

Planes Repetition, tensions of single spline points and Sew Surface on curved
faces ([sew-surface.md](sew-surface.md)).
