# Moving Field

Magnetic fields over time with a body that moves along a line. Form `kangal-model/src/analysis/forms/moving_field.rs`, window
`kangal-cmd-analysis/src/forms/moving_field/`, bodies and coils `kangal-analysis/src/electro/timed.rs`, equations
`kangal-electro/src/magnetic/time/`. The steady and alternating fields are in [electro.md](electro.md); machines that turn in
[machines.md](machines.md).

## Two ways

| | As a field over time | By tables |
|---|---|---|
| Currents in metal | yes | no |
| Magnets, several coils, a given speed | yes | no |
| Cost | a field for each step, two to four while a body moves | some steady fields, then nothing |

## The field over time

`curl (ν curl A) + σ dA/dt = J`, with the elements and the tree of the alternating field: in metal the potential is the electric field and its gradients
count. A coil on a voltage has `dψ/dt + R i = u`; its current is taken out of the equations, which stay symmetric and positive.

**No term with the speed.** Along an edge that moves with the metal `d/dt ∫A·dl = -∫(E + v × B)·dl` up to values at its ends, and that is just the field that drives the
current. So the values along the edges of the metal go with it, and nothing else has to be said, however fast it goes.

**Air keeps nothing.** Only the metal and the linkages are kept from step to step, so the elements of the air may be stretched as they like. The way of each node is one solution of a
potential equation, 1 on the body and 0 on all else. How far that goes is known before the run: until an element keeps a tenth of its shape. Beyond that the course ends and says so. The
mesh is not made anew during a run.

**Steps** look back at two moments, at one after the start, a jump or a blow. A trapezoidal rule would let the currents in metal ring after a jump. The next moment is guessed from three before
it; how far it is off sets the step. In iron each step is the lowest place of an energy, so a step of Newton that is too long is halved.

**Force and way** of a step are found together, in rounds until the way changes by less than a thousandth of that of the step. The force of the step before alone would put energy in. A blow ends a
step at its moment.

**The force** is the virtual work of a layer of elements around the body. Beside a magnet that layer lies in the magnet's own strong field, and on a coarse mesh the magnet pushes itself: in the
pipe below by more than its brake. So for a body with a magnet the layer lies at the still bodies that are magnetic and at the ends of the room, and `∫ J × B` of the still currents inside of it is taken off.
Where only air and metal are around, that is the push back on the currents, and at an even speed it is the heat over the speed. A magnet close to still iron is still read from the layer
between them: there the mesh has to be fine. A body without a magnet is read from the layer around itself.

## By tables

Steady fields at places `x` and currents give linkage and inductance. From them `i(ψ, x)` is made, and its energy `W(ψ, x) = ∫ i dψ`; the force is `-dW/dx`. So current and force belong to
one energy, and a course cannot make any of its own. The force of the fields themselves is only compared: more than 2 % apart is a warning. Over `x` a smooth curve is laid through the
places; an ideal gap is met exactly. The course is run by the block Pull Magnet.

## Checks

| What | Known from | Where |
|---|---|---|
| Field that jumps on a half space | closed form | `kangal-electro/tests/moving.rs` |
| Coil on a battery | `1 - exp(-t R / L)` | same |
| Heat of a sine after some periods | the alternating field | same |
| Fall and bounce without a field | by hand | same |
| Magnet in a copper pipe | theory of Partovi and Morris 2006 for the true magnet | same |
| Plate over two coils (public problem 28), held at 3.8 mm | mean push by rings, 3.273 N | same |
| Relay with two gaps | by formula and steps | `kangal-blocks/tests/nets.rs`, `time/tables.rs` |
| Iron that remembers, one cell | closed form | `kangal-blocks/tests/nets.rs` |

The plate in flight is two long tests that are run by hand (`--ignored`): its first top within 12 % and its height at rest within 3 % of what was measured. Our own runs outside the program start
15 to 20 ms before the measured plate; why is not known. A test of its first 60 ms would test something else.

## Waits

* A new mesh of the air during a run, for ways that are long against the gap.
* Bodies that turn and move freely, sliding faces with meshes that do not match.
* Solid conductors with a current of their own over time.
* Iron that remembers inside the field, and magnetising a magnet by a pulse: they need cells fitted to a real steel, and the curve of the magnet after a weak pulse.
* Pictures of moments between start and end.
