# Design note: Electric Machine, Machine Layout

A motor or generator with magnets, computed from the drawn part: the magnetic
field in a flat section across the axis, rotor position by rotor position. Voltage,
torque, cogging, losses; on wish the whole range of speed and torque under the limits
of a supply. How a kind of study is described:
[../patterns/study-kinds.md](../patterns/study-kinds.md); fields in space:
[electro.md](electro.md).

| Part | Where |
|---|---|
| Mesher of the section, shared with the slices ([slices.md](slices.md)) | `crates/kangal-volmesh/src/flat/` |
| Field, gap, winding, losses, range | `crates/kangal-machine/src/` |
| From solids to outlines and back, pictures, heat by place | `crates/kangal-analysis/src/machine/` |
| What it asks for and gives | `crates/kangal-model/src/analysis/forms/machine.rs` |
| Command, texts, help, icons, sentences | `crates/kangal-cmd-analysis/src/forms/machine/` |
| A first layout from wishes, and its outlines | `crates/kangal-machine/src/layout/` |
| The dialog that draws it | `crates/kangal-cmd-part/src/commands/machine_layout.rs` |

Units inside: mm, s, V, A; flux density in V·s/mm² (1e6 T), torque in N·m,
speeds in 1/min. Angles to the left are positive, seen against the axis.

## What the user says

* **Bodies and materials.** What a body is follows from its material: a remanence
  makes a magnet, a B-H curve iron, any other metal a conductor, the rest is as
  air with its permeability. Metal without any magnetic value is refused: a shaft of
  steel taken for air would be a silent fault.
* **Sheets.** Of the stack only a part `k` is iron. In the section that is a mean over the
  length: `B(H) = k B_iron(H) + (1 - k) μ0 H`. The strongest flux density told is that in
  the sheets, the mean over `k`.
* **Poles.** The bodies that are magnets are sorted by angle into the poles, north and
  south in turn, each magnetised as chosen; a closed ring takes the poles into itself.
  Magnet, the load of Magnetic Field, gives a single body its own way.
* **Slots.** On the circle through the middle of the conductors the gaps between the
  teeth are counted. Which phase lies where follows from the star of the slots, below; or the
  user says it with Phase, for all conductors.
* **Part of a machine.** When the section repeats, only the smallest repeating part is
  computed, with the opposite sign on its second side where the poles are odd in number. A
  drawing may itself be one of `n` alike parts.

## The field

The potential `A` along the axis obeys `div (ν grad A) = -J - curl (ν Br)`. Six-node triangles
with curved sides, `ν(B)` from the curve of the iron, Newton's method with a step chosen by
the energy. On a circle a little outside the machine `A = 0`; on both straight sides of a part
`A` is equal or opposite.

**The gap has no elements.** Between two circles in the air `A` is a sum of
`(a r^k + b r^-k) e^(ikθ)`; the evenly spaced nodes on both circles are coupled by it exactly
(after A. Abdel-Razek et al., IEEE Trans. Magn. 18 (1982) 655). Turning the rotor by `α` only
turns the waves of its side by `e^(ikα)`: no new mesh, no noise of a mesh in the cogging, and one
pattern of the matrix for all positions.

**Torque.** From Maxwell's stress on a circle in the gap, which with the waves is a sum
without error of its own. It is held against a second way in every study: over a whole
number of half periods the work of the voltages, `∫ Σ i dΨ`, is the work at the shaft plus
nothing else when the currents are sines and the field comes back to where it was. The
result says by how much the two differ, and warns above 2 %. A third, the slope of the energy
at constant currents, is in the tests.

## Windings

For `Q` slots and `p` pairs of poles a coil side in slot `j` has the electric angle
`2π p j / Q`; the six zones of 60° give phase and sign (star of slots, for example
J. Pyrhönen, T. Jokinen, V. Hrabovcová, Design of Rotating Electrical Machines, chapter 2).
A winding exists when `Q / (3 gcd(Q, p))` is whole. The factor of wave `n` is the sum of the
phasors of all sides of a phase over their number. The tests hold it against tables: 12
slots and 10 poles 0.933, 9 and 8 0.945, 12 and 8 0.866, 36 and 4 0.960.

## From the field to numbers

With `Ψd`, `Ψq` the linkages of the peak of a phase in the axes of the rotor,
`T = 3/2 p (Ψd iq - Ψq id)`. The angle of the magnets is found from the field, not from the
drawing. Voltage in steady running: `u = R i + j ω Ψ`.

**Heat of the windings:** `3/2 R i²`, `R` from the drawn area of the conductors, the part of it
that is metal, the length of the iron and the wire at both ends. When that is not typed it is
taken as half a circle over the way from slot to slot. All conductors are taken to share the
current evenly: thick wires at high frequency lose more.

**Heat of the iron:** the loss of the steel at 1.5 T and 50 Hz is parted into that of the
currents in a sheet, `σ d² / 12 <(dB/dt)²>`, and the rest, which goes with `f B²`. Both are
summed over the triangles from the course of `B` over the positions, so waves of any shape count.
In the rotor, where `B` pulses about a mean, only the first is taken; small loops are left out.
The names of steels after EN 10106 (`M270-35A`: 2.70 W/kg, 0.35 mm) give both numbers; those of other letters mean another loss and are not read.

**Cut edges** (`cut_edges.rs`), off unless a number is given: the part with `f B²` grows by `1 + c exp(-x / d)`, `x` the
way to the nearest outline of a body of iron; where the drawing goes on in the next pole nothing is cut. A strip `b` wide
has `2 d / b (1 - exp(-b / 2 d))` of `c` in the mean, so strips of several widths give both. `d` = 3.75 mm was measured on
strips cut by laser (Sundaria and others, ICEM 2018); no `c` is offered, since it hangs on steel, tool and wear. That
the edges also lead the field worse is not in it: it needs the curve of the edge itself.

**Magnets:** the field against their direction, `H` along `-Br`, is compared with their
coercivity at the temperature of the analysis; from 70 % the result warns. Beyond it a magnet
loses strength for good, which the field does not follow.

## The whole range

For currents on a grid of size and angle the linkages, the torque and the iron loss are
computed, and curves laid through them. From these: at each speed the most torque with the
voltage and the current within their limits, and for a given torque the current with the
least heat. The supply is a steady voltage `U`; phases joined in a star see at most
`U / √3`, in a delta `U` (the round part of the voltage of three half bridges). With the windings
joined at speed the current is that where `Ψd = 0`.

## Slant

Without current every place along the length is as it is alone. So a slant over the angle `γ` takes from wave `n` of the
linkage the factor `sin(n p γ/2) / (n p γ/2)`, and from the curve of the cogging the same with its own waves: no field more is
computed. With current the length is taken in slices, turned evenly from end to end, each with the same current and its own
full iron; torque, linkages and heat are their means. `S` slices leave the waves alone of which a whole number lie from
slice to slice: a slant over some slots needs more slices than that.

## Outside the iron

The ends of the coils are bows of thin wire from slot to slot, as high as the length of the wire allows, with their image in the
face of the iron (the same way along the face, the other way across it); the linkage of a phase follows by Neumann's integral
from the place of every coil, the two other phases carrying the current back. It is in all voltages told, not in the torque. An
estimate, some 20 %: small against the slots of long machines. A ring of a cage is computed alike.

## Forces for vibration and sound

From the waves of the gap at every position: `(Br² - Bt²) / 2μ0` outwards and `Br Bt / μ0` along the circle, summed over each
tooth: a pull, a push aside, and a moment about the middle of its face. They repeat with twice the frequency of the
currents. The teeth pass a short wave on as a long one (order 10 on 12 teeth is order -2), so the waves told are those of
the teeth. A rotor off the middle by `d` is pulled aside by at most `π R l B² d / (2 μ0 g)`, `B` the peak of a wave; for two
pairs of poles or more.

## A switched supply

A sine held against a triangle switches each leg of a half bridge. The voltage beside the sine, summed up over time, is
the flux beside the sine; over the inductances for a small change of the current, found with two more currents, it gives
the current beside the sine. The resistance is left out of that step. The heat told is that of the resistance
alone. The triangle is taken a whole number of times in a period.

## Cage motors

A study of its own (`cage_motor`): voltage and frequency are given, and the current follows. Each side of the gap swings as a
sine at its own frequency, the stator at `f`, the rotor at `s f`, and is computed in its own frame with complex numbers. The
one wave of the gap with `p` pairs of poles that goes round with the field joins both; all other waves end at the opposite side.
Since that one wave is a single number for each side, the equations of both are solved apart and joined by two equations.

A bar has the voltage its ring currents leave: with currents alike from bar to bar but for `2π p / Q` the rings count as
`Z / (2 sin²(π p / Q))` more in each bar, `Z` a piece of one ring. The current in a deep bar crowds as the field makes it.
The iron takes the reluctivity of the peak at each place, found in rounds. Torque follows from the same wave; it is held
against the power of the supply. The slip of the largest torque is found between the computed slips by a parabola over the
logarithm of the slip.

Bars must lie whole in the computed part: a part whose sides cut one is refused.

## Machine Layout

Part Design draws a first machine from torque, speed, voltage and size: magnets on the
surface of a rotor inside. For every pairing of poles and slots with a good winding, and for
a row of bores, the machine is laid out in one pass:

* The flux density in the gap from the magnet and the gap in series, the gap made longer
  by the slots (F. W. Carter, Electrician 47 (1901) 925), 5 % lost beside the way.
* Teeth for 1.5 T and yokes for 1.3 T; what is left between them is the slot, with
  parallel teeth.
* The ampere turns from the area of the slots, its metal part and the current density; the
  length from `T = 3/2 p Ψ i`.
* The turns from the voltage, with the inductance of gap and slots; branches side by
  side when one conductor in series is too much.
* The hole of the rotor from a shear stress of 25 N/mm² in the shaft.

The one with the least heat, long ones held back, wins. Without a diameter it is the
smallest whose iron is no longer than 0.7 of it. OK makes four bodies, each a sketch and a pad;
nothing remembers the wishes. The tests compute the field of layouts of 2 and 40 N·m and
hold torque and linkage to what the formulas promised.

## What it does not say

The field is that of a long machine: what leaks at the ends is left out, so short ones give
less than told. Nor are there: currents in magnets, sleeves and thick wires,
friction, windings of other than three phases, gaps along the axis. A cage motor has no slot waves over
time (ripple, their heat in the bars), no slanted bars, no second cage and no faults. The result and the help say so.

## Checks

* A ring of magnets in a smooth gap against the closed form of the waves; a part against the
  whole; torque on three ways: `crates/kangal-machine/tests/known.rs`.
* A round magnet in a bore with six wires, flux and torque in closed form:
  `magnet-in-a-bore` in `crates/kangal-verify`.
* A motor drawn as solids, lying any way, and its heat handed on in full:
  `crates/kangal-analysis/src/machine/tests.rs`.
* Slant, cogging, coil rings, force waves, switched legs: closed forms beside each file of `crates/kangal-machine/src/`.
* A thin layer of metal on a smooth rotor against the closed form of the layers, at five slips, with the balance of
  power: `crates/kangal-machine/tests/cage.rs`.
* Open: a machine with measured values.
