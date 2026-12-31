# The drawing as a whole

What holds for all sheets of a drawing or for a whole sheet, and the parts of
symbols and tables that came with it. The layers and the views are in
[drafting.md](drafting.md). The commands are registered in
`kangal-cmd-drafting/src/modules/drafting_sheets.rs`; what they do is in small files
of `kangal-drafting`, without a window or a session.

## Lines and letters

`DrawingStyle` (`drawing_style.rs`) is one set of widths and heights for the
drawing, `Drawing::style`: visible edges, letters, letters of dimensions, arrow
heads. Every other width follows from that of visible edges, half of it; the frame
stays 0.7 mm. Every other size of a symbol grows with its letters, so a symbol
keeps its shape.

*By the paper* is 0.7 mm and 5 mm on A0 and A1 and 0.5 mm and 3.5 mm below. A
paper of another size counts as the format its long side is nearest to: the limit
is halfway between A1 and A2, (841 + 594) / 2 = 717.5 mm.

A drawing without a style is drawn as all were before there were styles: 0.5,
0.35 and 0.25 mm, letters 3.5 mm. That is why the default for new drawings
(`o_drw_style`) is off, and why files open as they were saved. Sheet Setup gives a
drawing the set of its new paper when it had that of the old one; a set typed by
the user stays.

Sheets and views carry the style while the drawing is open (`DrawingSheet::common`,
`View::drawn`), so a function that is given a view needs no more than that.
`Drawing::dress` hands it out. It is called when a drawing is read and after each
change of style, notes or changes. These copies are not in the file.

## Notes of the block

`Drawing::sheet_notes` are texts by name. Five names have a row in the window;
any other is typed as `name = text`. Each is a row of 8 mm on the built-in title
block, which grows upwards; views and tables keep clear of it
(`drawing_view::title_block_size`). `DrawingSheet::notes` stands in the place of the
drawing's of the same name.

A title block from a file has its own form: it says a note where it names it
(`<Edges>`), and gets no rows. A text of the sheet does the same. A text in a view
does not: its names are those of the part the view shows.

## List of changes

`Drawing::changes`, the oldest first, drawn above the notes with the newest next
to the block. Eight are shown; a line says how many older ones there are.

- **Letters** count A to Y without I, O, Q, S, X and Z, as revisions of the vault
  do, then AA. The next one follows the highest in use, not the last row. A list
  that counts with numbers goes on with numbers.
- **Zone**: with `c` columns and `r` rows of the grid over the area inside the
  frame, `lo` to `hi`, a point is in column `floor(c (x - lo.x) / (hi.x - lo.x)) + 1` from
  the left and in row `floor(r (hi.y - y) / (hi.y - lo.y))` from the top, whose letter
  leaves out I and O. These are the fields the frame prints.
- **Flag**: a text in a triangle at the click, an annotation like others from
  then on.
- **From the vault**: a row for each revision up to the one that is open, with the
  comment, author and day of its last iteration. Who approved is known only of a
  revision with a released paper. Rows whose letter is there already are left.

The program never gives a row another letter: papers that are out refer to it.

## Copies and order

`Drawing::copy_sheet` gives the copy and all on it new ids, and turns what refers
to a thing of the sheet (the parent of a view, a dimension under a tolerance, the
view of a table) to its copy. What refers to another sheet stays. `move_sheet`
changes the order; the number on the title block is the place in it.

## Balloons

`balloon_places.rs`. Places stand on the four sides of a box round the view, its
dimensions and a distance, evenly from corner to corner; when they do not
suffice, on a second box further out. A place on another view, a table, a note, a
dimension, the title block or outside the frame is left out.

Each balloon gets the nearest free place, the one furthest from any first. Then
two balloons change places as long as that makes the sum of the two leaders
shorter. The sum falls with every change, so it ends. **No two leaders cross in
the end:** if the leaders `AP` and `BQ` cross in `X`, then
`AQ + BP < (AX + XQ) + (BX + XP) = AP + BQ`, so that pair would still change.

When too few places are free nothing is moved, and the command says so.

Further numbers on one leader (`Balloon::more`) are circles in a row away from the
part. They follow the bill as the first does.

## Centre lines

`HoleRing` keeps the holes, not the circle: it is fitted again when they move.
`hole_ring::fit` is the circle with the least sum of squared
differences of `x² + y²` from `2ax + 2by + c`, a linear system of three unknowns
taken from the centres' mean. For three centres, and for any number that lie on
one circle, it is exact. Centres on a line have no ring: the system has no
solution there.

`around` finds the ring from one hole: among circles of its size it looks for the
one through the most holes that stand evenly, the angles `360° / n` apart. Fewer
than three make none. The person can take holes in and out.

A hole on a ring has a stroke across the ring instead of its own cross.

## Signs on surfaces

A surface sign has a second requirement, the lay and the machining allowance
(positions b, d, e of ISO 1302) beside the first and the process.

The sign for the whole sheet names the value typed, or that most signs of the
sheet have; of two used as often the coarser, which asks for less. The other
values follow in brackets, the smallest first. They are read from the sheet when
it is drawn, so they cannot be out of date.

## Tables

`CellsLook` holds widths, alignment and whether cells are worked out.
`cell_formulas.rs` reads `=` with cells, numbers, `+ - * /`, brackets, and `SUM`,
`COUNT`, `MIN`, `MAX` over a range. The text stays in the file; the value is worked
out when the table is drawn. A cell that follows itself, one that cannot be read
and one that needs a number and has none are refused when the table is made, with
the cell's name in the window. The flag is set when a table is confirmed, so an
older table with a text that begins with `=` keeps it.

## Notes

- **Width of a text**: lines longer than it are broken between words; a word
  that is longer alone stays whole.
- **Tolerance frames**: after the value stand the projected zone and its length, the
  free state, the tangent plane, the uneven zone and its offset, each letter in a
  circle, and the common zone (`parse_marks`). The zone is a ball or round, not
  both. A text stands above and below the frame.

## Not built

- Marks for folding and trimming a print, signs on edges, and the envelope and
  reciprocity signs: their places or forms were not confirmed from an open source.
- Drawing templates with empty places for views, a table of a family of parts,
  cells that span others, a library of notes, bold or slanted letters, a sketch on
  the sheet.
- Centre lines of a grid of holes and of slots.
