# Response cases

A part that is shaken. Four kinds of study on one engine
(`kangal-cmd-analysis/src/engines/response/`), which stands on
`kangal_analysis::structure::modal_basis_on` and `kangal-response`
(response-by-modes.md).

| Kind | Question | Table (`Study::curve`) |
|---|---|---|
| Harmonic Response | How much does it swing at each speed of a machine? | size over the frequency; none: 1 everywhere |
| Random Vibration | Does it stand a rough ride? | density over the frequency, g²/Hz |
| Shock | Does it stand a shock given by its spectrum? | acceleration over the natural frequency, g |
| Motion over Time | How does it move while a load comes and goes? | size over the time; none: a sudden 1 |

* **What shakes it**: its supports along X, Y or Z, the table in g; or the
  loads of the study, the table as times their size (random: its square per
  Hz). A shock spectrum is always that of the supports.
* **One support alone** (`Shaking::only`): this restraint moves, the others stand
  still. It has to be clamped or held along the axes of the part. The part is
  strained by the motion itself, so displacements and stresses are those seen
  from outside. Not for a shock spectrum.
* **Supports beside each other** (`Shaking::beside`, random vibration and shock): as one;
  each by itself with a part in common; as a wave passes them, by the middles of the
  faces they hold; of a shock the worst. Every support that holds along the axis is one
  shake; all have the one table. A shock then asks for the largest way of the ground.
* **Loads that do not swing alike** (`Study::swings`, harmonic): times its size and degrees
  ahead for each load. By natural motions only.
* **Stiff motions in a shock** (`Shaking::stiff`): response-by-modes.md.
* **A run** (`Sweep::rate`, octaves a minute): the values stay those of a slow run. For each
  node the cycles at its largest stress are kept that do as much as one run, for the slopes 3,
  4, 6, 9 and 14: `60 / (r ln 2)` times the integral of `(s / s_max)^k` over the frequency.
  Random Fatigue reads between them. A rate above `86.6 z² f` at a natural frequency gives a note.
* **Which frequencies** (`Sweep::looked`): even steps, or so many in each octave; more round each
  natural one in any case.
* **Loads that know of each other** (`Shaking::link`, random vibration only): 1
  together, 0 each its own way, with the cross densities in phase between.
* **Nothing holds it**: its loads can shake it. Its motions as a whole count
  besides the natural ones and are in the displacements, not in the stresses; a
  sweep begins above 0 Hz.
* **Damping**: one part of the critical one for all natural motions, 2 % at
  first; or one at each of two frequencies (`Shaking::second`), as a sum of parts of the
  mass and the stiffness, also in the full equations.
* **Under load**: a static case can go in (`loaded`), as with natural
  frequencies.
* The tables of random vibration and shock are straight between their points
  in a diagram with logarithmic axes, the others in a plain one.

## The table

Typed as pairs of numbers (`20 0.01; 80 0.04`) or pasted as two columns
(`commands/shaking/table.rs`). A comma inside a number is refused: it could
part two numbers as well. A pulse (half sine, triangle, sawtooth, block) is
made from its size and length and kept as a table, so the file knows tables
only. The dialog draws the table; of random vibration it says the level, the
root of the area, which a test names too.

On the study map the row Shaking says what moves and opens this dialog. A case
without a table it needs is `Missing::Shaking`; one shaken by its loads without
any lacks a load. Loads of a case whose supports are shaken do nothing, which
is a warning.

## Dampers

A connection Spring and Damper with a damping adds to the damping of each natural motion: the work it takes in one swing of the motion, by
its shape (`damper_work`). All four cases take it so. The damping between two motions is left out; where it ties two of them the
notes name them and call the result rough. A shock spectrum already has a damping in it, so it is taken as given and the notes say so.

Harmonic Response has a way out: **Worked out by** its natural motions or the full equations
(`Sweep::full`, `engines/response/full.rs`; response-by-modes.md, "By the full equations").
Results then lists the motions with their damping, and how many natural motions were taken
is not asked. The study of the sound a part sends out goes on by natural motions and says so.

## Largest values

A result has one step, the largest values (`Shows::Largest`):

* the von Mises stress and the acceleration of every node, the largest of the
  whole, not made of the largest of their parts;
* the displacement: of a sweep and over time where the node is when it is
  farthest out; of random vibration and shock the sizes along X, Y and Z,
  whose length is the size of the whole. The nodes need not be there at the
  same moment, which Results says.

No stress components are given: largest components do not belong together.
Random vibration gives the root of the mean square; three times as much is
passed 0.3 % of the time along one axis.

## Quality

The natural motions not taken follow at rest, so only the reach counts: the
highest frequency taken against the highest one of the shaking, at least 1.5
times. Less is said in the notes and on the card. Over time the shaking is
taken to be as fast as a quarter swing in the shortest rise of its table.

## Range from the natural frequencies

A button of Harmonic Response takes the range from a Natural Frequencies study with
a current solution on the same mesh (the last of several; the status bar names it).
It goes from 0 to the highest frequency found over 1.5, so that the rule above holds
by itself. If not even the first motion lies below that, more motions are asked for and
nothing changes. It begins at a tenth of the first motion where 0 Hz has no answer:
nothing holds the part, one support moves alone, or the sweep counts in octaves. As many
motions are taken as were found.

## Room it needs

A place that swings with `p cos wt - q sin wt` goes along an axis `n` at most
`sqrt((p.n)^2 + (q.n)^2)` far. Harmonic Response keeps for every node the largest of
that over all frequencies along X, Y and Z, and tells the box round the part at rest and
the box round all nodes with these ways added to both sides. It is exact for each side of
the box; the part need not touch all sides at one moment. It is seen from where the
displacements are seen from, and the shift by steady loads is not in it. Random
vibration has no largest way, and a shock and a motion over time do not tell it yet.
The space itself, as a body, is not made.

## Checked against

One mass on a spring (a heavy end on a light bar): magnification at
resonance, Miles' formula, the half sine, the spectrum read at the natural
frequency. The bar itself: its static bending far below the first frequency.

## Not there

How alike motions of two computations or a test are, and where sensors should stand; a loss typed as a
table over the frequency; thirds of an octave and a list of one's own; natural frequencies
between two values or until a part of the mass moves; a table for each support; shaking that is not
normal; a run through the frequencies in a random vibration.
