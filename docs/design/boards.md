# Design note: circuit boards

How warm a circuit board and its parts get, how long their solder and the copper of
its holes last, and how the board bears shaking, blows and forces at rest. The board is a plate drawn in OpenKangal; its layers, its
parts, vias and copper are said in the window. No file and no other program is
needed. How a kind of study is described:
[../patterns/study-kinds.md](../patterns/study-kinds.md).

| Part | Where |
|---|---|
| Layers, grid, temperatures, solder, vibration, board files | `crates/kangal-boards/` |
| What the three cases ask for and give | `crates/kangal-model/src/analysis/forms/boards/` |
| Commands, the table of the parts, pictures, texts, help, icons | `crates/kangal-cmd-analysis/src/forms/boards/` |

Units inside: mm, W, K, kg, N, MPa; conductivities W/(mm K), films W/(mm² K).

## The board

The body of the study, or the one Board points at, must be a flat plate: two flat
sides of nearly one area that make up most of its skin. Its outline with holes and
cut-outs comes from the triangles of its upper side. The axes are the two axes of
the part that lie most in it, so places are typed as the part is drawn; the top is
the side from which the first turns anticlockwise into the second.

A grid of cells, whose size is that of the mesh of the study (40 to 240 along the
longer side), covers the outline; a cell counts when its middle is on the board.

## Layers

The foils are spread evenly over the thickness: the first is the top, the last the
bottom; a single one is the top. Along the board a foil with the share `f` of copper
conducts

* as a **plane** with gaps: Maxwell's formula in the plane,
  `k = k_c ((k_c + k_l) - g (k_c - k_l)) / ((k_c + k_l) + g (k_c - k_l))`, `g = 1 - f`; it
  is the best a sheet with holes can do (Z. Hashin, S. Shtrikman 1962);
* as **tracks**: the mean of copper and laminate side by side and one behind the
  other, for half of them run each way;
* as islands (engine only): the same formula with the copper as the spots.

Through the board everything lies one behind the other. Vias add copper through all
layers: `n π/4 (d² - (d - 2 t)²)` over the area they stand in, and their filling.
Copper: 385 W/(m K). The laminate conducts better along its cloth than through it;
the material gives the value through the board, the case the one along it (0.8 as a
start; **to be checked** against the data sheet of the laminate).

## Temperatures

Finite volumes: each slab (foil or insulation) of each cell is one unknown, joined
to its neighbours by the resistances of the two halves. A part is the two-resistor
model of JEDEC JESD15-3: a junction with the power, a resistance to the board
(spread over the cells under it) and one to the top of its case; its sides pass
nothing. The case gives its heat to the air, through a gap filler to a heat sink of
a given resistance, or through one to a wall of a given temperature. The model is
known to be good to 10 to 30 %, and for steady states only.

The heat that leaves is compared with the power; more than 1 % apart is told.

## Air

| Choice | Film |
|---|---|
| still, upright | natural convection on an upright plate (`kangal-heat`, heat.md); the height is the size along the second axis |
| still, level | the same for a plate that looks up and one that looks down; size = area over outline |
| blown | mean along a flat plate from its front: `Nu = 0.664 Re^½ Pr^⅓`, from Re 5·10⁵ `(0.037 Re^0.8 - 871) Pr^⅓`; the length is the size along the first axis |
| own | one coefficient for both sides |
| a flow study | the films and air temperatures of its walls, cell by cell (`WallMap`) |

Radiation with one emissivity to surroundings of the air's temperature. Films that
depend on the temperature are found anew until nothing moves by more than 0.005 K.

## Solder

**Engelmaier-Wild.** A part and its board grow by different amounts; the joint in
the corner takes the difference:
`ΔD = L |α_p ΔT_p - α_b ΔT_b| / h` for balls and pads, and for leads of stiffness
`K` over an area `A` of solder `ΔD = K (L Δ(αT))² / (1.379 MPa · A h)`. Half of the
joints have failed after
`N = ½ (2 ε / ΔD)^m`, `1/m = c0 + c1 T + c2 ln(1 + t0 / t)`, T the mean temperature in °C, t
the time at an end in minutes.

| Solder | ε | c0 | c1 | c2 | t0 |
|---|---|---|---|---|---|
| tin, lead | 0.325 | 0.442 | 6.0e-4 | -1.74e-2 | 360 |
| 3 to 4 % silver, 0.5 % copper | 0.425 | 0.480 | 9.3e-4 | -1.92e-2 | 500 |
| 2 % silver | 0.250 | 0.480 | 9.3e-4 | -1.92e-2 | 500 |
| 1 % silver | 0.225 | 0.480 | 9.3e-4 | -1.92e-2 | 500 |
| tin, silver | 0.275 | 0.430 | 6.3e-4 | -1.82e-2 | 400 |

Source: W. Engelmaier, Solder Creep-Fatigue Model Parameters for SAC and SnAg
Lead-Free Solder Joint Reliability Estimation, IPC 2009, table 1 (its author calls
the lead-free values tentative). Lives scatter by a Weibull law with the slope 4
without leads and 2 with them (the same author, IPC-D-279); the window shows when
1 % have failed. A cycle is switching on and off, from the surroundings to the
temperatures computed, or a chamber with two temperatures for all.

Limits: the mismatch between solder and copper themselves is left out; stiff leads
are judged too well (the author says so); pins in holes are not judged; underfill is
not known. Half or twice the life is the usual scatter of such rules.

**Norris-Landzberg** carries a test over to use:
(Compare with Hand Calculation, "Solder joints: from a test to use")
`AF = (ΔT_t / ΔT_u)^n (f_u / f_t)^m exp(E (1/T_u - 1/T_t))`. Four published sets are in
`solder::Transfer`: tin and lead (Norris, Landzberg 1969), two for tin, silver and
copper (N. Pan and others 2005 with the dwell time; V. Vasudevan, X. Fan 2008) and one
fitted by M. Osterman (CALCE, University of Maryland, 2018) with the mean temperature.
Test: his example of 4.77 for 0 to 100 °C at 24 cycles a day against 20 to 60 °C once
a day.

## Pulses

A part may be on for a while and off again in rounds of seconds (`pulses.rs`). Its
junction then stores heat (J/K, typed), and so does every cell: copper 3.45 J/(cm³ K),
the laminate from its material. The equations are those of the steady board with the
films of the mean powers, stepped by a method of two stages and second order that does
not swing where nothing is stored (R. Alexander 1977). A step is a tenth of the shortest
time any part is on or off. The run starts from the steady board at the mean powers, so
a slow board has not to be waited for, and ends when the highest junctions of two rounds
differ by less than 0.1 K. Rounds of different lengths must divide the longest one.
By hand: 20 K/W, 1.5 J/K and 2 W for 30 s of 90 s go up to 26.6096 K and down to 3.6012 K.

Limits: all parts are switched on together at the start of a round; heat is stored at
the junction, not along the way through the case, so pulses much shorter than the
part's own time are judged too mildly or too hard; the picture is at the mean powers.

## Plated holes

The board swells in its thickness more than the copper tube of a hole. Both are springs
side by side over the height (`hole.rs`): the ring of board that pulls is half the height
wide, but no more than half the way to the next hole. Beyond its yield point the copper
follows a second, flat line. With `K`, how much the strain gathers at the worst place, the
range of a cycle is `K e`, and the cycles until half have failed solve
`N^-0.6 D^0.75 + 0.9 S/E (e^D / 0.36)^(0.1785 lg(10⁵/N)) = K e` (IPC-TM-650, method
2.4.2.1 D, for foil). Copper: E 82 737 MPa, second line 689 MPa, yield 172 MPa,
strength 276 MPa, D 0.3 (a study of copper wraps in plated holes, 2020, which reads 258
cycles at a range of 0.02 as this does). Above the glass point the laminate grows by
its second value. Checked by hand for 40, 100 and 165 K.

Told with every life: its `K`. The width of the ring, the preset 260·10⁻⁶/K above the
glass point (four times the one below) and the Weibull slope 4 are ours; they are typed.
Not judged: pins pressed in, filled holes, humidity.

## A life of events

Board Event loads say what comes back in a year: switching on and off, or two
temperatures for all, so often and with so many minutes at an end. A course of
temperatures over hours, begun anew when it ends, is counted (`course.rs`): it is
turned to start at its hottest, so every range closes; swings under 2 K are passed
over; the time at an end is that in which the course stays within a tenth of the
range of the turning point, both ends averaged, at least a minute. The last two rules are
ours; sources differ.

For each place (the solder of a part, the copper of a group of holes) the shares
`n / N` of a year add up to `D` (Miner), and `1 - exp(-ln 2 (D y)^b)` of such places have
failed after `y` years (`events.rs`). Places race: the shares that still work are
multiplied. A group of holes counts as one place. The window gives the years until 1, 10
and 50 % of the boards have a failure and draws the curve; two digits, for such rules are
good to a factor of two. By hand: 365 cycles of 20 to 80 °C and 50 of -20 to 60 °C on one
joint use 12.9 % a year; 1 % have failed after 2.69 years, half after 7.75.

Limits: the order of the events does not count; equal parts of one bad batch are not
independent; what happens once (a blow, mounting) is judged by itself in the two studies
below, not put on the curve.

## Vibration

The board is a thin plate on the same grid with the element of Bogner, Fox and
Schmit (cubics in both directions, slopes continuous). It is held at the corners of
the cells nearest to the faces of a Clamp (no tilt either) or of a Displacement
square to the board. The parts add their mass, not their stiffness. The answer to a
random or a sine shaking of the frame comes from the lowest motions
([response-by-modes.md](response-by-modes.md)); how much of the mass they carry is
told when it is under 60 %.

**The bow under a part.** Steinberg's rule for a board on its four edges:
`Z = 0.00022 B / (C h r √L)` inches as three times the root mean square, `B` the edge
beside the part, `L` its length, `h` the thickness, `r` 1 in the middle, 0.707 and 0.5
at the quarters. `r` is the half wave of that board: the rule is about how much the
board bends at the part. So here the curvature κ along the part is taken from the
motions, `κ B² / π²` is the bow of a half wave that bends as much, and it is held
against the rule with `r = 1`. For a board on four edges both are the same; for
other supports this is our reading of the rule.

| Joined by | C |
|---|---|
| wires at both ends | 0.75 |
| pins | 1.0 |
| leads on pads, bent | 1.26 |
| balls | 1.75 |
| pads without leads | 2.25 |

Life: `log10 N = 6.05 - 6.4 log10(Z / Z_limit)`; for a random shaking the peaks follow
Rayleigh's law, which gives 1.8·10⁷ cycles at the limit, the 20 million of the rule.
Beyond 3.85 times the limit fewer than 200 cycles are left and the line does not hold.
Source for the rule, `C`, `r` and the line: T. Irvine, tutorials on electronic parts
under random vibration (vibrationdata.com), after D. Steinberg, Vibration Analysis for
Electronic Equipment.

### Edges in guides

A line of holds that let the board tilt may resist it by `k` N·mm for each radian and mm:
`k ∫ (∂w/∂n)² ds` is added along the sides of the cells between held corners. A strip
between two such guides has 1.170, 1.750 and 2.183 times the frequency of loose edges at
`k L / B` = 1, 10 and 100 (derived by hand; clamped 2.267). The number is to be taken from a
measured frequency; the program names none.

### Shock

Half a sine of the acceleration of the frame goes through the motions in time
([response-by-modes.md](response-by-modes.md)), the bows of all motions are added
moment by moment, and the largest is held against six times the limit for shaking, for up
to 200 blows (Steinberg's rule as T. Irvine, Extending Steinberg's fatigue analysis,
2013, has it). It comes from parts with leads; for balls it is a guess, which the window
says. By hand: 50 g and 11 ms on a motion of 150 Hz move it by 0.787 mm without
damping, 0.747 mm with 5 %.

## Bending

Board Bending: the same plate at rest under forces on small square patches, held like the
shaken one (`pressed.rs`). A force is spread exactly over the part of each cell it
covers. The strain of the skin is `h/2` times the larger of the two main bends of the
surface; what counts is the largest at the four corners of a part. The program names no
limit: it depends on the thickness and on how fast the board is bent. By hand (double sum
of sines): 10 N on 2 by 2 mm in the middle of a loose board of 100 by 100 by 1.6 bend it
by 0.1659 mm. Supports that stand higher or lower than others are not known.

## What else is left out of the vibration

The stiffness of parts and stiffeners; the damping is the user's.

## The table of the parts

Table of Board Parts shows every Board Part of a case in rows: typed, pasted from a
spreadsheet, taken from another case (heat and vibration share the parts), or read
from a file. One undo step for all.

## Boards from a file

`crates/kangal-exchange/src/import/idf/` reads the Intermediate Data Format
3.0, an open text format, after its published description. The board file
(`.emn`, `.idf`) has the outline, the holes and the places; the library file (`.emp`),
found beside it by its name, has outlines, heights, `POWER_OPR` (else `POWER_MAX`),
`THETA_JB` and `THETA_JC`. A part on the bottom is turned over about its second axis
and then turned the other way.

* **File > Open** makes a product: the board as a plate with its cutouts and mounting
  holes, each kind of part once as a block, all placed. **File > Import** puts the
  same solids into a part. Holes of pins and vias are left out and counted.
* **The table of the parts** takes places, sizes, power and resistances from both.

Not read: panels of several boards; IPC-2581, which is large and seldom has thermal
values; pictures or plot files of the copper, whose share is typed per layer and per
area: a study keeps numbers and tables, and has no place yet for a picture of dots.

## Tests

Closed forms in `crates/kangal-boards/tests/`: heat straight through a board with and
without vias, a fin, a wall and a heat sink; the frequencies of a plate on its
edges and of a cantilever, Miles' formula, a sine at resonance, a strip between guides,
a needle on a plate, a part in pulses. Beside the code: the
rules by hand. In the window: `session_board_tests.rs`.
