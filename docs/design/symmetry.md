<!-- SPDX-License-Identifier: AGPL-3.0-or-later -->
# Design note: Symmetry of curves and point equidistance

- **Code:** `kangal-sketch/src/constrain/symmetry.rs`.

## Symmetry

`ConstraintKind::Symmetric { a, b, axis, ccw }` takes two points
or two whole curves of a kind (`Part::Curve`):

| Curves | Held |
|---|---|
| Lines | each end the image of the nearer end of the other |
| Circles | centres; equal radii |
| Arcs | ends crosswise (a mirrored arc runs the other way); equal radii |
| Ellipses | centres, one axis end, equal minor semi-axis |
| Elliptic arcs | centres, ends crosswise, equal minor semi-axis |
| Splines | interpolation points in order (an open one may pair backwards) |

The pairing and the turn of each pair are read from the sketch as it stands
at each solve. Sketch Mirror makes one such constraint per element; the Constraint dialog offers it for two curves and an axis.

A curve that is trimmed or broken loses its whole-curve Symmetry.

## Point equidistance

`ConstraintKind::Equidistant { point, a, b, side }`: the point is as far from
`a` as from `b` (two points, or two lines; `side` says whether the signed
distances from the lines agree). Centered Rectangle ties its centre with two
of these (opposite sides), with no construction diagonal. The Constraint
dialog offers it for three points.
