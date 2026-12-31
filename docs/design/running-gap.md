# Design note: Running Gap

The gap between a part that turns and one that stands still, over a run from cold to hot: how small
it gets, when, and whether the two rub. For pumps, fans, compressors, turbines, bearings, seals and
spindles. A described kind ([../patterns/study-kinds.md](../patterns/study-kinds.md)) on the volume
meshes of the bodies.

A thin housing warms up faster than a heavy rotor, and a rotor grows at once with its speed. So the
smallest gap often comes on the way, or after a hot stop, and not at the end.

## What goes in

| | |
|---|---|
| Temperatures | a Steady Heat study, or a whole Heat over Time (feed `temperature`), on the same bodies; the meshes may differ. Optional, but its absence is a warning |
| Turning Side | faces at the gap, axis, speed, or a running schedule: s, 1/min, times the other loads act |
| Standing Side | faces of the housing across the gap |
| Turns Along | bodies of the rotor without a face at the gap |
| Other loads, restraints | as in a Static study; a rotation of everything and an even warming are not offered |
| Settings | moments looked at, temperature of the drawing, how far the rotor runs out of the middle, gap that has to stay |

Films of what turns come from Turning Surface, hot walls from Cooled Wall ([heat.md](heat.md)). The
schedule has the same form in both studies, so a run can be pasted into either.

## Method

1. **Moments.** Evenly over the run, and every row of the schedule: both sides of a jump.
2. **Bodies.** At each moment a linear static solution (`compute_structure_on`): free strain from the
   temperatures at the nodes, the pull of turning on the bodies that turn (`Load::Turning`), the other loads times
   their share, and the stiffness of each body at its mean temperature. Slow against vibrations, so
   without inertia.
3. **Gap** (`kangal_analysis::gap`). What turns passes every angle. So both sides are laid into one half plane, along
   the axis and away from it, whatever angle a point has. As drawn, each node looks for the
   nearest wall of the other side that faces it; that direction is kept. Later the gap is how far along it
   the moved wall is from the moved node. This holds for round, flat and conical gaps, for steps,
   and for a housing that is not round: its tightest angle counts. Both sides look, so that a narrow
   tooth between two nodes of the other side is not missed. Below zero is the overlap there would be.
4. **Out of the middle.** Comes off by its part square to the axis.
5. **Connections.** One that joins a face of the turning side with one of the standing side is left out,
   with a note: New Analysis connects bodies that nearly touch, and so lays one across a narrow gap.
   Others stay, such as the springs of a bearing beside the gap. In the Steady Heat study it stays too: it says
   there how warmth goes across.

The edges of the flat triangles of a round face are not further in than their nodes in that plane, so a coarse
mesh does not open or close the gap by its flats. A middle node that the mesher pulled back to the chord of its edge
([mesher-robustness.md](mesher-robustness.md)) is taken at its foot on the drawn face: from its own place a housing with one
element over its thickness seemed to close the gap by 0.040 mm instead of 0.020.

## What comes out

Smallest gap, its time, the gap as drawn and at the end, by how much it closes; a verdict (they rub,
with the overlap, the place and from when to when; less than wanted; or neither); the gap over
time, and how much each side closes it at the tightest place; a row and a picture for each moment.
Nodes away from the gap show the widest gap of the moment. The first line of the chart `gap` (s, mm) is the
smallest gap, for a study that goes on from it, such as a seal in a Flow Network.

## Limits

- Elastic bodies. Creep of hot blades, wear, plastic strain and vibrations are not in it.
- Once they rub, the numbers say only how far they would overlap: no contact force, no heat of rubbing.
- The rotor stays in the middle but for the distance typed; how a shaft bends and moves in its
  bearings is not taken over from a Rotor Dynamics study.
- The gap does not act back on the films: a flow through it that changes with its width needs the
  link of courses that the Flow Network brings (`course`).
- One solid alone is refused: the housing has to be a body.

## Tests

Gaps between walls laid by hand (`gap/tests.rs`), a turning ring in a warm one
against `rho w² b ((1 - v) b² + (3 + v) a²) / (4 E)` and `α ΔT r`
(`kangal-analysis/tests/structure/running_gap.rs`), the moments (`run.rs`), and the study
through the window with a hot shaft (`session_running_gap_tests.rs`).
