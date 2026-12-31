# A solid read as a sheet

Follows [sheetmetal-core.md](sheetmetal-core.md). Sheet from Solid takes the solid that the body has before the feature, own or
read from a file, and makes walls and bends of it. Later sheet tools go on with them. Kernel: `sheet/from_solid.rs`; model:
`sheet_metal/from_solid.rs`.

## Thickness

Every two flat faces that look away from each other with material between them vote for their distance with the smaller of
their areas. Distances that agree to 1e-4 are one. The largest group wins; when a second one has more than 90 % of its votes the
solid is refused as having two. The thickness has to be that of the part's parameters, to a thousandth; else the measured one is
said. A shelled block 60 x 60 x 30 with walls of 2 gives 2.

## Walls and bends

One skin is walked from the base face, over its straight edges:

- to a round face that touches both walls: a **bend** with that radius, taken as it is;
- to a wall over a sharp edge: a **link** that is bent or cut open.

A sheet cannot be laid flat when its walls close to a ring. So of the sharp links the longest are bent first, as long as they
join parts that do not hang together yet; the others are cut open. Picked edges are always cut open. Equal lengths go by the
number of the edge, so the same solid gives the same sheet. A ring of round bends has no edge to open and is refused.

## What a sharp edge becomes

R radius, a the angle the sheet turns, g the gap between the inner corners. Each wall is cut back from the line where the
**inner** faces meet by

| | edge points outwards | edge points inwards |
|---|---|---|
| bent | `(R + T) tan(a/2)` from the outer face | `R tan(a/2)` |
| cut open | `T tan(a/2) + g / (2 cos(a/2))` | `g / (2 cos(a/2))` |

Outer sizes stay. The box above, base 60, R 4, K by the DIN rule: walls 24 high, the flat cross is 111.082881 across.

## What proves it

The other skin. Every wall has one face opposite, every bend a round face about the same axis, T away, and every other face is a
rim that stands square on a wall and touches both skins. A face that is none of these is named, and nothing is made: a pocket
that goes half way through, a rounded edge, a bevel, a boss. With round bends only, the volume is compared as well, which finds
notches that go through a bend.

## Names

A face of the sheet that lies on a face of the solid keeps the name that one had, with the same normal and no farther off than the
thickness may differ (`Names::kept`); later sheet features keep it too. So features that refer to the solid go on finding their
faces, and edges between two such faces. A face that the bends part has pieces, numbered as everywhere. New are the bends at sharp
edges and the sides of opened ones; the edges that were there are gone.

## Not built

Bevels and rounded rims taken as such, holes kept as features (they are openings of their wall), notches in bends, spline
outlines, a slit drawn across a wall, one wall over the other at an opened corner (Close Corner does it afterwards), the thickness
laid on the other side.
