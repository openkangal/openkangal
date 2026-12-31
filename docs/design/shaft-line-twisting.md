# Twisting of a shaft line

A shaft that stands well while it bends can break by twisting: motor, coupling, gears and load
swing against each other about the axis. Rotor Dynamics study does both; **The shaft: Twists about
its axis** (`Speeds::twisting`) turns it to this.

Engine: `crates/kangal-rotor/src/torsion/`. The window's side: `engines/rotor/twist.rs`.

## The line

* The shaft comes from the solids as in [rotor-dynamics.md](rotor-dynamics.md), "From solids": the
  same stations and round pieces. A piece has the stiffness `G Ip / l`, a wheel its inertia about
  the axis. The inertia of a piece is half lumped and half spread by its even shape, which cancels
  the errors of both to the fourth order.
* A shaft bearing only says where the axis is. It neither holds nor brakes the turning.
* **Coupled Machine** (`forms/shaft_line.rs`) is a branch at a place of the shaft: a table with a
  row for each disc, from the shaft on: inertia, stiffness and damping of what leads to it, turns
  for one of the shaft. Stiffness 0 fixes a disc to the one before; when the speeds of both differ
  they are a pair of gears. Several machines make a line with branches.
* All is looked at from the shaft: inertia, stiffness and damping count with the square of the
  ratio, torques with the ratio. A row whose ratio is not above 0 is refused.

## What comes out

* Natural frequencies and shapes of `J f'' + K f = 0`. The motion that turns the whole line is left
  out. Its frequencies do not depend on the speed.
* Critical speeds: frequency over order, for each order of the torques and for *Also driven*. Once a
  turn counts only when nothing else is said.
* With torques: the steady swinging of `J f'' + C f' + K f = T` at 200 speeds, at the running one and
  at each critical one. The table has the shaft at its worst piece with the shear of the plain
  section, and what leads to each disc. Torques of one order add with their angles, those of
  different orders by their sizes, which no moment exceeds.
* The damping of a motion is what the dampers take along its shape, `f C f / (2 w)`: right while it
  is small. Peaks do not use it, they come from the equations.
* Without any damping a peak has no height, and that is said.

## Limits

* Teeth are stiff and without play; a coupling has one stiffness at every torque. Keyed seats and
  shrink fits give a little, which is not in the shaft: type it into the row of the coupling.
* Steady running only: a start, a short circuit or a jam is a motion over time.
* The stress is nominal. Notches and the mean torque belong to a fatigue study.

## Checked against

`crates/kangal-rotor/tests/torsion.rs`, all closed (J. P. Den Hartog, Mechanical Vibrations): two
discs, three discs, a pair of gears as one shaft by the square of the ratio, the share of a torque
that goes through the shaft below, above and at the peak, a bare shaft `n pi / L sqrt(G / rho)`.
Through the window: a disc behind a soft coupling (`session_shaft_line_tests.rs`).
