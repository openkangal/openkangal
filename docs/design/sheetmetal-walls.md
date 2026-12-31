# Sheet metal walls of every day

Follows [sheetmetal-core.md](sheetmetal-core.md), [sheetmetal-flanges.md](sheetmetal-flanges.md) and
[sheetmetal-steps.md](sheetmetal-steps.md). Everything here ends in walls and bend records; nothing is a new kind of solid.
T thickness, R inner radius, K place of the neutral layer, `a` the angle the sheet turns, `S = (R + T) tan(a/2)`,
`BA = a (R + K T)`.

## Walls from an open line

Wall with a sketch that is one open chain of lines and arcs (`sheet/chain.rs`). Every line is a wall, every sharp corner a
bend of the radius R, every arc a bend of its own. Along the line the drawn side is the outer face of a bend that turns
towards the material and the inner face of one that turns away from it; in the middle position it is `T/2` out. A corner that
turns by `t` takes `r tan(t/2)` from both legs, `r` being R, `R + T` or `R + T/2`. A leg that two sharp
corners use up is refused; the line may begin and end with an arc and have arcs side by side
([sheetmetal-rolled.md](sheetmetal-rolled.md)).
Lines that turn by less than 0.01 degrees are one wall.

The wall with the number `stays` is the root, which lies still in the flat view; the others are bent off it both ways. The
lengths come with the open line (`SmWallLine`) and go when a closed profile is picked. Faces are numbered by the element of
the leg, so they stay when another leg is added.

## A further Wall

- In the plane of a wall (its sketch plane lies in the thickness): the areas are united (`sheet/joined.rs`, `tab`). Old edges
  keep their `src`, new ones are named by the sketch element. A bend whose edge the area covers refuses it.
- In another plane (`stand_plate`): of all free straight edges of the sheet and all straight edges of the plate that run along
  the line where the inner faces meet, the nearest pair is joined. Both are cut or drawn on to `R tan(a/2)` from that line,
  `a = 180 deg` less the angle inside the corner. The bend is as long as both edges have in common, with the part's relief on
  the older wall.

A part has one root, so two separate plates that are joined later are drawn the other way round: the second one is joined as
soon as it is there.

## Where a Wall On Edge stands

`m` is how far the outer mould line lies beyond the edge; the support is cut back by `S - m`.

| Bend Place | m |
|---|---|
| Material inside | 0 |
| Material outside (`invert`) | T / sin a |
| Bend outside | S |
| Outermost point | 0 up to 90 degrees, above it S - (R + T) |

The clearance `q` adds `q / sin a`. The part of the edge is kept the way it is told (`SmLimitWay`): a width stays when the
edge grows.

**Up to a face.** `H(y) = ((p - o - y e) . n - q) / (w . n)` is straight along the edge, so a slanted plane gives a slanted top
edge without approximation. Of both faces of the wall the lower height counts. Planes and flat faces only.

**Angle by a face.** Parallel: `tan a = -(o . n) / (z . n)`; square: 90 degrees more. The edge has to run along the face within
1e-6.

**Leaning ends** are side lines of the wall's outline, at most 85 degrees from square.

## Hems

The forms Open (`R = gap / 2`, 180 degrees), Pressed shut and Rolled (`R = wire / 2`, 270 degrees to begin with). A pressed hem
is drawn with `R = 0.01 T`, because the model needs a radius, and never asks the DIN rule for its length: that is typed
(`flat_length`, turned into the K factor that gives it), or measured in the shop, or said to be unknown. A rolled one is refused
when `R - r cos a + L sin a < 0` for the inner or outer fibre: it would run into its sheet.

## Joggle

Two bends in line that turn by the same angle and back, `s = 2 R + T`:

    h = s (1 - cos a) + L sin a        run = s sin a + L cos a

It is a Bend From Flat with a `step`, so the blank keeps its outline. L must stay above 0; the steepest angle is
`acos(1 - h/s)`. The step starts at `T + 0.1`: free choice, to lie on a sheet as thick.

## Close Corner

Two walls on neighbouring edges of one wall, bent to the same side (`sheet/closing.rs`). The corner line `d` is where their
inner faces meet, the faces that look to the other wall. In the section across it, with the angle D between the walls:

- edge to edge: both ends `g / (2 sin(D/2))` back from the line;
- the first over the second: the second `(g - min(0, T cos D)) / sin D` back; the first past the line by the share covered of
  `(T + max(0, T cos D)) / sin D`.

The end of each wall becomes the line parallel to `d` at that distance, so walls that lean close all along. A wall drawn on past
its bend keeps the bend as it is; one cut back shortens it. The gap is more than 0: walls that touch would grow together and
close a ring. It starts at `0.1 T`: free choice.

## Not there

- A lip along a round edge: the sheet stretches or gathers, so its blank is no more than an estimate.
- A bend along a part of a wall beside a slit, and a bend line that the edges of the wall do not cross square.
- Several areas in one sketch, and a sheet of several roots.
- Up to a curved face.
- True mitres through the thickness: a laser does not cut them.
