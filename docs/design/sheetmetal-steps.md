# Sheet metal: steps on a finished sheet

Cutouts could be made one by one, and any other tool ended the sheet. These steps keep it a sheet: they change the records
(`SheetPart`), so the folded solid, the flat pattern, the DXF, the check and the price all have them. `sheet_metal::sheet_at`
replays them in the order of the tree. Flat coordinates are never stored as such.

`sheet_metal::is_step` says what is a step: the sheet metal features, a pattern or mirror whose objects are all Cutouts, and a
Mirror with `sheet` set.

## Copies

RectPattern, CircPattern, UserPattern and Mirror with Cutouts as objects (`sheet_metal/copies.rs`, kernel `copies.rs`). There is
no kind and no field for it: before, such an object was refused. The copies are placed about the middle of the first cutout, and
each takes the outline of the original.

- A motion that keeps the plane of the wall is read in the flat sheet: the copy belongs to the wall its middle lies in.
- Any other motion has to bring it onto a parallel wall at the same height in the sheet.
- A copy that reaches a bend is left out, unless the cutout goes over bends: then the copy does too. The feature carries a
  warning with the numbers of the copies left out. "Reaches" is the rule of Cutout itself, without a margin.
- Cutouts and other features in one list are refused, and so is a pattern of such a pattern.

A copy's faces are the original's names as copies of the pattern (`FaceName::copied`).

## Corners

`SmCorners`, kernel `corners.rs`. A free corner lies between two straight edges of a wall's outline, of a hole or of a cutout,
turns by more than 1 degree, and ends at no bend and no relief. Between the edges is the angle `b`. A round of radius `r` takes
`r / tan(b/2)` of each edge and the area `r² (1/tan(b/2) - (π - b)/2)`; a cut `a, c` takes `a c sin(b) / 2`. Two corners share
the edge between them. Too large is refused, or with `fit` both become 0.999 of what the edge allows.

`all` stores the rule, not a list, with the exceptions by name. An opening over bends is one outline kept by several walls: its
corners change in all of them, and only when they are free in all.

The new edges have the `src` `CORNER_SRC + k`; `k` is a place in `Names::edges`. An edge of a cutout goes on in the names of that
cutout. The element number of a corner's face comes from its wall or cutout and the edge before it, so it stays when other
corners come or go.

## Outline of a wall

`SmOutline`, kernel `outline.rs`: one closed line replaces the outer outline of the wall it faces. Under every bend of the wall
the new outline has to have one straight edge that holds the bend. Holes and cuts in it stay.

## Mirror

`Mirror::sheet`, kernel `mirror.rs`. The image of a wall with the plane `o, x, y` has the plane `Mo, Mx, -My`; `(u, v)` becomes
`(u, -v)`, outlines run the other way round, and radius, K, angle and side of a bend stay. Walls the plane meets square are joined
with their image, and a bend that runs up to the plane becomes one of both halves. Refused, each with its reason: a wall or bend at
a slant, walls on both sides, a first wall that does not reach the plane, a ring, and an opening the image would close.

Without `sheet` (every file so far) the image is one of the solid, as before.

## Drawn in the flat

`SmCutout::flat`. The sketch lies on the plane of the first wall, which is the plane of the flat pattern. When the cutout is made
its place is turned into a home: a wall and the map to its coordinates, or a bend and how far across it (0 to 1) the middle of
the first area lies. When thickness, radius or K change, the opening keeps its distance from the wall's edge at the bend, or its
share of the bend. Picking the sketch again makes a new home.

## Read back

Kernel `read_back.rs`. After the last sheet feature, faces of other tools become records for the flat pattern if they prove it:
square to one wall and through all of its thickness. A closed ring of planes and cylinders inside the wall is an opening. One
cylinder tangent to two edges, or one plane between them, is a round or cut corner. All else stays out and is named.

## Not built

Corners beside an arc; sheet features after a feature of another tool; patterns of flanges; filling an area with a hole
pattern; a light picture for thousands of holes; pockets with splines read back.
