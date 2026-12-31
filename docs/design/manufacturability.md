# Manufacturability: can it be made, and at what price

The third layer beside design and analysis. A body is measured against a chosen way of
making it. Every finding has its place (faces or edges), the reason, the measured value, the limit it was
held against and, where a command can settle it, the change, made by a click.

## Crates

| Crate | Holds | Stands on |
|---|---|---|
| `kangal-make` | measures, findings, the values of a shop, the estimate; no document, no window | `kangal-kernel`, `kangal-voxel`, `kangal-standard` |
| `kangal-cmd-make` | the windows, texts, help; findings by name; the change as a feature | `kangal-core`, `kangal-make` |

## The part as it is measured

`Part` spreads about 2500 spots over the faces, at least eight on each, with the exact normal of the surface. A ray from a
spot meets the triangles of the picture, so a distance to a curved face is as exact as the picture; radii, angles, axes and
edges are read from the surfaces and are exact. What is smaller than the spacing of the spots can slip through.

An edge is folded outwards, inwards or smooth by the normals of its two faces at its middle.

A hole is a full round of hollow cylinder faces about one axis; an inner round is a part of one.

## Machining

- **Reach.** A tool is a straight cylinder as long as the way in, with the smallest radius of the shop. A spot is
  reached from a direction when the cylinder standing on it, moved aside by its radius along a wall, meets nothing.
  Where the shop has a table of end mills with their steps from the tip up (cutting part, neck, holder), each of them is
  tried: every step wider than what is below it brings a ring of rays of its own, beginning at its height. The deepest place
  in a slot is where the first step begins that is wider than the slot; along a wall, wider than the cutting part. That
  then takes the place of the largest ratio of depth to diameter. Tools that cut backwards are not looked at.
- **Clampings.** The directions tried are the axes, the normals of flat faces and the axes of round ones. The one that
  adds most work is taken, then the next, until nothing is added; a tilting table reaches every direction within its
  tilt in one clamping. An inner corner counts as work as well, so that one is made from the side whose flat tool leaves
  it sharp. What turns out not to be needed is dropped at the end. A search over sets then looks
  for fewer (`cover.rs`); the window says whether the number is proven or how many are needed at least.
- **Holder.** Where a cutting part would reach and only its holder stands on the part, the finding is how far the tool must stand out.
- **Turning.** What is round about the axis with the most round area, and open to a tool, is turned, the rest milled by driven tools.
- **Judged:** faces no tool reaches, inner corners along the tool (with the round it leaves), radii too small or too
  deep for their radius, narrow gaps by depth over width, walls and floors, holes by depth over diameter and by their
  size against drills, threads and screws (`kangal-standard`), number of clampings, slender shafts.

### Holding

Off as usual; then the plan knows no jaws, as before. On, `holding.rs` lists the ways of holding: a vice on two flat opposite sides
at the lowest height they share (8 pairs at most), four clamps from above, screws through holes, a sucker, a chuck. The first
clamping may hold the blank, which is a box square to the axes; with a longer blank by a piece that is cut off later. Each way
keeps out the faces it touches and the tools that would meet its blocks, which are boxes. Of all ways and directions the fewest
clampings are searched. What a tool reaches but no way of holding allows is *Cannot be held for this face*. Not in the price: the
longer blank. Not judged: how hard it is held (Hand Calculation has a part in a vice) and the inside of chuck jaws.

### Under the cut

Two flat faces that stand up beside each other, joined to the part below and open above, are a wall. The force of the last cut is
`kc b h^(1-m)` with the wear and the share across the wall; the wall is a strip fixed at its foot, 2 heights wide, or 1 height at a
free end, and the slenderest cutter that is long enough gives way beside it. Both together are held against one value of the shop.
Walls held at both ends and shorter than two heights are not judged, nor are plastics, which have no cutting number.

## Printing

- **Overhang and bridge.** An underside flatter than the limit hangs. When something stands on both sides of it within
  the longest bridge, along any line through the spot, it is bridged. The room below what hangs, down to the bed or the
  part, is the room for support.
- **Shut rooms.** Closed voids are read from the shells of the solid. For rooms with openings the air is put on a grid
  that stands along the direction up: what a ball of the smallest way out fits into, but cannot leave, is trapped. The
  grid has at most 1.2 million cubes; when an opening is smaller than two cubes the finding is only a note.
- **Cups.** Room with a way out only through what lies above it, or only through what lies below, larger than the limit.
- **Ways up.** The six axes and every flat face as the bed, at most 18; those that fit the machine first, then by time:
  the volume and the support at the speed of the printer, and the height at its rise. A side is also tried turned by
  90 degrees on the table, not at other angles.
- **More ways up, supports as bodies, warping:** [additive.md](additive.md).

## Sheet metal

Read from the records of walls and bends (`SheetPart`), so exact: bend radius, holes near bends and edges, their size,
flanges, a bend that ends beside sheet that goes on (relief), and the flat pattern lying on itself. All limits are
ratios to the thickness. The least radius is the metal's: the value of its data sheet (`least_bend`, for 90 degrees), else from its true
breaking strain e by the length of the outer fibre, R/t = 1/(2(1 - exp(-e))) - 1, else the one ratio of the shop. The window says
which. The elongation at break of a tensile test is not used: held against an open table for aluminium sheet it asks 3.3 t of
5083-H111, which bends at 1 t, and 3.1 t of 2024-T3, which needs 4 t. Beside each bend stand its K factor
with who decided it, the die opening (the narrowest die of the shop's table that takes the sheet, else a ratio) and the force of bending in air, (1 + 4t/V) Rm t² b / V. Features the record of the sheet does not know are a finding, and
the price names them (`Estimate::without`). Which walls overlap is not known from the flat pattern: all that are bent up are shown.

### At the press

`fold.rs` lays the sheet with some bends made and the others flat, cut square to the bend in work; `press.rs` asks
whether anything meets the punch, the beam over it, the die or another wall while the sheet swings up, and `search.rs` finds the
cheapest order in which nothing does ([sheet-order.md](sheet-order.md), "Order of bends"). When there is none, the bend that comes
furthest is told with the angle at which it stops. A punch longer than the room between two walls needs pieces (`punch_piece`).
Bends on one line that are alike are one stroke, hems up to 118 degrees are looked at, and the die is a block one opening wide to
each side. Not seen: walls
below the die, the operator's side.

### The metal of a bend

`kangal_base::workshop::bent`: strain through the thickness, wall that is left, and the angle in the press by
`Ri/Rf = 4 x^3 - 3 x + 1`, `x = Ri Y / (E t)`. That is a first guess for one yield strength without hardening; nothing is said without a
yield strength and a modulus. The Thin Part study can count with such bends ([thin-part-case.md](thin-part-case.md)).

## Tube

`tube::read` takes the round faces and rings of the radius most of the skin has, and their middle lines: axes and circles.
Faces on one line are one piece; a free-form face is taken for the line or ring its points lie about when pushed in by the
radius along their normals, within 0.01 mm. The pieces are put in turn, each going on where and in the direction the one before
ends (0.001 mm). Refused by name: another shape, a tube that closes on itself, a bend that is no arc. Faces of something else
(holes, brackets) are counted and said, up to 15 % of the skin. A straight pipe counts as a tube from three diameters on.

- **Table.** Push: the straight before a bend. Turn: `atan2((n0 x n1) . d, n0 . n1)` with the axes `n` of the bend before and
  of its own and the direction `d` of the push. Bend: its angle. Points are the corners where the straights meet; a bend of 180
  degrees has none. `Table::through` goes from points and radii to the table, `Table::points` back.
- **Checks.** Radius over the diameter; the dies of the shop, held against only when one is given (the table of tube dies by
  diameter and wall goes before the six single radii, and its least straight before the ratio); straights shorter than the
  clamp, which cannot be made between bends and cost extra at the ends; several radii; the wall outside a bend.
- **Wall.** The middle line keeps its length and the material its volume: `t / (1 + (D - t) / 2R)` outside, with a minus inside.
- **Springback** is a percent of the angle, 0 until the shop gives one. It depends on metal, wall and radius, and no open table
  for it was found, so no value is made up.
- **Cost.** Weight of the length before bending and what is lost for each piece, two cuts, the bends, setting up.

Not looked at: flattening, wrinkles and mandrels, collisions with the machine, tubes that are not round.

## Moulding and casting

- **Opening.** Of the normals and axes of the faces the direction with the least undercut is taken, and of those the one
  that sees the most area. A face belongs to the half that sees it; one neither half sees is an undercut. Undercuts that
  touch are one slide. The parting line runs where a face of one half meets one of the other.
- **Draft** is measured between the wall and the opening direction. The change is one Draft Angle for all walls held at the
  same flat face.
- **Walls.** The usual wall is the one half of the surface is thinner than. Walls far from it, heaps (the largest ball that
  fits, over the usual wall) and ribs (two flat sides standing on the same flat face; thickness and height over the wall
  under them) are judged. Casting means pressure die casting: sand casting has other limits.

## Thickness in colours

A view of the check of a moulded part (`kangal-make/src/thickness.rs`): red below the least wall, grey within, orange above
the largest; what has nothing opposite is not coloured. The triangles of the picture are parted until none is longer than a
24th of the body, then read at their middle and at their corners moved 1 % inwards. One whose readings lie in different steps
is parted in four, three times at most, and has the colour of its middle. Read by the largest ball or straight through; how a
place beside an edge is read stands in [measure.md](measure.md). Beside the picture: the thinnest and the thickest place read
and the share of each colour.

## Time and cost

Rough, to compare designs and processes. Every line names the values of the shop it rests on, and nothing else is in it.
What prices are, and the cost as a parameter of the part, is in [cost.md](cost.md).

| Way | Lines |
|---|---|
| Machining, an even section | bar by its section and length, saw cuts, holes, setting up; no milling |
| Machining | stock by its box or round bar, roughing by the volume taken off, finishing by the area, drilling by the depth, clamping, setting up over the batch |
| Printing | material with support, machine by volume and height, work before and after; one piece at a time |
| Sheet metal | sheet by the box of the flat pattern, cutting by length and piercings, bends, setting up over the batch |
| Moulding | material, cycle by the square of the thickest wall, mould and slides over the batch; one cavity |

## The values of a shop

`Limit` is the table of them: key, area, unit, usual value, range and source. A source is a page that was read,
or "to be checked": common practice, not from a page. The window shows which. Prices have no usual value. A shop holds only what is not
the usual value, so that a better usual value reaches who never chose; a value of a later version is kept unread.

It is stored in the preferences (`make_shop`, hidden on the pages of Tools > Options) and as a file `.kshop`
(`{"kshop": 1, "name", "currency", "values", "prices", "materials", "rates", "tables"}`; all but the first and `values` may be
missing).

## The tables of a shop

`Shop::tables` holds six lists of rows, each row with a name of its own: `gauges` (material, thickness, inside radii, sheet
sizes), `bends`, `dies` (opening, sheets from and to), `tube_dies` (tube diameter, wall from and to, radius, least straight),
`cutters` (steps as length and diameter, from the tip up) and `press_punches` (outline to the front and to the back as height and reach, shortest piece). A shop without them reads the single values as before. A table a later
version adds is kept unread; a row that cannot be is refused, so what is stored is always sound. A new row in the window is
unfinished at first: its remark says so, and OK waits for it.

- **One bend, told in three ways.** The row and its mathematics are in `kangal_base::workshop`, because a part keeps the same rows
  as a shop. With S = (R + T) tan(a/2): length of the bend BA = a (R + K T), deduction BD = 2 S - BA, K = (BA/a - R)/T. What was
  typed is kept; every row is turned into K when it is asked. Beyond 90 degrees a deduction says where its legs end: at the sharp
  corner or at the outermost point (S = R + T). At 135 degrees, R 4, T 2 that is 17.658 against 0.688 for one bend.
- **Limits.** K from 0 to 0.6. Above 0.5 there is a remark: mostly the true radius is not the one named. So is there below 30
  degrees, where errors of reading weigh as 1/a. Two rows for one bend of one material are refused.
- **Between rows** K runs evenly over R/T and the angle in the narrowest cell whose corners are all there, among rows of a sheet
  within 2 % of the thickness. Never the mean of deductions, which the tangent bends: 1.84 mm wrong for one bend between 60 and
  120 degrees. Never beyond the last row.
- **Pressed shut.** Up to R/T 0.05 the length counts and not the radius: a row of radius 0 gives its length to each of these. By
  the DIN rule such a bend has none at all; no open source for the true length was found, so none is made up.
- **Trial strip.** BA = (L0 - (sum of legs - 2 n S))/n for n equal bends; the n + 2 readings, each off by u, leave K open by
  u sqrt(n + 2)/(n a T).
- **Spreadsheet** (`tables_csv`): the head names the columns and their units; columns called length, deduction or K say themselves
  how a bend is told. A line that is not understood is named with its number and the reason.

What a part does with the rows: [sheetmetal-core.md](sheetmetal-core.md), section 2.

## In the window

The menu at the upper left has a drawer **Manufacturing**: Manufacturing Check, then Machining, 3D Printing, Sheet Metal Check,
Moulding and Casting. A click opens the tab MANUFACTURING of Part Design and the window (`Workspace::start_check`). The tab
also has Shop Values.

- **Manufacturing Check** puts every way side by side: what cannot be made, what costs, time, cost. Below stand the lines of the
  chosen way and the values it rests on, typed over in place. It leads into the check of that way.
- **A check** lists its findings, the worst first. Until one is chosen their faces are coloured in the view; a chosen one is lit
  alone with its reason, its value and the proposed change.
- **Make this change** tries the change on a copy of the document first. When a feature fails that did not before, nothing is
  changed and the reason is said. Rounds and holes that are part of a sketch are changed there: the window says the value.

## Not built

- Fixtures and soft jaws made for one part, the force of holding inside the check, the tolerance of a face as the limit of a wall that
  gives way (one value of the shop holds for all).
- Sheet sizes of the gauges as the proposal of Nest on Sheets; the angle between the walls in place of the angle turned.
- Five axes at once, tools that cut backwards, wire and spark erosion.
- Nesting of several parts in a printer or on a sheet; more than one cavity.
- Flow of plastic or metal into the mould, and warping. That is for the flow and heat studies.
- Sand and investment casting, forging, extrusion.
