# Connections of an assembly

Code: `crates/kangal-connect`. Used by every kind of study of a product. It
depends on the kernel only and knows no documents.

## What goes in and out

`find(&[Placed], &Options) -> Findings`. A `Placed` is a solid, its
transform, its name and its permanent body number. `Findings` holds contacts,
bolts, proposals, groups of alike proposals, and warnings; bodies are numbered
as in the input, faces as in their solids. `kangal_kernel::interrupt` stops it.

`ConnectionSet` is the stored model. Millimetres and newtons.

## Contacts

Pairs of bodies come from a tree of boxes, pairs of faces from their boxes.
A pair counts when the gap (below zero: overlap) is within the tolerance
(0.1 mm unless set) and the outward normals are opposed within 30 degrees.

| Pair | Area | Gap |
|---|---|---|
| Flat on flat | closed form | closed form |
| Pin in a hole on one axis | closed form, both faces unrolled; on the pin's radius | radius difference, plus and minus the offset of the axes |
| Any other faces, and flat or round ones that are not aligned | sampled | exact at the samples |

### Common area

A region is the signed sum of what lies below its boundary edges. The common
area of two regions is the sum over pairs of edges of what lies below both.
There is no clipping, so coincident boundaries cannot fail. Circles become 256
sides moved out until the polygon has the circle's area: rings and whole discs
are exact, and where arcs cross the error is about 1e-4 r².

### Any other faces

The triangles of the smaller face are halved, except where the distance says
nothing can be near. Points lie on the exact surface and their distance to the
other face is exact (`SolidDistance`), so only the border of the area is
approximate (a few percent). A contact that opens up at once is marked
`line_or_point`: its area depends on the tolerance and must not be read as a
bearing area.

Before an exact distance the triangles of the other face are asked whether any
of them is near and looks this way; most pieces go there.

A pin in a hole it is too large for, on one axis, is a screw in its thread.
Pairs with a face of the thread are not sampled: the flanks would take
minutes and the bolt holds the two together.

## Bolts

A bolt is a body with a pin, holes of other bodies around it (0.7 to 1.25 of
its radius plus 0.2 mm), and something that holds at both ends:

- **Head:** a flat ring or a cone of the same body, pressing on a part, that
  the pin leaves. A stud has a nut here instead.
- **Other end:** the last body on the pin when it fits without clearance, or a
  second head (rivet). A body reaching at most 3.5 shank radii from the axis is
  a nut, a larger one has a threaded hole. A hole drawn with the drill size is
  accepted and its overlap is not reported.

A thread cut into the solid leaves of its cylinder a narrow strip that winds
round it. Faces of one cylinder that reach every side of its axis count as a
pin or a hole however little of it is left (`round.rs`), so a cut thread is
read like a plain one; the turns of screw and nut in each other are no overlap.

The clamped length runs from the face under the head (the top of a countersunk
head) to the face of the nut, or of the part with the thread. When all holes
fit without clearance and there is no nut, or two bodies on the pin do not
touch, the bolt is marked as not sure and the reason says so.

`Bolt::bearing` is the outer radius of the ring that presses at each end: the
rim of a round head, and for flats (hexagon, square) the circle around the same
area. It is made from the area both have in common, so a part that ends under
the head makes it smaller. For a countersunk head it is the wide end, for a
threaded hole the radius of the hole. A study that uses a beam loads this ring
and not the whole face, which is often a flange shared by all its bolts.

## Proposals

| Found | Proposed |
|---|---|
| Bolt | Bolted; the sides are the faces under the head and under the nut, or the threaded hole |
| Flat faces | Bonded |
| Flat faces pressed together by a bolt | Sliding; Bonded when one is a washer |
| Pin in a hole | Sliding; Bonded for a press fit |
| Ball in a socket, line or point contact | Sliding |
| Other shaped faces | Bonded |

Contacts of a pair of bodies of one sort make one proposal. Contacts of the
bolt itself (`Contact::bolt`) are not proposed separately: a study that keeps
the bolt as a solid has to connect them from the bolt's bearings. Sliding
connections do not hold a part along the faces; the study checks for free
motions.

### Alike

Proposals that differ only in their place form a group: the same bolts through
the same parts, or copies of one part on one other. The group says whether the
places lie evenly on a circle or in a row.

## Overlaps

A point deeper than half the tolerance in both bodies is looked for first
(under the skin, and where edges go through the other body's faces). Only when
there is one, the kernel's boolean measures the common volume. If the boolean
refuses, the pair is reported as not checked, never as an overlap; if it finds
nothing in common, the point was wrong and nothing is reported.

Before any of that the triangles are asked whether one body runs through a hole
of the other with room all round. Over the length where both are, less half
the tolerance at each end, the farthest place of the one from the axis of the
hole is held against the nearest place of the skin of the other. A screw in a
clearance hole is settled so, whatever its thread looks like.

## Warnings

Loose part with its nearest neighbour; groups of parts that do not touch each
other; overlapping volumes; contact below 1 % of the smaller side; parts that
meet only at an edge and are not held together otherwise; bodies that are no
solid; pairs that could not be checked.

## The model

A `Connection` has a permanent id, a name, a kind (bonded, sliding, bolted
with its axis, diameter, clamped length and the bodies it stands for), two
sides as body and face sets, on/off, settings (preload, stiffness, heat
conductance, tolerance), its origin and the reason. A study reads the settings
it knows. `check` refuses what cannot be used.

`merge` takes new findings over: a connection of the same faces keeps its id
and what the user set, untouched ones are brought up to date, new ones are
added, and those no longer found are listed but stay. Face numbers are those
of the solid; the document maps them to its persistent names.

## Not built

- Slotted holes, jam nuts, a washer or split pin behind the nut.
- Friction, and contact that opens: the connections have neither; that is the work of the
  nonlinear analysis.
