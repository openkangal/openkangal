# Design note: electromagnetic waves

Waves in closed spaces, through ports, out of antennas and into bodies; the matrix of conductors;
lines, filters, radio links and first sizes of antennas by formula. Fields that do not change, or slowly, are in
[electro.md](electro.md). How a kind of study is described:
[../patterns/study-kinds.md](../patterns/study-kinds.md).

| Part | Where |
|---|---|
| Edge elements | `crates/kangal-field/src/edge/` (shared with the magnetic field) |
| Equations, ports, resonances, far field, files | `crates/kangal-waves/src/` |
| Lines, filters, links, first sizes by formula | `crates/kangal-waves/src/lines/`, `filters/`, `links.rs`, `first/` |
| Near field, phase centre, power by mass | `crates/kangal-waves/src/far/{near,centre}.rs`, `tissue.rs` |
| What is done with tables of ports | `crates/kangal-waves/src/networks/`, `touchstone.rs` |
| From solids to the mesh and back; matrix of conductors | `crates/kangal-analysis/src/waves/` |
| What the studies ask for and give | `crates/kangal-model/src/analysis/forms/waves/` |
| Commands, texts, help, icons | `crates/kangal-cmd-analysis/src/forms/waves/`; `commands/lines/`, `modules/lines.rs`, `lines_more.rs`; drawing: `crates/kangal-cmd-part/src/commands/antenna_layout.rs` |

Units inside: mm, s, V, A, W. A wave number `k` in 1/mm stands for the frequency.
All that swings goes with `exp(jωt)`; fields are amplitudes, powers means over a
period. The window shows GHz, kV/mm, kA/m and W/m².

## What the user says

* **Materials.** A body whose resistivity is at most 1 ohm mm, or a metal without
  one, is metal: no wave gets into it, its skin loses power. All others need a
  relative permittivity; loss tangent and relative permeability count when they
  are given. What is taken for granted is said in the notes of the result.
* **Space.** Bodies of air or insulator are space for waves. So is a hollow that
  metal closes on all sides, though no body stands for it. In a closed study the
  outside of everything is metal unless a Wave Wall or a port says else.
* **Wave Port**: the flat end of a guide or line that goes on as it is. **Gap Port**:
  a source with a resistance between two conductors at the rim of a small face.
* **Wave Wall**: a face is a metal, a wall the electric field runs along, or an open
  end. Between two bodies of space metal is a sheet without thickness. There it can also be
  a film with a resistance, a thin foil, or a resistor, coil or capacitor.
* **Wave Material**: a body's values follow the frequency or differ along X, Y and Z.
* **Body in a Wave**: a plane wave from far away meets the bodies.
* **Pattern in a Wave**: the bodies are one cell of a pattern without end.
* **Antenna**: open room all around; at the low end along each axis there can be
  a plane of symmetry or an endless plane of metal.

## Edge elements

The unknowns are values along edges, on faces and gradients (J. C. Nédélec, Numer.
Math. 35 (1980) 315; J. P. Webb, IEEE Trans. Antennas Propag. 47 (1999) 1244):
6 in an element of first order, 20 of second. What runs along a face is the same
from both sides, what stands on it may jump, as the laws want it. Elements have
straight edges: on curved faces the error of the shape falls with the square of
the element size.

## The equations

`∫ 1/μ curl E · curl v - k² ∫ ε E · v + j k ∫ (Z0/Zs) E · v = 0` with
`ε = ε' (1 - j tan δ) - j Z0 / (ρ k)`. A metal has the surface impedance
`(1 + j) √(k Z0 μ ρ / 2)`, times a factor for its roughness. The matrix is a sum of
few fixed matrices times functions of `k`. It is complex and symmetric, and solved
by one factor (`kangal-linsolve`); what is left of the equations is checked.

**Faces** (`faces.rs`). Metal that is rough or has a coat follows the frequency by a law of its own, so it
gets a matrix of its own; so does each kind of sheet. A coat of thickness `t` over `Z2`: `Z1 (Z2 + Z1 tanh γt) /
(Z1 + Z2 tanh γt)`. Rough: E. Hammerstad, O. Jensen (1980) by the height, or the balls of P. G. Huray (2010); both factors
are put on the whole impedance. A sheet with the admittance `Y` of a square adds `j k ∫ Z0 Y E · v`, once for both
sides. A foil has `2 tanh(γt/2) / Z`: what it takes in is right at any thickness, what gets through while
it is thinner than a third of its skin; the notes tell when it is not. Parts of a circuit have `Y = l/(w Z)` with the
way `l` and the width from the area.

**Materials over the frequency** (`spread.rs`). Each has a matrix of its own times `-k² ε(k)`, so a sweep stays
one of few matrices. Even loss: A. R. Djordjević and others (2001), from 1 kHz to 1 THz. One frequency at which
the parts stop turning: P. Debye; water: H. J. Liebe, G. A. Hufford, T. Manabe (1991). All obey the tie between
permittivity and loss, which a fixed pair over a wide range does not; the notes tell when it is used. The factors of the
permittivity along X, Y and Z are inside the matrix.

**Open room.** Waves die out in a layer in which the distance from the middle is
stretched into the complex numbers (W. C. Chew, W. H. Weedon, 1994; F. L. Teixeira,
W. C. Chew, 1997). It does not follow the frequency, so that a sweep keeps its few
matrices. The layer is 0.3 of the longest wave length deep; behind it stands a
condition of first order.

## Ports

On a port the field along it has a known shape and an unknown strength. The shapes
of a guide are the solutions of its section (J.-F. Lee, D.-K. Sun, Z. J. Cendes,
IEEE Trans. Microw. Theory Tech. 39 (1991) 1262). With one filling they are found
once and follow the frequency by formula; with several they are found at each. The
shape of a gap is the field of 1 V at rest between its two conductors.

## From ports to scattering parameters

With strength 1 at one mode and 0 at the others the solution gives a column of the
admittances; with `y` over what each mode refers to, `S = (1 - y)(1 + y)⁻¹` (K.
Kurokawa, 1965). A line refers to its own impedance or a given resistance. A mode
below its cut-off gets no wave and is told.

**Seen another way** (`kangal-analysis/src/waves/seen.rs`), after the fields are known. A plane `l` further in:
`S_ij e^(γi li + γj lj)`; it takes the loss of the piece away too. Two ports as a pair: `M S Mᵀ` with `(a - b)/√2` and
`(a + b)/√2`; what turns from one into the other always stands beside it. Both refer to the same resistance, else it
is refused.

## Sweeps

The field is a smooth function of the frequency. The equations written for a mixture
of a few solutions are tiny and give the parameters at all other frequencies,
resonances included. New solutions are taken where the answer changes most; each is
compared with what was foretold there, and that difference is the error the result
tells.

## Resonances

`∫ 1/μ curl E · curl v = k² ∫ ε E · v` also has every gradient as a solution with
`k = 0`. Edge elements hold them exactly, so they do not spread into false
resonances, and they are taken out of every vector. Losses are worked out from the
field without them: `Q = 2π` times the energy over what is lost in a period.

## A mesh that refines itself

As for the other fields: [electro.md](electro.md), "A mesh that refines itself". The rule of a
quarter of the wave length (a twelfth when linear) stays the largest size; the resonator takes
the wave length from the resonances of the mesh before. The range of frequencies, the
pictures and the pattern are computed on the last mesh only.

## Antennas

The fields on a surface around the antenna act as currents whose waves far away are
plain sums (S. A. Schelkunoff, 1936; C. A. Balanis, Antenna Theory, chapter 12);
planes of symmetry and of metal add mirror images. Directivity compares with the
power sent, gain with the power taken in, realised gain with the power that comes.
What is neither sent nor lost is told when it is more than 5 %.

Ports can be driven together: the fields of the ports, solved once each, are added with the square root of
their part of the power and their phase. What goes back at a port is then that with what the others send
into it.

The field is taken apart along a direction and across it by the third definition of A. C. Ludwig (1973), or into
its two turns, seen the way the wave goes. How alike the signals of two ports are is worked out from their fields in all
directions (R. G. Vaughan, J. B. Andersen, 1987), so it also holds with losses, for which the short
way over the scattering parameters (S. Blanch, J. Romeu, I. Corbella, 2003) does not.

## Rows of antennas

`crates/kangal-waves/src/far/array.rs`. The pattern of one antenna times that of the row (Balanis, chapter 6), with phases that
steer the beam and, when asked for, the drives of C. L. Dolph (1946) for side lobes that are all alike. The directivity comes
from the power of the product in all directions; the gain has the efficiency of the single antenna. What neighbours do
to each other is left out, which the result says. A second beam is told when the antennas are too far apart for the direction.

## Near an antenna, and where it stands

The same currents give the field at any place outside of their surface: each piece is a small electric and a small
magnetic dipole, near and far (Balanis, chapters 3 and 4). Inside of the surface the sum is 0, which a test uses. Places
nearer to it than an element, or behind a plane, are left out and counted.

The phase centre is the place from which waves would have the phase the field has, by least squares with the power as
weight, over a cone about the strongest direction that is widened ring by ring so that no turn is missed. What is left
is told; above 10 deg there is no such place.

## People nearby

`crates/kangal-analysis/src/waves/tissue.rs`. Bodies that lose power and have a density: power by mass in an element, and its
mean over cubes of 1 g or 10 g along the axes. The elements are filled into cells of at most 1 mm that keep power and mass;
around each cell a cube grows until it weighs enough. One with more than 10 % air is taken with a side on the skin
instead. This is near to the rule of the standards, not the same, and the result says so.

Power through the skin is the mean over 4 cm² of the normal flow, `c* H c` in the drives `c` of the ports. With the size of each
drive given its phases are turned one by one from 20 starts; with the sum of the powers given the worst is the largest
eigenvalue of `H`.

## What a device sends

`crates/kangal-analysis/src/waves/emission.rs`. Each frequency is solved; the largest field in any direction at the distance, effective,
`√(Z0 U) / d`, twice that over ground. A voltage of pulses is taken by the lines that bound its parts (C. R. Paul, section 3.2), so
the field is a bound, not a value. No limit of a standard stands in the program: the user types it.

## Ready antennas

Antenna in Part Design draws first sizes: patch and horn after Balanis, chapters 13 and 14, rows of rods as P. P. Viezbicke
measured them (NBS Technical Note 688, 1976), dipole and small loop. The horn is drawn as the air inside of it.
They are where a study begins.

## Links

Radio Link: H. T. Friis (1946); two ways over flat ground; M. Hata (1980) for towns, only where the law was made for; inside
buildings Recommendation ITU-R P.1238-10.

## A wave from outside

`crates/kangal-waves/src/incoming.rs`, `crates/kangal-analysis/src/waves/body.rs`. In the bodies and the elements
that touch them the unknown is the whole field, further out what the bodies send back. Where both meet the known
wave, put on the edges and faces of the mesh (`edge/laid.rs`), is the source: of a function with the whole field
`-Σ a_ij E_j` over those without it, and `+Σ a_ij E_j` the other way round. The layer takes in only what leaves. Areas
are powers over what the wave brings to a square; the echo is `4π r² |Es|² / |Ei|²`. What is sent and taken in must
be what is missing straight behind the bodies (the optical theorem), and is told when it differs by more than 2 %.

## Heat

A solution keeps where power is lost: in the elements of bodies and on the skin of
metal. A Steady Heat study or Heat over Time takes it from its first picture, times a factor, and
every body gets exactly the power it has here. Of a Resonator study that is the first
resonance with the energy asked for, else the wave into the first port. The
temperatures do not change the wave. What is lost in metal no body stands for warms
nothing.

## Conductor Matrix

Capacitances are those of the Electric Field study, resistances and inductances those
of the Magnetic Field study with 1 A in each conductor. A slice with two conductors is
a line: `Z = 1 / (c √(C C0))` with the capacitance `C0` without insulators. Join Conductors
wires them afterwards and writes a circuit file: [electro.md](electro.md), "Conductors joined".

## Lines and filters

* Microstrip: E. Hammerstad, Ø. Jensen (1980), with the dispersion of M. Kirschning, R.
  H. Jansen (1982). Stripline: S. B. Cohn (1954), H. A. Wheeler (1978). Coaxial line: exact.
* Filters: G. L. Matthaei, L. Young, E. M. T. Jones, chapter 4. The circuit made of the
  elements is computed again, also with coils and capacitors that lose something.
* Wires: exact. Strip with ground beside: G. Ghione, C. Naldi (1984). Two strips: M.
  Kirschning, R. H. Jansen (1984) on a board, S. B. Cohn (1955) between planes. All without
  thickness and at low frequency; the formulas on a board were held against charges on strips
  and are within 0.4 %.
* Answers with zeros (W. Cauer; Chebyshev's second) and the flattest delay (W. E. Thomson 1949)
  are found by their poles (`filters/steep.rs`). The ladder is taken off the admittance
  `(E + F) / (E - F)` part by part (`ladder.rs`): at each frequency without passage a capacitor
  across, then a coil and a capacitor side by side. All orders of the zeros are tried; when none
  gives positive parts there is no such ladder, which is said (flat below with 40 dB from order 7
  on, for one). A band makes two traps of each.
* Many circuits (`spread.rs`): 4000 with parts evenly off, counted; the same numbers each time.
* Filters of lines (`on_lines.rs`): wide and narrow pieces, half waves beside each other (Cohn
  1958), divider and couplers from the admittances of their arms.
* Coupled resonators (`coupling.rs`): polynomials after R. J. Cameron (1999, 2003), poles by
  Aberth's way, all resonators side by side first and then turned into the folded form.

## Tables of networks

* Another reference: `S' = A^-1 (S - G)(1 - G S)^-1 A` with `G = (R' - R)/(R' + R)` and
  `A = 2 sqrt(R R')/(R + R')`. No impedance is formed, which need not exist.
* One behind the other and fixtures taken out by the matrices of waves. When the fixture's
  matrix makes an error count over a thousand times, it is said.
* Two tables meet on the frequencies of the coarser one, in their common range. Between two
  samples the turn of each entry is taken off before the straight line.
* Held to what goes in: the singular values over 1 are set to 1 (one-sided Jacobi).
* Poles (`networks/poles.rs`): B. Gustavsen, A. Semlyen (1999), with the common numbers taken out
  of each entry first. Where the model sends out as much as goes in follows from the eigenvalues of
  S. Boyd's matrix, so nothing between the samples is missed. The poles judge a table;
  moving them so that a run in time may take it is left out, as no run takes one yet.
* Along a line: the answer to a step, faded with a Kaiser window of 6. Behind the first strong
  change it is off by what that took; peeling layer by layer is left out.
* References that are complex or differ by port are not read: for complex ones two definitions
  exist.

Left out: noise circles, filters of hairpins and combs, evening out a delay, two bands on one port,
tuning a field model by a circuit.

## Patterns without end

`cell/`: a box whose sides across X and Y are not there. A plane wave with the wave number `K` along
the pattern gives every cell the field of the one before times `exp(-j K · a)`, so the unknowns of
the far sides are sums of those of the near sides times such factors: `x = P x'`.

* **Twins** (`twins.rs`). An edge or a triangle of a far side reads its values off the near side as a
  known field is laid on edges, piece by piece, so the two meshes need not be alike; the triangles
  take the curl only, so that gradients stay gradients. Rows that are
  shifted change only where it reads. Metal at a near side holds the far one at 0; at a far side
  alone it is refused.
* **Equations**: `Pᴴ (S - k² M) P` with the matrices of all other studies. They are not symmetric, but
  their structure is: `Analysis::factor_general`. Each frequency and angle is solved in full.
* **Ends** (`orders.rs`). The waves that fit the pattern are `K + p b1 + q b2`, two fields each. Those
  that run away, and those of which over 1 % is left at the end, take what comes there with
  their admittance `y`. With `Z = A⁻¹ q*`, `G = qᵀ Z` and `D = j k y` the waves that leave are
  `S = (1 + G D)⁻¹ (G D - 1)`: a small system, so the large matrix keeps its few entries. Without a
  loss the parts add up to 1 on any mesh: that proves ends and phases, not the mesh.
* **An even material** (`stuff.rs`): D. R. Smith and others, Phys. Rev. B 65 (2002) 195104, from what
  comes back and goes through, straight on. The branch follows from the lowest frequency.
* **Room**: half a cell above and below, a tenth of the longest wave at least; the cell has four
  elements over its longer side at least.

Left out: an antenna as the cell (a row of coupled antennas), as no value to hold it against has been
run; two layers of different cells.

A band from one run over time, and cables: [waves-over-time.md](waves-over-time.md).

## Limits

* A resonator has to be closed, and its losses small.
* Metals are thick against the skin depth, but for a foil. A foil about as thick as its skin or thicker,
  with a field of its own on each side, is not there; nor are ferrites, whose waves differ by their way, and tables of
  values over the frequency.
* The permeability is the same in every direction. A material with directions or a sheet must end before a Wave
  Port; one that follows the frequency is refused in a resonator.
* A port with several conductors gives the modes of its section, not one wave for each conductor.
* A wave from outside is a plane one through empty space; the mesh of that study does not refine itself.
* The near field cannot be taken as the source of another study, nor written to a file with its phases.
* Power by mass and what is sent at a distance need the antenna without planes of symmetry; the first is steady, not a mean over minutes.
* A helix is not drawn.
* Patterns are flat over X and Y, met from +Z through empty space; their mesh does not refine itself.
* A Wave Port stands at the outside of the space and is flat.
* Rows of antennas: no coupling between them, and all alike, also at the ends.
* The antenna is a few wave lengths large at most: the mesh ends at 100 000 nodes. What a
  large body around it does: [waves-on-bodies.md](waves-on-bodies.md).
* Resistances and inductances of the matrix are those of steady currents: no skin
  effect.
* Pictures show skins only; the pattern is drawn in three planes, not as a body.

## Tests

Closed forms in `crates/kangal-waves/tests/`: box and round cavity, cut-off, coaxial line,
dipole; sheets, foil, water and rough metal in `materials.rs`; the patch antenna of a book and the echo of a
ball of metal (`incoming.rs`) with `--features slow-tests`. Patterns (`cells.rs`): a slab at an angle, a
grooved plate against coupled waves, thin strips against an exact sum. Near fields, tissue,
links and first sizes: beside their code. Solids:
`crates/kangal-analysis/src/waves/tests.rs`. Closed forms in `kangal-verify`:
`round-cavity`, `coaxial-line-wave`. Window:
`crates/kangal-commands/tests/analysis/session_waves_tests.rs`.
