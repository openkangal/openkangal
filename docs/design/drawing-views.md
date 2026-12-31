# Broken, limited, opened and aligned views; files for the sheet

What a view shows of its model, slope, taper and curve dimensions, title blocks
and tables from files, and where new views go. The options themselves are listed
in [product-drawing-options.md](product-drawing-options.md).

## What a view shows

`View.shape` (`drawing_shape::ViewShape`) says it; the plain view leaves it out
of the file.

| Part | Made when | Why |
|---|---|---|
| `breaks`, `turn`, `gap`, `line` | the sheet is drawn | the cache keeps the whole projection, so dimensions measure true lengths and a break can be taken back |
| `limit` | the sheet is drawn | the same |
| `openings` | the view is projected | material is taken away, so hidden lines change |

**Fold** (`drafting_symbols/fold.rs`). A break is a map of the view plane onto
the paper that squeezes each stretch taken out into the gap. Edges are cut into
pieces at the breaks and each piece is moved; dimension lines, notes, leaders and
clicks go through the same map (`View::to_sheet`, `from_sheet`). The dimension's
value is taken before the map, so it is the true length.
A dimension whose place falls into a gap is drawn beside it.
For a part that lies aslant the map is turned about the view's origin
(`ViewShape.turn`): one direction for all breaks of a view, since stretches
across two slanted directions would not leave straight edges in line. The views
beside it are then not broken alike, as none shows the part at that angle.

**Limit.** A half, a circle or a closed outline of the view plane. What lies
outside is not drawn and takes no clicks. A half ends on its axis, the others on
a thin break line. When one end of a length is outside, the dimension is drawn
half: one arrow, the line past the edge, the whole value. `DimLook.half` asks for
that by hand.

**Opening** (`hlr/broken_out.rs`). The part inside the outline and in front of
the cut is taken away, then the rest is projected, the cut faces are hatched and
the outline gets a break line. The depth is typed, or the cut runs through the
axis of the hole, else of the round body, under the outline. When there is
neither, the kernel says `NoAxis` and the command asks for a depth; it does not
guess.

## Cut lines

`drawing_cut::CutLine` is the line of a section: straight, in parallel steps, or
aligned. The legs of an aligned cut run in any direction; each is cut square to
the parent and shown turned into the plane of the first, so every leg has its
true length. The kernel takes one frame per leg (`SectionOptions.legs`).

**Pins.** A click within 1 mm on paper of a circle's centre is put on it, and the
view remembers that circle (`CutPin`): a point of the line lies on it, or a leg
runs through it. When the parent changes, `follow` moves the points onto the
centres before the section is cut again. A detail keeps its centre in the same
way, and an auxiliary view the line it is square to (`Auxiliary.edge`). Parents
are projected before the views made from them.

A pin whose circle is gone leaves the point where it was.

## Slope, taper and length along a curve

`drafting_symbols/slope.rs`. Slope is the tangent of the angle between a line and
its reference (the view's horizontal unless picked). Taper is the change of the
cone's diameter over its length, `2 tan(a/2)` for the whole angle `a` between its
outlines; the second outline of the same face is found by itself. Both are written
as a ratio, in percent or as the angle. A dimension of any kind placed by OK moves
outwards, a row at a time, until its text lies clear of those of the view's other
dimensions (`drawing_dim_arrange::clear_place`): slope and taper of one edge stand
one above the other. Curve length is that of the curve as
projected: a curve that is not parallel to the sheet is shorter in the view.

## Title block from a file

`DrawingSheet.template` (`drawing_template.rs`) holds the strokes of a DXF file,
so the drawing does not need the file afterwards. A drawing of about the size of
the paper inside its margins replaces frame and title block, a smaller one only
the title block, in the lower right corner.

Each sheet has its own. The command lists those the sheets have, and puts one on
every sheet, on the active one or on those after the first, which often have a
smaller title block.

A text with a name between angle brackets is written with the value: the fields
listed in `FIELDS`, and every property and parameter of the part shown, the
syntax of linked texts. A field with no value is left empty; a name
nobody knows stays as written, so that a slip is seen. The built-in title block
is written from the same values, and has Material and Mass.

The mass is there when every body of the part, or of every part of the product,
has a material and the documents are open; a mass from an assumed density would
be believed. Properties and material reach the drawing without a new projection.

## Tables from a file

`TableContent::Cells.file` names the CSV or tab separated file a table follows.
The front end reads it on Update, and from then on when the user comes back to
the window, in a network on Update only ([linked-files.md](linked-files.md));
the session compares (`session_drawing_tables.rs`). A file
that says something else puts the drawing out of date as a changed part does:
the user is told and Update takes the rows. The rows are kept in the drawing, so
one opened without the file, or in a browser, is whole. The place is stored as
the system gave it, so on another computer the table stays as it is until the
file is chosen again. While it follows, Table Properties does not offer the lines.

## Scale and place of a new view

- The first view takes the sheet's scale when it fits; else the largest scale of
  ISO 5455 at which it fits with the views from its left and from above beside
  it, and the sheet takes that scale. **Fit the sheet** asks for that scale also
  when the part is small.
- A new view keeps clear of the views with their names and dimensions, the
  tables, blocks, notes and the title block (`view_place.rs`, `view_arrange.rs`;
  the free places are `drawing_view_room.rs` of kangal-drafting).
- **A view lined up with its parent never leaves its line.** A projection, a
  section and an auxiliary view slide away from the parent until they are free.
  With no room left in the line, all views lined up with each other move together
  to where they and the new one go, and the status bar says so.
- A front view, an isometric view and a detail go to the nearest free place.
- **A front view with others** is placed as one: lined up, in the middle of the
  free part of the sheet, then the isometric view beside them.
- **What does not go on the sheet is not made without a word.** OK is refused,
  and so is the click on the sheet that would make the view (a section, a detail, an auxiliary view);
  the dialog says what the views need and what the frame has, and offers the
  largest standard scale and the next larger sheet that take them
  (`drawing_views/no_room.rs`). "Place them all the same" puts them there, in line.
  Only the first views, with no scale typed, take the scale that fits by
  themselves. A projection has its parent's scale, so for it only the sheet is
  offered.

## The name of a view

The name and the scale stand below the view, and below every dimension that would
run through them (`drawing_view_label.rs`). The place is worked out as the sheet is
drawn, so a dimension added or dragged by hand moves the name too.

## In the files written

PDF, DXF and SVG write the strokes of the laid-out sheet, so breaks, limits,
openings, templates and all dimensions are in them as on the screen. SVG
(`export/svg.rs`) is the active sheet at 1 mm to 1 mm.

## Not built

An opening shown in two views at once; a revolved
section laid over the view.
