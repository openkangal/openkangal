# Design note: Unbalance Response

How far a shaft swings and what its bearings carry when masses are off its axis.
A described kind ([../patterns/study-kinds.md](../patterns/study-kinds.md)) on the
engine of [rotor-dynamics.md](rotor-dynamics.md); the shaft is cut from the solids
as in a Rotor Dynamics study (`engines/rotor/mod.rs`, `Turning`), with the same Shaft Bearing and
Wheel.

## Decisions

* **An unbalance stands on faces**; the middle of them along the axis is its place
  and the nearest station of the beams takes it. It is given as mass times
  distance, or as a balance quality grade `G` (mm/s): the permitted offset is
  `G` over the speed in rad/s (`kangal_rotor::permitted_offset`), times the mass of
  the *whole* rotor. Several unbalances by grade share that evenly.
* **Speeds** are even from rest on, with the running one among them. The peak is
  then looked for between the neighbours of the largest one, by thirds. A second
  peak that is lower stays as the table of speeds has it.
* **Without damping** there is no height at a critical speed. No peak is given then,
  and it is said.
* **Swing** is the distance from the axis at the worst moment, not the whole way from
  one side to the other.
* **Room**: every speed below the running one is passed on the way up, so the largest
  swing up to there is held against the free way. The time spent there is not
  looked at: passing quickly swings less than this says, see below.

## Over the time

**The speed** (`passes`) is held, changes evenly, or goes by a table (`Study::courses`, also from the speed
of a shaft in a Flow Network). Then `forms/unbalance/passage.rs` follows the shaft with `Rotor::run_up`
([rotor-dynamics.md](rotor-dynamics.md), "Running up") beside the usual answer, so that both stand next to
each other: the largest swing on the way with its time and speed, the force of each bearing,
curves over the time of which each point is the largest value in a 400th of it, and the shape at the
worst moment as the last picture. The verdict on the free way goes by the way then.

* **Blow on Shaft** (`unbalance_blow`): one force across the shaft, half a sine. Without a speed over the
  time it is refused, for it has no moment to act at.
* **What it stands on is shaken**: an acceleration across the shaft, half waves of a sine.
* Two speeds at one time are refused: a shaft needs time.
* `passes` came after files had been saved: it stands in the stamp only when it is not as usual
  (`Settings::stamp_with_later`), so what was computed before stays up to date.

## What was let go

`LEFT_FEED` takes the unbalance an [Impact](impact-cases.md) leaves behind when a
piece was let go (`forms/unbalance/left.rs`): its mass times distance, at the place it
had along the shaft, on the other side of the axis. No Unbalance is needed then, and
others add to it. The axis of that case must be that of the bearings, else it is
refused. The body that flew and the shields of that case do not turn with the rotor
and are left out; the rest of the analysed bodies is the rotor. A piece that broke off a
body is still in that body here, so the rotor has its mass; above 2 % of its own the
result says so. For half a wheel, model what is left as a body and type the unbalance.

## Limits

* Bearings that are typed are the same all round, and the shaft runs in circles; a
  calculated one ([bearings.md](bearings.md)) makes ellipses. The picture is the moment
  the mark on the shaft passes x.
* Wheels are rigid or part of the shaft; blades do not bend.

## Tests

`kangal-rotor` checks orbits and forces against closed forms (rotor-dynamics.md,
"Verified"). Through the window: a stiff shaft on two equal soft bearings with its
unbalance in the middle swings by `(U / m) r^2 / sqrt((1 - r^2)^2 + (2 D r)^2)`
(`session_unbalance_tests.rs`); a slow way through the critical speed comes near that peak, a quick one stays below.
