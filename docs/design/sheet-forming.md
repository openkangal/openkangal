# Design note: sheet forming

Two described kinds ([../patterns/study-kinds.md](../patterns/study-kinds.md)) on
the crate `kangal-forming`: **Forming**, a flat blank drawn between a punch, a
die and a blank holder, trimmed and let go; and **Blank Estimate**, the blank of a
finished shape in one step. The triangle and the metal are in the crate `kangal-sheet`, which
thin parts in a blow use too ([walls-in-a-blow.md](walls-in-a-blow.md)).

## The engine

* **Sheet**: triangles whose only unknowns are the places of their corners. The
  bending of a triangle follows from the three triangles around it (Flores and
  Onate 2005, the EBST element). Large strains, logarithmic, 3 to 9 Gauss points
  through the thickness; the thickness follows from the kept volume.
* **Yielding**: von Mises, Hill 1948 from three r-values, or Barlat and others 2003
  (Yld2000-2d) with its eight constants found from strengths and r-values at 0, 45
  and 90 degrees and both ways. The curve of the material is followed by cutting
  planes; it widens the yield surface and does not move it.
* **Time**: explicit steps with the true density and a punch faster than a press.
  The share of the kinetic energy is given, and above a tenth it is a warning.
* **Tools** are rigid triangles of the picked faces, brought to the blank along the
  way of the punch. The sheet has its thickness; it is pushed out by a stiffness and
  slides with Coulomb friction. The holder moves freely under its force.
* **Springback**: what is above the cut goes, the strains of what stays are kept, and
  the sheet comes to rest without tools by damped steps in time. On the way nothing
  yields: the swing of a sheet let go at once bends places at their yield strength
  further, and they would keep that. What is over its strength at rest yields then.
* **Stages** (`course.rs`, `press.rs`): one sheet goes from press to press with its strains
  and what its metal remembers, let go between them or still clamped. Each press has its own
  tools, stroke, friction of each tool and force of the holder over the depth, and may push
  from the other side. On a flat blank a tool stands where it touches it; to a formed sheet it
  is brought in steps of a quarter of the thickness and then by halving. Depths go on from
  press to press.
* **Beads** (`bead.rs`) are lines that are not meshed. A small piece of the line holds the
  triangle it lies on by a friction square to the line with a fixed limit (after Chen and Liu
  1997). What a round bead holds is worked out from six bendings to its radius and from
  friction like that of a rope; what has come through it has the strain of those bendings and
  is harder. A hold above what the sheet carries is refused. The lift is taken from the holder.
* **Cuts** (`cut.rs`) along a closed line, which falls onto the sheet along the way of the punch.
  Places nearer than a quarter of a side move onto the line, the triangles it still crosses are
  cut in two or three. Children take the strain and the memory of their triangle. Shapes kept
  before get the same triangles, so all steps of the picture have one mesh.
* **Own weight** (`weight.rs`): the blank first sinks elastically onto the die or, when its
  weight points against the punch, onto the holder, without friction. Where it would yield, that
  is said. Masses that suit the stretch make a flat sheet swing far slower than a step allows,
  for its height is held by bending alone; along the height the mass is therefore the part of
  bending, and more where a triangle leans.
* **Tools that are corrected** (`correct.rs`): the wanted part is the sheet as the drawn tools
  close on it, cut and not let go. After each round the released part is laid on it as well as a
  stiff motion can (Horn 1987), and what it misses is added to the faces of the last tools at
  each place, smoothed once (displacement adjustment, Lingbeek and others 2005). The part of it
  that is added starts at 1 and is worked out anew when a round got worse. Beyond the part the
  change fades out up to the holder. The punch stops at the same stand over the die as with the
  drawn tools. A run at 0.9 of the speed tells the noise: a tolerance below twice that is not
  told from it.
* **Necking**: the limit is `n / (1 + b)` up to plane strain and that of Swift beyond,
  `b` the smaller over the larger strain; both meet at `n`, so one measured strain
  can take its place. Without one, `n` is the strain at which the curve of the
  material reaches its largest force (Considere), and the solution says that it is
  an estimate. Straight paths only.
* **Wrinkles**: large ones are in the shape. *Pressed Together* is the strain below
  that of a strip that is only pulled: there the sheet wrinkles when nothing
  holds it. It is a hint, not a proof.
* **Blank Estimate**: the flat sheet whose stresses are in balance along the finished
  shape, its edges free, each piece straining straight from flat to finished (after
  Guo, Batoz and others 1990). It starts from a flat map without a fold (Tutte 1963)
  and comes to rest by damped steps. In balance a free wall gets thicker. The sheet of
  the least work was rejected: it pressed a few triangles at the rim of a cup to a
  quarter and left those beside them as they were, and gave a cup of 20 by 8 a blank
  5 % smaller than the surface of the cup. The blank found by balance is 10 % larger.

## Decisions

* The working faces are loads on faces, so groups of faces, the tree and the report
  come from the description. The end of the punch says which way it goes.
* The thickness is measured on the blank, not typed; in Blank Estimate it is typed,
  because the picked faces are one side and the middle is found from them.
* The tools need no material. That of the blank needs a curve; with a yield strength
  alone it is computed and said that it thins far too much.
* The picture draws the sheet with its thickness. After a cut, the triangles that went
  are hidden (`Step::hidden`); the cut edge has no face of its own in the picture.

## Limits

* No heat, no rate of strain, no bending of the tools.
* The corrected faces are given as a field on the sheet and, by Bend Against Warping, as a mesh of the
  sheet between them; the surfaces of the drawn tools are not moved. A press ends by its stroke, not by a force or a gap.
* The lift of a bead has no estimate; beads that are not round need a measured hold. The estimate
  leaves out the pull while the sheet is bent: about a seventh too much.
* The yield surface does not move, so springback after bending there and back (over
  a tight die edge) comes out too large for many steels. A note beside the springback says so.
* Neighbours give the bending: a rounded edge needs about four triangles.
* A cut along a line that falls onto a wall standing the way of the punch is refused; the cut
  above a depth is there for that.

## Tests

`kangal-forming` alone: the forces are the slopes of the elastic work; a strip bent to an
arc springs back as beam theory says; r-values and strengths come back from both
laws; a cut changes no strain; a flat piece stays flat in the estimate and a cup comes
from the disc of its closed form: a free wall is pressed around only, so the rim comes
from `(1 + 1.5 h/r)^(2/3)` radii and is thicker by the root of that. `cup_tests.rs` holds a round cup in an aluminium sheet
against measured force, thickness and ears ([arXiv 1703.10126](https://arxiv.org/pdf/1703.10126),
values read off its figures, bands of 15 % on the force and 3.5 to 5 % on the thickness).
The same method, checked against that test with a separate implementation, gave
16.2 kN at 11.5 mm (measured 17.5), 0.92 mm at the thinnest place (0.92 to 0.93) and
1.32 mm at the thickest one at a depth of 20 mm (1.3). At the end of the stroke the
bottom was 0.955 mm thick where 0.985 was measured, and the ears stood in the right
places, at 45 degrees, but 1.0 mm high instead of 0.4: after Hill 1948 from r-values
alone the bottom stretches too much and ears come out too high.

Not compared: the measured opening of a ring cut from that cup (not done yet), and the bent U profile that is the usual measure of
springback: no open source with its whole geometry and measured angles was at hand.

`course_tests.rs`, `cut_tests.rs` and `correct_tests.rs`: one stroke or two short ones give the same
cup; a strip sinks as a beam does; a round bead by hand; a line of 80 N/mm holds a strip of 50 mm
with 4000 N; a cut keeps area and strain; the factor of the correction is that which would have
fitted; a bent strip comes out of corrected tools nearer to its shape.

Through the window: `session_forming_tests.rs`, a strip bent between two posts, the
same held by a bead and trimmed, and the blank of a cup.
