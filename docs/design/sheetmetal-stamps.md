# Stamps and marks in sheet

Follows [sheetmetal-core.md](sheetmetal-core.md) and [sheetmetal-steps.md](sheetmetal-steps.md). A stamp is a record on its
wall (`Wall::stamps`), and so is a mark (`Wall::marks`). Neither changes the outline of the flat pattern; folded and flat come
from the same record. Kernel: `sheet/{pressed, stamp, part_way, marks}.rs`; model: `sheet_metal/{stamp_data, stamps}.rs`.

## One section

T thickness, `Rd` inner radius at the foot, `Rp` inner radius at the top, `h` height, `a` angle of the side, `s = Rd + Rp + T`:

```
L   = (h - s (1 - cos a)) / sin a       below 0 the angle is lowered to acos(1 - h/s)
run = s sin a + L cos a                 from the edge of the flat wall to the edge of the raised floor
middle line of one side = s a + L
```

| Form | What the section does |
|---|---|
| Dimple | turned about its axis |
| Embossed field | goes round an outline of lines and arcs |
| Bead | goes round a line of the given width, round at its ends |
| Louvre | on three sides; the fourth is cut |
| Bridge | on two sides; the others are cut |
| Bent tab | none: three sides are cut and the tab is bent, its flat length by the bend's K factor |
| Drawn collar | a quarter round and a straight wall drawn out of a hole |
| Pressed part way | none: see below |

All faces are planes, cylinders, cones and tori, so nothing is fitted. A round of the outline has to be larger than
`run + Rp + T`; without a corner radius a louvre and a rectangle take 0.1 T more than that. Sizes are told by the **outer**
outline, where the flat wall begins: distances to edges, bends and neighbours count from there.

The solid has the thickness T everywhere. Real metal keeps its volume and gets thinner: 1.68 instead of 2 mm on average in the
dimple of the example below. So the mass of the flat pattern is the right one.

**Collar.** D is the middle diameter of its wall, H the height from the far face, R the inner radius at the root:
`d = D - 2 (H - R (2 - pi/2) - T (3/2 - pi/4))` is the hole that is cut. `d <= 0` is refused.

**Stretch** is `(2 (s a + L) + floor) / width - 1` across a bead and `D/d - 1` for a collar.

**Pressed part way.** The area of a round, or of a line with round ends, moves on by `h < T`: it stands out on one face and is
sunk into the other, joined all round over `T - h`. Raised and sunk volume are equal, area times `h`, and the volume of the sheet
stays. `h >= T` is refused, it would be a cutout. In the flat pattern it is a sign like the others, nothing is cut. How far a
sheet can be pressed before it tears depends on material and clearance and is not judged. Round of 10, 1 deep: 78.540 mm³ on
each side.

## Places and names

Every standard point of the sketch is a place. A bead and a part-way press may follow an open line instead, and a field a closed area. The wall is
the one that lies in the sketch plane or beside it. A stamp that runs over an edge, a bend, an opening, or another stamp is
refused.

A stamp is named by the sketch element of its place, face `n` of it by `10000 e + n`, so names stay when a point is added.
Patterns copy the record; a copy that has no room is left out and named, as with cutouts. Mirror turns records over.

## The punches of the shop

Shop Values has a table of punches (`Tables::punches`): name, form and sizes. Stamp offers those of its form and copies the
sizes with the name. A size changed by hand takes the name away. The part opens without that shop.

## Marks

Lines of the sketch get a width and a depth; closed areas are taken out as they are drawn (letters made of curves go this way).
Depth 0 leaves the solid alone. A groove joins no faces: the sides of a wall and its bends stay apart. A typed text is only in the flat pattern, where the machine writes it with its own letters. The
remaining sheet has to be thicker than 0, and a mark may not run into a stamp.

## The flat pattern

Cuts of a louvre, a bridge and a tab are lines to cut, the hole of a collar is an opening. The outline of a stamp, a cross at
its middle and `UP 5` or `DOWN 5` are signs, marks are lines: both have the line type `LineType::Mark` and in the DXF the layer
`MARK`. Seen from the other side UP becomes DOWN.

## The check

`SheetStampRoom` (distance from a stamp to the edge, to an opening or bend, or to the next stamp, over the thickness) and
`SheetStretch` (percent) are values of the shop. Both are 0 to begin with, which means not checked: no source with a usual value
was found, and how far a sheet can be stretched depends on its material.

## Known answers

T 2, Rd = Rp = 2, h 5, a 60 degrees: L 2.309401, run 6.350853. Dimple 40 across: 2987.229981 mm³. Bead with a floor of 10:
22.701706 wide, stretch 0.197495, 3262.220732 mm³ for each 60 mm. Collar D 12, H 6, R 1: hole 3.716815, 487.567739 mm³ in the
circle of 16. A groove 0.5 deep, 1 wide and 100 long takes 50 mm³ and nothing of the flat area.

## Not built

A punch of any shape given by a body, a dent across a bend, a bead round on top or closed to a ring, beads with open ends, closed
cups, a bend groove (its K factor is not known), and text cut into the solid. Patterns do not copy marks.
