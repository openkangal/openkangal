# Skins for ducts, and free edits

Sheets between two outlines that can be laid flat, joints of several ducts, a
dome laid flat with the least stretch, an area raised out of a face, a shape
carried along by curves, a finer cage, a surface out of a table, and a place
found by walking over a surface.

## 1. A sheet that can be laid flat between two curves

`kangal-kernel/src/unroll`. A sheet of straight lines from `a(s)` to `b(t)` can
be laid flat when along every line the tangent plane is one:
`g(s, t) = det(a'(s), b'(t), b(t) - a(s)) = 0`. Lines at equal shares of the two
curves do not fulfil this, so the pairing is searched.

- On each of 200 lines `s + t = w` the roots of `g` are found; the way
  through them that turns least from one to the next, never backwards on either
  curve, is the pairing. Of two closed curves the start of the second is tried
  at several places.
- A corner is a stretch on which the place stands and the tangent turns: it
  gives a cone. Two straight pieces that lie in one plane give a flat part.
- Where no way goes through without lines that cross, it is refused.
- *Of flat pieces* cuts the parts that bend into triangles and flat strips and
  tells every fold. It also goes where the smooth sheet does not.

A multi-sections surface with exactly two sections has it as an option; the
coupling, guides, spine and end conditions say nothing then and are not shown.
The free ends of a sheet between open curves are the lines the search ends on.

## 2. A joint of ducts

`gsd_surface/joint.rs`. The middle is the mean of the rims' centres, the plane
the one their axes lie nearest to. Every rim is parted at its top, its bottom
and its two sides. A blend goes from each half rim to its neighbour's, leaving
both ducts in their tangent planes (or with their bend); what is left open
above and below, with as many sides as ducts, is a fill tangent to the blends.
Rims in one line have no middle plane; two ducts are Blend's work.

It is an option of Fill: the boundary holds the rims, the supports the ducts.
The greatest angle left between the joint and the ducts is told.

## 3. Laid flat with the least stretch

`develop/stretch.rs`. The face is taken as triangles. They are first spread out
without folding, then in turns each triangle gets the turn that fits it best and
all corners are solved together, until the lengths change as little as can be:
the sum of `(s1 - 1)² + (s2 - 1)²` times the area, with `s1` and `s2` the
stretches of a triangle. Along a curve asked for, lengths stay.

- One face with one border; one that closes on itself or folds over is refused
  and said to be cut first.
- The change of length at every place is shown in colours; the least, the most,
  the mean and the change of area are rows. Above 5 % a note says that a stiff
  sheet wrinkles or tears.
- For a cap of a ball of half angle `x0` the rim becomes longer by about
  `x0²/8` and the middle shorter by `x0²/16`.

It is an option of Develop, for both ways. Without a curve the outline of the
face is unrolled. Without a plane, a point and a direction the flat piece lies
at the middle of the face, along its first direction.

## 4. A raised area

`deform/raised.rs`. Inside a closed smooth outline on one face the skin goes
along its normal by `h f(q)`, `f(q) = q³(10 - 15q + 6q²)`, `q` the distance from
the outline over the width of the soft edge. Slope and bend run in without a
jump at both ends; the steepest slope is `1.875 h/w`. The face gets the outline
as an edge, two faces for the soft edge and one for the middle, which on a
plane, a cylinder or a ball stays of its kind. A width the area has no room for
is refused with the greatest one that fits.

## 5. Carried along by curves

`deform/carry.rs`. Each start curve goes onto its target, equal shares of the
length onto each other; space goes along by
`x + sum W |x - p|³ + V(1, x)`, the smoothest move through all places. Curves
that are only shifted and turned carry the shape stiffly. Places are added
until the curves are met within 0.0001 mm. *Only near the curves* multiplies the
move by `f(1 - d/reach)`.

A pair of curves is matched end to end the way that is shorter; a closed one is
begun where it is nearest. Where two start curves meet and their targets do not,
it is refused.

## 6. A finer cage

2 to 9 points along each side; changing the number clears the moves, which
belong to numbers. Up to four points give the same map as before. With more, a
moved point acts on all of the element, or only near it (cubic B-splines at
equal steps). The box may lie along a plane; moves are then given along that
plane's axes and normal.

Borders that stay multiply the change by a share of the distance `q` to them:
`q(2 - q)` keeps the place, `q²(3 - 2q)` the slope too, `f(q)` of §4 the bend
too.

## 7. A surface over rows of a table

`gsd_surface/through_rows.rs`, `table_curve/sheet.rs`. Rows are parted by an
empty line or by a number of points each. Rows of equal number make one grid,
through every point or within a tolerance by as few spans as do; rows of
different number a curve each and a skin through them, which can neither be
smoothed nor closed across. A first point or row told again at the end is left
out when that way is closed.

## 8. A place by walking over a surface

A reference point on a surface takes a second length. It is then found by going
straight over the skin along the direction, and from there square to it, to the
left seen from the side the surface looks to: at each step half ahead, back to
the surface, the direction turned into the tangent plane. On a bent skin the
order counts: first along, then across.

## 9. A bulge

`deform/bulge.rs`. A skin of one face goes out by `h w` along one direction,
`w = 64 s³(1-s)³ · 64 t³(1-t)³` over the shares `s`, `t` of the way across its
parameters: 1 in the middle, and 0 with two slopes at the border, which so keeps
place, tangent and bend. `w` is a polynomial of degree 6 each way, so on a
surface without weights the sum is exact: a degree below 6 is raised to 6 and
`h` times the polar form of `w` is added to the control points; the first and
last three rows stay as they are. A surface with weights is followed by a cubic
one, and the dialog tells how far off it is.

The border that stays is that of the surface, not of a trimmed face on it; the
dialog says so. A plane has no border of its own: the rectangle round the face
is taken, along its longest straight edge. A surface that goes round is refused.
A square of side `a` stands over the volume `h (64a/140)²`.
