# Sketch ellipse

The Sketcher's Ellipse and the
ellipses that Project 3D Elements makes of tilted circles.

## Behaviour

- Ellipse: click the centre, the end of the major semi-axis, then a point the
  ellipse passes through. The value fields are H, V of the centre; Major
  radius and Angle of the second click; Minor radius of the third. Typed
  semi-axes become dimensions, a typed Angle an angle of the major axis
  from the H axis.
- An ellipse has five degrees of freedom: centre, orientation, two
  semi-axes. The dimensions on it are Semimajor axis and Semiminor axis;
  its geometric constraints are coincidence (point on the ellipse, its
  centre, an arc's ends), tangency, concentricity, and the orientation
  constraints that act on its major axis.
- Projecting a circle whose plane is not parallel to the sketch gives an
  ellipse (an arc gives an elliptic arc); it is usually kept linked like other
  projections.
- Trim, Break and Quick Trim cut an ellipse into elliptic arcs.

## Data

`Curve2::Ellipse { center, major, minor, arc }`:

- `major` is the vector from the centre to the end of the first semi-axis;
  its length is the semimajor axis. `minor` is the other semi-axis, a
  quarter turn counter-clockwise. Neither has to be the longer: a drag may
  make the "minor" axis longer, and the names stay with the axes the user
  drew.
- `arc: Some([start, end])` is an elliptic arc running counter-clockwise; the
  ends are points on the ellipse (the solver keeps them there).
- References: `Center` is the centre, `Start`/`End` an arc's ends, `Curve`
  the ellipse. For Horizontal, Vertical, Parallel, Perpendicular and Angle
  the curve stands for its major axis.
- `ConstraintKind::SemiMajor { ellipse, value }` and `SemiMinor`; their
  constraint-type names are the usual ones (`MajorRadius`,
  `MinorRadius`).

Geometry: `kangal_kernel::profile::EllipseFrame` gives points, derivatives, the
eccentric angle of a point, the nearest point and the exact rational
quadratic NURBS (`BsplineCurve2::ellipse_arc`). Profiles use that NURBS: a
whole ellipse is one closed edge, an elliptic arc an open one, so Pad,
Pocket and the other extrusions take them like splines.

## Solver

Unknowns per ellipse: centre (2), the end of the major semi-axis (2), the
minor semi-axis (1); an elliptic arc adds its two ends (4) with two own
`PointEllipse` equations. Equations (kangal-solve, gradients exact through
forward-mode dual numbers, `dual.rs`):

- `PointEllipse`: `(rho^2 - 1) * sqrt(a b) / 2`, with `rho^2` the ellipse's
  level function at the point; scaled to millimetres near the curve.
- `LineEllipse`: the signed distance of the centre from the line minus
  `side * sqrt(a^2 (n.u)^2 + b^2 (n.v)^2)` (the ellipse's support function):
  tangency of a line away from a joint.
- `EllipseAngle`: the angle from the ellipse's tangent at a point to a
  direction; tangency at a shared end (line: 0 or pi; circle: through its
  radius, +-pi/2).
- Circle and ellipse away from a joint: an auxiliary contact point on both
  (PointEllipse, Distance = r) with the directions matched (EllipseAngle).
- Two ellipses tangent: not supported; the constraint reports conflicting.

## Tools

- `sketch_shapes::Kind::Ellipse` (command `ellipse`, Circles family). The
  third point sets the minor semi-axis so that the ellipse passes through it;
  beyond the major semi-axis its distance from the major axis is used.
  Typed Major / Minor radius become dimensions.
- Constraint dialog and quick Constraint: SemiMajor / SemiMinor on one
  ellipse; point on ellipse, concentricity, tangency with a line or circle.
- `geom2` handles ellipses for intersections (exact B-spline
  intersections), trimming, splitting, nearest points and mirroring. The
  offset of an ellipse is not a conic: it is a fitted spline
  ([spline.md](spline.md), "Offset").

## Foci

`ConstraintKind::Focus { point, ellipse, second }` keeps a point at a focus:
two numeric equations, `point = centre ± sqrt(a² - b²)` along the longer
semi-axis. Constraints Defined in Dialog Box offers it for a point and an
ellipse and takes the focus nearer to the point; Ellipse by Foci makes it.
