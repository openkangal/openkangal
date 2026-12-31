# Sound

`kangal-sound` computes the pressure that swings in a still fluid: air, water, gas or oil. It has
no solid and no document; `kangal-analysis::sound` gives it the spaces and the swinging skins of
parts, the kinds of study ask for it. Four questions:

| Question | Module | Method |
|---|---|---|
| At which frequencies does a space ring? | `resonances.rs` | finite elements, lowest modes |
| How loud is it in a space with walls, mouths and sources? What does a silencer keep back? | `room.rs`, `silencer.rs` | finite elements at each frequency |
| How loud is a swinging part in the open? | `radiation/` | boundary integrals over its skin |
| How do a part and the fluid it holds swing together? | `together/` | finite elements of both, joined |

All values swing as `Re(p e^(jwt))`; amplitudes are peak values, levels are formed from the root
of the mean square. The engine takes any consistent units; the program uses t, mm, s and MPa.

## The space inside a part

`kangal_kernel::inner_space` makes the space a solid of its own. Without openings it is every void
of the solid. With them the program walks over the inner faces from the holes of the picked faces
and closes the holes by caps; reaching the outer edge of a picked face means that a hole was not
named, and that is an error, not a guess. Several bodies are united first, so that a housing and
its lid enclose a space; the history of the union says on which faces of which body a face of the
space lies, so walls are picked on the part. A body that *is* the space (drawn as such) is taken
as it is.

## Studies

They are described kinds ([../patterns/study-kinds.md](../patterns/study-kinds.md)) on a mesh of
their own; what they share (medium, space, openings) stands in `forms/sound/mod.rs` on both sides.

* **Room Resonances**: the lowest resonances with their shapes. The first mesh has the usual
  size; when the highest resonance has less than the good number of elements in its wave, a second
  one is made with the size it needs, up to 60 000 elements. No material is needed: the walls are
  rigid. At an open hole the pressure is zero; the end correction of 0.6 (free) to 0.85 (in a wall) radii
  is told and not added.

* **Room Sound**: sources, absorbers, holes, endless pipes and microphones are loads of the
  study. The elements follow the highest frequency (six of the wanted size in its wave, since the
  longest edge is longer than the wanted size). Curves have all frequencies, pictures only a few:
  each picture holds three values at every node, so they are taken at the peaks of the mean level.
  One wave that comes in and one endless pipe, and no other source, make a silencer; the loss is
  then worked out for a wave of pressure 1 and all pressures are scaled to the wanted one. The
  loss of the medium starts at 0.002, as without any a resonance has no end.

* **Sent Sound** takes a Harmonic Response study as its input (`SWINGING`). The stored fields of that
  case hold only the largest swing of each place, so its modes are worked out again on the same
  mesh and its sweep is run through (`engines/response/sweep.rs`); no arrays are handed over. The
  skin gets triangles of its own (`kangal_analysis::sound::skin_mesh`), as large as the waves allow
  and at most about 6000; each takes the motion of the body at its middle. The equation of the
  outside is solved once more at the frequencies of the pictures, for the pressure on the skin.
  The ball of the pictures lacks an eighth, so that the part is seen. A floor or the surface of a
  liquid is square to an axis; in a wall only the faces named as sounding are taken.

* **Filled Part** runs on the mesh of the study, with a mesh of its own for the filling. A
  level cuts the space with a plane; what is above the liquid is left out. The free surface has no
  pressure, or sloshes when asked for, which puts many slow waves before the motions of the walls.
  The empty part is computed once more for its lowest frequency. Pictures show the bodies: their
  motion, and the pressure on the nodes the filling touches, so a cut shows it. The walls of the
  space must lie on bodies that take part; how much of them does is checked.

* **Flow Noise** and **Judged Sound** have notes of their own:
  [flow-noise.md](flow-noise.md), [heard-sound.md](heard-sound.md).

* **Sound on a Body** and **Sound Through a Panel**: see "Sound from outside" and "Through a
  panel" below.

## Finite elements

The space is a mesh of tetrahedra (Tet4 or Tet10). With `K` of the products of the gradients of
the shape functions, `M` of the products of the functions and `B` of the same on a face, a wave
number `k = w/c` meets

`(K - k² (1 - j n) M + j k sum b B) p = f`,

with `n` the loss of the medium and `b = rho c / Z` of each border. A wall that moves into the
space with the velocity `v` gives `f = j w rho v` times its shape functions, a point source of
the volume flow `Q` gives `j w rho Q`, a plane wave `P` that enters gives `2 j k P` on a border
with `b = 1`, where the echo leaves.

### Resonances

`K p = k² M p` by the Lanczos method of `kangal-linsolve`, shifted because the even pressure of a
closed space has no frequency. That pressure, one for each connected space, is left out of the
answer. Where the space is wide open to the outside the pressure is zero; the air before a mouth,
which makes a pipe a little longer than it is, is then not counted: say a mouth instead.

### At given frequencies

The matrix is complex, symmetric and not definite. It is solved directly
(`simulation-core.md`, "Complex symmetric matrices"), and every solution is refined until its
remainder is below 1e-8 of the right side. Where a space without any loss rings exactly, no
answer exists; the error says so.

### Many frequencies

A curve needs hundreds of frequencies. The answer changes smoothly between them, so it is
computed in full at a few and combined from those at the others: the equations are projected on
the full solutions, and the frequency at which they are met worst is solved next, until all are
met to 1e-5 of the right side (a greedy reduced basis). While frequencies are chosen the
remainder is judged by its products with 16 random vectors; at the end it is measured in full.

The sound of a swinging part needs the same thing in another form. The part has sharp peaks,
but what one pattern of its motion sends out does not. The integral equation is solved for all
patterns at Chebyshev's places between the lowest and the highest frequency, five and one and a
half for each radian of phase over the size of the part, and polynomials give the rest. The size
of their last coefficients is the error that is told.

### Walls and mouths

| Border | `b = rho c / Z` |
|---|---|
| Rigid | 0 |
| Swallows the share `s` | `(1 - r)/(1 + r)`, `r = sqrt(1 - s)`: a real, hard wall |
| Impedance | as given |
| Layer of fibres or foam on a rigid wall | Miki's law from the resistance to a steady flow, trusted for `0.01 < f/resistance < 1` |
| Sheet with holes, wool by five numbers | see below; the wool is a layer on a rigid wall |
| Mouth with or without a flange | the free space before a piston; Levine and Schwinger's echo |
| Endless | 1: plane waves leave without an echo |

The share a table of a maker gives is often that of sound from all sides, which is larger than
that at right angles; the difference is on the quiet side.

### Narrow passages

In a passage of about a millimetre the air sticks to the walls and gives them its warmth. Averaged
over the section it behaves as a gas of another density and stiffness, both complex
(`filling.rs`): `rho_e = rho / F(w rho / eta)` and `K = kappa P / (kappa - (kappa - 1) F(Pr w rho /
eta))`, where `F` is the mean of the motion over that without rubbing, with the two Bessel
functions in a round tube and a hyperbolic tangent in a slit. The equations of a room keep their
matrices; only the factor of the mass and those of the borders and sources change with the
frequency. The passages themselves are not drawn: the whole space of a Room Sound study is one of
them, or full of them alike. Below ten layers `sqrt(2 eta / (rho w))` across they count.

### Wool and foam

A skeleton that stands still is described by five numbers: resistance to a steady flow, the part
that is open, the winding of the ways, one length for the rubbing and one for the warmth. They too
give a density and a stiffness, used for a whole space or for a layer on a wall
(`Z = -j Zc cot(k d)`). A skeleton that swings with the air is not computed.

### Sheets with holes

`Z = (j w rho (t / F + 0.85 d) + a R) / s` for holes of the diameter `d` in a sheet of the
thickness `t` that is open to the part `s`; `R = sqrt(2 eta w rho) / 2` is the rubbing on the
faces, counted `a` times, once for rounded rims, four times for sharp ones. Air of the depth `D`
before a hard wall adds `-j rho c cot(w D / c)`. Sound so loud that the air leaves the holes as a
jet meets more; that is not in it.

### Silencers

A wave of pressure 1 enters at the inlet, the outlet is endless. The transmission loss is
`10 lg` of the energy that enters over that which leaves. It means something only while plane
waves alone run in the two pipes; the frequency up to which that is so (half a wave over the
largest width) is given with the result.

## Into the open

Three ways lead out of the mesh: a layer that swallows all waves (perfectly matched), infinite
elements, or integrals over the skin. The integrals were taken:

* The space around a part has no mesh at all. The other two need one between the part and its
  outer border, a room of awkward shape around a housing with ribs, which the mesher would have
  to make for every part and every frequency range.
* Levels at a point ten metres away and the pattern of the directions follow from the same
  integrals, without a second step.
* A floor or a wall is a mirror and costs nothing.
* The price is a full matrix: its memory grows with the square and the time with the cube of the
  number of triangles. The skin for the sound is therefore a mesh of its own, as coarse as the
  wave length allows. 6000 triangles take 0.6 GB; more than the memory holds is refused.

Each triangle has one pressure and one velocity. Of the two forms of the integral equation, for
the pressure and for its slope, each fails at the resonances of the space *inside* the skin; the
second is added with the factor `j/k (x² / (1 + x²))²`, `x = ka/2`, `a` half the size of the part,
which is Burton and Miller's `j/k` for short waves and vanishes for long ones, where nothing rings
inside and the first form is the more exact. It vanishes with the third power of `k`: the pressure
in step with the velocity, which carries the power, is only the part `ka` of the whole. With a
factor that goes with `k` the error of the second form makes the power of long waves 8 to 10 % too
large on a ball of 320 triangles; with this factor it is below 2 %.

### The integrals

With `G = e^(-jkr)/(4 pi r)` four integrals over a triangle are needed at the middle of every
other one: `G`, its slopes along either normal, and both together. Farther than three sizes three
points do. Nearer, and on the triangle itself, they are turned into integrals along its edges.
With the height `h` of the point over the plane, `R` the distance to a point of an edge, `p` the
distance of the edge in the plane and `x = R - h`:

* `∫ G = sum ∫ p ds e^(-jkh) phi(kx) / (4 pi (R + h))`, `phi(u) = (1 - e^(-ju))/(ju)`,
* `∫ dG/dn = -sign(h) sum ∫ p ds e^(-jkh) (1 + jkh phi(kx)) / (4 pi R (R + h))`,
* the slope along the normal of the point from the gradient: its part in the plane is the
  integral of `G` along the edges times their outward normals,
* both slopes: `k² (n·m) ∫G - n · sum ∫ dl x grad G` (Stokes). On the triangle itself this is
  the finite part of an integral that has no value otherwise.

All are smooth; Gauss's rule with six points runs over pieces of the edge that grow with the
distance from the foot of the point.

### Large skins

Above 4000 pieces the full matrix is not made. The pieces are halved along their longest side into
groups of at most 48. Of two groups whose distance is at least the size of the smaller one, the
floor's image counted too, one does to the other what a short sum of columns times rows says,
found from a few of its own rows and columns to 1e-5 (adaptive cross approximation). As a sum can
look finished while a part of the block has not been seen, four rows far apart are looked at
before it counts as done; one that gets longer than half of the block is kept in full. The
equations are then solved step by step (GMRES) to 1e-5, helped by the exact solution of each small
group. Both the matrix of the pressures and that of the velocities are kept so. Memory and time
grow a little faster than the number of pieces, not with its square and cube.

### The push back

The sound presses on the skin that makes it. With `Z_ij` the integral over the skin of the
pressure pattern `i` makes for a velocity of one times pattern `j`, and `g_j` how far a force of
one moves the part along pattern `j`, the swing `w` with the fluid follows from that without,
`w0`: `w_j + g_j jw sum_i Z_ij w_i = w0_j`. The `Z_ij` are at hand from the few solutions of the
transfer, so this costs a small system at each frequency. The natural frequencies in the fluid are
those of the modal masses with `Im Z / w` added, read at the frequency found last; the sweep has
its close steps around these and not around the old ones. What is left out: modes the Harmonic Response
study did not take, which move under this pressure too. Take more modes when the fluid is dense.

### Sound from outside

A wave from far away meets a hard part that stands still. The part sends out what would stop the
wave on its skin, `v = -(d.n) p / (rho c)`, by the same equation; both together are the pressure on
it (`incoming.rs`). A sound from all sides is a number of waves spread evenly over all ways, 60 or
more, twice the square of the size of the part in radians; their phases are independent, so the
squares of their pressures add up. The study is Sound on a Body.

### Directions

`Radiator::at` gives the pressure at points, `far` the limit of pressure times distance for a
direction, `ball` a surface around the part to show the level on, `ring` directions around an
axis. Points inside the part are found by the solid angle under which they see the skin and are
refused.

## Together with what it holds

The displacements `u` of the part and the pressure `p` of the fluid meet

`Ks u = w² Ms u + L p`, `A p = w² (C p + Lᵀ u)`,

`A = K/rho`, `C = M/(rho c²)`, plus `B/(rho g)` on a surface that sloshes, `L` the wet faces. The
usual matrix of the two is not symmetric. Putting the second equation into the first, and `C A⁻¹`
before the second, gives

`[Ks 0; 0 C] x = w² ([Ms 0; 0 0] + [L; C] A⁻¹ [Lᵀ C]) x`,

symmetric on both sides and positive, so the same Lanczos method finds the modes with three
sparse factors. In a closed space `A` leaves the mean pressure open: `1ᵀ(Lᵀu + C p) = 0` (what
the walls leave, the fluid fills) is kept by all vectors instead.

The meshes need not match: each point of a wet face goes to the nearest point of the faces of the
part. Each mode says how much of its elastic energy is in the part: near 1 the fluid only adds
mass, near 0 the fluid rings. The part must be held. The fluid does not flow. It can start from the state of
a Static study: the stress there adds to the stiffness, so a pressure on the walls (that of the
filling, given as a load) makes them stiffer.

## Through a panel

Sound Through a Panel needs no mesh (`panel.rs`). An endless flat plate has the impedance
`j w m (1 - (f / fc)^2 sin^4 (1 + j e))` under an angle; `fc = c^2 / 2 pi sqrt(m / B)` is where its
bending waves run as fast as the sound. The part `1 / |1 + Z cos / (2 rho c)|^2` of the energy gets
through. From all sides it is averaged over the square of the cosine, to 90 or, nearer to what is
measured, to 78 degrees; the part where the panel is met along itself has steps of its own. Two
panels with a gap are a chain, square on only: in a slanted mean the gap would need its loss. Bands
hold the mean of nine energies, and `Rw` moves the curve of ISO 717-1.

## How fine

The length of a wave falls with the frequency, the mesh does not: above some frequency any mesh
gives numbers that mean nothing. `Fineness` counts elements in a wave length over the longest
edge.

| Elements | Too coarse below | Good from | Error of the wave length there |
|---|---|---|---|
| Tet4 | 6 | 10 | `(kh)²/24` = 1.6 % |
| Tet10 | 3 | 4 | `(kh)⁴/1440` = 0.4 % |
| Triangles of the skin | 6 | 8 | a few per cent of the pressure |

The study chooses the size from the highest frequency asked for, and says up to which frequency
the mesh is good. The errors of the phase add up over a long way: in a space of many wave lengths
take a finer mesh.

## Levels

20 µPa counts as 0 dB in air, 1 µPa in liquids, 1 pW for power. The A weighting is the formula of
IEC 61672-1; bands of a third of an octave have the exact middles of IEC 61260-1. Tones of
different frequencies add by their energies.

## What is verified

Unit tests against closed forms (`hand.rs`), and in `kangal-verify`: resonances of a box and of a
round pipe, a wave and its echo, an expansion chamber, a breathing ball at a frequency where the
space inside it rings, a piston in a wall, a plate under water.

## Not computed

Sound in a fluid that flows; waves so loud that they change the density of the fluid; loud sound in
the holes of a sheet; wool whose skeleton swings; a filling in a part of a space only; how a part
swings under sound from outside; panels of the size and the rims they have.

## Sources

* P. M. Morse and K. U. Ingard, Theoretical Acoustics, McGraw-Hill 1968: standing waves, balls,
  pistons.
* A. J. Burton and G. F. Miller, Proc. R. Soc. London A 323 (1971) 201: the two forms together.
* S. Marburg, J. Comput. Acoust. 10 (2002) 25: elements per wave length on the skin.
* Y. Miki, J. Acoust. Soc. Japan (E) 11 (1990) 19: porous layers.
* D. Y. Maa, J. Acoust. Soc. Am. 104 (1998) 2861: sheets with small holes.
* M. R. Stinson, J. Acoust. Soc. Am. 89 (1991) 550: narrow tubes and slits.
* Y. Champoux and J.-F. Allard, J. Appl. Phys. 70 (1991) 1975; D. L. Johnson, J. Koplik and
  R. Dashen, J. Fluid Mech. 176 (1987) 379: wool by its five numbers.
* L. Cremer, Akust. Z. 7 (1942) 81: panels and their critical frequency; ISO 717-1: the rated one.
* H. Levine and J. Schwinger, Phys. Rev. 73 (1948) 383: the mouth of a pipe.
* M. L. Munjal, Acoustics of Ducts and Mufflers, Wiley 1987: the chamber.
* M. Bebendorf, Numer. Math. 86 (2000) 565: short sums for blocks of integral equations.
* Y. Saad and M. H. Schultz, SIAM J. Sci. Stat. Comput. 7 (1986) 856: GMRES.
* F. E. Jones and G. L. Harris, J. Res. Natl. Inst. Stand. Technol. 97 (1992) 335: water, against
  which Kell's formula is tested.
* W. Marczak, J. Acoust. Soc. Am. 102 (1997) 2776; G. S. Kell, J. Chem. Eng. Data 20 (1975) 97:
  water.
* H. Lamb, Hydrodynamics, Cambridge 1932: water that sloshes or is moved by a plate.
