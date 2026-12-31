# Sheet metal cutouts, flanges, hems and bends from flat

Follows [sheetmetal-core.md](sheetmetal-core.md) and
[sheetmetal-corners.md](sheetmetal-corners.md). Behaviour source: the usual sheet metal practice. The lengths are checked against the formulas; there is no measured reference.

All of them stay records of the sheet (walls and bends), so the folded solid
and the flat pattern come from the same data.

## Cutout

A profile sketch cuts the wall it faces, normal to it: the parallel wall
whose face the sketch lies on, else the nearest one it overlaps. The cut is
kept on the wall (`Wall::cuts`, wall plane coordinates) and subtracted from
the wall's plate folded and flat, so it may also notch the outline. Refused:
a sketch not parallel to a wall, a profile that misses the wall, a cut that
reaches a bent edge (unless it goes over the bends, below), a cut that splits
the part. A later bend may not stand on an edge a
cut reaches, nor cut its support back through a cut.

### Openings across a bend

**Over bends** (`SmCutout::over_bends`) lays the profile out in the flat sheet,
from the wall it is drawn on, and cuts whatever it meets there. The flat pattern
then shows it as drawn; folded, every wall and bend has its share.

- **Records.** Each wall it meets keeps the whole profile in its own plane
  coordinates (`Wall::cuts`), and each bend the tag of the cut
  (`BendRecord::cuts`), which it reads from its support. So a wall that later
  moves in the flat takes its share along. The flat pattern counts a profile
  kept by two walls once.
- **Folded solid** (`sheet/cut_over.rs`, `sheet/wound.rs`). What is left of each
  wall and strip is worked out in the plane. Walls are thickened, strips wound
  round the axis: a flat point `u` from the tangent line lies at the turn
  `u / (R + K T)` on one radius through the thickness. An edge across the bend
  becomes an arc, one along it a line; any other one is a spline within 1e-7 mm
  on the inner and outer cylinder, with the side ruled along the radii between
  them. Both splines go through the same places, so the ruled face holds both.
- **Joining.** The pieces share their end faces exactly and are joined there,
  corner by corner. A boolean would have to find the edge along which a wall's
  side runs smoothly into a spline side. Bends without an opening are still
  united as before.
- **Volume.** An area `A` of the strip takes `A T (R + T/2) / (R + K T)`; the
  tests hold the folded solid to it and the flat one to `A T`.
- **The shop's check** does not hold the distance of holes from bends against an
  opening that goes over that bend on purpose.

Refused: a sheet that overlaps itself when flat, an opening that parts the
sheet. Cut edges may be splines, here and in a plain cutout.

## Flange, Hem, Tear Drop

A Wall On Edge whose support keeps its length (`WallOnEdgeSpec::keep_support`):
the bend starts at the edge. No corner relief: the strips of neighbouring
edges do not meet.

- **Flange:** angle between the walls (as Wall On Edge); length Straight
  (default), from the Outer or from the Inner Mould Line.
- **Hem:** turn 180 degrees, length is the straight part.
- **Tear Drop:** turn past 180 degrees until the end of the straight part is
  `min(0.1, R/2)` mm above the sheet (a line contact would not be one solid):
  `R (1 - cos θ) + L sin θ = gap`, θ between π and π + 2 atan(R/L). L > R.

Flat: the wall's edge, `θ (R + K T)`, then the straight part.

Only a Flange stores an angle and has the parameter `Angle`; the turn of a hem
and a tear drop follows from the shape.

## Bend From Flat

Each sketch line on a wall is by default the **middle** of a bend (the default line type; it can also be the start or the end of the bend): the wall is split at the two tangent lines `BA/2` either side, the part
past the line turns with everything bent off it, and the flat pattern keeps the
blank's outline exactly. The larger side stays (a wall on a bend keeps the side
on its bend; `flip_fixed` picks the other). Refused: a corner of the wall in
the bend, edges crossing the bend not square to the line, a curved edge, a
hole or cutout in the bend, a line through an edge that carries a bend, the
bent side running into another wall.

## Ribbon

WALLS: Sheet Metal Parameters, Wall, Wall On Edge and Flange large, Hem and Tear
Drop small beside them. CUTS AND BENDS: Cutout, Bend From Flat, Fold/Unfold, Flat Pattern as DXF. Every
command has a button at 1280 points. Sheet Corners and Wall Outline stand beside Cutout.

## Not built

Flanges on curved edges, user flanges. Copies, corners, outlines, mirrored halves and
cutouts drawn in the flat: [steps](sheetmetal-steps.md).
