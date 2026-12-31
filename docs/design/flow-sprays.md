# Sprays, films, wear by grains, grains and gas both ways

Grains and drops of a flow ([flow-case.md](flow-case.md), "Grains that feel eddies") fly on ways
of `kangal-flow/src/read/tracks/`. What they do beside flying is `kangal_flow::spray`; the study's
side is `kangal-analysis/src/flow/grains/`, the settings are `FlowGrains::acts`
(`kinds/flow_sprays.rs`, rows `flow_spray_rows.rs`) and the load Spray Nozzle
(`forms/spray_nozzle.rs`). A study saved without `acts` is computed as before.

A grain that is followed stands for a lot: so many kg/s of like grains. `Rider` (`tracks/ride.rs`)
goes along with it, is told of every step and every wall, and may change the grain. `Cargo`
(`spray/cargo.rs`) is the rider of a lot; `Tracks::spray` sends all of them and sums what they did
in the order of their numbers, so any number of threads gives the same digits.

| Part | How | Where |
|---|---|---|
| Push, heat, vapour | in each cell what the drag gave the lot, taken from the gas (Crowe, Sharma, Stock 1977); weight and walls are not in it | `pass.rs`, `cargo.rs` |
| By turns | grains, then the flow with what they give it, half of the new values each time, until the largest changes by less than 1 %, 20 turns at most | `grains/turns.rs` |
| Drying | Abramzon and Sirignano 1989, transfer numbers held at 20; the temperature of the drop goes to its balance by a step that cannot overshoot, the square of its diameter falls evenly; at the boiling point as fast as heat comes in | `drying.rs` |
| Breaking | waves the gas draws (Reitz 1987) above a Weber number of 6 by the radius, and those of hard slowing (Patterson and Reitz 1998); what is stripped is a lot of its own once it is 3 % of one | `breaking.rs` |
| Joining | a lot meets drops the last pass left in the cell, as often as they are there; the lot stays as heavy and stands for fewer, larger drops, so mass, momentum and heat are kept over many meetings | `crowd.rs` |
| Film | on the cells along the walls, steady: weight and the pull of the gas against friction (Nusselt 1916); what lands runs to the next cells by the faces between them, until no way leads on | `film.rs` |
| Wear | Oka, Okamura, Yoshida 2005, by the hardness of the wall, speed, size and angle | `wear.rs` |
| Nozzle | full cone, hollow cone or fan from the middle of a face | `nozzle.rs` |

The flow takes `Case::fed`: a force in the momentum of each cell, heat beside that of friction, and
the vapour as made of the carried substance. When drops dry the substance is their vapour, and what
an Inlet brings of it is the moisture of the air. The mass of the vapour is not added to that of the
gas, whose density stays that of the case.

The film's speed is that of a thin layer with weight and pull: `ρ g h²/(3μ) + τ h/(2μ)`.

Heat into a drop is `π d λ Nu* (T - T_p) ln(1+B_T)/B_T`: with the mass it loses by
`π d (λ/c_vapour) Nu* ln(1+B_T)` this gives the known balance `B_T = c_vapour (T - T_p)/L` at the
wet bulb.

## Where they enter

Grains that come with the fluid are spread over the whole of each opening
(`kangal-flow/src/read/tracks/inlets.rs`), up to the rim less their radius, and each stands for the
same part of what enters. A net over the opening is weighted by the speed of what enters in each
square, summed by rows and along them, and an even row of number pairs, begun by the seed, picks
the places. So the pieces the cells cut out of an opening are not seen in the starts, the same seed
gives the same starts, and a small change of the flow moves them little, which the turns of
`turns.rs` need. An Inlet passes its fluid evenly, so there the slow cells beside the wall are not
asked; at an Open End the speed is that of the cells. The cells end at flat pieces: between these
and a round wall, a hundredth of the area at 8 cells across, no grain begins.

## What is typed and told

No open source confirms the constant of the wear for a pair of materials, from which Weber number a
drop splashes and how much comes back, nor that below which two join. They are rows with an order of
size to begin from; every result says so. Wear is never told without the hardness.

## Refused

Pushing on a flow over time, a gas that is pressed together or a flame; drops that dry without heat,
in a liquid or in such gases; a wall that is wetted by grains that are no drops; a nozzle on a face
that touches no fluid.

## Left out

Several liquids in one drop (one carried substance is computed), vapour that settles on drops, how a
sheet falls into drops at the nozzle, a film that dries, is torn off or makes waves, the pressure of
the gas on the film, wear that moves the wall, each wall with a hardness of its own, and grains that
strike each other: where they weigh more than a tenth of the gas a remark says so. Beds of grains
blown through by air belong there too.

## Known answers

Unit tests beside each part, `spray_tests.rs` for the balances: 1 kg/s of gas at 20 m/s and 2 kg/s of
grains at rest end at 6.667 m/s and lose nothing; a drop of 100 µm of water at 300 K lives 1.960 s;
wet bulbs of 14.0, 24.8 and 32.4 °C; a film of 0.1 kg/(s m) is 0.3014 mm thick; the wear of a wall of
1.53 GPa is worst at 32 degrees. `inlets_tests.rs`: each ring of a round opening has the grains of
its flow, and heavy grains that drift aside wear the wall behind it alike, at two sizes of the cells.
