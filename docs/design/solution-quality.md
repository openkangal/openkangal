# Solution Quality

Mesh Quality judges the shapes of the elements before anything is computed.
Solution Quality judges what was computed on them: a verdict, its reasons,
what to do next, the error in colours, and places to refine.

## What is measured

`kangal_analysis::Meshed::judge` works from the displacements alone, so a
solution read from its file can be judged once its mesh is at hand. Each body
is judged on its own mesh with its own material; nothing is averaged across a
border between bodies.

- **Error**: the estimate of [error-estimate.md](error-estimate.md), whole and per
  element.
- **Jump**: at every corner node the von Mises stress of each element beside
  it; an element's jump is its largest difference to the others there.
- **Energy**: the strain energy integrated over the elements. The energy of
  the study is worked out from forces and displacements, so the two agree only
  when the equations were solved.
- **Modes**: each shape is judged like a displacement. The frequency errs by
  half the square of the relative error of the shape and is too high. The
  remainder is the difference between the strain energy and the energy of the
  movement at that frequency.
- **False peaks**: see below; they are looked for when a study is computed.

Only static and frequency cases are judged by their displacements. The other
kinds with stresses of solids show their highest places, and say that they give
no estimate of their error.

## Bodies that are warm

The stress of an element is the stiffness times its strain *less the strain the
material takes without stress*. An even warming follows from the loads. That of a
study of heat is kept with the solution at its nodes (`Step::free_strain`), also of a
combined case.

Where the stresses of elements do not follow from what is kept, the page and the picture
say why and show no number for them: a solution without the kept strain,
residual stresses that go in, a stiffness that follows the temperature
([directions.md](directions.md)). A motion about a warm state carries none of its strain.

## Nothing but rounding

A part that grows freely, or moves as a whole, carries no stress; what the
equations leave over is some 1e-9 MPa, and percents of it say nothing.
`kangal_analysis/src/rounding.rs` knows how much rounding there can be in a stress
(from the stiffness and the displacements over the size of the elements) and in a
force. A result that stays below is 0, has no safety factor, and is judged as "no stress
to speak of" (`Judged::idle`).

Loads less reactions are compared with the largest of both sums and of the single
reactions; where all cancel, as under a moment, with the force that does the work,
`2 U / u` (`result_tables::unbalanced`). A reaction that is wrong only by a moment does
not show there but in the energy.

## Said with the result

What a mesh cannot follow is known before it is computed (`mesh_doubts.rs`). It is said in
Compute, kept with the solution, and shown by Results, the report and this page:

- a sheet (20 times as long as thick, by twice its volume over its surface) with
  elements longer than 1.5 thicknesses and none asked for across the wall. A static study
  with an estimated error below 5 % followed it all the same. Compute offers to make a
  Thin Part study with the same restraints and loads. A drop or an impact of a sheet points to
  Thin Part Blow instead ([told before](told-before.md));
- linear elements of a material that hardly changes its volume;
- layers of linear bricks and wedges in a nonlinear study, a drop or an impact, with how many
  times too stiffly they bend; the result says it again from the mesh itself;
- more elements than are computed (in Compute only).

A brittle material has no yield, so no safety factor: the result says that, with the
largest pull beside the strength in tension.

## Heat and flow

Their solutions are judged by what the computation kept (`heat_and_flow.rs`): the
balance, the error of the flux, of views and of steps in time for heat, with the limits of
`kangal_heat::HeatQuality`; the grade of the flow with what does not balance, and whether it
settled.

## Limits

| Number | Look at it from | Do not use from |
|---|---|---|
| estimated error of the energy norm | 10 % | 30 % |
| loads less reactions | 0.1 % | 1 % |
| energy of the loads less that of the field | 1 % | 5 % |
| jump at the highest stress | 15 % | - |
| frequency too high by | 2 % | 10 % |
| remainder of a mode | 0.1 % | 1 % |

A sharp corner at the highest stress, a connection that slides or opens, a bad
shape under more than half the largest stress, and modes that move less than
80 % of the mass along an axis are always "look at it". The verdict is the
worst of all.

## False peaks

An angle between two elements on one face of the part is no corner: it is how a coarse
or poor mesh lies on a round face.

`kangal_analysis::false_peaks` works from the skin of the mesh, the stresses on it
and the restraints, so one way serves every kind with stresses of solids
(`StudyKind::has_peaks`). `solution_quality/peaks.rs` looks at each body by
itself and keeps the answer with the numbers (`Solution::peaks`), so sensors,
the report and design graphs read it without the mesh. A solution without kept
peaks is looked through when it is shown; its sensors stay without a value
until it is computed again.

Lines at which the stress of a linear material may have no limit:

- an edge between free faces with 220 degrees of material or more;
- the border between a face held fast and a free one, and edges and corners that
  are held;
- the border of a face held only square to itself when the material and its
  mirror image make 220 degrees or more. Such a face is a plane of symmetry.
- An elastic support gives way and has none.

A sharp corner has no limit from 180 degrees on (Williams 1952,
doi 10.1115/1.4010553); up to 220 the growth is too weak to tell from that of a
coarse mesh.

The ten highest places, 4 % of the diagonal apart, are each held against these
lines: within two element sizes the line is the cause. The largest stress away
from false peaks leaves out a zone around all lines, two element sizes wide. It
is widened by 1.4 until twice its width changes the value by less than 5 %, at
most to a tenth of the diagonal; beyond that the value is given with the remark
that it still falls. Both numbers are always named, with the width left out: a
false peak is never dropped without a word.

Not looked at: borders of connections between bodies, borders of loads. The
values of parameter studies and the life of a fatigue case are still those of
the largest stress.

## Is this peak real?

`solution_quality/trial.rs` computes the study twice more in a copy of the
analysis, with balls of smaller elements around the place: half the size within
2.25 elements, then a quarter within 1.7. After a refinement the first mesh is
made in the same way too. What goes into the study and is not touched by the
mesh is taken as it is. The value is the largest stress of the same body within
one element of the first mesh. `kangal_fe::error::judge_peak` judges the three:

- no steps to speak of, or steps that shrink and a last one within 3 %: real,
  with the value and how far it may be off;
- a value that rises by even or growing steps is never taken as settled, however
  small they are (Sinclair and others 2018, doi 10.1115/1.4041766). At a line of
  the list above it has no limit; elsewhere the mesh is still too coarse;
- meshes too alike: nothing can be said.

The answer stands at the place in `Solution::peaks` and counts for more than what
lies there. Mesh and solution of the document stay.

## Refine here

A place of the list gets a ball of smaller elements: 0.4 times the size of the
element there, 2.5 of its sizes around it. It is an ordinary size region of
the mesh and can be changed or deleted in the tree.

## Has it settled?

With a refinement `solution_quality/trend.rs` follows the largest stress and
displacement over the meshes (`kangal_fe::error::behaviour`): settled (within 3 %
in the last step), still changing, or growing without limit, with the value it
goes to where one can be given. The chart has the number of elements on a
logarithmic axis.

## Not built

The hatched marking of false peaks in the picture; their labels say it.

The overlap left in a contact and its remaining pressure are not among the
values a solution keeps; the page shows what a connection has: its state, its
largest pressure and its largest gap.
