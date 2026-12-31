# Design note: cooling items by their numbers

A sink, a fan, a heat pipe or a chip is mostly bought. It can be drawn and meshed, or told by its numbers. This note
says how the numbers go into a study of heat. The laws are in `kangal-cooling`, which knows no documents; what a study
does with them is `kangal-cmd-analysis/src/engines/cooling_items.rs`.

## One form for all

Whatever stands on a face ends as a link: `heat = conducts (T_face - around)`. With the area of the faces that is a
film. An item with a source inside is a link too, only that `around` is then no place in it. So nothing new enters the
equations, and an item works on one body, on several, and over time, where it stores no heat.

A number a data sheet has to give stands at 0 until it is typed. The study then stops and asks for it by its name; no
usual value is taken for it.

Two commands put them on faces: Cooling Item and Part by Resistances. No data of makers are shipped.

## Fans

`Fan` is a curve of pressure over flow, straight between its points. At another speed the flow goes with the speed, the
pressure with its square and with the density; curves are taken as measured in 1.2 kg/m³. Side by side the flows are
added, one behind the other the pressures. It works where its curve meets the loss, on the piece right of a hump. Where
the pressure still rises with the flow no steady state is sure, and that is said.

## Sinks blown through

`Fins::blown`, for a flow that begins even between the plates and is not turbulent. With `D = 2 gap`,
`X = length / (D Re)`:

    Nu = (7.541² + (0.64 / sqrt X)²)^(1/2)
    f Re = (24^2.5 + (3.48 / sqrt X)^2.5)^(1/2.5)
    loss = (Kc + 4 f Re X + Ke) rho U² / 2
    R = 1 / (C (1 - exp(-h A / C)))

Known for 3e-4 < X < 0.15 and Re < 2300 (within 2 % of the flow computed step by step); outside it is refused. All air
goes through the fins, and none leaves over the tips. Free in a box a sink does worse.

## Sinks in still air

`Fins::in_still_air`: `Nu = (576 / R² + 2.873 / sqrt R)^(-1/2)` with `R` the Rayleigh number of the gap times gap over
height. Far apart each side is a plate by itself, close together the gap is full of moving air. The film follows the
temperature, so it goes into the study as a table over it, with the air at the mean of foot and room. Above a Rayleigh
number of 1e9 by the height the air tumbles, and the table ends. Radiation is not in it.

## The foot

`Foot` adds what heat loses on its way from a small source outwards: the series for a round source on a round plate
with a film below, 150 terms; held against the disc (a thin plate) and the half space (a thick one). Other shapes count as round ones of the same area. The film is that of the sink behind.
Known for sources from a hundredth of the plate on.

## Heat pipes

`HeatPipe` has the two ways through wall and wick, and four limits: the wick draws no more, the vapour goes as fast as
sound, it tears liquid off, the wick boils. How well a wet wick conducts lies between 3.6 and 195 W/(m K) for the same
grains of copper, by how they hang together. So a study takes the resistance and the most heat from a data sheet or a
test. A state in which the pipe would carry more is refused: it dries out, and its resistance holds no longer.

## Peltier coolers

`Peltier::from_sheet` takes the three numbers of a data sheet. With the sink on the hot side the module is a link again,
since both sides are linear in their temperatures. When the hot side cannot give off what the current makes there is no
state, and that is refused. The solution tells the hot side, the power, and the current that would cool most with this
heat: more current than that warms.

## Parts as two resistances

`Part` gives its heat down to the face and up through its top, with closed sides; good to 10 to 30 %
([boards.md](boards.md)). In a study it is a film against the air and a heat flow, so that it stands among the heats
below. Inside is told at the warmest place of its faces.

## Exchanger faces

`Core` cuts a face into strips along the way of the liquid, each with its own air. No study uses it yet: a flow has to
give the air of each strip.

## Who warms whom

`kangal_analysis::heat::who_warms_whom` makes each heat of a steady state 2 % of all heats larger and solves again. The
difference for each W is one column of a table, by the warmest place of each body and of where each heat enters. So it
is right where films follow the temperature, near the state; one more state without heat and one with half of it show
whether it holds far from it too. That costs a run for each heat and three more; the factor is not kept.

The study of that name lists every body with a limit by the share it uses, `(T - air) / (limit - air)`, with the two
heats that warm it most. For a component the drop from inside to case is added, for heat made in that body alone. No
limit is ever assumed. Heat that is regulated, or comes from a flow, a current or another study, is refused.

## Known answers

In the tests of the crate: a sink at 2, 4 and 6 l/s and with a fan on it; the best gap in still air and both ends of its
rule; two feet and a source that fills the plate; a copper pipe with water; a module that gives its data sheet back, and
a chip on it; an exchanger of 1838.2441 W with even air and 1781.2478 W with uneven; a part of 5 W. In
`kangal-analysis/tests/who_warms_whom.rs`: bars, held at one end.

## Left out

- An item against the same one drawn, in a flow study, has not been run; nor items as cells of a flow.
- Sinks of pins: no formula was confirmed.
- The usual exponents by which an exchanger follows its flows: they were not confirmed.
- Choosing an item from a catalogue: catalogues live in graphs ([market-items.md](market-items.md)) so far.

## Sources

Micromachines 10 (2019) 80 for the losses at both ends; Bar-Cohen and Rohsenow for the gap in still air, after open
lecture notes; Yovanovich, J. Electronic Packaging 125 (2003) 169 for the foot; arXiv 2411.11518 and a paper of the
thermal workshop TFAWS 2024 for heat pipes. The film and the friction between plates, the module, the strips and the
table of who warms whom are derived.
