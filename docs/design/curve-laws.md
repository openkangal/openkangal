# Curves driven by formulas

How a curve known by its equations (a trochoid, a cam, a law of offset) is
drawn and follows its parameters. Code: `kangal-model/src/law/`,
`commands/curve_laws/`, `modules/curve_laws.rs`.

## Formulas on point coordinates

A GSD Point (Coordinates) already stores X, Y and Z as parameters. A sketch
point element has parameters `Sketch.N\Point.<id>\H` and `\V`
(`params/fields.rs`); projected points have none. Point by Using Coordinates
(from the origin) and the point's Definition take formulas in H and V; with a
reference point the two values are offsets and only give the value once, and
Circle Using Coordinates does the same (no f(x) button on those rows). A relation on a coordinate removes
the dimension that held it to that axis, and the solver is given the driven
points as held positions.

## Law

A Law is a formula of one formal parameter `t` (an angle or a real), giving a
length, an angle or a real. It is stored like a relation's formula with
`{u:0}` for `t` (document ids start at 1), plus the values of the document
parameters it reads, refreshed when relations are applied. So a consumer
rebuilds exactly when a value changed. A missing parameter is an update
error of the law.

`Law::compile` maps `x` in 0..1 to `t` over 0..1 (real) or a full turn
(angle). Parallel Curve takes a Law: the offset is `law(s / length)` on a
planar support. The chain must be tangent continuous; the offset is
interpolated through 161 points with exact end tangents, closed when the
chain is closed and the law repeats.

### From two curves

A law from curves: a straight reference line and a
definition curve (`law/from_curves.rs`). At a place of the line the value is
the distance of the curve in the plane square to the line there, times a
scaling (a parameter): mm, degrees or a number, as the law's output says. Of
several crossings the nearest counts. The curve is met exactly at every call,
not sampled; a curve that does not reach beside the whole line is refused with
the place it is missing at. `Law::follow` gives either kind of law ready to
call. A law with curves has the update key of its curves in its own, so what
follows it updates when they move, and it reports its own failure.

## Points Repetition

One feature with many points, which Spline takes all at once (a tree pick of
the feature):

- On curve: `count` points between the ends at equal arc length, with the
  ends too on request; a closed curve has them round the whole loop.
- Formula point: `t` from `first` to `last` in `count` steps, `X`, `Y`, `Z`
  as formulas of `t` and the parameters. `last` is left out unless asked, so
  a closed shape has no repeated point.

Create normal planes also makes a plane square to the curve at every point
(gsd-depth.md §3).

## To a solid

Pad and Pocket take sketch profiles. Project 3D Elements copies a 3D Spline
onto a plane parallel to its points as a sketch spline through the projected
points; chord lengths are unchanged, so it is the same curve. It follows the
spline on update. Splines with tangent directions, and tilted planes, are
refused.

## Connect Curve

One Bezier from an end (or a point) of one curve to one of another: degree
`c1 + c2 + 1` for continuity orders 0 to 2. The tangent leaves each curve
with length `tension * gap`; curvature continuity sets the second derivative
to the curve's curvature vector times that length squared; curvature rate
(order 3) the third to the rate the curvature changes at. Without points the
two nearest ends are joined. Trim elements
cuts both curves there and joins them to it (gsd-depth.md §3).

The tensions can be dragged in the view: a ring at each end stands a third of
the gap times the tension away along the end's direction, where the second
point of a tangent connect lies.

With a base curve (`law/connect_base.rs`; connect type Base Curve) the connect is the part of that curve between its places nearest
the two ends, taken by length, moved so that its ends lie on them. At each end
a polynomial over the half beside it then turns it into what the joined curve
asks for there (degree 7, with nothing left of it at the middle, up to the
third derivative). One polynomial over the whole length would flatten the shape:
a bow 20 high between two level lines would rise to 3. The tension counts in lengths
of that part. The result
is a B-spline fitted within 0.00001 mm with the end directions kept; its
curvature at the ends is as exact as the fit. The base curve must be smooth
and reach from one end to the other.

A Law also drives a Sweep's angle, radius and lengths (gsd-depth.md §3).
