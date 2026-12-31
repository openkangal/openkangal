# A sheet order

What a shop needs to cut and bend: a file for each flat piece with its count, and a
table of bends in the order they are made. Commands `asm_sheet_files` (product),
`make_sheet_files` (part), `make_bend_table` (part). Laying pieces on stock is
[nesting.md](nesting.md).

## Pieces and counts

`workspace_sheet_order.rs` walks the same tree as the part list, so what a list leaves
out or what is switched off is not counted. A part counts as often as the product of
the counts above it. One entry for each part and body; the workspace lists them before
the window opens, writes when it says so (`sheet_order::Bridge`), and never opens a
document. Named, not left out: parts whose files are not open, bodies that are no sheet
metal, sheets that overlap when flat.

## The file of a piece

`sheet_metal/cut_file.rs` makes the lines, `export/dxf/cut.rs` writes them. Classes with
a layer each: outline, openings, bends up, bends down, texts, marks, signs of stamps. The order in the file is
texts, marks, signs of stamps, bends, openings with the cuts that stamps need, outline last: a cutter that goes by the file must not lose the
piece first. The names of layers are the shop's; the class is what the program keeps.

**Marks and stamps.** The lines are those of the flat drawing
([sheetmetal-stamps.md](sheetmetal-stamps.md)): marks with their texts on `MARK`, the outline
of a stamp, its middle and `UP 5` on `STAMP`. Neither counts as a length to cut. Before the
order is written the window lists every piece that is not only to be cut (`Forms`): stamps to
press, marks to engrave, those of them on the side that lies below in the file, and what is
rolled and so has no bend line. The list beside the files says the same.

**How it lies.** As drawn; the longest straight side along X; or the least box. One side
of the least box lies on a side of the convex hull, so every side is tried. Of equal
ones that with the longer side along X, then the smallest turn.

**Text.** In the largest circle that lies in the outline and clear of openings, stamps,
marks, the limits of all bends and the folds of a transition, found by halving squares to 0.01 mm. The box of the text lies in the
circle; below 2 mm it is left out and the piece is named.

**Names.** `{name}`, `{number}`, `{revision}`, `{material}`, `{thickness}`, `{count}`;
characters a system does not take become `-`, at most 120, equal names get `_2`.

## What changed since

When files are written, a fingerprint of each piece is kept in the document in front
(`shop_notes.rs`, `ShopNotes.ordered`): its lines, thickness and material and the angle,
radius and side of each bend. The next order says of every piece whether it is new,
changed or the same, and takes only the first two on request.

## Half open

`SheetPart::opened` gives the planes of the walls with each bend made by a share `f`. The
neutral layer keeps its length `L`:

```
a' = f a            the end of its arc:  along  L sin a' / a'      up  L (1 - cos a') / a'
```

Below 1e-4 the series is taken, so nothing jumps at 0. Only pictures and the search below
use it; no solid is made.

## Table of bends

Bends in one line with the same side, angle and radius are one stroke. For each: way,
turn or inside angle, angle to bend to, inner radius, length, deduction, and how far the
part reaches from the bend line to either side at that moment:

```
deduction = 2 (R + T) tan(a/2) - a (R + K T)         sum of outside legs - deductions = flat
```

The reach counts the walls already bent by their farthest point. Whether the stop touches
them there is not looked at.

The folds of a transition ([sheetmetal-rolled.md](sheetmetal-rolled.md)) are rows too, from the
seam on, each a stroke of its own. Their reach is that of the flat sheet, before towards the
seam where they begin. They have no deduction: their flat is the middle layer with sharp edges.
No state between two folds is known, so there is no picture and no order is proposed.

## Angle to bend to

`springback.rs`. A strip bent evenly, elastic inside, plastic outside, no hardening; `r`
is the radius of the middle layer under load, `Y` the yield strength, `E` the stiffness:

```
x = r Y / (E T)           r / r_free = 1 - 3 x + 4 x^3           x >= 1/2: springs back whole
turn to = turn / (1 - 3 x + 4 x^3)
```

`r` is found from the free radius by Newton. A bend much wider than thick takes
`E / (1 - v^2)` and `2 Y / sqrt 3`, about 5 percent more. Air bending is not even: the size
is right, not the tenth of a degree. The percent the shop knows takes its place when chosen.

## Order of bends

There is one search for the check Sheet Metal and for the Bend Table, so both tell the same. `press.rs` says
whether a stroke can follow others: no wall may meet a punch, the beam, the die or, but for those a bend joins,
another wall while the sheet swings up ([manufacturability.md](manufacturability.md), "At the press"). It takes
punches, beam and dies from the shop.

`search.rs` goes from the flat sheet on, the cheapest way first. What can follow depends on the set of strokes
made, not on their order, so it is asked once for each set. Costs, which have no source: turning over 3, another
direction 1, another punch or radius 5. After 1500 looks it goes for any order, after 3000 it gives up; the
window says both.

`through.rs`: walls are flat polygons in the middle of the thickness. Two go through each other when the line
their planes share runs inside both over a length; touching does not count. Pairs that do so in the finished
part, a tab in a slot, are left out.

**Kept with the part.** OK keeps the chosen order (`ShopNotes.bends`) with each bend as
it was: side, turn, radius, length, and how far the flat piece reaches from it. When one is
another the next time, the order is shown, that bend is named, and OK keeps the order for
the bends of now. An order by hand or kept is held against the press like any other; the
sheet metal check tells the kept one while it can be made and its bends are the same. With more or fewer bends the kept order says nothing: they come as
drawn, and the window says so.

## Not built

The frame of the press beside the beam; the back
stop on a bent rim; numbers as outlines to be engraved; colours of layers; another wall than the first as
the one that stays.
