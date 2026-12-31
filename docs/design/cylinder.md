# Engine cylinders

A study of numbers (`cylinder`) for the cylinder of a piston engine, computed by `kangal_burn::cylinder`. Form `kangal-model/src/analysis/forms/cylinder.rs`,
window `kangal-cmd-analysis/src/forms/cylinder/`. Angles count from the top at which it burns.

## What is followed

With both valves shut (`shut.rs`): the energy `U` of all gas, the entropy of the gas not yet burnt, the work and the heat to the walls,

`dU = -p dV - dQ_w`, `ds_f = -h (T_f - T_w) A r_f / (p V)`.

The gases hold the heats of formation, so burning changes none of the four and the rate of the fire is never asked for: a fire that ends sharply needs no care beyond a step
that ends there. The burnt share `x` is a curve that is put in, `(1 - exp(-a y^(m+1))) / (1 - exp(-a))`; the division makes all burn. The pressure is the one at which both
zones fill the volume and hold `U`. The burnt zone is at balance until the fire is over and it is colder than 1700 K, then its make-up stays. Below a burnt share of 1e-4, and
with one zone, all gas has one temperature. A zone touches as much of the walls as it has of the volume (ours).

Heat to the walls: the law of the mean gas speed with 129.8, bar, m, `T^-0.55` (`walls.rs`). Two open pages differ in that power, -0.55 and -0.53; the number belongs to the
first. The window computes 0.7 and 1.3 times it too.

Gas change (`gas_change.rs`): a nozzle without loss for each valve, straight in the difference where both pressures are within 1e-4. What goes back into the intake waits there and returns first; what comes
back out of the exhaust is the mean of what left. Steps are cut where a valve evens out the pressures fast. Cycles go round, with one zone at first, until the pressure and the burnt gas left at the closing of the
intake change by less than 1e-4, at most 50 times.

Knock (`knock.rs`): `∫ dt / wait` over the states of the gas not yet burnt, by a typed law or by a scheme from a file, whose waits are computed on a grid of 3 pressures and 6 temperatures that covers those
states and read straight in `ln wait` over `1/T` and `ln p`. The rates of the flames in `kangal-burn` are not for this and are not offered.

Nitric oxide: the three steps of `nitric.rs` in the burnt zone, exact in each step for the state at its end.

## Known answers

Bore and stroke 86 mm, rod 143 mm, 10 to 1, 287 J/(kg K), 1.35, from 1 bar and 330 K at the bottom, 1000 J (`tests.rs`):
without fire 22.387211 bar and no work; all heat at the top `1 - 10^-0.35`; a fire from -20 for 50 degrees 537.95978 J; with walls of 450 K at 3000 1/min 489.744531 J and 123.574806 J to them;
two zones at four angles; a made-up wait that reaches 1 at -7.490 degrees; a valve below and at the speed of sound; a tank that empties. With real gases: entropy without fire, the gas at balance at one volume,
gas and energy over a whole cycle, a slow engine that fills to `e/(e - 1)`.

No measured engine was compared.

## Left out

A flame, spray and piston in a mesh; waves in pipes; two strokes; rubbing; soot; the short law of petrol by its octane number, whose constants were not confirmed. Fuel is mixed with the air before.

Sources: F. Alam, C. Depcik 2021 (the fire); arXiv 1005.5410 (the walls); J. C. Livengood, P. C. Wu 1955 as told in Gases 4(6), 84, 2024 (the sum).
