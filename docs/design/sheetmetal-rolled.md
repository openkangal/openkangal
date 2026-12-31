# Rolled walls and transitions

Follows [sheetmetal-core.md](sheetmetal-core.md) and [sheetmetal-walls.md](sheetmetal-walls.md). T thickness, K place of the
neutral layer from the inner face, all lengths in mm. Kernel: `sheet/{rolled, transition, formed}.rs`; model:
`sheet_metal/{rolled_data, rolled}.rs`.

## Tubes are bends

A tube is one bend of up to a whole turn between two **bare walls**: records whose region has no width
(`SheetPart::is_bare`). They make no solid and no strip in the flat pattern, and no wall can stand on their bent edge. So
openings over bends, the flat pattern, the bend table and the checks work on a tube without a word of their own, and an open
line for Wall may begin and end with an arc, or have arcs one after the other.

```
flat length = sweep (Ri + K T) - slit
```

A whole turn without a slit is one closed solid with a seam. The slit is measured on the neutral layer; its middle lies at the
seam angle. Straight pieces before and after an arc are walls of their own (a clamp).

## A cone is a ring sector

r1, r2 the radii of the neutral layer at both ends, h between them along the axis:

```
slant = sqrt((r2 - r1)^2 + h^2)      radii of the sector: r1 slant / |r2 - r1|, r2 slant / |r2 - r1|
angle = 2 pi |r2 - r1| / slant
```

The drawn diameters are told of the outer, middle or inner face of the sheet, and always by the edge of the end. Ends square to
the sheet are what a cut sheet has after rolling. Ends flat across the axis need a cut afterwards or a bevel; the flat pattern
is then the neutral layer between the two planes.

Example, middle radii 30 and 50, h 60: radii 94.868330 and 158.113883, 113.841996 degrees, 15895.341225 mm2.

## A transition lies between parallel tangents

Two convex outlines A(t), B(t) on parallel planes. The surface that touches both and lies flat joins the points whose
**tangents are parallel**. Against a corner of one outline stands a whole piece of the other, which makes a cone with its tip in
the corner; against a straight side stands one point, which makes a flat triangle. An arc is taken in n equal chords for each
quarter, so all pieces are flat and are laid out by their true lengths.

- **Folded**: n is what the press brake does. Each edge between two pieces is a fold; its angle is that between their normals.
  The flat gets shorter there by `2 (Ri + T/2) tan(a/2) - a (Ri + K T)`. The corner points in the solid are drawn sharp.
- **Rolled**: n = 64 in the flat pattern and 16 in the drawn solid, no fold lines. The flat outline is a polyline.

In the solid a corner is one point on either side, though the pieces that meet there look different ways. It is put where
their thicknesses are right on the whole, each piece counted by its area: the wide sides are then nearly as thick as the sheet,
and the example weighs 0.4 % less than its flat. (Counted alike they were a sixth too thin at the corners, and it weighed 5 %
less.)

The outlines are the middle layer. The seam goes through the middle of the flat piece that looks towards the seam angle, which
is where it is welded easiest.

Example, square 100 to round 60, 80 between them, n = 4: 20 folds, for each corner 12.367, 21.581, 20.106, 21.581 and 12.367
degrees, 24668.970870 mm2 at the middle layer; rolled 24690.66 mm2.

## Formed parts

Cone and transition are no chain of walls and cylinders. Their sheet has one wall, the flat blank, and `SheetPart::formed` with
the solid, the numbers of its faces and the fold lines. They are the only step of their sheet: a further wall, an opening or a
stamp is refused with that reason. Later tools of solids work, and the flat pattern dialog names them as not in it.
Face numbers of a cone: 1 outer, 2 far end, 3 inner, 4 near end, 5 and 6 at the slit; of a transition: 1 inner, 2 outer, 3 and
4 the rims, 0 the seam.

## Not built

Cones with a slanted axis or slanted ends (an oblique reducer is a transition), transitions in two halves, collars at their
ends, branches and elbows, inner or outer size for the ends of a transition, a slit of even width along a cone (it narrows with
the cone), splines as ends.
