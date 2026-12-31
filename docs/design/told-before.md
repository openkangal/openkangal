# Time, memory and doubts told before the run

What Compute says before it computes. Code: `kangal-core/src/runs/past.rs` (the mathematics), `kangal-cmd-analysis/src/told_before.rs`
(which study, which words), `kangal-cmd-analysis/src/doubts/` (the rules), `kangal-linsolve/src/made.rs` (the size of a factor).

## What a run leaves behind

Every study on a mesh leaves one line: kind with the order of its elements, part, elements, threads, seconds without the mesh,
seconds of the mesh, the factors made with the memory of the largest and the multiplications of all. A factor's multiplications are
the squares of the lengths of its columns, summed; for a block of w columns and h rows `w h^2 - h w (w-1) + w (w-1)(2w-1)/6`.
The worker counts them and sends the line back with its answer.

No line: a study that was stopped or failed, one that refined its mesh on the way, and one that shared the computer with another
computation of the program.

The window keeps the last 400 lines with the preferences of the user (`past_runs`). The server without a window keeps them until it
ends. Nothing is written into a document, and nothing leaves the computer. Run List can forget them.

## What is told

* **Time**: `t = a0 + a1 elements + a2 multiplications` with no negative part, fitted to the last 20 runs of the same kind and
  number of threads by the least squares of the relative errors. It needs three sizes that differ by a fifth.
* **Span**: every run is told from the others. The middle of those errors corrects the time, the 10th and the 90th of a hundred are
  its span. With fewer than five runs: half to double. With fewer than three sizes: from half of growing as the elements to double of
  growing as the multiplications.
* **Memory and multiplications** grow from the run nearest in size: through the last two meshes of the same part, else with the
  elements to the power 4/3 and 2, which holds for compact bodies. A sheet grows slower (about 1 and 3/2), so its first forecast is
  too high.
* **Memory first**: what is above the limit has no time, but the element size that would fit: the memory goes with the size to
  the power -4.
* **A nonlinear study** is told by the round, since the number of rounds is not known.

A kind that was never computed here gets no time. Kinds with cells or grids of their own (flows, particles) tell what they know of
themselves (`OnBodies::foretold`).

## A mesh

What a mesh took is the time of all its tries (`MeshStats::seconds`, timed by `Work`), with what was tried before the tetrahedra. Before,
only the last try was told. Make Mesh leaves a line of the kind `mesh` in the same list, and the meshes made for studies count as well.
The Mesh dialog tells the next one from the time for each element: of the same part, half to double, or the 10th to the 90th of a hundred
from five meshes on. Of a part not meshed yet a wide span is told, a fifth to ten times the middle, since one that takes several tries
takes many times as long; and nothing before the first mesh on this computer. The time is kept for each element foreseen, since
the next one is foreseen too: a bladed wheel got 20 800 where 8 800 were told. A study whose mesh is to be made gets the same span added.

## Beside the window

About how many elements there will be and the thinnest wall take seconds on a part with blades, the wall most of a minute.
`worked_out.rs` works out each once for a solid (the elements for its mesh settings too) and keeps it as long as the solid is there: the
time, the doubts and the Mesh dialog ask the same place. Compute opens with what is known; the rest comes in `Command::sync`, which the
window does beside itself ([long-operations.md](long-operations.md), "Previews"). Until then "Will take" says "counting...", and OK does
not wait. The wall is looked for only where it could be told of (`thin_wall` below).

## Doubts

A rule gives an id, a weight (stops, likely wrong, look), words and what mends it: an item of the analysis or a command. They need no
mesh. The same list stands in Compute, whose rows agents read and choose, and in the report. The states of `analysis_state` are part of
it; these are asked beside them, once nothing is missing:

| Rule | Says |
|---|---|
| `not_held` | the restraints of a single solid leave motions free, by the check that also refuses the run |
| `loads_cancel` | forces that add up to less than a millionth of their sizes |
| `tiny_load` | a force or pressure below a millionth of the largest |
| `yields_by_hand` | one force in a linear static study, over the smallest section between it and the restraints, passes the yield strength. The whole force goes through each such section, so the stress there is at least that |
| `thin_wall` | fewer than two parabolic or three linear elements across the thinnest wall, unless elements across or sizes in single places were asked for |
| `sheet`, `locks`, `too_many` | what the mesh cannot follow ([solution quality](solution-quality.md)). A sheet in a static study is mended by a Thin Part study with what holds and loads it, by a button of its own, and is not told of as a thin wall too |
| `struck_sheet` | a drop or an impact takes a thin body as a solid: likely wrong while its elements lie flat in the wall, else only slow. Bodies that do not bend are left alone. A button makes a Thin Part Blow study with the same speed, way, friction, yielding and time (`doubts/as_thin.rs`), where everything flies against a flat wall across its way and does not turn |
| `short_edges` | faces with edges below a fifth of the element size, the shortest first |

## Refused before the mesh

A Thin Part, a Frame and a Thin Part Blow refuse connections that are not bonded, supports on edges, some loads on several bodies, and a
face that no wall ends or lies on. Each used to be told alone, after the mesh. `forms/told_first.rs` asks them all, with their names and
without a mesh: as doubts that stop in Compute (`refused`), and once more before a run makes its first mesh. `forms/conditions.rs` holds
one check for an item, asked here and by the engines, so the two cannot differ.

- The faces of a body laid from plies: under, over, and those that share an edge with one under them. The rims of plies that end within
  the body are left. Where a ply is thinner than a twentieth of the stack, and for walls that are found in a solid, only the mesh can
  tell: then all wrong faces are told together after it.
- Compute offers Bond What Only Touches for connections these studies would refuse, and Find Connections proposes only bonds where no
  study takes anything else.
- Why a computation failed stands first in Compute, before what is only to be known, and in the reply of an agent.

## A place that does not settle

A nonlinear study that finds no balance names the node where most force was left (`Newton::no_balance`).

## Not here

A picture of the forces left over; the time left while a study runs; a first measure of the computer's speed, so that also the first
run of a kind has a time; a band of frequencies above the last mode found.
