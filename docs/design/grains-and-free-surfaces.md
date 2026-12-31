# Design note: Grains and free surfaces

Two described kinds ([../patterns/study-kinds.md](../patterns/study-kinds.md)) that
follow particles: the **Bulk Flow** (grains that fall, slide, roll, pile up, mix
and wear) and the **Splashing** (a liquid with a free surface that is poured,
sloshes or is thrown). The computing is in `kangal-particles`, which knows nothing of
documents; the window side is `kangal-cmd-analysis/src/forms/{bulk,splash,particles}`.

## Grains

* Every grain moves by Newton's laws (Cundall and Strack 1979). The step is that of a
  velocity Verlet scheme, a part of the time a surface wave needs over the smallest
  ball and of the time the fastest blow lasts.
* **Push** by Hertz with the damping of Tsuji et al. (1992), which gives the asked
  bounce whatever the speed. **Friction** by Mindlin's spring, held at Coulomb's limit,
  with its load history shortened when the push falls. **Rolling** by a spring and
  damper up to a moment `µr R N` (Ai et al. 2011, model C). **Sticking** is a constant
  pull `2 π R Γ` while grains touch (Derjaguin, Muller and Toporov): right for small,
  stiff, dry grains, not for wet ones.
* What holds soft and damp grains, heat, breaking, fibres, flat faces and parts the grains
  move: [bulk-grains-in-depth.md](bulk-grains-in-depth.md).
* **Shapes** are balls that hold together (Favier et al. 1999): rod, block, broken
  stone. Edges are as round as the balls. A box with flat faces is a shape of its own.
* **Softening.** Grains may be given a much lower stiffness than they have; the step
  grows with the root of it. The result says how deep the deepest dent was and warns
  above 5 % of the radius.
* **Wear** by Archard (1953): depth = rate × pressure × way rubbed. The rate is a
  measured number of the two materials and is asked for; none is proposed. The depth
  is drawn out from the time measured to the hours typed, so the flow has to be steady.
* **Mixing** by Lacey (1954): 0 apart, 1 as thrown together at random.

## Liquid

* Smoothed particles, slightly compressible (Monaghan 1994): Wendland's C2 kernel,
  smoothing length 1.3 parcels, sound ten times the fastest flow. A diffusion of the
  density (Molteni and Colagrossi 2009, with the part of the standing pressure taken
  out, Fourtakas et al. 2019) calms the pressure. Viscosity after Morris et al. (1997).
* **Walls** count as filled half spaces in closed form (Kulasegaram et al. 2004), not as
  rows of extra particles: any triangle mesh is a wall, and thin ones do not leak.
* **Nothing goes through a wall** (`liquid/held.rs`). The pressure keeps parcels off a
  wall, but not one that is hit hard or pressed against a box by a wheel. So the way of
  each parcel in each step is cut with the triangles, as seen from the wall, and ends in
  front of the first one. Shut in between a wall that stands and one that moves, it stays
  on the inside of the one that stands. Over the rim of an open box it may go.
* **Volume** (`liquid/loose.rs`). The density follows from how parcels go towards each
  other, so two free surfaces that meet press on each other before they touch. Without
  a correction poured water takes a third more room than it has, under a pressure 1.7
  times too high. That such
  methods gain volume in splashing flows is known (Pilloton et al. 2024). Here the filled
  part of the surroundings is summed up besides; where gaps are left that no free surface
  explains, the pressure gives way until the weight has closed them. It never pulls, so
  thin films and spray stay as they are. What is left comes from the walls, which parcels
  stand a little too far off: water poured 8 parcels deep and 10 wide stands 7 % too high.
* **Surface tension is left out.** A pull between parcels was weighed: a drop five
  parcels in radius swings twice as fast as it should and does not come to rest. A wrong
  force is worse than none that is said to be missing; the notes of each solution say so.

## Walls

* The parts are rigid. Their display triangles are divided to a **tile** so that
  pressure and wear are told place by place.
* A part runs (a belt: only the picked faces), slides, turns, or shakes; a gate is gone
  from a time on; faces of an outlet take away what touches them.
* The search among triangles is built once, in the place of the wall as designed. Only
  the nearest place of each side counts, so a round wall drawn with many triangles is
  one contact.

## In the window

* `forms/particles/scene.rs` turns mm and MPa into m and Pa and makes the walls.
* **Before the start** Compute lists about how many particles, steps, memory and time it
  will take (`OnBodies::foretold`). The time is a guess from the count of contacts, off
  by up to three times. More than 24 GB is refused. While it runs the progress shows the
  part done, and Stop is heard every 25 steps.
* **Pictures.** A particle is a small closed solid of 20, 8 or 4 triangles, by how many
  there are. All moments together hold at most 2 million places; with more, fewer
  moments are shown, and beyond that only one of every few particles. Both are said in
  the notes. The time slider plays them in true size.
* **What has no value.** Grains have a speed, walls have not. A value that is not a
  number stands for that: pictures leave such triangles out and draw the edges of the
  parts instead, marks and probes pass over them (`picture/mod.rs`, `gaps`).

## Into a static case

A Static study takes the **mean** push over the time measured or that of the
**hardest** moment between two points of the curves. The push by area at the nodes of
the walls times the area around them gives point forces, and each is shared among the
nodes of the element of the static mesh it lies on (`structure::Load::Points`,
`kangal_field::LoadMap`): force is kept exactly, the moment up to the size of a tile. A
part that turns gets its push in its own directions, at its place as designed. A
force further from the body than 2 % of its size is refused, not lost.

## Limits

* No air: no dust, no pumping, no cushion under a wave.
* No twisting resistance between grains.
* In a sharp corner of two walls both count for a liquid, which is a little too much
  push beside the corner.
* The force of a hit is a mean between two points of the curves (1/200 of the time for
  grains, 1/400 for a liquid); the peak of a short blow is higher.
* Grains in a liquid are not there. The two engines share walls and search; what is
  missing is the drag between them.
* Of the parts only those on a hinge are moved by grains; a liquid moves none.

## Checks

`cargo test -p kangal-particles` (long ones behind `--features slow-tests`):

| Case | Held against |
|---|---|
| Ball at rest, dropped, sliding into rolling, rolling to rest, on a slope, hung sticky | closed forms |
| Hopper runs out | Beverloo et al. 1961, `C = 0.58`, `k = 1.4` |
| Slope of a heap | Zhou et al. 2002, 30 % wide. The formula is known here from papers that cite it; its units are **to be checked** against the original |
| Drum, belt, box, pusher, shaker, gate | balance of mass, weight and torque |
| Water at rest, filling | weight and depth |
| Column that collapses | Martin and Moyce 1952, table 2: speed of the front. The front sets off earlier than measured |
| Water that swings in a tank | linear theory |
| Thick liquid in a drum that starts to turn | Batchelor 1967, 4.5 |
| Toothed wheel in oil, in a closed box | no loss through walls, braking torque; no measurement |

Through the window `session_particles_tests.rs`: grains and water at rest in a tray press
with their weight, and the static case is loaded with the same force.
