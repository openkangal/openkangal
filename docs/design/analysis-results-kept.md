# Results that stay

What an engineer looks at after a static or a frequency study, what of it is
kept in the analysis, and the report. Where a study is computed:
[analysis-document.md](analysis-document.md).

## What is kept

A study has a list `kept` (`analysis::Kept`: id, name, what). It holds what to
show, never a value:

| Kept | Command | Holds |
|---|---|---|
| `Picture` | Results | quantity, mode, axes, amplification, colours, limits, cut, marks, arrows, the study it is held against |
| `Points` | Values at Points | quantity, mode, places on the part as designed |
| `Path` | Values along a Path | quantity, mode, an edge or points, how many readings, split or not |

Every opening, and every report, reads the solution of now. While that is out of
date nothing is shown but the state, so an old value can never pass for a
current one. A member at its usual value is not written. When a study goes, the results held
against it go too.

Kept results stand below the solution in the tree. Definition or a double-click
opens the command that made them; Delete takes them out.

## Pictures

`picture::draw(solved, picture, other, words) -> Scene` is the one way to a
picture, for the window, the report and an agent.

1. **Values** (`values.rs`): one per node, components first turned into the axes
   of the chosen face (radial, tangential and axial on a round one). Not
   averaged: the stress of each triangle's own element at its corners, worked
   out from the displacement on the mesh.
2. **Surface** (`surface.rs`): the skin, or the part behind a plane; then only
   the chosen faces, only what is beyond a limit. The limit is closed with the
   surface of that value inside the part.
3. **Colours** (`colours.rs`): the range, smooth or in bands, in even steps or
   even factors. Triangles are divided where the colour changes its course, so
   the border of a band is where the value is, not where a triangle ends.
4. **Scene** (`scene.rs`): triangles with a place, a displacement and colours.
   A frame of a movement only moves them: nothing is worked out again.

The scale starts at zero for a value that is never negative. For the safety
factor red is at the small end, and factors above 10 count as 10. A scale in
even factors over values that reach zero spans four decades.

What reaches beyond the part follows the background: arrows have a light and a
dark set of colours (`picture::Ground`), the part as designed is drawn in the
`preview` colour of the view's palette. The scale and the labels stand on plates
of their own and are the same everywhere. A report is on white.

A peak is a point with no higher neighbour; two peaks are at least 4 % of the
part's diagonal apart, so one notch gives one peak.

Two studies beside each other share one scale over both ranges. The difference
goes from node to node on the same mesh; on another one the other study is read
between its nodes ([looking inside](looking-inside.md)). In the room of a flow it
needs the same grid.

## Tables

`table::Table` is a head and rows of cells with a number as shown and as it is.
The dialog lists it, the report prints it, and a file for a spreadsheet has the
number with a decimal point and ten digits, in the unit of the head.

**Modes**: frequency, what each mostly does, the share of the mass that moves along X, Y and Z
and of the moment of inertia that turns about X, Y and Z through the centre of
mass, and a word. The word comes from the motion itself (`mode_motion.rs`), for a
part held nowhere has no shares: the skin is cut into slices across the long axis
of the part (and across X, Y and Z where it is at least half as long along them),
and the motion of each is taken apart into a turn about the axis, a way along it
and a way across it with its tilt. At least half of the squared motion as a turn
that differs from slice to slice is "twists about X", as a way along that differs
"stretches along X". Else a share of 10 % or more names the direction ("moves
along Z", "turns about X"); below that no mass moves as a whole, and it "bends",
mostly along where the slices or else the points of the shape go. The last row adds the shares: too little there
means that more modes are needed.

**Reactions**: each restraint, their sum, and the sum of the loads.

**Bodies** (only when there are several): the largest displacement and stress of
each, and its safety factor from its own material. A click on a row hides that
body, whose name then stands in brackets; the last one stays. A picture keeps
the ids of the shown bodies, none meaning all. Its colour scale covers the shown
bodies only.

**Connections**: behaviour, state, the force carried; for faces that touch also
the area, the largest pressure and the largest gap. **Bolts** have a table of
their own: the preload, the tension now, force and moment. Both come from
`Solution.joints`.

The safety factor of a study is that of the body that yields first, which is not
always the one with the largest stress. When one material has no strength there
is no factor.

## Several bodies

Each body is read on its own mesh, which the session keeps from the last
computation (docs/design/analysis-bodies.md, "Meshes"), with its own material. A
cut therefore shows the inside of every body, a limit is closed inside each, and
the stress of single elements is that of the element's own body. Values never go
from one body into the next: where two touch, each keeps its own colour. A body
alone (the others hidden) is cut and limited alone, and the colours cover it.

### After opening

The results file beside the analysis holds the volume meshes with the fields
([kresults.md](../format/kresults.md), "The volume meshes"), each with the stamp of
what it was made from. An analysis that is opened puts them where a computation leaves
them, so a cut, values inside, single elements and Solution Quality work without Compute,
and a changed load is computed on the mesh that is there, whichever version of the
program made it. A single solid keeps the mesh used last: a study on other mesh settings
is shown by its surface. Tools > Options > Analysis > Saving results leaves the meshes out;
a file without them holds the fields alone.

A point where two bodies touch belongs to the first of them in the list. A
stress is split along a line within one body. When the mesh of one body is not in
memory (a file without the meshes was opened) all are shown by their surface, and a note says
so. A single solid is the same with one body.

Every triangle of the skin knows the face it lies on, by its number in the
solid of its own body (`Skin::faces`), so chosen faces are coloured in one body
or in many. The triangles are sorted by face within each body.

## Directions

Components are along the axes of the part, those of a face (a picture only), or
those of `SystemAxes`: an axis system of the part, or radial, tangential and
axial about X, Y or Z of it or of the part. The axis systems and the lines of the
sketches come with the source (`analysis_reference.rs`) and are never copied into
the file. When the axis system is gone the axes of the part count. A split stress
is turned into the directions at the middle of its line.

## Comparison

`mode_pairs.rs` sets the modes of two frequency cases beside each other by their
shapes, not by their numbers: the shapes are read at some 400 points of the one
skin and at the nearest points of the other, which may be another mesh. How alike
two shapes are is the square of their product over the product of their squares;
below one half there is no pair.

## Values at points

A study with several states or moments is opened at the one it is first looked at for
(`Values::telling_step`): the last state, the worst moment.

A point is read inside the element it lies in while the mesh is in memory, else
on the nearest point of the skin. A point up to 1 % of the diagonal beside the
mesh counts as on it: a point clicked on a round face lies a little off. Further
away the table has a dash.

## Values along a path

An edge, or a straight line between two points. Where the line leaves the part
the curve has a gap.

**Split.** For a stress along a straight line of length t through one wall, for
each component s(x) in the axes of the part:

- membrane = the mean of s over the line,
- bending at the start = 6/t² · ∫ s (t/2 − x) dx, the other sign at the end,
- peak = what is left.

The equivalent stress is worked out from the components of each part, never from
split equivalent stresses. All components have a bending part; rules that leave
some out are not applied.

A path can also run along the lines of a sketch of the part, put end to end.

In place of a value the force and the moment through cuts square to the path can
be read: [analysis-cut-forces.md](analysis-cut-forces.md).

## Over the computations

`Study::runs` (`analysis/runs.rs`): the numbers of every computation, the last
one's at the end. `Study::keep_solution` is the one way a solution gets into a
study, from Compute and from a graph; it adds the run.

- Kept are the numbers the kind gives (`Gives::numbers`), so a new kind is in the
  table without more; and the mass and the safety factor of that moment, since
  they are worked out from the part and are gone when it changes. Not kept are
  fields, and lists of more than twelve values except those of modes.
- A run has the stamp of its solution. The same stamp as the last run takes its
  place: nothing was changed. A hundred are kept.
- A run has no date: the document has none for its other steps either.
- They do not enter the stamp of a study or the text by which a graph knows it
  again.

`Values over Computations` (`commands/earlier_runs.rs`, tables in
`run_tables.rs`) also opens on a study that is out of date: the numbers are those
of then, and the window says so. The report has the table from two runs on.

## Report

`analysis::ReportSetup` keeps title, author, notes, the safety factor to reach
and the sections with their order. Nothing is filled in by itself, not even the
author. `analysis_report` collects the content, `kangal-report` writes the page
([analysis-report.md](analysis-report.md)).

- A study that is not up to date has its inputs and a critical remark, and no
  value.
- The conclusion compares the yield strength over the largest von Mises stress
  with the factor to reach: reached, below it, or yielding.
- Loads and reactions are always compared; more than 0.1 % apart is a warning.
- Without kept pictures the report has the usual ones: stress and displacement,
  or the first four modes. A kept picture that cannot be drawn is named.
- A section with nothing to say is left out. One the user leaves out is named at
  the top, and its warnings stay.

## Checks

- Values along a line in a field with a known membrane and bending part.
- Cuts, bands and limits keep the area they should.
- Effective inertia of a free bar against the closed form.
- Session tests on the bracket: modes, kept pictures, points, path, report.
