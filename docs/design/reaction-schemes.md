# Reactions from a file

`kangal_burn::scheme` burns gas by the hundreds of steps it takes, read from the text files in
which such schemes are handed on, and the Flame study offers it with *Reactions from a file*.
What the one or two steps of the program are for stands in [burning.md](burning.md).

## The file

Sections ELEMENTS, SPECIES, THERMO and REACTIONS, `!` before remarks. The heats can stand in a
second file; what the first one says goes before it. Read are

- heats of seven numbers in two bands, each gas with a band of its own, entropies at 1 atm;
- steps with `=`, `<=>` and `=>`, amounts such as `2OH` or `0.5O2`, `+M`, `(+M)`, `(+N2)`;
- `LOW`, `TROE`, `REV`, `DUPLICATE` and helping gases; energies in cal, kcal, J, kJ, K and eV,
  amounts in mol or particles, cm and s.

Inside all is mol, m³ and K: a factor for `n` amounts is multiplied by `1e-6^(n-1)` once, while
it is read.

A wrong digit is the most likely fault there is. Refused with its line is: a step that does not
keep its atoms; two bands that do not meet; a gas without heats; a step that stands there twice
without `DUPLICATE`; `(+M)` without `LOW`; every keyword that is not known (`SRI`, `PLOG`, `CHEB`
and others), as leaving it out would change the rate. Helping gases that are no species are left
out and told.

The study holds the text of both files (`Study::scheme`), so that it stays whole without them.
It is part of the stamp: another file makes the result old.

## Rates

The way back follows from the free energies, `K = exp(-sum n g/RT) (p0/RT)^(sum n)`. Fall-off is
Troe's, or the simple one without `TROE`.

## Vessels

The state is the mol of each gas in a kilogram and the temperature. Shut in at constant
pressure, which is also gas on its way through a tube, or at constant volume; or stirred, fed and
left all the time. The stepper is that of `stiff.rs`, with the slopes from the steps instead of by
moving each amount. It keeps its order with slopes that are not quite right, so that how a
fall-off's shape and the heat capacity follow the amounts is left out of them.

`in_a_row` lets vessels feed each other, with ways back: rounds until no temperature moves by
0.1 K and no gas by a millionth, half steps where something goes back, 50 at most.

## What drives the answer

How far each step went is summed along the run. For the twenty that went farthest the answer is
computed with the step 2 % faster and slower, forth and back alike.

## Nitric oxide

`nitric` is the thermal way in burnt gas of one temperature: with `x` the part of the amount at
rest, `dx/dt = 2 R1/[NO] (1 - x²)/(1 + x R1/(R2 + R3))`, which is solved in closed form. The rate
of the first step is that of N + NO turned round by its equilibrium. The oxygen atoms are those of
gas at rest; a flame front has more, and this way tells 2 to 10 times too little there. A scheme
with nitrogen steps gives the nitric oxide of its vessels itself.

A cold gas has no seeds of a fire but what falls apart by itself, far less than the solver counts. They
grow by themselves, and a method that damps what settles would put them out in one long step: the gas then
seemed never to ignite. So no step is longer than a sixteenth of the time the fastest growth takes; the
sign of a determinant tells it.

## Soot

Two numbers, mass and count, that come of acetylene and benzene, grow with acetylene and burn off
with oxygen and hydroxyl, after the paper named in `soot.rs`. The paper has a factor for how fast
particles join that was not at hand; here they are hard balls that fly as a gas does and stay
together, which is worked out (`dN/dt = -2 sqrt(d) sqrt(6 k T/rho) N²`). Soot is worked out behind
the run and takes nothing off the gas. A trend.

## Known answers

`scheme/tests.rs`: rates and fall-off of the public scheme for natural gas at three states, first
order in a tube and in 1, 2 and 10 vessels, a way back, A to B to C, hydrogen in air against the
least free energy and against another solver (it ignites after 49.5 microseconds at 1300 K, 1.055 ms at
850 K), the printed rates of the soot, joining in closed form. Not tested against a
whole public scheme: none is in the repository.

## Left open

The flat flame by a scheme (it needs how each gas spreads; its present factor per mixture must not
be used with a scheme); a typed course of the volume; flames against each other; tables of small
flames for a flow; a front followed by its speed; sprays; gas that reacts on walls; soot by sizes
and in rooms.
