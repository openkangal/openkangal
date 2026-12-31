# Views of products and parts

How a product stands in a view, how single parts and edges are drawn, what a
section does not hatch, pictures, and views on another sheet. What a view shows of
its own model is in [drawing-views.md](drawing-views.md).

## Components as in a named view

A named view of a product can keep where the components are and which are hidden
(view-display.md, "Named views"). `ViewLook.scene` names one: the view then shows
the components there; the product is only read. `workspace_drawing_scenes.rs` gives
for each solid the way from where it is now to where it was,

```
move = world_now^-1 , then world_kept          world = place, then those of the components above it
```

and `view_cast.rs` moves the solids before they are projected. A component made
since stays where it is; one deleted is passed over. The fingerprint of the view
takes in that of the scene (`Resolved::print_for`), so a scene kept anew makes the
view out of date. When the named view is gone the view keeps its lines and stays
out of date. Threads do not go along: which solid a thread belongs to is not known,
so a view of a scene that moves something draws none.

**A second place.** `second` names a scene whose components are drawn besides, thin
with two dots, when they stand elsewhere there than in the first. They are projected
by themselves: nothing of the first picture hides them, only their visible edges
are drawn, and lines that lie on lines of the first are left out. Their edges are
numbered as those of cut 31, so a dimension can run from one place to the other.
Not in sections and cut pictures.

**Sizes between moved parts.** The cache keeps for each solid its shift in the view
plane and a number for its turn. A dimension between two solids tells no size of the
product when they are turned otherwise, or shifted against each other along the way it
measures; a width between parts that were only lifted stays right, and so does an angle.
Such a dimension is not refused, for the open position of a lid may be meant: it is
drawn in brackets as a reference, counts for no size in the check of the drawing, is
named there and before the drawing goes out. A dimension to the second place is what was
asked for and is not marked.

## Parts and edges

`parts` holds a rule for a part number: left out, thin, or as a neighbour (thin
with two dots, never cut). A part left out hides nothing. The solids keep the
numbers they have in the document, so dimensions, balloons and the rows of a bill
stay right.

`edges` holds the line of single edges by a `GeomRef`, looked up again after each
projection as that of a dimension. An edge that is not drawn stays in the cache
with the pen `Off`: its dimensions stay, clicks pass it by. A rule whose edge is not
found waits for it.

## Ribs

A rib, web or stiffener cut along its flat side is not hatched, for it would look
solid. With `S` the solid, `T` the material its feature added:

```
R = S and T          the rib as it is now
A = S less T         the rest
```

`A` is cut and hatched, `R` stays whole and gives its outline; this happens where
the plane runs through `R` and `|w . n| > 0.94` (within 20 degrees), `w` across the
rib, `n` the normal of the plane. `w` is the normal of its largest pair of opposite
faces. When the two do not come apart cleanly the solid is hatched whole.

Features of kind Stiffener count by themselves, in all parts of a product. A rib made
as a pad does not, nor do copies a pattern made, nor a part that is shown as it was
saved and was not made again. Off in views made before; on in new sections. In an
aligned cut every leg meets a rib in its own way: there it does nothing.

## Hatching

With a hatching of its own for each part, parts that touch in the cut must differ
(`hatch_looks.rs`). Two touch when their outlines run nearer than 0.7 mm on paper
over more than 1 mm. The part with the largest area chooses first; each takes the
first of these that no neighbour has:

```
turned by        0    90     0    90     0    90     0    90     0    90    degrees
spacing times    1     1    0.6   0.6   1.6   1.6   0.4   0.4   2.5   2.5
```

A part with five such neighbours or fewer needs the first six. A part keeps its look
in all views of the same document: the looks of the other views are given, and only a
clash with a neighbour changes one. `ViewCache.hatch_looks` holds the choice; a view
projected before has none and is hatched by its row in the bill, as it was.

A cut face is thin when its mean width `2 A / U` (area, length of its outlines) is
below 1 mm on paper; with `thin_black` it is filled.

## Pictures

`view_pictures.rs`. The eye looks from a corner `e`, up stays up:

```
all axes alike     e = (+-1, +-1, +-1) / sqrt 3        each axis at sqrt(2/3) = 0.816497 of its length
depth at half      e = (+-1, +-sqrt 7, +-1) / 3        the front's two axes at 0.942809, the depth at 0.471405
```

(right, towards the eye, up, in the axes of the front view).

**Quarter and half cut** (`hlr/notch.rs`). A box reaching from a point towards the
eye is taken from every solid that is not left whole. Quarter: towards the eye along
the X and the Y axis of the document; half: along one of them. Nothing can hide the
cut faces, for all in front of them is gone. Each is hatched along the longer
diagonal of a square in its plane: seen from the right corner above, 60 degrees one
way and 60 the other.

## Changed later

View Properties shows the letter of a section, detail or auxiliary view, the points
of a cut line with its side, and the circle of a detail (`cut_rows.rs`). The view keeps
its id, place and dimensions; its cut line is put on the hole centres it passes, as a
new one is, and the views made from it are projected again. A name that ends with the
letter follows it. No two views have one letter.

## Another sheet

`Drawing::send_views` moves views or makes copies with new ids. Dimensions, notes and
tables of holes, points and bends go along; a bill of material stays. A view on another
sheet than its parent is free (`look.free`). Its name says the sheet of the parent and
the letter at the parent the sheet of the view, `A (2)`; both are worked out as the sheet
is drawn.

## Table of bends

`bend_rows.rs`: number, direction, angle, inner radius and length of the line for
each bend of an unfolded view, with the number written at a quarter of the line. The
order is that of the bends of the part; the order at the press is not known.

## Not built

Shaded pictures under the lines; hatching by material; sections laid over their own
view; scale by the true length along the axes of a picture; paths of an exploded picture; ribs chosen by hand.
