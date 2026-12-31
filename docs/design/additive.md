# Design note: printing as a process

A part is built layer by layer. Each new layer shrinks on the one below, so the part bends, keeps stresses, and moves again when it
is cut off its plate. This note covers the way up, supports, the build, what it leaves in the part, and the shape bent against it.

| Piece | Where |
|---|---|
| Which way up | `kangal_make::printing::search`; command Best Way Up |
| Supports | `kangal_additive::support`; command Supports |
| The plate, whether a part stands, brim, raft, sizes | `kangal_make::printing::plate`; command Print Plate; `export/threemf/plate.rs` |
| Build, release, heat, time | `kangal_additive::{build, release, heat, pace}`; Printing study (`analysis/forms/printing.rs`, `forms/printing/`) |
| Tracks, heat into stress | `kangal_additive::{tracks, warming}` |
| Order of cuts, oven | `kangal_additive::{release, oven}`; `forms/printing/process.rs` |
| Into other cases | feed `residual_stress`; `kangal_analysis::residual_on` |
| Bent the other way | command Bend Against Warping; `GivenFeature`, as for an optimised shape; as faces `kangal_additive::fit_box` and a Deform by a cage |

No method here is our own. What was compared with a measurement is under *Checks*; what is not
verified yet is under *To be checked*.

## The grid

The part stands on cubes along the direction up. A cube holds the share of it that is filled, from the exact lengths of four columns through it, and
its stiffness goes with that share. Several real layers are one layer of cubes (the usual size is chosen for about 120 thousand
cubes). A wall thinner than three cubes bends too easily or too stiffly; the case says so.

What hangs flatter than the chosen angle can be held by support of a share of the stiffness. It is stood on for the build and taken
away with the plate. Bodies marked with Drawn Supports are built with the part they touch instead, each cube filled by them as far as it
is; the filled room then only stands under what they leave hanging.

## Layer by layer

The inherent strain method: a new layer gets a strain in its plane (`along_x`, `along_y`), all that is there already answers, and
the inner forces are kept. The strain of several real layers is put in at once. A strain upwards makes no stress in a layer that is
free above, so it is not asked for.

With a yield strength the stress is brought back to the yield surface along the radius (perfectly plastic) in rounds. That matters:
without it the stresses of a metal grow far beyond what it holds, and the warping rests on a fitted strain alone.

A piece that begins in the air (no support) is held by the room around it at 1/10000 of the stiffness until it is joined.

For extrusion the strain comes from cooling: expansion of the material times the way from the temperature where it gets firm to that
of the room.

## Along and across the tracks

A layer shrinks by `e1` along its tracks and `e2` across them. With tracks at the angle `a` from x, `c = cos a`, `s = sin a`:

    xx = e1 c² + e2 s²     yy = e1 s² + e2 c²     xy = 2 (e1 - e2) s c   (as an angle)

Each layer is turned against the one before; a layer of cubes takes the mean of those in it, each by its height there. With the usual
67 degrees ten layers are within 1e-3 of `(e1 + e2) / 2` both ways for strains of 0.013 and 0.003, so the tracks count for turns of 0, 90 and
180 degrees and for cubes of few layers. Two strips printed with all tracks along x, one lying along x and one along y, tell both (Test Strip).

## Heat first, then stress

When it is asked for, the heat of the build (*Hot spots*) runs in step with the stresses. A layer of cubes takes its own strain and, from the
mean temperature it has at the end of its time, `A(T) - A(T laid)` with `A` the growth of the material; all cubes below grow and shrink with
their temperatures too, and after the last layer all is cooled to the room while the plate still holds. The cooling of the melt is in the
strain of a layer and is not added: that would count it twice. When the strain itself comes from cooling, a layer cools to the temperature
it is laid at, and the rest follows. The yield strength follows the temperature of each cube where the material says it; its stiffness
stays that of the room, and creep during the build is left out. The plate keeps its size.

## Off the plate

The plate is rigid. Cutting off is one solve with the inner forces turned round, on three points that hold no force, or on the nodes
of the faces Kept on Plate. Cut off all round, the best rigid motion is taken away, so the warping shown is against the drawn part.

Where the cut bends the part back so far that the yield strength is passed again, it yields again, in the same rounds as during the
build: a cut without that left 480 MPa in places of a steel bar that holds 250. The bridge below rises by 0.3 % more with it.

By steps, the supports come off first or last, and the plate is cut from one side in strips. After each cut what was held is let go in four
parts, yielding in between. Without yielding the end is the same whatever the order: that is a test. One row of nodes would be a hinge, so it goes with
the last cut. The plate itself does not bend: a plate that is unscrewed and springs with its part is not computed.

## In the oven

All of the part has one temperature, held or by a table. In each step every cube creeps along its stress as if it kept its length, at the stress
in the middle of the step; then the whole takes that up. A step takes a tenth of the highest stress at most, so steps grow as the stress
goes: a held bar is within 1 % of the closed law. The yield strength falls with the temperature as well. The rate is that of the material
(`creep_rate`); without one the study is refused. No printed alloy has one in the library yet. An oven after the cut has no weight on the part: long thin
parts would sag, which is not computed.

Cubes read the stress in their middle, so a plate wants four of them over its height:
of a slab of 24 by 24 by 2 mm the oven left a third of the warping with two and 6 % with four.

## The blade, and cracks

* **Blade.** How high the upper side of a layer of cubes stands when the next one comes, over the powder of that one: `layer / share of solid`, the
  thickness it settles at. Cubes hold many layers and rise by all of them, while the blade levels each one, so the rise is taken by the share of
  one layer in the height of a cube. Told from a half on, and as a hit from one on: limits of our own.
* **Cracks.** The even plastic strain of a cube over the strain the material bears. That limit is the user's or the breaking strain of the material;
  without either nothing is judged. No open number for whole printed parts was found.

## Into other cases

The stresses of the part cut off go into a Static study and a Fatigue study (`residual_stress`):

* **Static**: added to those of the loads, on its own mesh. The case is linear, so a sum over the yield is a sign, not a state.
* **Fatigue**: they stay while the others come and go, so they move the mean stress. Both cases need the same mesh. They add to
  those of a constant case; one that was given the residual stresses itself holds them already.

A case that has them cannot go into anything that takes its stresses several times over (a combined case, the swinging part of a fatigue, weld or creep case, a burst case, a crack) or carry a buckling or frequency case: they would count twice or be left behind.
The nonlinear case does not take them: it needs the state inside the elements.

## Bent the other way

Every node of the skin goes against its way, times a factor, and the skin becomes a Mesh in the part. One undo takes it out. Large
warping does not answer in proportion, so a Printing study can go on in rounds (`rounds.rs`): the shape is built, each point is moved
against what it is off its wanted place, times a factor, and the new shape is built again. It ends when the points that must fit are
within the limit, after the most rounds, or when two rounds in a row brought nothing; the best shape counts. The limit is a tenth of a
cube at least: below that one sees only how the cubes lie in the skin.

* What is bent is the skin of the study's mesh, so cubes and mesh both limit how fine it is.
* A part cut off all round may lie as it likes: the best small turn and shift of the points that count are taken out first.
* A part with faces kept on the plate stays there: no point goes below the plate, and those on it do not count, for they cannot go lower.
* Known: a strip without yielding needs one round; on a beam with legs the rest falls every round.

### Tools

`commands/against_tool.rs` gives the same command to two studies that tell how a part comes out of a tool. **Mould Filling**: every node against its
warping, one body, once; the even shrinkage stays apart, as the study tells it. **Forming** with corrected tools: the step before the sheet is let go is
the sheet between the corrected tools, so it goes into the part of the blank as a mesh whose two sides are the faces of punch and die; the factor counts
from the drawn tools. The studies compare the whole part, laid on the wanted one as well as a stiff motion can. Never compare it held at places of no
springback: that way is protected. Not there: rounds for a mould, faces instead of a mesh for a press, a part that was measured.

### As true faces

The shape to print is a way at every node of the skin. A box round the part with moved points (a Bezier volume, the free-form deformation of
Sederberg and Parry) is fitted to these ways by least squares, each node by its area, with 3, 4, 6 or 9 points along a side: the direction that
helps most gets more, up to 300 points, until no node is off by more than 2 % of the largest way. Of more than 6000 nodes the
heaviest in each of 18 by 18 by 18 cells is fitted, for all in it; what is left is measured at every node. What is left is told. The points go into
the part as a Deform by a cage over the whole skin, so faces keep their number and names and the points can still be moved. A bent hole
is no longer round (0.01 mm for a radius of 5 in the parabola of the check) nor square to its face; the help says to cut it anew.

## Hot spots

One balance per layer of cubes: the heat of the layer goes in while it is made, conducts to the plate in steps that cannot overshoot
(implicit), and leaves the skin with a film value. Reported is how warm each place still is when the next layer comes. The molten
pool is far smaller than a cube and is not seen. The heat engine was not used: it cannot add material during a run.

## Supports

Below what hangs, down to the plate or to the part: crossing walls, trees whose branches join on the way down, or a lattice. They keep
a gap beside the part and touch it only with necks. They are kept as a grid of distances in an implicit body, so they are measured,
meshed and exported as any other. Branches thirty times as high as thick are counted and told (a preset of ours); whether they hold is
not computed.

### Supports as a feature

Making supports takes long, so an update does not do it. The feature keeps how they were made (`SupportRecipe`) and a row of numbers of the
body: its faces and corners, the sums of the corners and their squares, the box round it, the middles of its edges. When they differ the
feature warns; a double-click opens the window as it was, and OK makes them again. The grid stays what it is until then. A body turned
into itself with the same corners is not noticed.

### Where supports go

For each place of the skin that looks down, in this order: the last mark that covers it decides; else a face kept free is not held; else it
is held when it hangs flatter than the angle. A mark is a face, or a radius round a place kept in the parameters of the surface, so
it stays on the face when the face grows. A mark whose face is gone is kept and told.

*Plate only* leaves out what has the part below it, and so does a face kept free that a support would stand on. Such places are counted,
with their area, and drawn red.

Gaps above and below are whole layers: `ceil(gap / layer) layer`. The cubes of the grid are at most half the smallest gap, or it would
vanish; a grid that gets too large by it is refused.

Not there: marks as boxes, supports in a second material that comes off.

## Which way up

The flat faces, the axes, directions spread evenly over the ball, and smaller turns around the best three. Each is rated by the
volume below what hangs over that of the part, the height over the longest way, the mean height of the steps over a layer, and the
hanging area over the skin, times the user's weights. The steps are the cusps `layer * |cos|` of the angle between the skin and up.

### Wishes about faces

* *Must lie on the plate*: only the way up against the normal of the face is left. Faces more than 0.1 degrees apart, a curved one, and one
  with something of the part below it are refused.
* *Kept clean*: not held, not stood on, not on the plate. Ways that touch no clean face come first, the others follow by the area
  touched, and the column says which of the three it is. So the list is never empty.
* *Kept smooth*: the steps on these faces count once more with a weight of their own.
* *Pulled along*: `weight * |up . pull|`, as layers part easily.

Warping is not in the rating; the Printing study tells it.

## The plate

`printing::plate`, in the axes of the printer. A body stands with its supports on its way up; that is what is measured and laid.

* **Does it stand.** At a hundred heights while it grows: the centre of the mass below, `H` high, and its least distance `e` from the border
  of the hull of what touches the plate. It tips at `atan(e / H)`, reported at the worst height; below 0 it falls. Under 10 degrees (a
  preset of ours) the brim `H tan 10 - e` is offered.
* **Brim and raft** follow the outline cut half a layer above the plate, of the part and its supports together.
* **Sizes.** A shrink `s` makes every length `1 / (1 - s)` as long. Outlines move only within the layers: each corner goes where the
  outlines of the faces round it have gone. Supports shrink but keep their outlines.
* **Laying.** The shadow on the plate, holes closed, goes to the nesting of flat parts. A convex one is exact; any other comes from a grid of
  400 steps, and what it may be off is added to the gap. Nothing lies over another part's shadow. When more than one plate is
  needed, an order by height is tried as well; fewer plates win, then the smaller sum of the heights, which cost their time once each.
* **Files.** 3MF: one object for each part, one item for each copy; supports, brim and raft are objects of the type `support` beside it.
  STL: everything in one skin.

The plate is a window, not a document: what it lays is made again when it is opened. Left out: stacking in a bed of powder, settings of
the printer in the file, and warping.

## One's own printer

`calibrate.rs`. A strip is printed on legs like a comb, one end of it solid down to the
plate. The legs are cut and the rise of the free end is measured. Flat on the plate a strip
is of little use: each layer is held as firmly as the one before, all are stretched alike,
and only the ends bend. The strip is built and cut by the same `build` and
`release`, and the strain is looked for with which it rises as far: first as if nothing
yielded, then in steps of 1.6 until the rise lies between two, then by the secant with the
Illinois rule, to 0.2 % of the rise.

* One strip: both axes of the printer are taken alike. Two, one along x and one along y:
  each axis is fitted in turn with the other as it is, until both stay.
* Three cubes over the height of the strip at least, none larger than a leg or a gap. So many
  of them make the free length exactly; the other sizes are met by cubes filled in part.
* A strip that yields all through bends no further with more strain. Then nothing is found,
  and the largest rise that can be is said.
* How much the strain would change with the measured rise is given. A strip cannot tell the
  strain from the yield strength, which is always said beside the result.

* The strain belongs to the cubes, each one layer high, it was found with. The same strip and strain rise by
  0.3276, 0.3459, 0.3629 and 0.3697 mm with cubes of 1, 0.5, 0.25 and 0.125 mm, so a strain found with 1 mm bends a part
  in 0.5 mm by 5 % too much. The study keeps the size (`found_cell`, 0: not known) and warns when its own cubes
  differ by more than a tenth.

The command Test Strip writes the strains into the Printing study. It takes the material
and the choice "The material yields" from that study.

Checks: a strip made with a known strain gives it back, with and without yielding; two
strips give two strains; without yielding the rise goes with the strain.

## Checks

Bridge of twelve legs, 75 by 12 by 5 mm, nickel alloy 625, cut off its plate but for one end; measured rise of the free end 1.276 mm
(NIST, AM-Bench 2018-01). E 207 GPa, Poisson 0.278, cubes of 1 mm. The table is from an independent program written for this check; the test of the
crate is held against it within 3 %:

| Strain | Yield, MPa | Rise, mm | Against measured |
|---|---|---|---|
| 0.01 | 493 | 0.733 | -43 % |
| 0.01 | 550 | 0.874 | -32 % |
| 0.01 | 630 | 1.085 | -15 % |
| 0.01 | 700 | 1.271 | 0 % |
| 0.004 | 630 | 1.323 | +4 % |
| 0.00371 | none | 1.439 | +13 % |

So the right size comes out for likely values, and a wrong yield strength is worth more than a wrong strain. This is no proof of
accuracy: the yield of the printed alloy was not measured for that bridge in the published data, so the row at 700 is not a prediction.
How the rise depends on the size of the cubes has not been computed.

The gaps of 2 mm between the legs and their thicknesses (5, 0.5, 2.5 mm) are worked out from the drawing, not stated there.

Known answers of the steps above, worked out by hand or by programs of their own: strains at 30 and 67 degrees; stresses of a wide slab
held by its plate, with tracks and with 100 K left in every layer; the closed relaxation of that slab, also over two temperatures; an arm that rises
by its last layer (88.5 times the strain); plastic strain of a slab held both ways; a parabola and a wave through the box.

## Free sides that radiate

`Heating::shines` is the emissivity of the free sides. `sigma eps (T^4 - T_room^4)` is taken along its tangent at the last guess, and a step
is solved again until nothing moves by more than 0.1 K. A tangent, and not the usual quotient of both fourth powers: that one swings to and
fro when a cube holds little heat. In a vacuum the film is 0 and the room is what the part sees. Known answer: one cube on a warm plate
gives off what comes up. Layers alone, a melt pool and an oven for powder: [melting-and-sintering.md](melting-and-sintering.md).

## To be checked

* The blade warning against a build that was hit, limit strains of printed alloys, and the strain upwards.
* The creep of printed alloys: one published law for a titanium alloy was not legible enough to be taken over.

* The yield strength of printed alloys, and the strain for each machine: a printed strip, cut and measured, gives the strain for a given yield
  strength (Test Strip). The case says
  that its strain is a starting value.
* The temperature at which extruded polymer gets firm (105 °C is a starting value).
* Extrusion against a measured strip.

## Sources

* J. Res. NIST 125 (2020) 125005; NIST AM-Bench 2018-01, description and data pages (geometry, power 195 W, speed
  800 mm/s, hatch 0.1 mm, layer 0.02 mm).
* Phan and others, Integr. Mater. Manuf. Innov. 8 (2019) (strains and deflection of the bridge).
* Setien and others, inherent strains of a titanium alloy (zenodo 2637825).
* Wilkins, Methods in Computational Physics 3 (1964) (radial return).
* Patankar, Numerical Heat Transfer and Fluid Flow (1980), ch. 4.
* Sederberg and Parry, Free-form deformation of solid geometric models, SIGGRAPH 1986.
* De Baere and others, Additive Manufacturing (2021) (creep, falling yield and the order of oven and cut).
* Dolenc and Mäkelä, Computer-Aided Design 26 (1994) (height of the steps).
