# Hand over

What leaves the program for somebody who does not have it, and what is kept of
it. Everything here writes files; nothing is sent.

## A page to look at

File > Export, format "Page". One `.html` file with our own viewer and the light
copy ([light-copy.md](light-copy.md)) as base64 in a data block. Code:
`crates/kangal-exchange/src/export/page/`. The page turns, shifts, zooms and
cuts the model, shows its tree with tick boxes and says name, revision, state and
date, and that the shape is for looking, not for making.

Its content security policy allows no address and only the one script whose
SHA-256 it names, so it neither loads nor sends. Names go in as text, never as
markup. Size: the viewer and four thirds of the model; above 50 MB the status bar
says that it opens slowly.

What is hidden is left out of the file, not only hidden in it, and counted.

## A product as a mesh file

Code: `export/assembly.rs` (parts once, instances with their places),
`export/threemf/tree.rs`, `Workspace::modelled` (the same model STEP and the
light copy are written from).

* **3MF** keeps the tree: each part an object once, a sub-product an object of
  components, one item to build. An object stands before all that name it. A place
  p' = R p + t is written as the three rows of R transposed, then t, because the
  format has points as rows. The item is moved to positive coordinates, not the
  parts.
* **STL and OBJ** have no places: every triangle is moved to where it is; OBJ and
  text STL name each instance.
* **A file for each part**: in its own axes, once, with a list of how many there are.

IGES has no places for parts and is refused in a product. Bodies that lie into
each other are not mended: a slicer unites them.

## All drawings in one run

File > All Drawings. Code: `drawings_out.rs`, `workspace_drawings_out.rs`,
`commands/export_drawings.rs`. The documents are the one in front and all below
it, each once. Drawings of them are looked for among the open documents, in the
vault (the newest iteration), and in the folder of the document and three levels below
(`FileRequest::DrawingsBeside`); the first place counts. A document nobody drew
is listed.

A drawing is brought up to date on a copy and written; the drawing itself is not
changed. A Released one is not touched: its PDF is the paper made at its release.
The PDF has a page a sheet, DXF a file a sheet. Names: number, revision, sheet;
characters a system does not take become `-`, a name given twice gets `_2`.

One that fails does not stop the others. `Drawings.csv` beside the files says for
each: part, drawing, files, and what is missing (no drawing, not up to date, not
found, dimensions that lost what they measure, not released, failed with the reason,
stopped before it).

## Dimensions in DXF

Code: `export/dxf/dims.rs`, `drawing_dim/dxf.rs`. Lengths, diameters and radii
are written as DIMENSION, each with a nameless block that holds the strokes we
draw: a program that draws dimensions itself takes the entity, any other the block,
and both say the same.

The sheet lies at 1:1 on the paper, so 100 mm in a view at 1:2 measures 50. The style
of the dimension has the factor back (code 144, here 2): 144 times 42 is the number
shown. There is one style for each set of factor, decimals and tolerance.

Strokes stay, and are counted in the status bar: angles, chamfers, slopes, tapers,
chains, lengths of curves; dimensions in a broken view, drawn half, in a frame, with a
second unit, in feet and inches, with limits or with the deviations of a fit.

## The paper made at release

Code: `kangal-vault/src/paper.rs`, `workspace_vault_paper.rs`, `drawing_paper.rs`.
When a drawing becomes Released, in this order:

1. The iteration to be released and the documents it pins are read into a workspace
   of their own. A view behind its part, a document that is not there or a dimension that
   lost what it measures refuses the release, with the reason.
2. State, revision, day and who releases it go into the title block. They are not
   typed.
3. The PDF is made of exactly that and kept: `papers/<id>/<letter>.json` with the hash
   of the drawing, the documents it shows as pinned, revision, day and person, and the
   PDF under its own hash.
4. The state changes last. If that fails the paper goes again.

A change request that releases drawings makes their papers in the same way. The
paper of a Released revision is never written again, also when a later version of the
program would draw it otherwise: it is what was approved. Verify names a paper that is
missing, damaged or not made from what its revision holds. History > Released paper and
the tool `vault_paper` hand it out.

A PDF or print of a drawing in the vault that is not Released carries the state in the
title block and across the sheet. Releasing a part names the drawings that still pin an
earlier revision of it: "the drawing D-1 still shows A".

Drawings released before there were papers have none.

## Two states of a drawing

Data > Compare Open Documents and Compare of the vault take drawings too. Code:
`sheet_compare/` (the strokes), `drawing_compare.rs` (sheets, views, dimensions),
`commands/compare_sheets.rs`.

The strokes are compared, not pixels. Lines on the same line (direction within 1e-4,
distance within 0.01 mm) and arcs on the same circle are compared stretch by stretch, so a
line drawn in two pieces, or backwards, is no change. Texts go by words and place, hatches
by their border and pattern, chains of eight points or more by their largest distance.
Another pen or line type is a change of its own kind.

Colours as in [shape-compare.md](shape-compare.md). The list groups what lies within
5 mm. A dimension is told by its id, "Front view: 40 -> 45", not as a text gone and a text come.
A view that only stands elsewhere is one row; "Lay moved views on each other" takes its shift
away. Sheets and views are matched by id, so two drawings made apart have only the sheets and
views in common whose ids agree. Save as PDF keeps the overlay, a page a sheet.

## A new version of a product

`asm_new_version` compares the product in front with a newer STEP file of it. The
file is read by the workspace (`workspace_product_file.rs`), the dialog shows a row
for each part, and Take Over changes the product. What the two tell each other is
in `product_file.rs`.

**Which part is which** (`product_version.rs`). A file of another program has no
ids that last. A part is told by its name, its volume `V`, its three main moments
of inertia `J` about its centre and its area `A`. The difference of an older and
a newer one, in squares of usual deviations:

```
c = 4 (another name) + min(9, (ln(V'/V) / 0.05)^2) + min(9, sum (ln(J'k/Jk) / 0.1)^2)
```

A part without a partner costs 8. The pairing with the least sum is taken
(`matching/assign.rs`), so one part cannot take the partner another one fits
better; a pair that costs more than 16 is none. The logarithm makes a part twice as
heavy as far away as one half as heavy.

The same shape is one with `c < 1e-6` apart from the name and areas within 1e-6 of
each other; then the solids are laid on each other
(`shape_compare::same_material`), for a mirrored part has the same volume and
moments. Only solids that came from the older file are compared: pads and pockets
made on them do not count as a change of the partner's. A part without such a
solid was modelled here and has no row. A part of skins and curves only is told by
its name, and stays.

**What stays.** A changed part keeps its document. Each solid gets the place of
the older one by the name of its body, else in order, and what stands on its
faces follows as in Replace from File. A part with another number of solids than
the file has is not touched and said.

**Places.** Products are compared level by level: an instance of a part is the
one with the same name, else the nearest of the same part; a sub-product that of
the same name, or the only one left on both sides. Each gets the place the file
gives it. Instances of parts modelled here stay. A part that is gone goes with its
instances when its row is ticked. Constraints are not solved: those that no longer
hold are named.

**Undo.** The product has a step for the places and one for each changed
document, linked to that one's own (assembly.md, "Undo and journal").

A new instance of a product that is a component without a document here is left
out: there is no document to point to.

## Not built

* Remarks of a reviewer kept beside the document, and their exchange.
* A motion in the page.
* The angle of two lines as a DXF dimension: the roles of its points are not confirmed.
