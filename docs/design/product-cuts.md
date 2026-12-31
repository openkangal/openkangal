# Holes drilled in a product

**Drill Through Parts** (`asm_drill`) makes a hole through parts that lie on
each other. It belongs to the product; the files of the parts do not change
unless asked.

## What is kept

`Product::cuts` holds a `ProductCut` for each: the places in the frame of the
product, one direction, and for every part drilled its path, diameter, depth in
a blind part, seat of the head and the place the part had. The sizes stand at
the parts, so a table of screws that changes later changes no hole.

The path lists the instances of documents from the product down, each by its id
in the document that holds it. A cut of a sub-product has paths from there and
shows in every instance of that sub-product.

## Shape

`product_cuts::drilled` works in the frame of the part:
`shape(path) = B - inverse(W) * tool`, in the order of the tree. So equal holes
in equal parts give one shape: the walls of a hole are named after the cut and
the key is the shape of the part, the sizes and the axis to 1e-6 mm (1e-9 for
the direction). What was made for the view before is taken again.

The tool begins 1 mm before the point clicked, so nothing before the point is
cut but this one millimetre, and ends 1 mm beyond the part. Depth and seat are
measured from where the drill touches the part first: the part is cut with the
through tool once to find it.

`met_by` finds the stack the same way: the plug the drill would take out of each
part says from where to where, and its volume against that of the drill whether
the rim only grazes the part (below one half). Parts out of the drill's way are
passed over by the ball around them.

## In the workspace

`workspace_cuts.rs` puts the shapes in as the view of the product is made, so
the view, clash, sections, drawings and analyses of the product see the parts
drilled. `Live::here` keeps the parts without the product's own cuts for the
dialog. The mass that is gone is taken from the mass of the product, not from
the part's row in the list, which is the part as it is ordered.

STEP: an instance with a hole is written as a product of its own with the part
number of the part; a sub-product with such a part below it too.

## In the tree

One row for each cut with the names of its parts. It tells a part that has
moved since it was drilled by more than 1e-3 mm, one that is not reached any
more, and one where the boolean failed; that part is then shown whole.

A constraint may hold on to the wall of a hole. When it moves the part that is
drilled, the hole stays where it is in the product: the constraint is then not
satisfied, and says so.

## Into the files

Every part gets an ordinary Hole through the Hole command, and the product's
cut goes. All or none: refused when a part is not open, read-only or in use,
when the drill does not begin square on a flat face of it, and when another
instance of the same part is drilled otherwise or not at all. The hole for a
thread is a plain hole of that diameter; its thread is set in the part. Undo in
the product brings the product's hole back and leaves those of the files, so
undo there too.

## Not there yet

Pockets, cuts by a face, added material, and a nest with a gap around a
neighbour; screws put in at once; new instances asked for whether they are
drilled too.
