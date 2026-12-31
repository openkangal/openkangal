# Form finding, `kangal-form`

Shapes that follow from forces, as a net of triangles between boundary curves
given as points. Nets keep rows and columns, so a surface can be fitted.

- `Net::between` two curves (open or closed), `inside` four, `within` a closed
  one.
- `film`: tension the same in all directions (a soap film) or along and across a
  direction (woven), pressure on one side, cables along free edges.
- `hang`: a net under its own weight with a given rise. Turned over it is a
  shell in pure compression.
- `Found`: the net, its area, the principal forces in every triangle.

- `hand`: the chain of a span and a rise, the radius of a film under pressure,
  the widest gap between two rings, for "Compare with Hand Calculation".

## Method

`film` takes the present shape as the unstrained one, puts the points in balance
under the wanted tension by one linear system and repeats (Bletzinger and Ramm
1999; for even tension Pinkall and Polthier 1993). Points move only across the
surface (on a cable or free edge: across the edge); along it, springs keep the
spacing of the first net. Without this the points slide along the surface for
ever: a woven tube's net is spoilt after 100 rounds; with the springs it settles
in 10.

`hang` uses force densities (Schek 1974) of an even sheet in the flat net, with
the weight of the area each point carries in the hanging shape. A free edge keeps
its outline in plan and needs an edge member for the pull across it.

Refused with a reason: rings too far apart for a film (it collapses), a
pressure larger than the tension can hold, curves that do not meet.

Verified by: catenoid (neck and area), part of a ball under pressure, balance at
the neck of a woven membrane, catenary with its force, arcs of edge cables.

## The command: Form Finding

`gsd_form_finding` beside Fill in SURFACES makes a feature (`FormFinding`,
`crates/kangal-model/src/form_finding/`) whose result is a sheet; the preview is the
sheet itself. One type with a kind, because all kinds take the same curves.

| Kind | Takes | Values |
|---|---|---|
| Even tension | - | tension, pressure |
| Tension along and across | direction | two tensions, pressure |
| Hanging weight, Standing shell | what is up (else Z) | rise |

Curves: one closed boundary; or two curves opposite each other, both closed or
both open. Free edges are the two sides between open curves, and all four when a
boundary is held at its corners only. A tight net needs a cable there, so its
force is asked for exactly then; without one the edge draws in for ever.

From curves to net (`gsd_surface::paced`): two opposite curves get as many places
each, evenly by length between corners, corner on corner. If one has none, the
other's corners go to the same share of its length; if both have but not as many,
it is refused, since any pairing would be a guess. Closed curves are turned so
that they start near each other and run the same way. A closed boundary is cut
into four sides at its sharpest corners, as Fill does. Even steps only, so that no
triangle lies flat in a corner of the net that is no corner of the curve.

From net to sheet (`gsd_surface::netted`): cubics through the columns, a cubic
through these across, closed when the rows are closed and smooth; a patch edge
at every corner. The curve is not the cubic between two places, so what is
missing on a held side is added, fading to the other side. The fit is that of the
lofts and stops within 0.001 mm or is refused with the distance. A sheet that turns
over itself is refused.

Limits: a boundary without corners gets four places where two sides of the one
face run on in line, so its normal is not reliable exactly there; Fill has five
faces for this, a film would need a net of the same five parts. Tangency to
neighbours is no condition: a film cannot have one. A crease at a corner of a
curve runs through the whole sheet, though it all but fades. Forces in the found
shape are not shown; Stress analysis of the thickened sheet gives them.

Tests: catenoid between the rims of a tube, ball over a ring, chain, arcs of a
sail held at its corners, all through the dialog
(`session_form_finding_tests.rs`); the sheet alone in `tests_netted.rs`.
