# Design note: Electric, Magnetic and Alternating Field

Voltages and charges on bodies: the field in them and in the room
around, capacitances, forces, how much of the dielectric strength is used, and what
insulators leak and lose.
Steady currents, magnets and iron: flux density, forces, inductances (section
"Magnetic Field"). Currents at one frequency, those they drive in metal
and their heat (section "Alternating Field").
How a kind of study is described: [../patterns/study-kinds.md](../patterns/study-kinds.md).

| Part | Where |
|---|---|
| Mesh of the bodies and the room, nodes shared | `crates/kangal-volmesh/src/space/` |
| Equations and what follows from the field | `crates/kangal-electro/src/electric/`, `magnetic/` |
| From solids to the mesh and back to their skins | `crates/kangal-analysis/src/electro/` |
| What it asks for and gives | `crates/kangal-model/src/analysis/forms/electric.rs`, `magnetic.rs`, `room.rs` |
| Command, texts, help, icons | `crates/kangal-cmd-analysis/src/forms/electric/`, `magnetic/`, `room.rs` |

Units inside: mm, s, V, A; a charge in C, a field in V/mm, an energy in J, a
force in N (1 J/mm is 1000 N). The window shows kV/mm, nC and pF.

## What the user says

* **Materials.** A body whose resistivity is at most 1 ohm mm, or a metal without
  one, is a conductor. All others need a relative permittivity; the dielectric
  strength is used when it is known.
* **Voltage** on faces. One face of a conductor stands for the whole body; faces of
  an insulator get a thin coating. All faces of one item are one electrode.
* **Charge**: the whole of it, on metal (it spreads by itself), evenly on faces of
  insulators, or evenly through their bodies.
* Metal without either belongs to the electrode it touches, else it hangs free:
  no charge, a voltage of its own. The result says which bodies do.
* **The room**: its permittivity and strength, its radius over that of the bodies,
  and flat ends across X, Y or Z at the ends of the bodies. One flat end is a
  plane of symmetry; two make a slice of something long.

## The mesh

One mesh fills all bodies and the room; neighbours share their nodes. The faces
of the bodies are meshed as for any study, coinciding points of touching bodies
are joined, the room gets points on its outside and a grid that grows away from
the bodies. The Delaunay tetrahedra of all points are repaired until every
surface is made of element faces. Elements have straight edges: on curved faces
the error of the shape falls with the square of the element size. Thin layers of
the mesh settings are not made here; the result says so.

## The equations

`div (ε grad φ) = -ρ`, with functions of first or second order (the order of the
study's mesh). Inside conductors there is no field. Every electrode is solved for
alone, at 1 V with the others at 0; the charges are the capacitances of Maxwell's
matrix, and any mix of voltages and charges is a sum of these fields. A small
dense system finds the voltages of electrodes with a given charge.

The table shows for each pair the capacitance between the two (minus the entry
of the matrix) and the entry itself; for one electrode with its surroundings the
sum of its row.

**The open outside.** Beyond a ball of radius `R` a field falls as `1/r` or faster.
Instead of more elements the ball gets the energy
`ε0/2 (1/R ∫φ² + R/2 ∫|∇_S φ|²)`, exact for a charge and for a dipole
in the middle (after A. Bayliss, M. Gunzburger, E. Turkel, SIAM J. Appl. Math. 42
(1982) 430: conditions that hold for the first terms of the far field). A column
gets `ε0/2 R ∫|∇_S φ|²`, exact for two opposite line charges;
its charges must add up to zero. Flat sides through the middle take parts out of the
far field: where the field runs along a side the potential is even across it, where it
stands on it odd. Both factors are then those for the lowest two orders that are left
(`far.rs`), so a quarter or an eighth of a room is as good as the whole one or better.

**The next orders** (`beyond.rs`) are told apart on the round side itself: around a column
the waves up to order 5, on a ball the surface harmonics up to order 3, those the flat sides
allow. Each has a strength `Σ U a` that follows from the unknowns, and gets the difference
between what its order asks for and what the matrix has: `K + Σ w U Uᵀ`. That joins all
unknowns of the round side, so it is kept beside the matrix and an iteration led by the
factor of `K` takes it in, in about as many steps as there are patterns. A whole room does
not know that its sources are four poles; its field does. Electric and magnetic fields,
steady and alternating, take the same patterns. Without them four wires of alternating sign
in a whole column twice as large as they are had an inductance 0.5 to 1 % too low; with them it is off by less than 0.06 %.

**Forces** follow from the energy when a body is moved a little with its nodes:
`F = -∫ T grad g`, `T` the stress of Maxwell and `g` 1 on the body, 0 one
element away (J. L. Coulomb, IEEE Trans. Magn. 19 (1983) 2514). Where a body
reaches the outside of the room, at a mirror say, `g` is not 0 there, and
`∫ g T n` over that part of the outside is added: the force is that on the
body's own skin, without what the other half does across the mirror. The torque
is about the origin.

## Insulators that leak

`crates/kangal-electro/src/electric/leaking.rs`, `crates/kangal-analysis/src/electro/leaking.rs`.
The study says what the voltages do:

* **Just switched on** (as before): insulators part the field by their permittivities.
* **Settled**: `div (σ grad φ) = 0`. The same equations with `σ` in the place of `ε`, over the
  largest `σ` there is; currents and conductances come out as charges and capacitances do. What
  does not leak, the room above all, gets a millionth of the least conductivity times its
  permittivity: its field then follows the voltages at its faces, and it takes a millionth of the
  current. Bodies that leak and touch no electrode have come to one voltage and are
  taken as metal that hangs free. Conductivities may be many powers of ten apart; the heat against
  what the electrodes put in shows when they are too far apart for the factor.
* **Alternating**: `div ((σ + jω ε + ω ε tan δ) grad φ) = 0` for a field slow enough to drive no
  currents around (H. A. Haus, J. R. Melcher, Electromagnetic Fields and Energy, 1989).
  A complex symmetric factor; without the memory for it, conjugate gradients with the diagonal.

Voltages that alternate are effective, the fields told are those at the peak: the long axis of
the ellipse the vector draws. Heat is `E σ E` in each element and goes into a study of heat as
that of an alternating magnetic field does.

**Insulator Values** on a face gives a body its own permittivity, resistivity and loss tangent,
also along X, Y and Z, in place of those of the material. Resistivities of the library are powers
of ten of dry plastics at room temperature.

## What the result says

* The strongest field is read in the middle of the elements. At a sharp edge of a
  conductor the true field has no limit: the number grows with finer elements,
  and the warning says so.
* From half of a strength on it warns, from all of it on it says that the field
  breaks through. The half is a rule of ours, not of a standard. Breakdown along
  surfaces and the length of a gap are not looked at.
* On the skins of conductors the pictures show the field just outside.

## When a gas gap starts

`crates/kangal-electro/src/gas/`, `crates/kangal-electro/src/electric/lines.rs`,
`crates/kangal-analysis/src/electro/gap.rs`. Not the highest field counts but how far it
reaches: a first electron has to become many on its way along a line of the field,

`I = ∫ α(E, p) dl ≥ K` from the electrode to where `α` comes to 0, or to the other side.

* **Dry air**: `α` and `K` after B. Korthauer, O. Sefl, C. M. Franck, J. Biela, J. Phys. D 58
  (2025) 235203, equations 1 to 11. `K` is the lesser of what one crowd of electrons needs by
  its own charge and what comes back to the electrode. Below 25.2 kV/cm at 1 bar air takes more
  electrons than it makes. The voltages lie 4 % on average and up to 10 % below measured ones.
* **Another gas**: `α = A p e^(-B p / E)`, `K = ln(1 + 1/g)` (F. Paschen, J. S. Townsend).
* Other temperatures count by the density of the gas.

Lines begin at nodes of the skins where the field is above half of the highest, at most 200, an
element apart. Each is followed by steps of fourth order, a fifth of an element long, through the
field at the corners of the elements. `I` grows with the voltage, so halving finds the one at
which a line starts, and the least one counts. Of voltages that alternate the field at the moment
of its peak is taken.

Nodes where two faces meet in more than 30° are left out: there the field has no limit and the
answer would follow the mesh. The result says so and how much higher the field is there. The
electrons should grow over four elements; with fewer it says the size to set. When the start is
known the strength typed for the room is only a first look and is not judged any more: at a wire
of 0.5 mm in a tube it is 2.4 times too strict.

In an even gap the gas breaks through at that voltage; elsewhere it glows first, and the voltage
at which it then breaks through is not computed. Files without the setting do not look for the
start; new studies do, in air.

## Conductors joined

`crates/kangal-electro/src/circuit/`, window `Join Conductors`
(`crates/kangal-cmd-analysis/src/commands/join_conductors/`). From the matrices of a Conductor
Matrix or an Alternating Field, without another field:

| Wired | Matrix |
|---|---|
| in a row, there and back | `Nᵀ Z N`, `N` of 1, -1, 0 |
| side by side | `(Mᵀ Z⁻¹ M)⁻¹`, at the frequency |
| shorted at both ends | `Z_kk - Z_kg Z_gg⁻¹ Z_gk`, at the frequency |
| capacitances: grounded | row and column struck out |
| joined, floating | `Mᵀ C M`, `C_kk - C_kg C_gg⁻¹ C_gk` |

When the current of a circuit does not come back through the conductors its inductance is a part
of one only, which is said.

**Circuit file**: the words R, L, C, K of the programs that came from Berkeley, in two parts,
currents and voltages: the ends of conductors and the bodies have names of their own, so the
user joins the pins. Each circuit is a ladder, `R0` and a coil in a row with up to five steps of a
resistance beside a coil. The places of the steps are searched, their sizes are the least squares
among numbers not below 0, so the circuit can never give out energy. The first number of steps
within 1 % of all frequencies is taken. All pairs of coils are coupled with nine digits, and the
matrix is tested to be positive as it is written. A resistance two circuits share has no word in
such a file; it is left out and said.

## A mesh that refines itself

"Refine until the numbers stand still" is there for all fields: electric, magnetic,
alternating, the conductor matrix and the studies of waves. The loop is the one of the other
studies (`kangal-analysis/src/finer.rs`, `Refined`); `field_finer.rs` gives it a mesh of the
bodies and the room together.

*Where.* For each element: how far it is from its equation, and what jumps at its faces,

```text
e² = h²/X ∫ |J - curl H|² + ½ Σ hF/X ∫ |[n × H]|²
   + h²/b ∫ |q - div F|² + ½ Σ hF/b ∫ |[n · F]|²
```

(R. Beck, R. Hiptmair, R. H. W. Hoppe, B. Wohlmuth, ESAIM M2AN 34 (2000) 159).
`kangal_field::mistakes` works it out from fields given at the corners; each physics says in a
`mistakes.rs` of its own what `H`, `F`, `X` and `b` are and what holds at a face. An outer
face counts whole with what its condition lacks; where the potential is given, nothing is
asked. Not looked at: what goes on beyond a round open outside, the law at a metal that
goes by its skin, faces with a coating or a charge, ports, and the layer waves die out in.
With a steady current that ends inside the room it cannot be told, and the study says so.

*How much smaller.* The sum is to fall to a quarter, or with a field that changes linearly in
an element to an eighth, so each mesh has about three times the elements. The mesher makes more of
them than a plan counts; the next sizes make up for that (`over`). An element becomes
at most 2.5 times smaller and 1.5 times larger; sizes stay within what the mesh settings
allow, and for waves within what the wave length asks for (`plan_parts`, as for stress).

*When it ends.* The estimate says where, not how much: its factor is not known. So the
numbers decide, and they have to change by less than the limit twice running, for one small
change can be luck. The largest field never decides: at an edge it has no limit.

| Study | Must stand still | Limit at first |
|---|---|---|
| Electric Field | capacitances (or what leaks) against the largest, energy, forces | 1 % |
| Magnetic Field | inductances and linkages against the largest, energy, forces | 1 % |
| Alternating | impedances and losses against the largest, energy, forces, at the highest frequency | 1 % |
| Conductor Matrix | as the first two, a mesh for each field | 1 % |
| Resonator | every frequency asked for | 0.2 % |
| Wave ports, Antenna | scattering parameters against 1, at the highest frequency and that of the pictures | 2 % |

A force counts against no less than the energy over the size of the room, so that what
symmetry takes away does not keep it going. The numbers come from energies, whose
error falls with the power `2p/3` of the number of elements on meshes that suit the field.
From the last two meshes follows what is still missing, `change / ((N'/N)^(2p/3) - 1)`; it is
told as an estimate and is no bound.

When more than 60 % of `Σ e²` lies in metal and the numbers have not settled, the
result points to Metal by Its Skin. A mesh that fails or is too large ends the loop
with the result of the one before.

Tests: `kangal-field/src/mistakes_tests.rs` (two elements by hand), `field_finer_tests.rs`,
a ball by itself (`4 π ε0 r`), a bar with a thin skin, and a hollow with an inner edge.

## By formula

`crates/kangal-electro/src/bars.rs`, offered by Compare with Hand Calculation: straight bars
(C. Hoer, C. Love 1965, equation 14, summed with what each step loses), two round loops (the
double integral of F. Neumann, 720 steps on each), what two coils hand over at best, and the
even gap of gas.

## Limits

* Pictures show skins only, not the field inside the room.
* Permittivity and leak do not follow the field, and directions are those of the axes.
* The room does not leak, nor do faces: dirt and moisture on them are not seen.
* Between just switched on and settled nothing is computed; the result says how long it takes.
* The start of a gas gap is for clean, dry gas and smooth metal, below about 10 µm not at all,
  and compared with measured voltages at 1 bar only. Lines along the face of an insulator,
  moisture and charge that gathers are not seen.

## Tests of the electric field

Engine: `crates/kangal-electro/tests/electric.rs`; mesh:
`crates/kangal-volmesh/src/space/space_tests.rs`; solids:
`crates/kangal-analysis/src/electro/electro_tests.rs`. Closed forms in `kangal-verify`:
`coaxial-line`, `sphere-in-a-field` (Rayleigh's lattice), `disc-capacitor` (Love's
equation, with the field at the edges), `charged-ball`, `plate-that-pulls`.
Leaks: `crates/kangal-electro/tests/leaking.rs`, two layers after Maxwell and K. W. Wagner,
settled and at three frequencies.
Gas: `crates/kangal-electro/src/gas/tests.rs` (even gaps, a wire in a tube), with a mesh in
`electro_tests.rs`. Joined conductors: `crates/kangal-electro/src/circuit/tests.rs`, a round wire
as a ladder. Window: `crates/kangal-commands/tests/analysis/session_electric_tests.rs`.

# Magnetic Field

Inside, a flux density is in V·s/mm² (one is 10⁶ T), a field in A/mm (the same as
kA/m), an inductance in H. The mesh and the room are those of the electric field.

## What the user says

* **Materials.** A B-H curve makes soft iron; else the relative permeability
  counts; what is no metal and has neither is empty space. A metal without either
  is asked for one: it could be iron.
* **Coil** on a face of a body that is a closed ring: current of a turn and turns.
  The axis goes out of a flat face through the middle of the body, or is the one of
  a round face, towards +X, +Y or +Z. The current is right-handed about it.
* **Current In** and **Current Out** on faces of solid metal (at most 1 ohm mm).
* **Magnet** on a face of a body: direction, and a remanence when it is not the
  one of the material.
* **Stack of Sheets** on a flat face along the sheets: the part of the height that is steel, and a grain.
* **Field from Outside**: the flux density there would be without the bodies.
* **Magnets were used before**: the temperature they had, and how many times larger the currents were.
* **The room** as above. Along a flat end the field runs where currents cross it;
  it stands on it where the plane cuts a coil between its turns.

Iron Stretch and Held against Stretch say that iron changes its length in the field:
[Several fields in one element](coupled-fields.md), "Iron that stretches".

## The equations

`curl H(curl A) = J` for a vector potential `A`. Its unknowns are the values along
the edges and, of second order, two on each face (`crates/kangal-field/src/edge/`),
so the flux density is even or linear in an element. The gradients of second order
make no field and are left out. The edges of a tree through all nodes are given
as 0, which leaves one solution (R. Albanese, G. Rubinacci, IEE Proc. A 135 (1988)
457).

* **Iron.** `H(B)` is a cubic between the points whose slopes keep it rising (F. N.
  Fritsch, J. Butland, 1984); beyond the last point the iron adds nothing more, and
  the result says so. Newton's method, each step shortened until the energy falls.
* **Magnets** and all other laws: see "Iron and magnets as they are".
* **Currents.** In a coil the flow around the axis is a potential that grows by one
  turn on the way round; wire gets the same density everywhere, then what is needed
  so that no charge is left behind. In solid metal the voltage between the faces is
  solved for, and the voltages of several currents by a small system.
* **A current that ends in the room** goes on through all of it as from a point in
  empty space. The field is then the one of Biot and Savart, and the result says
  so.
* **The open outside.** A ball gets the energy `R / 4μ0 ∫ (B n)²`, exact for a
  dipole in the middle; a column `R / 2μ0 ∫ (B n)²`, exact for two opposite lines
  of current, and the field `I / 2πR` of a net current is given. It is taken as the
  slope of the angle between the nodes of the round side: so it leaves no charge at any
  node, however the triangles lie. (A field even in each triangle leaves charges, which an
  alternating current in metal has to carry off, with 0.5 % more resistance.) Between flat sides
  the lowest part left may be of a higher order: `R / 2(l+1)μ0` and `R / 2mμ0` with that
  order, as for the four opposite lines of a quarter with both sides alike; the orders above it
  are taken in as in electric fields. With one more flat
  side across X or Y the current in the room is a share: where the field stands on the
  side it is mirrored as it is, so the field is `I / πR` of a half and `2I / πR` of a
  quarter; where the field runs along the side its image runs the other way and nothing
  of a net current is left far away. The window has one setting for all flat sides, and
  a current along the slice needs "along" at its ends: half of a wire cut there does not
  stand for a whole one, and the result says so.
* **Solving.** One factor of all equations while it fits into the memory. Else
  conjugate gradients led by a factor of the edges alone and the diagonal of the
  unknowns on faces.

## Coils in circuits, skins and coats

**Coils in circuits** (`alternating/circuits.rs`, `electro/circuits.rs`). The field gives the voltage at each drive for 1 A in each
other, `Z`; no equation of the field is new. With the loops `N` (a column for each free current, ±1 for the way a coil is wound) and the
parts outside `Zx = R + jωL + 1/(jωC)`: `(Nᵀ Z N + Zx) i = u`. In a row is one loop; side by side is one loop for each coil, all with
the same `u` and all through `Zx`. Iron with a curve is settled in the rounds there are, with the currents of each round. Steady fields use
the resistances alone. With a capacitor the result tells `1 / (2π √(LC))` and warns within 5 % of it.

**Metal by its skin, and coats** (`alternating/faces.rs`). In metal much thicker than its skin nothing is computed: its elements have no
energy and no unknowns of their own, and on its faces `Y E` flows by width, `E = -jω (A - Σ u e)`, `Y = σδ / (1 + j)` (Leontovich). The heat
is `σδ/2 |E|²` by area. It is put into the element behind the face, so that a study of heat takes it like any other. The force follows from
the elements outside. Such metal may not touch other metal. It has a permeability, no curve.
A current that begins or ends inside the room is refused beside it: its way on leads through all of the room, that metal too. Round metal of a radius of 5 skins gets 10 % too
little resistance; the term `1 / (2σa)` for that is not in it, as faces do not tell their curvature. A coat of the thickness `d` on
a body without currents has `Y = σd` and the same field on both sides. That holds up to a third of a skin and for metal that is not
magnetic. A coat that reaches two flat ends of the room is closed there.

**Chopped currents** (`electro/chopped.rs`). Wave `n` = 1, 3, 5, ... of a square of the height `I`, whose edges take the part `r` of the period:
`4I / (√2 πn) · sin(πnr) / (πnr)`. The field is solved for the waves 1, 3, 5, 9, 17, ... with all coils and circuits; between them the heat of
each element is a power of the frequency. It ends when the last ones add less than 5e-4. Refused are iron with a curve but no steady
current, the loss of ferrite, and coils out of step by other than 180°: there the waves do not add up.

Known answers: a coil behind a resistor, two coils with mutual inductance in both ways, a bar in a slot and a plate by their skins,
a coat before a conductor, and a square current in a round wire against Bessel functions.

Not computed: the field on both sides of a sheet thicker than a third of a skin, sheets of iron as faces, coats in electric fields.

## Iron and magnets as they are

`crates/kangal-electro/src/magnetic/laws/`. Every law is `H = grad w(B)` with an energy `w` that is a bowl. So its slope
`dH/dB` is a symmetric 3 x 3 tensor without a way down, Newton's steps lead down, and forces do not depend on the way
taken. Shorter ways, such as two permeabilities read at `|B|`, have no such energy and are not used.

* **A stack** (`stack.rs`), steel part `F`: along the sheets `H` is the same in steel and gap, through them `B` is. The flux
  density `y` in the steel solves `F y + (1 - F) μ0 H(y) = B`. For straight steel that is `F μ + 1 - F` along and
  `1 / (F / μ + 1 - F)` through. A curve is that of the steel itself, so `F` counts once. Full iron is judged by `y`.
* **A grain** (`grain.rs`): flux densities with the same energy lie on an ellipse through the points where the two curves
  hold it (F. Martin and others, IEEE Trans. Magn. 2014). A pair of curves that leaves no bowl is refused when it is read.
  Steel that is worst near 55 degrees cannot be shown.
* **A magnet** (`magnet.rs`) with a coercivity of the polarization `Hc`: `B = Br + μ0 μ H - D exp(-(H + Hc) / s)`,
  `D = Br - (μ - 1) μ0 Hc`, so that nothing is left of the polarization at `-Hc`; `s` is 0.025 `Hc` unless typed. The bend is a shape
  of ours, not one of a standard. Across its direction it is a line. Without a coercivity all of it is a line.
* **What a magnet lost** (`given.rs`). Each element has one number, the part of its remanence that is left. In a field that is stronger
  against it than any before it runs on the curve, else on the line back from the strongest one. The number is set at the end of a
  solved state only: a step of Newton's method may go too far, and that would stay. It is kept as a part, so it holds at another
  temperature too, where the curve of that temperature takes over below it. With other currents before, all states are gone through twice;
  if the second round still takes more than 0.1 %, that is said. Slow loss over weeks is not in it.
* **A field from outside** `B0`: unknown is only what the bodies add, `∫ (H(B0 + curl A) - B0 / μ0) · curl v = ∫ J · v`. In air
  nothing is left of the load, and the open outside acts on `A` as ever. `B0` has to fit the flat sides. The shielding factor
  counts the elements of the room that cannot be reached from its round side.

**Forces** follow as above, with the stress `H B - w` where `w = ∫ H dB`.
**Inductances** are the slopes of the flux through the turns at the currents there
are; without iron with a curve they are the usual ones.

## What the result says

* How much of its coercivity the field against a magnet uses, in the middle of the
  elements. From 0.7 on it warns. The 0.7 is a rule of ours: compare with the curves of the data sheet.
* What each magnet has left, in the mean and at the worst place, the volume beyond the knee (a tenth of the remanence gone), and a
  picture of it.
* The flux density in the steel of a stack beside the mean one, and how well a closed body shields.
* Resistance with steady current, and the heat it makes.

## Limits

* Steady currents only: no eddy currents, no iron losses.
* Magnets have one temperature for each study, not that of the place; curves of a data sheet point by point, as AlNiCo needs
  them, are not taken. The machine study does not follow what a magnet loses. Iron has no memory.
* Flux through sheets that changes drives currents in them, which no study computes.
* Pictures show skins only.
* TEAM problem 13 (thin saturated plates with a gap of 0.5 mm) is not among the
  reference problems: it needs the mean flux density of a section, which no result
  gives yet.

## Tests of the magnetic field

Engine: `crates/kangal-electro/tests/magnetic.rs`, `flow.rs`; solids:
`crates/kangal-analysis/src/electro/magnetic_tests.rs`. Closed forms in `kangal-verify`:
`long-coil`, `wire-pair`, `iron-in-a-coil`, `ball-magnets`. Laws against numbers worked out apart: `laws/tests.rs`. Window:
`crates/kangal-commands/tests/analysis/session_magnetic_tests.rs`.

# Alternating Field

`crates/kangal-electro/src/magnetic/alternating/`, `crates/kangal-analysis/src/electro/alternating.rs`,
`losses.rs`, `crates/kangal-model/src/analysis/forms/alternating.rs`,
`crates/kangal-cmd-analysis/src/forms/alternating/`. Bodies, mesh and room are those
of the magnetic field.

## What the user says

* **Frequency** of the pictures and the numbers, and if wanted curves of resistance,
  inductance and heat over a range of frequencies. Currents are effective values, each with the degrees it runs
  ahead of the others.
* **Alternating Coil**, **Alternating Current In** and **Out** as with steady
  currents. A metal body without any of them gets the currents the field drives in
  it; a closed ring needs no load either.
* **The wire** of a coil: so thin that it loses as with a steady current, or round, with the
  diameter of a strand and the strands of a turn. The part of the section that is metal
  then follows from the turns.
* **No Eddy Currents** on a face of a body of sheets, strands or powder, or of ferrite or
  powder with the three numbers of its data sheet.
* A metal needs a resistivity beside its permeability or B-H curve.

## The equations

`curl (ν curl A) + jω σ (A - Σ u e) = J`. In metal `E = -jω (A - Σ u e)` with no
other potential, so `A` has its full space there: edges, faces and, of second
order, the gradients along the edges, which carry the charge at the faces. Outside
the tree of the steady field is used, each piece of metal counting as one node.

* **Solid conductors.** `e` is the field of 1 V between the ends or once around the
  ring; only its voltage counts, not its shape, since `A` takes up any gradient.
  Current and voltage are bound by one equation for each conductor, solved after
  the large system.
* **Ends** have one voltage each (`A × n = 0`). On a flat end of the room the current
  goes on as in a mirror. Inside the room it goes on through all of it by a
  potential, and leaves the end as the steady current does, so that at a low frequency
  the inductance is that of the steady field; how a current parts among several ends
  inside the room is not known beforehand, so that is refused.
* **A slice.** Metal that leads from one flat end to the other without a Current In
  carries no current in all. In a room open around it an even `A` along the slice with
  the same voltage on every conductor changes nothing, so `A` is held to 0 along one way
  on the round side: from there voltages count. Without that the equations are singular,
  and resistance, inductance and heat are arbitrary.
* **Iron with a curve** is straight in each element, `ν = 2 w(B̂) / B̂²`: as much
  energy at the peak as the curve has. Found in rounds, each a new factor.
* **On top of a steady current** of the coils: the steady field is solved first, and each element keeps the slope `dH/dB` it has there,
  a tensor. The inductance is then the slope of the flux, not flux over current. Around a steady field iron runs on small loops, whose
  slope is less than that of the curve near its knee.
* **Sheets**: `σ (ω d B)² / 12` with the effective flux density, for sheets thinner
  than the skin and flux along them.
* **Solving.** A complex symmetric factor; when it does not fit into the memory,
  conjugate gradients without conjugates (H. A. van der Vorst, J. B. M. Melissen,
  1990) led by the factor of the edges and the diagonal.

### The wire of a coil

`alternating/wound.rs`. The field is computed with the current spread evenly over the coil.
A round strand of radius `a` then loses more in two ways that do not disturb each other, the
one being even and the other odd across it (J. A. Ferreira, IEEE Trans. Power Electron. 9
(1994) 127):

* its own field crowds its current: `R / R0 = Re(k a J0(k a) / 2 J1(k a))`, `k = (1 - j) / δ`;
* the field `H` of all others drives currents in it, by length
  `ω μ0 π a² L (2 H² across + H² along)` with `L = -Im(J2(k a) / J0(k a))`; for wires far
  thinner than the skin that is `σ ω² B² d² / 16` in each mm³ of metal.

The second one follows from the field of an endless wire in an even field:
`A = C J1(k r) sin φ` inside, `μ0 H (r + D / r) sin φ` outside, both with the same slope at
the face, so `D = a² J2 / J0`. The quotients come from their continued fraction, which holds
for wires of any thickness. The field is that of the elements, so gaps, cores and other coils
count; layers need not be typed (C. R. Sullivan, IEEE Trans. Power Electron. 14 (1999) 283,
uses the squares of a field in the same way). `Z` gets the same loss as a resistance, also
between two coils. Left out: what the currents in the strands do to the field around them, and
unequal currents in strands that are not twisted. From three skins on the result says that the
heat is a rough estimate.

Without the wire the heat is the steady one; the result then names the diameter up to which a
round wire makes less than a tenth more in this field.

### Ferrite and powder

`p = p0 (f / f0)^α (B̂ / B0)^β` (C. P. Steinmetz, Trans. AIEE 9 (1892) 3), typed for 100 kHz
and a peak of 200 mT; `B̂` is the long half axis of the ellipse the flux density draws. It is
heat of the body, not resistance of the coils, as with sheets.

### Over the frequency

The mesh and the drives are made once, the field anew at each frequency. The table has the
size of the elements over the skin at each, and the result says from where on it is too large.

`Z_kl` is the voltage at winding `k` for 1 A in `l`. The heat in solid metal has to be
the real part of `Σ I* Z I`; the difference is `balance` and is reported above
0.1 %. Forces are means over time.

## Is the mesh good enough?

`δ = √(2 / ω μ σ)`. The size of the elements across the skin, taken along the flow of
energy `Re (E × H*)` into the metal, over `δ`, both as means weighted by the
heat, is good up to 1 with elements of second order and up to 0.5 with those of
first order; from twice that on the heat is not to be trusted. These limits are a
rule of ours. For a field that falls off as in a flat skin the error of the best
approximation in the element is about `(√2 h/δ)⁴ / 720` of the heat with second
order and `(√2 h/δ)² / 12` with first order. The window says the size to set.

## Into a study of heat

The result keeps the tetrahedra that make heat with W/mm³ each, and the heat of the
wires of coils; `docs/design/heat.md`, "Heat from losses".

## Limits

* Sines only: full iron distorts them, which is not seen. No
  hysteresis, no magnets, no motion.
* The loss of ferrite is for a sine about 0: other waves are not computed, and what a steady field on top adds to it is
  not either. Stacks and magnets are not offered here. Foil and flat wire in a coil are not either; draw them as solid metal.
* Flux across a stack of sheets drives currents in their plane; that is not
  computed.
* Thin layers at the faces are not made with a room around: in iron at high frequency
  the sizes that are needed can be out of reach, also for a mesh that refines itself.
* The field is not computed again with the temperatures it causes.
* No reference problem covers iron with a curve at a frequency.

## Tests of the alternating field

Engine against closed forms of flat layers, the winding of round wire against P. L. Dowell
(Proc. IEE 113 (1966) 1387): `crates/kangal-electro/tests/alternating.rs`;
solids: `crates/kangal-analysis/src/electro/alternating_tests.rs`. `kangal-verify`:
`wire-at-high-frequency`, `rod-in-a-coil`. Window, with the way into a study of heat:
`crates/kangal-commands/tests/analysis/session_alternating_tests.rs`.
