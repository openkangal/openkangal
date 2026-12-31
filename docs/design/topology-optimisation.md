# Topology optimisation, `kangal-topology`

Says where in a design space material should be. A pure crate: grid, holds and
loads in, densities out. `kangal-generate` makes a body of them
([geometry-from-results.md](geometry-from-results.md)).

## What a caller gives

`Problem`: a `Model` (grid and holds), a material, for each voxel `Free`,
`Kept` or `Empty`, load cases with weights, a `Goal`, a `Shape` and a `Run`.

- **Goals.** `Stiffest { volume, over }`: the least compliance for a part of
  the space, over the sum of the load cases or the worst. `Lightest { limits }`:
  the least volume with limits on compliance, on the displacement of a place
  along a direction, and on the stress of von Mises. `Highest { volume, .. }`: the
  highest natural frequencies, with masses the part carries.
- **Loads** are forces on nodes and what the mass of the material does (`Drive`:
  weight, turning, being accelerated).
- **Shape.** Least member and gap, greatest thickness, clear edges, planes of
  symmetry, copies along an axis or about one, and the process: printed (45
  degrees, no supports), drawn from a mould one way or two, extruded, cut by tools
  from several sides.
- **Report.** After each round the density, volume, compliances, change and
  how far limits are passed. `stopped` is asked in every iteration of the
  solver.

`Outcome` has the compliance of the full space too: the price of the volume
that was taken away.

`Outcome::quality` puts together what tells how far the part can be trusted:
balance of loads and reactions, voxels across the least member, undecided
voxels, loose pieces, how far volume or limits are missed, whether it settled;
`remarks` is the verdict in words. `hand` has Michell's least structures, which
no part of the same volume can beat: a check for "Compare with Hand
Calculation".

## The method

Densities with stiffness `soft + (1 − soft) d^p` (Bendsøe and Sigmund 2003).
From the numbers that change to the densities (`shape/`), each step with its
derivative back, tested against differences:

1. mean over mirror images, copies and extruded lines; copies about an axis are
   read between voxels, so they are alike but for what the grid rounds off;
2. mean over a cone (Bruns and Tortorelli 2001);
3. a smooth step whose steepness goes 2, 4, 8, 16, 32 (Guest and others 2004);
4. the process: Langelaar's filter for printing (2017); for drawing
   `1 − Π (1 − d³)` over the voxels above, which leaves no undercut; for cutting
   the same from every side, joined so that a place is empty when one tool
   reaches it;
5. kept voxels 1, empty ones 0.

**Member size** (Wang, Lazarov and Sigmund 2011): the solver sees the part
eroded (step at 0.75), the volume is that of the part dilated (step at 0.25)
scaled to the part between, which is the result. For compliance the eroded part
is always the worst of the three, so one solution a round is enough. The cone's
radius is 1.13 members: a slab of 0.885 radii just survives the erosion.
Members under two voxels cannot be kept; choose voxels of at most half a member.

**Updates.** One volume: optimality criteria. Several limits: the method of
moving asymptotes (Svanberg 1987, 2007), its small dual problem by Newton steps; where
the joined step gains nothing one multiplier goes by itself.
As limits are judged on the eroded part, every 8 rounds both parts are solved
and the limits eased by their ratio, so the result itself meets them. The
volume is measured through all steps, not from its derivative.

**Steps** (`stage.rs`, `trust.rs`). A number changes by at most 0.2 in a round,
less when the edges are steep, so that it cannot jump over one. A round that
makes the part much worse (compliance half as much again, or a limit passed by a
quarter more) is taken back and the next steps are shorter. This is needed from
the first round on: a printed part that loses its footing does not come back.
It is settled when hardly a number or hardly any material moves, and volume or
limits are met. Where the volume is the most and not what must be reached, a round
under a rising penalty is not held against the one before, and the edges stay
soft until it has risen.

**What goes out** (`best.rs`). No round has measured the part after the last
step, and steps near a limit go back and forth across it. So the last part is
measured too, and what goes out is the lightest of the parts measured with the
last edges that meets every limit; while none does, the one that misses them
least. Met means passed by at most a hundredth; beyond that `quality` says
"Missed".

**Delicate cases.** For a printed part and under a stress limit the part itself
is computed instead of an eroded one, and the edges stop at a steepness of 16.
An eroded support is gone with all that stands on it, and the largest stress of
an eroded part says little of that of the part. The least member then rests on
the cone alone and is not guaranteed; check it.

**Printing.** The largest of the five voxels below is a power mean that is never
less than the largest. With the usual scaling, which gives five equal values
back, a slender strut loses a little in every layer and fades: 0.9 is 0.32
after 40 layers. Its slopes are powers of the ratio of a voxel to that mean: the
40th power of 1e-8 is too small a number to divide by.

**Stress limits**: a power mean (10) of `√d · σ` over all voxels without a held
or loaded corner, scaled each round to the largest (Le and others 2010; Bruggi
2008). The stress is that in the middle of a voxel: at an edge of voxels it is
an estimate. The smooth body must be computed again (`recheck`, or a study).
Voxels at the loads are kept, as their stress does not count and nothing else
would hold them, and the compliance may be at most ten times that of the full
space.

This goal is the least reliable one. On the L-bracket (103 MPa when full, 37.5 in
the plain arm) limits of 85 and 70 MPa are met; 60 is not: it ends at about
70 MPa and `quality` says that it is missed. Starts from half density and a mean of
power 6 failed at 70 too, so the start (0.85) and the power are not free
choices. It takes all the rounds it is given. For a stress peak on a known shape
the free surface of `kangal-generate` is the better tool.

**Own weight** (`drive.rs`; Bruyneel and Duysinx 2005). A voxel pulls on its corners
in proportion to its density; the slope of the compliance gets `2 u · ∂f/∂d`, so it
can go both ways and moving asymptotes take the place of optimality criteria. The
stiffness is a straight line below a density of 0.25: with the power law alone
faint voxels would weigh more than they bear. The volume is then the most and not
what must be reached; `quality` says how much was spared.

**Frequency** (`tone.rs`, `elastic/modes.rs`). The lowest modes come from block
iterations with the multigrid solver as preconditioner. The mass of voxels under a
density of 0.1 falls faster than their stiffness (Tcherniak 2002), else they would
swing alone. Stiffness and mass are both those of the eroded part: with the mass of the
part between the skin that is eroded away swings by itself. The six to twelve lowest are joined by `(Σ λ⁻⁸)^(−1/8)`, which has a
slope where two are equal. At most 600 000 voxels.

**Heat** (`heat.rs`). With y and z held and a material with `k` on its diagonal the
equations of the solver are those of heat: x is the rise of temperature, the
compliance is heat times rise. Empty voxels conduct a thousandth.

**An even bar.** Where a bar is pulled, bent across its width or conducts evenly, no place
is better than another and an even grey stays even: the edges then cut the whole bar
through. So a part with clear edges begins 5 % denser inside. Heat along an arm of 60 by
20 by 10 mm with 40 % of it left: 560 times as warm from an even start, 3.3 times from
this one, by a computation apart (2.5 is the best there is).

**Greatest thickness** (`shape/widest.rs`; Guest 2009, Fernández and others 2020).
Around each voxel a ring of the asked diameter may not be full. The largest share
is a power mean (100), looked at in the dilated part once the edges are clear.
Voxels outside the space count as empty: no larger ball fits there either.

**Cut parts** start nearly full and come down to the volume, as a shade of half full
voxels would close every way in. Coming down makes the part worse in every round, so
they too go by moving asymptotes with the volume as the most.

## The equations

`elastic/`: trilinear cubes with eight nodes, all the same but for a factor, so
no matrix is stored. In sums and differences over the corners the 24 × 24
stiffness has 72 entries (`parity.rs`), and whole rows of voxels are done at
once. Conjugate gradients in `f64` are preconditioned by a multigrid cycle in
`f32`: coarse stiffness `Pᵀ K P` over the fine voxels (Amir, Aage and Lazarov
2014), Chebyshev smoothing, a direct solution of the coarsest grid. Solutions
start from those of the last round.

Several materials with a share in each voxel are allowed: that is how bodies of
cells are judged. A sheet that bears in its plane is one voxel thick with
`plane_stress` and `hold_plane`; its equations are those of flat four-node
elements.

`repeated` gives the stiffness of a pattern without an end (homogenisation).

## Verified by

| Case | Reference |
|---|---|
| Beam on two supports, 60 × 20, volume 0.5, filter 2.4 | compliance 233.71, Andreassen and others 2011, fig. 3 |
| Force beside a wall | two bars at 45 degrees, `(2 F L)² / (E V)` |
| Force round a disc | Michell's spirals, `(2 F L ln(L/r))² / (E V)` |
| L-bracket | the lightest part for the compliance of the stiffest has its volume; the stress limit rounds the corner |
| Five hollow boxes | Svanberg 1987, weight 1.340 |
| Pulled bar, cantilever | exact; beam theory with shear |
| Hanging bar with its own weight | even stress, `F (F L / V + g L) L / E` for load and weight |
| Rod with a mass at its end | Turner 1967: `ω L √(ρ/E) = asinh 1` for equal masses |
| Heat made evenly in a square | full: 0.89054; 40 %: 1.751, own computation |
| Greatest thickness, copies, tools from two sides | measured on the result |
| Layers, closed boxes | Backus 1962; bound of Hashin and Shtrikman |

## Not built

Pressure on the moving surface, films and radiation there, prescribed
displacements, supports askew to the grid, elastic supports, buckling as a goal, a
frequency as a limit for the lightest part, the hottest single place as a goal, the
radius and the length of tools, several materials.
