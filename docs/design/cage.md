# Shape from a coarse cage

A smooth surface shaped by the faces, edges and points of a coarse cage round
it. The engine is the crate `kangal-cage`: no window, no documents, standing on
the geometry only. The feature is `CageSkin` (`kangal-model/src/cage_skin.rs`),
the dialog `gsd_cage`.

## 1. The rules

A cage is points and faces of three or more corners, all against the clock seen
from outside. An edge has one face or two that run against each other along it,
the faces at a point lie round it in one fan, no face uses a point twice.
Every command gives a cage that keeps this, or refuses.

One refinement (Catmull and Clark, 1978):

- a face gets its mean `f`;
- an edge gets `(p + q + f1 + f2) / 4`, a sharp edge or a border `(p + q) / 2`;
- a point with `n` edges goes to `((n - 3) p + mean f + 2 mean of the edge
  middles) / n`; with two sharp edges to `3/4 p + (a + b) / 8`; with three or
  more, at the border of a single face, or marked as a corner, it stays.

Sharpness `s` from 0 to 1 blends the two rules, at a point by the mean of its
sharp edges; both halves of an edge get `s - 1`. From 5 on an edge stays sharp.

Where a point comes to in the end: `(n² p + 4 Σe + Σd) / (n (n + 5))`, `e` its
neighbours along edges, `d` across faces; on a sharp line `(a + 4 p + b) / 6`.

## 2. Which face becomes what

- The cage is refined until every face has four sides and at most one odd
  corner, and no edge is half sharp.
- An even corner has four edges and none sharp, or lies on a sharp line with two
  faces on this side, or is a corner with one face. A face with four even
  corners is exactly a part of a uniform cubic B-spline.
- Round an odd corner the two rings of faces are taken out as a mesh of their
  own and refined on: each round makes three quarters of every face there even.
  After the rounds asked for (3) one patch is left, given by the masks of Loop
  and Schaefer: inner points `(n p + 2 e1 + 2 e2 + d) / (n + 5)`, edge points the
  mean of the inner ones on both sides. It meets its neighbours in place, with
  a small angle that falls by 2.3 a round.
- A flat part closed in by sharp lines is one plane face.

## 3. One surface out of many faces

Even faces are taken together into rectangles, only within one face of the cage,
so a face can be found again after a point is pulled. Beyond a sharp line or a
border stands a row `2 p0 - p1`, which makes the surface end there. The points
of the uniform net give those of a clamped surface by the first two and last two
only: `(a + 4 b + c) / 6`, `(2 b + c) / 3`.

## 4. Sewing

A point has a number that all meshes know: its own, that of the edge or that of
the face it was put on. Edges are the same when their numbers are, nothing is
looked for by distance. Where a large patch meets small ones its side is several
edges. The result is a sheet and is checked as one.

## 5. Commands

Push out, cut a loop, bridge, close a hole, join points, delete, sharpen, mark a
corner: each takes a cage and gives another. The part keeps the cage as it
stands, not the moves; the dialog goes back step by step while it is open.

- The mirror keeps one half. Points of the border within a hundredth of the
  cage's size are set on the plane, and stay in it when they are moved.
- *Through the points* moves each point by one and a half times what the skin
  misses it by, until nothing is missed. A box of six faces cannot always
  follow: points that go in and out by turns give the same skin.
- A handle on the surface moves its point by as much more as the surface lags
  behind.

## 6. What it is held against

For a cube of side 2: the skin at a corner 0.5 0.5 0.5; the volume within
2.57696, 2.60947, 2.61768 after 3, 4, 5 refinements; the largest angle between
patches 2.62, 1.15, 0.50, 0.21 degrees for 0 to 3 rounds; the four top edges
sharpened by 0, 0.5, 1, 2, 3 draw the top corner to 0.5003, 0.6255, 0.7508,
0.8773, 0.9444, and a sharp line to 1. A flat cage with one point lifted is the
cubic B-spline of its sixteen points.

## 7. In the dialog

Everything a hand does in the view can be said by rows: the numbers of the
things picked are a text, a move is three lengths and a button.

## 8. Round a scan

A cage can begin round a closed mesh or a body (`kangal-model/src/cage_round.rs`).

1. The main axes of the shape carry a grid with cells of the size asked for, else
   an eighth of the longest side or half of the thinnest wall. It begins 0.37 of
   a cell before the shape, so a flat side does not lie in it.
2. The dual net of the distances at its places (`kangal-mesh/src/coarse.rs`): one
   point for each patch of the surface in a cell, one face of four for each grid
   edge that crosses it. The sum of `4 - edges` over the points of one closed
   piece is `8 (1 - g)`, with `g` holes through it.
3. The points are evened out five times: each goes to the nearest place on the
   shape from the middle between itself and the mean of its neighbours.
4. `kangal-cage/src/fit.rs`: the places `P = A X` of the smooth skin at the corners
   after two refinements are sums of the points `X`. Twelve times the nearest
   places `Y` are looked up and `(A'A / m + u L'L) X = A'Y / m + u L'L X_before`
   solved, `L` a point less the mean of its neighbours, `u` 1e-4 of the traces.
   One factor serves all rounds.
5. How far the skin lies off is measured at the corners of one refinement more,
   which the fit did not see.

The wall is looked for from up to 600 triangles inwards; the thinnest hundredths
are left out as chips. Faces larger than half of it are refused, for the net
would jump through. A net that is not one closed piece, or lies farther off than
asked, is tried with cells smaller by 1.4, four tries in all.

Held against (worked out beside the code, half as much again allowed): a ball of
20 with cells of 8, 5.7 and 4 has 126, 234 and 486 faces and lies off by 0.0121,
0.0053, 0.0034 on the whole and 0.056, 0.026, 0.016 at the worst place; a block of
60 x 40 x 20 along the grid with cells of 10 has 88 faces and eight odd points.

Not done: faces that follow the flow of the shape or its bends, cells of several
sizes, and sharp edges found in the scan; the skin rounds those off. A cage has at
most 1500 faces here.

## 9. Left out

- Odd corners stay closed by the last patch on purpose; no smooth fill takes its
  place.
- The bend at odd corners is not even; with more than four edges it grows slowly
  towards the corner. The dialog shows them.
- The start stands at the origin along the axes; the cage does not follow the
  outline it began with; no picture of a face of the model as a start.
