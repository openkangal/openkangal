# Design note: Wheel Vibration

A wheel of equal sectors, computed on one of them: stress while it turns, and
motions by the number of waves around it. Method and equations:
[loaded-states.md](loaded-states.md), "Wheels". The wheel as a shape:
[bladed-wheel.md](bladed-wheel.md). How the kind is described:
[../patterns/study-kinds.md](../patterns/study-kinds.md).

## Use

The part is one sector: a blade with its piece of the hub. `Sector Cuts` marks
the faces it was cut out along, on both sides in one item. The axis is X, Y or
Z of the part through its origin. Restraints, pressures and warming are the same
on every sector. Something must hold the wheel along and around its axis: a
clamp, blocked directions, or an elastic support, which stands for the shaft in
the bore and turns with the wheel. It needs a stiffness along the face too.

## Decisions

* **Which cut is which** is found, not asked: the faces whose middles a turn by
  one sector, right-handed about the axis, brings onto the middle of another
  picked face are the low ones. Every face must have a partner within 1 % of the
  largest distance from the axis; else the angle that was expected is told,
  before the mesh is made.
* **Same mesh on both cuts.** The mesher gets the pairs of cut faces, the axis and the
  angle (`forms/sector/cuts.rs`) and meshes them alike
  ([mesh-turned-sides.md](mesh-turned-sides.md)). A note says so when it could not.
* **Speeds.** The state and the motions are computed anew at each speed, from
  rest to the running one. Nothing is fitted through them.
* **Waves.** From 0 to the number asked for, at most half the sectors: finer ones
  cannot be told apart. While it turns a pair splits into a wave with and one
  against the turning.
* **Disturbances.** Something at rest that comes `k` times a turn drives the
  waves `k mod n` leaves, in one sense only (`kangal_rotor::driven_diameter`). The
  speed of the resonance is `60 f / k` with the frequency `f` at the running
  speed: exact where it matters, near that speed. Nearer than a tenth of the speed is
  a warning. That tenth is a rule of ours, not of a standard.
* **Pictures.** First the state under load, when there is one, then the motions.
  Of the two moments of a wave the one that moves more is shown.
* **Temperatures.** Those of a study of heat on the same sector strain the wheel at every
  speed; its stiffness and strength follow them where the case asks for it
  ([directions.md](directions.md)). The pressure and temperatures of another analysis are not
  brought in.

## Limits

* One sector is shown, not the whole wheel.
* The sector is one body.
* Blades that differ a little (mistuning), damping and the strength of the
  disturbances are not in it.
* Only the axes of the part through its origin.

## Tests

Engine: `crates/kangal-fe/tests/wheel/` (one sector against the whole wheel),
`kangal-verify` problems `spinning-sector` and `ring-diameters` against closed
forms. Window: `crates/kangal-commands/tests/analysis/session_bladed_wheel_tests.rs`.
