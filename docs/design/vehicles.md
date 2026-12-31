# Vehicle over a Course

A road or rail vehicle over a table of speed: a study of numbers (`vehicle`), computed by `kangal-vehicle`. Form
`kangal-model/src/analysis/forms/vehicle.rs`, window `kangal-cmd-analysis/src/forms/vehicle/`.

## Backward from the wheels

The course is met exactly: `F = m g (c cos b + sin b) + 1/2 rho c_dA (v + w)² + (m + m_r) dv/dt`. In a piece of the course the speed changes evenly, so its work is a sum
of powers of the speeds at both ends: exact, however the course is cut. Where the force changes its sign the piece is cut; driving and braking are never summed into one
number. Rolling and slope can be given by three numbers of a coasting test instead.

Behind the wheels stand one part that comes through while driving and one that comes back while braking, a battery (voltage behind a resistance), an engine (fuel over power,
bent evenly), or both. What is not straight is summed by Gauss over pieces of 0.1 s at most.

A limit that is hit is an error with its time, speed and what is missing. A course is not met quietly in another way.

## Battery and engine

At each moment the battery gives what makes `fuel + s U I` least. One `s` for the whole course, found by halving so that the battery ends as it began, is the least
fuel of this model for a course that is known beforehand. An engine that is off where nothing is asked of it goes on and off at one `s`: the charge jumps there. Both
ways cost the same at that `s`, so some moments go one way and the rest the other until the battery is even. A vehicle on the road does not know it; the result says so.

## Forward

With a driver, slip, gears and clutches a vehicle is drawn in [Blocks over Time](block-diagrams.md): Mass, Dry Friction to a Frame for rolling, Air and Slope, a motor. Wires, Fuse,
Solar Cell and Store Capacitor are blocks for its electric net.

## Checks

By hand: force and power at 100 km/h, a course of seven points, the same cut into 6000 pieces, coasting (closed form), a battery, two powers shared,
an engine that goes on and off (closed form)
(`kangal-vehicle/tests/known.rs`, `src/shared.rs`); coasting with the blocks (`kangal-blocks/tests/nets.rs`).

## Waits

Maps of motor and engine over speed and torque, a choice of gears, legal test procedures, tyres that slip. No measured vehicle has been compared.
