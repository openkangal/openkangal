# Design note: light on bent paths

The Light Path study needs one axis. Bent Light Path follows light over faces that stand anywhere: mirrors that lean,
prisms, ruled gratings, scanners. The rays are `kangal-optics/src/path`; how bodies become faces is
`kangal-cmd-analysis/src/forms/light/bent`.

## A face

`path::Face` has a place, axes of its own, a shape round about its own z, a rim (its triangles seen along z), what it
does, and the media on both sides. A ray is met in the axes of the face, first in the plane through the top, or the
wrong sheet of a conic is found.

Lines: with `w = n1 d + (m λ g, 0, 0)` in the axes of the face, only the part of `w` in the face counts, and the way
of the light grows by `m λ g x`. That is a path that gets longer along the face, which `surface::unevenly` already
knew. It holds on bent faces too: the lines are cuts of planes equally far apart.

## From bodies to a path

The base ray starts in the middle of the face Light In names and leans as the study says. The triangles tell which
face comes next, the exact face where (`found.rs`). Inside a body only the way out of it counts, outside only a way
in: a triangle of the face just left lies a hair beside the exact place. Beyond the critical angle light stays in the
glass. After 100 faces it stops.

All other rays go over this list in this order. Some rays are also sent free; the part of them that meets other faces
is told as stray.

Shapes: flat, a piece of a ball, or anything turned about an axis that is known from the body; the top of the shape is
found from `r² = a + b h + c h²`, so a piece beside the axis of a hollow mirror works. Others are refused by name.

The x of a face points to the right as one looks at it from outside with up in the part upwards; the order of ruled
lines counts along it.

## Close to the base ray

There are no radii to reckon with. Eight rays, 0.001 mm and 0.001 of slope to both sides, give the four 2 x 2 parts
of `(place', slope') = M (place, slope)`. Light comes together where `det(A + t C) = 0` for even light, or with
`A s + B`, `C s + D` for a point `s` before: two places, whose distance is the astigmatism. Focal lengths are one over
the singular values of `C`. The turn of the picture is that of the turning nearest to the map; a negative determinant
says that left and right are swapped. Both are told in words.

## The rest

* **Swing** (`swing.rs`): each face as a matrix on the field in space, with the `r` and `t` of its layers and their
  phases. A mirror known by its share alone is taken as a perfect one. Coatings given by shares do not say it.
* **Ghosts** (`ghosts.rs`): for each two faces light goes through, back at the later, back at the earlier, on. Share
  against the straight light by the base ray; brightness by the areas of a thin beam.
* **Turning mirror**: the path with the face turned, for each angle; the spot against `law x angle of the beam`.

## Known answers

A prism of 60° at its least turn (38.646695° for 1.5168) and beside it, orders of a grating in and out of the plane,
two mirrors of 5000 mm focal length, a ball mirror at 30° (216.506 and 288.675), a hollow grating on H. Rowland's
circle, A. Fresnel's rhomb, a plate and a lens with their ghosts.

## Not there

Waves, contrast and errors of making on a bent path; a beam aimed at the stop; the share of light in an order (Grating
Orders tells it from the outline); a path typed as a table; holograms; cylinders as lenses.
