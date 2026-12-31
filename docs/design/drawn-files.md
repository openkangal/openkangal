# DXF and SVG in and out of the model

A flat drawing goes into a sketch as curves, and a flat face or a sketch goes out as DXF for a cutting machine.
Drawings with views and dimensions are another matter ([drafting.md](drafting.md)).

## Into a sketch

`import::drawn` reads both kinds into one form, `Drawn`: curves, what a unit of the file is, and what was not
read.

- Curves come as what they are. An ellipse stays one; an arc under an uneven scale becomes a piece of an ellipse. A
  B-spline whose knots a sketch can hold comes with its own control points, and so does every Bezier curve of an
  SVG. Any other goes through points of the curve, more of them until it lies within 1/100000 of its size.
- The unit is `Stated` or `Guessed`. A DXF states it in `$INSUNITS`; an SVG by a width or height in mm, cm, in
  or pt. A guess is shown first (millimetres for a DXF, 96 pixels per inch for an SVG) and the prompt asks for
  it to be checked beside the size.
- `join` brings ends no farther apart than the gap into one point. Lines give way to arcs, because the end of an arc has
  to lie on its circle. Each corner is then tied with a coincidence. With more than 500 corners the ties are off
  at first: the sketch would be slow to solve.
- Curves that lie on one another are kept once: a doubled line has no closed profile.
- Dashed and centre lines are help lines and become construction elements.
- Bounds: 10000 curves; an SVG element that uses itself, or groups in one another without end, is refused.

The session hands the file to the command through `Cx::sketch_file`. A file that arrives while no tool waits for
one (File > Import in an open sketch, an agent's `import_file`) starts the tool; in a drawing it starts
Insert DXF in the same way.

## Out of a face or a sketch

`flat_outline` gives curves with a layer, `export::dxf::write_outline` writes them.

- A face is seen from outside the body, in the axes a sketch on it would have, so that it is never mirrored.
- Layers: `OUTLINE`, `HOLES`, `OPEN` (what closes nothing) and `CONSTRUCTION`. In a sketch a loop in an opening
  is an outline again.
- Splines and ellipses are written as such. With Curves as Short Lines they are chains of lines, for a machine that knows
  no others.
- The unit of the file is millimetre or inch, stated in the file; a document in inches proposes inch.

## Files of kinds that are not read

`import::refusal` says for each known kind where it goes or how to save it: DXF and SVG into a sketch or a
drawing, DWG as DXF, other meshes as STL, other solids as STEP.
