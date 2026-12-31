# Nest on Sheets

Flat patterns laid on stock sheets: `kangal_make::nest`, the command `make_nest` in the group SHEETS of the tab
MANUFACTURING.

## Method

- **Outlines.** Each flat pattern becomes a polygon; curved edges are chords within 0.3 % of the part's size (at least
  0.02 mm). That distance is added to the gap on both sides, so a true outline never comes nearer than asked. Straight outlines
  are exact and lose nothing, whatever holes they have: a hole counts only when parts may lie in openings, and a round one
  not even then, since its chords lie inside it.
- **Convex pieces.** The polygon is cut into triangles and these joined across shared edges while the result stays convex
  (Hertel and Mehlhorn). Openings count as material unless parts may lie in them. Points along a straight side, as a
  flattened ply has them, are taken out: rounding bends the side there, and the sums below would come out of order.
- **Where a part may not be.** For two convex pieces the origin of the moved one may not lie inside the sum of the first, the
  second turned about and a polygon of twelve sides around a circle of the gap. Its sides lie level and upright, so rectangles
  keep the gap exactly. No union is formed: a place is free when it is inside none of the sums.
- **Lowest place first** (Burke, Hellier, Kendall and Whitwell, 2006). The best place is a corner of one of the sums, or a
  crossing of two of their edges or of one with the frame. The places are gone through from the start of the sheet on; the first
  free one is taken. Of the turns allowed, the one that ends nearest to the start wins. A part like one laid before on the sheet
  is not looked for before that one's place: laying more never frees anything.
- **Turned alike.** Part by part this can waste the end of a sheet. When it needs more than one, all parts are also laid in one
  direction (and half a turn from it), and that is taken when it needs fewer sheets.
- **Order.** The longest parts first; then two are exchanged as often as said and the new order kept when it needs no more.
  The choice of the two comes from a fixed row of numbers and the tries are counted, not timed: the same parts always get the
  same layout.

## What is said

- The share used of whole sheets, and that with the last sheet cut off behind its last part.
- The least distances, measured afterwards on the outlines by a function of its own (`nest::least`).
- The price of a sheet metal part takes the box of its flat pattern over a share (`SheetNest`). The button gives it the share
  of the boxes in this layout, at most 100 %.

## In the file

One DXF for each sheet at 1:1. The outlines are on the layer that is cut, bend lines on those of the flat pattern, the edge of
the stock on `PHANTOM`.

## Not built

Leads, bridges, common cuts and the order of cutting; rests of sheets with a shape; parts of a whole product; counts kept with
the part. Public sets of shapes were not used for a comparison: none was found with a licence that lets them into the
repository.
