# Curve Smooth

Curve Smooth takes discontinuities out of a curve within a deviation.
Imported outlines, projections and intersections come in several pieces, and a
corner or a jump of curvature in a guide shows in every surface made from it.

- **What is found:** a turn of more than 1e-4 rad where two pieces meet, or
  where a B-spline has a knot that allows one; unless Corners only is on, also a
  curvature that jumps by more than a thousandth of the greater one.
- **What is made:** the curve is cut before and after the place and a curve of
  degree 5 goes between, with the point, the tangent and the curvature of both
  cuts. It is the longest one within the deviation (found by halving, then by
  bisection), and never reaches past the middle of the way to the next place.
- **What stays:** everything else, exactly: lines stay lines. That is why the
  result is a wire of several edges and not one approximated curve. *Make one
  light curve of it* makes one where one is wanted (surface-options.md §24).
- **Deviation** is measured from points of the new curve to the old one, and
  from the corner to the new curve.
- **Refused by name:** a deviation of zero, pieces that do not follow each
  other, a curve with nothing to take out.

## Evening out the whole curve

A curve through measured or traced points has no corner, yet its bend shivers.
*What to do* = *Even out the whole curve* (`gsd_wire::smooth_even`):

1. Corners and jumps go as above, with half of the deviation at the most.
2. The run becomes one cubic B-spline: as it is where it is one with simple
   knots and a steady speed, else fitted by its length within a tenth of what is
   left.
3. `bspline::even_out` moves control points, none farther than the rest of the
   deviation. The rate of the bend jumps at the knots of a cubic; taking a knot
   out and putting it back moves one control point so that its jump goes
   (Farin, Rein, Sapidis, Worsey 1987). Here a point goes where the squares of
   all jumps it has a hand in come to the least, always the one that gains the
   most: their sum falls with every step, which taking knots out one by one does
   not promise. A curve lies in the hull of its control points, so the
   deviation holds without measuring.
   The jumps of a ring fall too when it only gets smaller; a ring is therefore
   set back to its size, as far as the deviation lets it.

- **Ends** of an open curve keep the point, the point and the direction, or the
  curvature too: the first one, two or three control points stay. A closed curve
  whose ends run on into each other is a periodic one and has none.
- **The result** is one edge. It uses the deviation up where that makes the bend
  more even; there is no weighing of closeness against evenness beside it.
- **Refused by name:** a run that cannot be made one curve this close (a corner
  the deviation is too small for), and one that is even already.

## What the dialog shows

The places changed and the largest departure for both ways, a point at each
place, and the combs before and after to one scale. Switching the combs off is
not stored. When evening out, the departure is the sum of what the three steps
may take: the curve is off by no more.
