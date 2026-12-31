# Design note: fast models from runs

A computation answers one course of power or one load. A fast model answers any other of the kind at once, inside what
finished runs taught it, and says how wrong it may be. The engine is `kangal-fast`; it knows no documents. Two studies
of the family of forms stand on it: Fast Warmth and Fast Field. They are kept in the analysis with the stamps of their
runs, like every study made of solutions, so a changed run makes them out of date.

## The told error

A model without its error is worse than none. The error told is the largest difference at any place, over the largest
rise or the range of the runs; never a mean, and not a sum of squares, which hides a small hot spot. It is the worst of
what is missed

- at the runs or moments learned from,
- at those left out, everything made anew without them, the shapes too,
- at runs that only test.

Above the error allowed the results say not to use the model. Outside of what was taught nothing is answered, unless
it is allowed, and then it is said.

## Warmth

`Network` is the answer of a place to a power switched on, as `sum R (1 - exp(-t/tau))` (Foster). First many times, ten
for each factor of ten, with resistances not below zero (Lawson and Hanson 1974); neighbours are joined; then all
resistances and times are freed at once, by their logarithms, and terms are dropped while the error stays within the
one allowed.

`Warmth` keeps the times of the warmest place for all places and gives each its own resistances by least squares. They
can be below zero where the warmth comes late. So the whole body is foretold and not one sensor.

A course of power is run exactly when it is straight between its points (`states`), whatever the steps.

`ladder` writes the network as stores to the ground with resistances between them (Cauer). Only that form may be joined
to another body, and only where the heat crosses evenly. It is found by orthogonal steps (Lanczos 1950) on the poles
and parts of the network; the division of polynomials of the textbooks loses all digits from about eight terms on.

What Fast Warmth asks of the run it learns from: the heat is switched on at the start and stays; every cooling stands at
the temperature the part starts at, else it warms without power; nothing comes from other studies. A test run must have
the same cooling and heat the same places in the same shares; its power may follow a table. Another cooling is refused:
at ten times the film a bar that had 61.5 K/W has 8.4, and nothing in the network shows it. Radiation and still air are
let in with a warning.

A Fast Warmth study can be given out to other programs: [exchanged-models.md](exchanged-models.md), "Giving out".

## Fields

`Field` takes the mean of the runs, their main shapes (Sirovich 1987; from the small matrix of all products, since there
are few runs and many nodes) and how much of each shape there is over the inputs: a plane, which is exact for what is
linear, or the fit that foretells best ([parameter-study.md](parameter-study.md), "What matters"). Fast Field tries the
plane first and keeps it while it is good enough.

Stresses are learned by component and the von Mises stress is made of them: by itself it has kinks. Of a study over time
the last moment counts. All runs need one mesh; dimensions cannot be inputs until a mesh can follow a changed shape.

## Engines without a study yet

- `Reduced`: the equations of a body in main shapes, with films that change. Taught at the two ends of the films it
  foretells those between; mixing two finished models instead is wrong by a factor. It needs the matrices of the heat
  engine.
- `Learned`: a course over time from some courses, linear or with squares, held small so that it does not run away: a run that takes its
  inputs twice may reach 2.1 times the largest taught state, since a slow linear body from rest reaches up to twice.
- `Magnet`: flux linkage and force over current and place as slopes of one energy, so that no cycle makes energy.
- `links`: conductances between few places from runs under many coolings, never below zero.

## Known answers

A slab heated at one face against its series, and a course not used for the fit. Three terms with a known ladder. Two
stores in a row in closed form. A linear field foretold outside its runs. A bar of 40 cells between two films. A linear
system that gives its matrices back. A plunger with a force in closed form. Made-up conductances that come back.

## Sources

Szekely 1997; Gerstenmaier, Kiffe and Wachutka 2007 (both forms, and why the first must not be joined); Sirovich 1987;
Benner, Gugercin and Willcox 2015; Tu and others 2014; McQuarrie, Huang and Willcox 2021; Haus and Melcher 1989,
section 11.7; Bornoff 2019.
