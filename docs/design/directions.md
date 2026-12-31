# Design note: materials by the place

A solid whose stiffness and free strain change from place to place: with the
temperature there, and with axes that turn with the shape. Built in the engine
for both and in the program for both.

## Use

A Static study or a Wheel Vibration study takes the temperatures of a study of heat
(`Temperatures from`). They strain the part. With `Stiffness and strength at the
temperature of the place` (`Input::by_place`) the tables of the material are
read at each place too. Off, the values of one temperature hold for a whole
body, and a remark says so when the material has tables. A frequency, buckling or vibration case about the state of such a static
case takes the same stiffness.

### Axes of a body

`AnalysedBody::grain`: counted from the document, an axis system (its vectors are
stored) or outwards, round and along a line; which of them the x axis of the material lies
along; an angle about its z axis. Bodies shows the rows only for a material with directions
(`commands/material_axes.rs`). `StudyKind::follows_the_axes` says who counts them: Static,
Frequency, Buckling, Harmonic, Random, Shock and heat. For the others Compute says that the
material is taken as alike in every direction, as it does for a body without axes.

`engines/by_place.rs` gives such a body the stiffness of the temperature of the analysis along
its axes. Its strain from warming goes by its three expansions, so an even change of
temperature goes from the loads into the material. `engines/laid.rs` turns the conductivity
and finds the safety factor: the least of strength over stress along the axes, six parts,
pulled and pressed apart (the criterion of the largest stress). It says nothing of parts of
the stress that act together, and is not told when a strength is missing for a part of
the stress above a hundredth of the largest.

## Method

* **Element layer** (`kangal_fe::directions`). `Placed` holds 21 numbers of stiffness
  for each element and six of free strain for each node. An element takes the
  stiffness of its middle; the free strain is linear in it. The forces are
  `∫ Bᵀ D ε₀`, the stresses `D (ε - ε₀)`.
* **Structure layer** (`kangal_analysis::structure::ByPlace`). A body has a state of the
  material over temperature, how warm it is, and its axes. The warmth belongs to
  the body, not to the loads, so a load that warms it as well is refused.
  Motions about a state leave the strain out: it is in the state.
* **Program** (`engines/by_place.rs`). The temperatures are carried from the mesh of the
  heat to that of the study, also to each finer mesh of a refinement.
* **Safety.** The strength at the temperature of each node over the von Mises stress
  there; kept as a field (`strength_reserve`) and its smallest value.

## Axes

`MaterialAxes`: directions of the part, of an axis system, or outwards, round
and along a line; the first axis is one of these, then all turn about the third
by an angle. A stiffness is turned with the tensor, not with its constants. On the
line itself no direction is outwards: a strain is the mean of all ways round.
Heat has the same (`Conductivity::Round`).

## Bars inside

`directions/inside.rs`, `Placed::with_inside`. A bar lies along a line of points through the elements, which need not know of it:
it moves with them, so its strain is `tᵀ ε t` of the element there, and `(E - Eb) A` times that, squared, goes to the stiffness of the
element, piece by piece (Phillips and Zienkiewicz 1976). `Eb` is the modulus of the body along the bar, whose place it takes. The strain told is the mean
over one element. A coat on a face does the same with the stretching of the face, as a layer in plane stress.

In the program: Reinforcing Bars and Coat (`forms/made_of.rs`, `engines/made_of.rs`), items among the loads of a Static or Frequency
study. `ByPlace::with` carries them, so a refined mesh gets them anew. Refused: a bar that leaves the body, a warming (their
growth is not known), a study about a loaded state (what the state leaves in them is not known), a slice, a material that keeps its volume.
Not there: slip, yielding and bending of bars, bars taken from drawn bodies, their mass, the stress in a coat.

## Limits

* An element has one stiffness: where it changes fast the mesh must be fine.
* A material with directions counts as alike in all of them, with the values along
  its x axis, where a body has no axes; the remark says so.
* The axes do not move with a component, and the sector of a wheel does not take them.
* Beyond its table a value follows the rule of the table; where it is not known the
  study is refused with the temperature.
* Refused with a material by the place: yielding and large displacements, cracks,
  impact, shafts, the change with the shape.
* The stresses of single elements are not shown for it.

## Tests

`kangal-fe/src/directions/tests.rs`: even constants give the old result; a strip pulled at
an angle to the grain (R. M. Jones, Mechanics of Composite Materials, chapter 2); a bar
softer at its hot end. `kangal-analysis/tests/structure/by_place.rs`: a held bar with a
straight course of temperature, a wound tube under pressure, a hot wheel against its
sector. `kangal-heat/tests/steady.rs`: heat through a wound tube. Window:
`session_heat_tests.rs`,
`session_material_axes_tests.rs` (a spruce strip at an angle, heat along and across the grain).
