# Special laws of materials

What a material does that a curve and a few constants do not tell. Three places, each with one
task:

* `kangal-matdata/src/special/`: which law a material follows, with its numbers and curves. One
  table per law (`kinds.rs`) says what it asks for: key, label, unit, what is allowed, the usual
  value, a few words. The window, the file and the check go by that table, so a new law needs no
  code there but its table.
* `kangal-laws`: what a law computes, one file each, behind `PointLaw`
  ([nonlinear.md](nonlinear.md), "A law of its own"). It knows no documents and no meshes.
* `kangal-cmd-analysis/src/engines/special.rs`: makes the one from the other at the temperature of
  the body; `breaking.rs` puts the way it breaks around it.

A material has at most one, and beside it at most one way to break by the state of stress
(`Material::breaking_by_state`, `LawKind::BREAKING`). Special laws with numbers for things that break stand in
`special/breaking.rs`. It counts before the stress-strain curve, the rubber and the creep
rate, in Nonlinear Static, Nonlinear Motion and the impacts. An impact refuses laws that become
stiffer (the seal). Metals that yield are elastic where a study lets nothing yield. Laws that need
time are elastic while no load stands, and the study says so.

A number may go over temperature (`200 at 20; 150 at 300`): straight between, refused beside. A
name the law does not ask for is an error, since it would do nothing.

## Yield that drifts

`drifting.rs`. The middle of the yield surface is a sum of up to three parts, each
`da = 2/3 C dep - g a dp` (Armstrong and Frederick 1966, Chaboche 1986); the half width is
`R0 + Q (1 - exp(-b p))`. The backward step folds all parts into one unknown, the plastic strain
of the step.

* Its slope is not quite symmetric (some thousandths). The symmetric part is given: the balance is
  the same, a round more may be needed.
* The error of a loop falls with the length of the step in a straight line. A step may add at most
  `0.5 / g` of plastic strain (`LONGEST`), else it is cut; that is about 2 % of the swing.
* One part drifts far too much, one with `g = 0` never. The smallest `g` rules it and comes from a
  test with a mean stress only.
* It does not mix with the kinematic share: the curve given there holds both parts.

## Yield by direction

`direction.rs`, Hill 1948 in the axes of the material: six ratios, or the narrowing of three
strips of a sheet. The curve is the stress-strain curve of the material. Ratios so far apart that
it would never yield some way are refused.

The axes are those of the part, turned by three angles. A study has no material axes for a body
yet; when it has, they take the place of the angles.

## Creep in stages

`creeping.rs`. A first stage with an end and a speed, an even one, and damage that shortens a life
(Kachanov, Rabotnov). All numbers are those under one stress at one temperature, which is how tests
are written down; exponents and an activation energy carry them to others. Each stage has its own
memory. For an even stress any step is exact; the step takes the stress at its end, and is cut when
the creep for the stress at its start would differ by a tenth of the elastic strain.

A point with less than a fiftieth of its life left ends the study and is named: what follows would
run into one row of elements. Creep that turns round is too stiff after the turn, because the
memory gathers strain without direction. Direction and healing by heat are not there.

## Solder

`solder.rs`, after Anand. There is no yield limit: it always flows a little. One number, its
resistance, runs to an end that goes with the speed. The search runs over
`(speed / fluidity)^m`, in which it is smooth down to no speed at all.

## Alloys that return

`alloy.rs`. The share of the second phase follows the stress in a straight line up and back
(after Auricchio 1997). The four stresses rise with the temperature from the four temperatures of
the change. Good for loads that keep their direction. Below the last of these temperatures the
strain stays until it is warmed; that is refused, not computed.

## Seals

`seal.rs`. Pressure over closing across z of the material, as makers give it: one curve up, up to
three back. Between two curves back their shapes are mixed; beside them what stays shrinks or grows
along. It does not pull, but keeps a ten-thousandth of its first stiffness when open, so that it
stays where it is. Sideways it has a shear modulus only.

## Foam

`foam.rs`, two laws. Both have a Poisson's ratio of 0, before and while they crush; a foam taken
as metal goes sideways and carries far too much.

* **By the curve of a pressed block.** The elastic stress is cut in its main directions, at the
  curve pressed and at a strength pulled; the largest crushing is kept. The cut is never steeper
  than the elastic modulus, so an impact can take its step from that. Beyond the curve the foam is
  full. A foam that springs back is a mixture: the share `h` follows the curve both ways, the rest
  loses all; so the stress stays without jumps. A curve over the speed of crushing multiplies it.
  Without a curve the pressure is estimated from density and solid (Ashby 2006: 0.3, 0.05, 0.2,
  full at 0.6), and the study says so.
* **By an ellipse in shear and mean stress** that grows with the filled share, flowing along the
  stress. One division answers a step.

## Curves by direction

`apart.rs`. Honeycomb and wood in a crash: each of six stresses alone, in the axes of the
material, cut at a curve over the crushing. The stiffness goes to that of the solid in a straight
line; full, it is that metal with one yield stress. An impact takes its step from the solid.

## Ground

`friction.rs`, Drucker and Prager 1952 with an opening angle of its own. Constants meet a pressed
test piece (0) or a pulled one (1), or lie between; there is no preset, because the first is unsafe
for tunnels and slopes. The slope has no mirror unless both angles are alike; its symmetric part is
given, so more rounds are needed the further they are apart. There is no cap: under even pressure
it never yields, and the study says so.

## Cracks

`cracking.rs`, for concrete, stone, ceramics.

* Main pulls lose the share `1 - (k0 / k) exp(-(k - k0) / kf)` of their stiffness, `k` the largest
  pull so far over Young's modulus. Pushes keep theirs: a crack closes.
* `kf` comes from the energy of a crack and the size of the element, so that the energy does not
  go with the mesh. That size is the edge of a cube of its volume (`PointStep::size`). An element
  above `2 E Gf / ft^2` cannot hold the energy: refused, not weakened in silence.
* Pressed, it goes by the friction law through the strengths one way and two ways, applied to the
  stress left after the cracks. Else the sound stuff between them would flow in a plain pull and
  the crack never open.

Cracks need small steps, and like to follow the rows of elements. A smoothed strain with an unknown
of its own per node would end that; it is not there.

## Cast iron

`iron.rs`. A surface for each main pull, one for the push, each with a curve; flow square to those
touched. Which are touched is found by taking one in or out at a time. Pull makes volume, push does
not. Real iron flows less square to the pull surface.

## Heat of yielding

`heated.rs`. The flow stress of Johnson and Cook by plastic strain, speed and temperature; the
share 0.95 of the work warms the point, which has no conduction. One unknown, the plastic strain of
the step, with the heat of the balanced stress in it. In a step of a second or more the heat is taken
as gone, so a slow study does not melt a part. Density and heat capacity come from the material.

## Growing holes

`holes.rs`, Gurson 1977 with the changes of Tvergaard and Needleman. Four unknowns: flow by volume,
flow by shape, plastic strain, share of holes; Newton with halved ways, and a shorter step where none
is found. It tears where the share reaches its end; a study in steps keeps a ten-thousandth of the
stiffness there. It counts holes only and says little in shear: there the next section is the
right one.

## Breaking by the state of stress

`breaking.rs` goes around any law that flows, also the ordinary curve (`own_law`).

* Two numbers tell the state (`six::state`): the mean stress over the equivalent one, and the shape,
  1 pulled, 0 sheared, -1 pressed. Linear elements share their mean stress, so an impact hands the
  shared one in (`PointStep::mean`); the one of a single element jumps.
* Damage grows by the plastic strain over the one at break in that state; from 1 on the point lets
  go. The strain at break comes from points a person typed, from the formula of Johnson and Cook, or
  from the plane on which shear and a part of the pull reach a strength.
* With an energy of a crack the stress fades over `2 Gf / Y1`, measured as size of the element times
  plastic strain, so the energy does not go with the mesh. Without one the element goes at once.
  Where a law shares its volume only the stress of its shape fades.
* A strain at break belongs to a size of element. With that size and the strain at which a neck
  begins, only what comes after the neck is carried over, `neck + (eb - neck) h_fit / h`.
* `About::lets_go` names the number that says so. An impact takes the element out when its mean over
  the element is 1. A study in steps has no way to take elements out: it follows the fading, and
  without an energy it says that nothing breaks.

There are no presets: only one set for one aluminium was found confirmed. A rule with two
curves is left out, because its source is damaged at the decisive place.

## Judged after a linear study

`kangal-laws/src/breaks.rs`, told with the result (`kangal-cmd-analysis/src/brittle.rs`).

* **Concrete**: how many times larger the stresses could be, by the surface of Menetrey and Willam
  1995 through its three strengths.
* **Glass**: a chance, never one number. Every triangle of the skin counts with its pull and area;
  a load that stands longer counts as a larger one, `(t / t0)^(1 / n)`. The push of toughened glass
  is taken off first. Edges need a strength of their own, which is not asked for: said. A tetrahedron
  mesh finer at notches gives a larger chance there, as it should.
* **Wood**: the safety factor takes the least of the largest-stress rule and two limits, along the
  grain and across it (strength sums of FHWA-HRT-04-097).

No values of these are in the library: scatter and tiring of glass, energies of cracks and the ratio
of cast irons were not found confirmed.

## Checked

`kangal-laws/src/{tests,crushing_tests,breaking_tests}.rs`: every law against numbers worked out apart from the program (closed
forms where there are some), every slope against differences.
