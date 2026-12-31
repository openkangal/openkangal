# Compare with Hand Calculation

A computed result can be wrong in ways no mesh shows: a load in the wrong
unit, a support that holds too much, a part left out. A simple calculation
beside it finds these. The command puts one of a set of textbook formulas next
to a case and says how far they are apart and whether that is to be expected.

## The formulas

They are in the crate `kangal-handcalc`, which knows nothing of documents,
meshes or the user interface. A formula (`Formula`) is data: its id, name, how
it is written, its source, what it assumes, its inputs and outputs, and two
functions: one works out the outputs, the other names the assumptions these
values break. Each kind has a file and one line in `KINDS`. A new kind needs
nothing else: the dialog, the tree, the file and the report read the data.

An output says which result of an analysis it stands against (`Against`): the
von Mises stress, the first or third principal stress, the largest shear
stress, the displacement, the first frequency, the highest or lowest temperature of a study
of heat, or nothing.

| File | Formulas |
|---|---|
| `beam.rs` | bar in tension; beam by its supports, with the shear part; first frequency of a beam |
| `shaft.rs` | round shaft or tube in torsion |
| `plate.rs` | round and rectangular plate under pressure, held or supported |
| `hole.rs` | hole in a plate of finite width in tension |
| `cylinder.rs` | thick cylinder under pressure; press fit |
| `spinning.rs` | disc, disc with a bore, thin ring |
| `bolt.rs` | bolts in tension and shear |
| `screws.rs` | group of screws with a force beside it, and one that tilts a bracket |
| `welds.rs` | group of fillet welds with a force beside it, and one that bends it |
| `lug.rs` | lug and its pin, pulled along, across or on a slant |
| `bent.rs` | bent bracket; sheet round a bend: wall left, strain, angle to bend to |
| `cut.rs` | force of a cut and how far a wall gives way; part in a vice |
| `column.rs` | column that buckles |
| `contact.rs` | ball on a flat face |
| `crack.rs` | crack in a wall, eight shapes; the formulas are in `kangal-crack` |
| `mass.rs` | one mass on a spring |
| `heat.rs` | heat through a wall, tube or ball; fin and pin; plate, rod or ball that cools; thick body with a sudden surface temperature; the formulas are in `kangal-heat` |
| `solder.rs` | cycles of a temperature test carried over to use; the rules are in `kangal-boards` ([boards.md](boards.md)) |
| `conductors.rs` | two bars there and back, two round loops, charging without a wire; the formulas are in `kangal-electro` ([electro.md](electro.md)) |
| `gap.rs` | even gap of air or another gas |
| `liquids.rs` | column on shut in gas, broad weir, share of bubbles, grains that settle, front that boils or melts ([flow-two-fluids.md](flow-two-fluids.md)) |
| `waves.rs` | wave on open water, sea by its height and period, slender and wide pile in waves, line partly on the ground ([floating.md](floating.md)) |
| `rooms.rs` | gas as a spring, room that empties through a hole ([closed-rooms.md](closed-rooms.md)) |
| `punch.rs` | piece that flies against a sheet |
| `film.rs` | oil pressed out between round plates; gas between a swinging strip and a wall |
| `housing.rs` | piece of a turning body against a metal ring and against one of fabric |

A chain of tolerances (`chain.rs`) is not a `Formula`, it has as many inputs as sizes:
[tolerance-chain.md](tolerance-chain.md).

Every formula has a test with an example worked out by hand.

## Piece that flies against a sheet

`punch.rs` stands alone: nothing in it is held against a case. It gives the speed
above which a blunt piece shears its outline out of a flat sheet, its speed behind
it, and the thickness that just holds it. Formula, the number of each material and
the range of the tests are from DOT/FAA/AR-03/37 (Lundin and Mueller, 2005); two of
its shots are the test. The report says itself that much heavier pieces may do more
than the formula and pieces that bend or break up less. Outside of what was tested
(sheets of 1.6 to 9.5 mm, pieces of about 0.65 to 0.8 kg, about 45 to 265 m/s) the
window says so. For a ring, a held sheet or the lasting dent there is the
[Impact](impact-cases.md) with a shield.

## Piece of a turning body against a ring

`housing.rs` stands alone too: nothing is held against a case. The metal ring is
sheared out along the outline of the piece, with the shear strength of titanium at high speed that DOT/FAA/CT-89/20 takes
from tests; another metal needs its own, and that of a slow test is only a guess. The
test is the example of that report: 750 000 in-lb on 5.79 by 0.159 in need 0.66 in. It
gives the energy a ring of some thickness holds as well. The fabric ring has two
numbers, from rings at full size and from sheets shot at, and shows both.

## Which formula comes first

`Design::formula` looks at the loads and the shape: a moment about the longest side is a
shaft, pressure in a bore a cylinder, on a thin part a plate, a pull along the longest
side a bar or, across a hole, the plate with a hole; a force across it a beam.

## Proposed values

An input says where its value can come from (`Proposed`). `hand_check/
proposed.rs` reads the box around the bodies, the smallest full round hole and
the largest full round outside, the material of the first body, the resultant
of the forces, the first pressure and speed, and the mass. A cylinder counts
as full when the pull of its normals cancels, so a fillet is no hole. What
nothing says is an example value and is marked as one: it has to be typed.

Only what the user typed is stored (`HandCheck::typed`). The rest is proposed
again whenever the check is shown, so it follows the design.

## What is compared

The largest value of the case, or the value at a place the user clicked. The
largest stress often lies at a support or a corner the formula knows nothing
of, so clicking a place is offered at once.

The verdict compares the largest difference with what is usual for the formula
(`usual_difference`, 3 to 10 %):

1. within it: they agree;
2. beyond it, and the values break an assumption: to be expected, with the
   assumption named;
3. beyond it, and an input is only an example: type the values of the part;
4. beyond it for no such reason: look at the place, the supports, the loads
   and units, then the mesh.

## Where it is kept

`Analysis::hand_checks` (optional), below its case in the
tree, and in the section Values of the report.

## Checks

Every formula has an example worked out by hand in `kangal-handcalc/src/tests.rs`.
`kangal-analysis/tests/hand_formulas.rs` computes parts that meet the assumptions
and holds them against the formula, no further apart than it calls usual: thick
cylinder, spinning disc with a bore, pulled plate with a hole, round and
rectangular plates held and supported, the six beams, their first frequencies
and a twisted shaft. Press fit, bolt, column, ball and single mass are checked by
their examples alone.
