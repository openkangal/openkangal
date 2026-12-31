# Design note: Several fields in one element

Piezo Part, Settling Ground, Moisture and Swelling, and the Iron Stretch of a Magnetic
Field study. Coolers and generators by current stand in [Heat](heat.md), "Coolers and
generators by current".

## The parts

| Part | Place |
|---|---|
| Equations, elements, solutions | `crates/kangal-coupled` |
| Bodies to one mesh, results to their skins | `crates/kangal-analysis/src/coupled` |
| Iron in the field | `crates/kangal-analysis/src/electro/stretch.rs` |
| What the studies ask for and give | `crates/kangal-model/src/analysis/forms/coupled` |
| Engines, words, help | `crates/kangal-cmd-analysis/src/forms/coupled` |

Units are mm, N, MPa, t, s and V. With them the charge that keeps the piezo equations
symmetric is N mm/V, a thousandth of a coulomb. Strains and stresses are in the order xx,
yy, zz, yz, xz, xy, shear strains as angles.

**Mesh.** The mesher of the electric field meshes the bodies with a room around them;
the room is thrown away. So bodies that touch share their nodes. The elements are
tetrahedra with straight edges; displacements and voltages have nodes in the middles of
the edges too, the pressure of water and the moisture only at the corners.

**Holds and loads.** Clamp, Surface Slider and held directions along straight axes;
Pressure and Force on faces. All else is refused by name. A piece that nothing holds is
held at as few points as it takes, and it is an error when the loads pull there.

## Piezo Part

`T = c S - e' E`, `D = e S + eps_S E`, solved together. A data sheet gives compliances,
charge constants and permittivities at constant stress; `c = s^-1`, `e = d c`,
`eps_S = eps_T - d c d'`. Numbers whose stiffness or clamped permittivity is not positive
are refused. The ceramic is alike all round its poling, which has one direction in a body.

- *Steady*: ways, stresses, potential, field, the charge of each electrode, the voltage
  of an open one. With two electrodes with voltages and no push: the capacitance, free to
  strain. The field against the poling is told, and judged by a limit that is typed.
- *Natural motions*: once with the driven electrodes joined, once open. Coupling
  `k² = 1 - (fs/fp)²` for motions that belong together.
- *Impedance*: of one electrode against the others at 0 V, at even frequencies, with the
  stiffness times `1 + j/Qm` and the permittivity times `1 - j tan`.

## Settling Ground

`div (c strain - b p) = 0`, `b div u' + S p' = div (k/w grad p)`, `w` the weight of water.
Displacements are one order higher than the pressure, else it swings. Backward steps of
even length. A first step below about `h²/(6 cv)` lets the pressure swing beside a drained
face; the result says so. The load is there from the first moment on.

## Moisture and Swelling

`c_most a' = div (D c_most grad a)`, with `a`, how full the material is, even across a joint.
Steps of second order in two stages that grow with the square of their number. The
strain `beta (c - c0)` then goes into a linear static solution at the moments asked for.
`D` goes with the temperature by `exp(-Ea/(R T))`. Bodies without values are tight.
What a wet face has at once grows with the size of its elements. Where that is more than
0.35 of all the moisture that moved, about 5 % too much, the result says so.

## Iron that stretches

The strain is `3/2 l (n n' - 1/3)`: `l` along the flux, `-l/2` across, volume kept, with
`l = l_most (B/B_full)²`, and `l_most` above `B_full`. One way only: field, then strain.
It is solved on the elements of the field, for the bodies with an Iron Stretch alone.

## Known answers

`crates/kangal-coupled/tests/known.rs`, `crates/kangal-analysis/src/coupled/tests.rs`,
`crates/kangal-heat/tests/coolers.rs`, `kangal-commands` `session_coupled_tests.rs`:

- A free ceramic block 3 x 2 x 1 mm at 100 V: 3.24e-5, 2.16e-5 and -2.19e-5 mm,
  5.862e-6 mC. The same with its axis turned.
- Thickness motion, sides held: 2234970 Hz joined, 2369252 Hz open, impedance at 0.7 of
  the latter 121.04 ohm.
- A layer of ground 1000 mm thick, drained on top: 4.2057 mm and 0.077139 MPa at
  `cv t/H² = 0.2`, 8.3333 mm at last.
- A plate 2 mm thick, wet on both faces: 0.35682, 0.69788 and 0.93126 of the whole after
  1e5, 4e5 and 1e6 s; stresses +8.477 and -17.811 MPa in a free one.
- Iron, 7 millionths: 7e-6 along, -3.5e-6 across, -1.47 MPa when held.

## Sources

T. G. Zielinski, Fundamentals of Piezoelectricity (lecture notes). S. Sherrit,
Characterization of Piezoelectric Materials for Transducers, arXiv 0711.2657 (impedance,
the set of values offered first). A. Merxhani, An introduction to linear poroelasticity,
arXiv 1607.04274. The series for the plate and the iron were derived by us.

## Limits

Not in it: strong fields, where a ceramic moves further and keeps some of it; poling round
an axis or by its electrodes; a resistor or capacitor at an electrode; damping that changes
with the frequency. Ground that stays pressed together, creeps or slips. Stress that moves
the water in a plastic, and plastics that get softer. Measured curves of stretch over flux,
iron whose permeability changes under stress, metal carried off by current. A real
stack or cooler has not been compared: no measured one with all its values was at hand.
