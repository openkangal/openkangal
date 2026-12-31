# Studies about a loaded state

Buckling, vibration under load and while turning, and wheels on one of their
sectors. Engine: `crates/kangal-fe/src/loaded/`, door:
`crates/kangal-analysis/src/structure/{buckling,turning,wheel}.rs`. Builds on
[simulation-core.md](simulation-core.md), "Modes", and
[mesh-connections.md](mesh-connections.md).

## Interface of the engine

All take a `Subject` (one part, joined parts, or a wave in a sector),
displacements of a static solution as `Prestress` for each body, and
`SolveOptions` (memory, `stopped`).

| Function | Gives |
|---|---|
| `buckling(subject, &BucklingRequest, options)` | `Buckling`: factors with shapes, `beyond`, `complete` |
| `loaded_modes(subject, &LoadedRequest, options)` | `LoadedModes`: frequencies under stress and turning, `Coriolis` |
| `Coriolis::whirls()` | the modes split by the turning, with their sense |
| `wheel_state(sector, options)` | static state of a wheel from one sector |
| `unlike_state(sector, loads, options)` | the same under loads that differ from sector to sector; `each_sector` gives displacement and stress |
| `wheel_buckling(sector, state, waves, count, following, density, options)` | load factors by the number of waves around |
| `lower_buckling(subject, &BucklingRequest, options)` | the same on the safe side where a pressed rim can move |
| `wheel_modes(sector, &WheelRequest, options)` | modes by nodal diameters, waves with and against the turning |

Errors (`LoadedError`) say who is to blame: `NotHeld` (restraints),
`Unstable` (the state itself), `BadInput` (in words).

## Buckling

`(K + Kd + f Kg) x = 0`: `K` the stiffness, `Kd` the stress that stays (dead
load, bolts), `Kg` the stress that grows with the factor `f`.

* Solved as `-Kg x = (1/f) (K + Kd) x`. `K + Kd` is factorised (or solved by
  iteration on a large single part); if it is not positive, the standing load
  alone makes the structure buckle: `Unstable`.
* `Kg` has both signs, so it cannot measure lengths as a mass does. The
  Lanczos method of `signed.rs` measures them in `K + Kd` and takes the
  eigenvalues from both ends: factors above zero, and below zero for the load
  turned round. Pairs of a square or round section are both found. Factors that
  were left out are looked for as modes are (`simulation-core.md`, "Modes").
* **Nothing buckles.** The other end of the eigenvalues crowds at zero, that is
  at endless factors. `beyond` is the factor at which the growing load would
  strain the material by 100 % (largest strain in the middle of an element).
  What lies beyond it is no answer and is not listed. An empty list with
  `complete` says: this load does not make it buckle.
* The displacement before buckling is taken as small and proportional to the
  load. Forces keep their direction. Pressures (even, given as a normal force, of a
  liquid, by place, from a flow, in a crack) turn with their faces: `Following`,
  below. A liquid's pressure keeps its value while the face moves up or down.
* What turns about an axis is pulled further out where it moves out:
  `Prestress::pull` times the mass stands in `Kg` and `Kd` beside the stress.
* Real thin shells buckle at a part of the computed factor: imperfections.

## Under load and while turning

`M u'' + 2 w C u' + (K + Kg - w² Mr) u = 0`, seen from the turning structure:
`Kg` stiffens (or softens), `Mr` is the mass across the axis (softening), `C`
the Coriolis matrix. `loaded_modes` leaves `C` out; `Coriolis` has it between
the modes found, and `whirls` solves the small problem that is left. It is
exact within these modes, so ask for about twice as many as you look at.

Every other study about a loaded state takes the softening from the state:
`Prestress::pull = sum w² (a aᵀ - 1)` over the lines a body turns about, made from
the loads in `structure/turns.rs`. That holds for Natural Frequencies, responses by
modes and by the full equations, parts filled with a fluid, and buckling. `Turning`
in `LoadedRequest` replaces it and brings `C` besides. Masses at points and spread over
faces are pulled too, and a point with moments of inertia meets
`-(sum I_m [e_m] T [e_m]ᵀ + sym(I T) - tr(I T))`, `T = sum w² a aᵀ`
(`coupling/softened.rs`): a flat disc is held upright, `w² (Iz - Iy)`. These studies
leave the forces of Coriolis out and say so.

* For a slender bar held at the axis the square of the frequency in the plane of
  turning is that out of it less `w²`; on a pin `r` beside the axis it is `w² 3 r / 2 l`.
* A motion nothing holds may only go along the axis or about it: there the pull and the
  softening cancel. Any other is refused (`turns::check_free`), and so is a response of
  a structure that turns and that nothing holds.
* A mechanism with bodies that bend has the term in its own equations
  (`kangal-motion/src/bending.rs`), a wheel on a sector by `Turning`.

A shaft that turns faster than its first bending frequency has no positive
matrix in this view although it is stable: `Unstable`. For shafts use
[rotor-dynamics.md](rotor-dynamics.md), which looks from outside.

## Wheels

A motion of a wheel of `n` equal sectors is a sum of waves with
`h = 0 ... n / 2` nodal diameters. One wave needs the sector twice (as real and
imaginary part), once for `h = 0` and `h = n / 2`; the cut faces are tied by the
equations in `sector.rs`. So a wheel with 12 blades costs a sector for the
static state and two sectors for each nodal diameter.

* A turn by one sector brings the low cut face onto the high one. Their meshes
  need not match, but the mesher makes them alike where it can
  ([mesh-turned-sides.md](mesh-turned-sides.md)). Nodes that all meet a node follow it; else the faces have
  equal averages over their common area, as a tie has them (`coupling/cut.rs`).
  The finer cut follows the coarser one, whichever side it is on: a coarse
  follower holds the nodes of a finer face less well (3.5 % against 0.8 % in
  the ring below). The choice is one for the whole cut. Cuts without element
  faces, or with edges bent so much that places on them are not found, are refused.
  Following the point under it leaves the nodes of a finer low face between
  them free: in a model of a turning ring with cuts meshed 2:1 its stress was up
  to 68 % off, with equal averages 0.8 %. A distance of more than 0.15 of an element is refused.
* Stress at the nodes: those on a cut count their elements in the next sector
  too, turned (`sector_stress.rs`), so both cuts say the same, and what the
  whole wheel says. A node on the axis has the mean over all sectors.
* When the two cuts move apart by more than a tenth of the largest
  displacement, the case is refused with that number. On a square plate with a
  square hole, cut along its diagonals, sound ties of coarse and unlike meshes
  stay below 5 %, those with every other equation missing come to 13 and 26 %,
  without a tie it is 150 %. That is a second line only.
* The stress is no measure of the tie. At a corner that is held, on the cut, it
  jumps by about the largest stress in a sound wheel (99 to 134 % on every
  mesh, also with cuts that match), and without a tie by no more (130 %).
* Loads and restraints are the same on every sector. Something must hold the
  wheel along and around the axis. Beds and springs (`Sector::springs`) turn
  with it, like a shaft in the bore.
* Uneven warming: `Prestress::uneven_strain` per node.
* `driven_diameter(order, n)` says which nodal diameter an engine order drives
  and which way its wave runs; `kangal_rotor::interferences` puts it together with
  the frequencies over the speed.

### Loads that differ

With `f_j` the load of sector `j` in its own axes and `t` a turn over `n` sectors
(`unlike.rs`):

`fa_h = 2/n sum_j f_j cos(h j t)`, `fb_h = -2/n sum_j f_j sin(h j t)`; for `h = 0` and
`n / 2` with `1/n` and no `b`.

Each wave is solved on its two copies, and `u_j = sum_h (a_h cos(h j t) - b_h sin(h j t))`.
Waves whose load is below 1e-12 of the largest are left out. Stresses are added up as
tensors, those on a cut with the elements of the sectors before and after, which are not
those of the same sector here. A strain of its own, as warmth, is in `h = 0` alone.

### Buckling with waves

The state before is alike in all sectors. For each `h` the pencil of "Buckling" is solved on
the copies of the wave, whose geometric stiffness is that of the one sector on each. Every
way of a pair comes twice and is given once.

### Pressure that turns with its face

`following.rs`: with `g1`, `g2` the ways of the face along its local coordinates the force
is `-p (g1 x g2)`, and minus its change stands beside the geometric stiffness:
`p sum N_a (dN_c/dr (v x g2) + dN_c/ds (g1 x v))`. Over a closed face, or one with a held
rim, that is symmetric, on one sector only after the cuts are tied. The symmetric half is
used; how large the other one is, is told (`one_sided`): with an open rim the load has no
potential. A ring gives way at `n² - 1` instead of `n²` times `E I / R³`.
The Buckling study gives every pressure so, on one part, joined bodies, walls
(`kangal-shell/src/pressed.rs`) and solids beside them.

**A rim that can move.** On the free end of a column the symmetric half is wrong on the
unsafe side: the column would stand `pi² E I / l²`, four times the load of Euler. (With the
whole matrix it has no second shape in balance at all; it would begin to swing at about
`20 E I / l²`.) So where the half that is left out is more than rounding
(`one_sided > 1e-6`), `lower_buckling` and `Model::buckle_pressed` solve twice with one
factor, with pressures that turn and with pressures that keep their direction, give the
answer with the lower first factor and say when it is the second. A tube with open ends
keeps its `n² - 1`, a column its load of Euler. The study of a wheel does the same for each
number of waves when its pressures are to turn.

Where a pressure *pulls* at a free rim the symmetric half alone finds shapes that are none: a
thick plate pulled on all sides would buckle. Pressures that keep their direction find no factor
there. Then only shapes count that are in balance with the other half too: what it adds at the
shape is at most a tenth of the other parts of its equations (`BucklingMode::unbalanced`, a
limit of our own). With none left the answer is that the loads do not make it buckle.

`following_tests.rs` holds the matrix against forces on faces that have really moved: an open
side, a closed body, and one sector with waves against the whole ring (written, not run yet).

## Quality

Every factor and mode has its `remainder`: what is left of the equations over
their parts. Below 1e-4 the solution of the equations is good; it says nothing
about the mesh. For the mesh compare two sizes: buckling factors and
frequencies come from above.

Hand formulas: `kangal_response::hand` (`euler_column`, `plate_in_compression`,
`cantilever`, `taut_beam`).

## Verified

`crates/kangal-fe/tests/loaded.rs` and `wheel.rs`:

* Columns: one end free 0.6 %, hinged 4e-5, clamped 1.2 % (the clamp of a solid
  holds more than that of a beam); a square plate 0.13 % and 0.8 %; a load that
  stays 3e-10; iteration against a factor 7e-11.
* A bar under tension 2e-5; a turning blade against Wright and others (1982)
  0.2 to 0.5 % at three speeds; a shaft split by its turning 5e-4.
* A disc with six blades: 24 modes from one sector against the whole wheel 5e-12,
  static state 1e-8, waves while turning 3e-11.
* A turning ring against its closed formula, at every node of both cuts: meshes
  alike 0.3 %, both coarse 1.0 to 1.2 %; one cut with half the elements of the other
  0.7 to 1.0 %, on either side, with nodes that meet or not, edges straight or
  bent. Warmed evenly it grows freely to 1e-14 mm and 1e-10 MPa.

Through the door (`crates/kangal-analysis/tests/structure/loaded.rs`,
`kangal-verify`): a column welded from two parts 0.3 %, turning blade 7e-5, a rotor
cut from solids 0.6 %; `euler-column`, `spinning-sector`, `ring-diameters`,
`resonance`.

## Not built

* Joined bodies and sectors are always solved by a factor: `Reduced` of
  `coupling/` (iteration for large models) is not reachable from here.
* Buckling after large displacements.
* Pressure that turns with its face in a vibration about a loaded state: near the pressure
  that buckles a wall the lowest frequencies are lower than told; the result says so.
* The derivative of a load factor for the shape (`adjoint/told.rs`) knows neither the
  pressure that turns nor the softening; it says so when such loads act.
* Stress stiffness of their own for bolts and springs between points.
* Free structures while turning (`compute_loaded_modes_on` has them at rest).
