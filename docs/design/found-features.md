# Features found in a solid without a history

**Find Features** (`found_features`) looks at a solid read from a file, or any other body,
and makes its holes, pockets, bosses, rounds and chamfers ordinary features again, on a
plain solid. The body looked at is kept and hidden. Nothing new is in the file format.

The result is **a** way the solid can be drawn. Many histories give one solid; no text of the
program says that this is the one it had.

| Place | What it does |
|---|---|
| `kangal_kernel::detail::find_features` | the details of any size ([small-detail.md](small-detail.md)); there is one finder |
| `kangal_kernel::detail::{read_bore, read_prism, read_cut}` | sizes from faces, or why there are none |
| `kangal_kernel::detail::is_same` | the comparison of two solids |
| `kangal_model::found` | takes out, makes again, compares; builds the new body |
| `kangal_cmd_part::commands::found_features` | the dialog |

## The proof

A find S is taken out of the solid V: its faces go and their neighbours close the gap. On
what is left the feature is made with the sizes that were read, by the update a part runs, in
a small document of its own. Only when that gives V again is the find proved. So nothing the
list offers can change the solid, whatever the reading of the sizes got wrong.

Two solids are the same when

- the volumes differ by at most 1e-7 of the volume and 0.001 mm on the faces made anew;
- every surface has a partner of the same kind: at nine points or more of its border no more
  than 0.001 mm away, with the material on the same side, the same area and the same middle.

Faces on one surface are compared together, since files and booleans cut faces where they
like. Volume alone does not tell: a hole beside its place takes the same volume.

Sizes are tried rounded first (0.0001 mm, 0.001°), then as read: a file says 10.0000003 where
10 was meant. The whole body is compared once more when it is made; if it is not the same
the part goes back to how it was.

## Holes

The pieces of the wall are put in order along the axis, from an open end inwards. The last
round wall is the hole itself.

| Before it | Kind |
|---|---|
| nothing | Simple |
| a wider wall and a floor | Counterbored |
| a cone | Countersunk |
| a wider wall and a cone | Counterdrilled |
| no wall at all, one cone | Tapered |

Behind it: nothing, a floor, or a cone to the axis (a drill tip). Anything else stays faces.
A hole open at both ends starts at the end with the head. Depths count from where the axis
meets the face carried on over the hole; on a curved face the sketch lies on the tangent plane
there. Two halves of a bore are one.

A thread is never guessed. A bore as wide as a tap drill stays a plain hole.

## Pads and pockets

An outline of lines and arcs on a flat face, walls square to it, one flat floor or top, or an
opening to a second flat face. Its corners belong to the outline. A pocket or boss that is not
this is **looked into** in the next round: the rounds at its foot and the holes in it are then
finds of their own, and once they are gone it is tried again.

## Order

Holes, then pockets and bosses from the smallest, then rounds and chamfers. When something
went, what stayed is tried again, until a round changes nothing. The tree is this order turned
round: the solid, and on it what was taken out last.

Holes alike on one face are one Hole at several points; rounds of one radius on one side of
the material, and chamfers of one width, are one feature. If they fail together they are tried
one by one. The edge a round or a chamfer stands on is one that the solid without it has and
the solid with it does not; an edge that only grew longer is none.

When only some rows are marked the search runs again for these alone, since a boss cannot go
while a round on it stays.

## Left out

- Patterns as features. Holes alike on a face are one feature at points already.
- The plain solid as a pad or a shaft: it stays a solid.
- Leaning holes, holes with heads at both ends, grooves about an axis, walls that lean,
  outlines with free-form curves or on curved faces, pockets open to the side.
- Free-form faces that are in truth cylinders or cones: they are not recognised as such.
- Healing by filling in the tool where the neighbours do not close the gap.
- Dimensions of the sketches; names on the new body for picks made on the old one.
