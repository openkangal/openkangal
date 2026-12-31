# Curve from a table

Shapes come as numbers in every field: the flank of a cam, the section of a
hull, an outline from a measuring machine, a curve another program calculated.
One feature, *Curve from Table*, draws a curve through the points of a table
that the part keeps. It knows nothing of what the points are; what serves one
field (sections by a formula, a catalogue) writes the table and uses this.

## Reading

`table_curve/read.rs`, apart from the design tables (`params/table.rs`), whose
first row must be headings and whose cells are formulas.

- **What separates the cells** is found, not asked: tab, semicolon, comma or
  blanks, whichever gives the most lines with at least two numbers. A comma is
  the decimal sign where it does not separate. Quotes as in CSV, on one line.
- **Headings:** every line before the first that has numbers in the chosen
  columns. A heading made of numbers (a count of points) goes by the number of
  lines to leave out. Empty lines and remarks (`#`, `%`, `!`, `//`) say nothing.
- After the first point a line that is no point is refused with its number: a
  hole in a measured outline must not close by itself.
- **Columns** from 1; 0 leaves the coordinate at zero, so two columns can stand
  for any two axes. A third column the table lacks is zero. For another table
  the columns are kept where they fit it, else set to the first with numbers.
- At most 10,000 points.

## The curve

`point_curve.rs` in the kernel, `bspline/fit_points.rs` in the geometry.

- **Through every point:** the cubic with chord-length parameters; both
  systems are banded, so thousands of points are no matter.
- **Smoothed:** a least-squares cubic with few knots. A span with a point
  farther off than the tolerance is halved among its points and the fit is made
  again. The distance of each point is measured to the curve, not at its
  parameter. Where a span has too few points to halve, the curve goes through
  all of them. Ends and corners are met exactly.
- **Lines** from point to point.
- **Corners** cut the curve into runs of their own: by the number of the point,
  by a turn above an angle, or by a point given twice in a row. A run of two
  points is a line.
- **Closed:** one periodic curve; with corners it starts at the first of them.
  The first point may stand again at the end.
- **Directions** at the ends of an open curve are lines: which way along them
  is taken from the points.

## Place

The columns run along the axes of a plane and its normal, or along the axes of
the part. Scale and turn are about the table's origin, which is then moved; the
second column may count the other way (a mirrored outline). All of them, the
tolerance and the angle of a corner are parameters.

## The file

The part keeps the text, so the curve is there without the file, on another
computer too. The place of the file is kept beside it. The front end reads the
file when the user asks for it, and from then on when they come back to the window; a
difference is told, never taken by itself. **Update** has the file read again
and takes the points, in one undo step. A file that cannot be read leaves the
curve as it is. Points typed over in the dialog cut the tie: they would be lost
at the next Update.

Places in a network are looked at on Update only
([linked-files.md](linked-files.md)); a macro or a
plugin can name files in the document's folder only.

## In a sketch

The same dialog without a plane and a third column. OK makes the feature,
hidden, and links the elements of the sketch to its edges as Project 3D
Elements does. So the table, the file and Update work the same, and the
elements can be constrained against. The curve lies on what the sketch lies on,
not on the sketch, which follows it: its place is worked out from the axes of
the sketch when it is made. With other points each element keeps its identity;
with more pieces than before the new ones have to be projected.

## A cam

`TableCurve::cam` holds the lift of a follower in place of points (`cam.rs`): rows of an
angle and a lift, the ways between them of the laws ([kinematics.md](kinematics.md)), the
base radius and the roller. The points are 720 of the outline (`kangal_motion::CamOutline`)
and the rows themselves, where its bend may jump; the closed spline through them keeps
within 0.001 mm of it for cams as large as a hand. All else, the place, the links into the
sketch, the parameters, is that of any curve from a table. The dialog of the cam
([sketch-options.md](sketch-options.md), "Cam from a lift") makes and edits it.

## Elsewhere

- **Artisan:** the block *Curve from a table* gives the points, the curve and
  the deviation; the table comes from a panel or any text.
- **Macros and plugins** fill the row `f_tc_text`.

## Not built

- Weights of single points, and a smoothing that also holds the curvature.
- A surface through a table of rows and columns.
