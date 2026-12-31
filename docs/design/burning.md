# Design note: burning

`kangal-burn` answers what a gas flame does without a mesh: for burners, stoves,
boilers, dryers, engines. It is pure and knows neither part nor window.

| Question | Function | Method |
|---|---|---|
| How much air, how much heat | `Fuel::air`, `lower_heat`, `upper_heat` | atoms and heats of formation |
| How hot at most, what is in the smoke | `flame` | least free energy at constant pressure and enthalpy, NASA RP-1311 |
| The same as worked by hand | `flame_complete` | whole burning, nothing falls apart |
| Does it ignite by itself, when | `ignition` | rates in a gas at rest, constant pressure |
| How short may gas stay before the flame goes out | `stirred`, `blow_out` | rates in a stirred vessel |
| How fast and how thick is a flat flame | `front` | one-dimensional flame with heat and gases spreading |

## The flat flame

Newton's method with steps in time that grow, on places that are halved where something
turns. How heat and gases spread is not found again for the small steps of the slopes.
Two things keep it from settling, and are dealt with: a rate that rises while the fuel
goes jumps to nothing at its end, so orders below one fade below 1 % of the fuel (10 % on
the first places); and a trial that uses up more than there is runs back instead of
standing still. A flame that stands while long steps find no solution counts as found.
Halving the places once more changes the speed by 0.2 %.

## Data

* Heat, enthalpy, entropy of 18 gases: NASA TM-4513. A test holds the numbers of
  both ranges against each other at 1000 K and against the heat of formation; a
  wrong digit fails it.
* Rates for igniting and for going out (`rates.rs`): one step for methane and propane,
  two for methane, from Westbrook and Dryer as quoted by the open sources named there.
  Hydrogen and kerosene have none: the functions that need them say so.
* Rates for flames that travel (`front/travel.rs`), kept apart from those: the same
  steps for methane and propane, one step after Marinov and others for hydrogen, one
  with the energy of Freeman and Lefebvre for kerosene. The first step has a factor for
  each mixture, set so that `front` runs as fast as measured at 1 atm.
* Spreading of heat and gases: molecule sizes of NASA TR R-132 and the kinetic
  theory of gases; kerosene as dodecane, from its critical point.

## What a number is worth

* Temperatures and gases at rest with themselves are good to a few kelvin; soot and
  liquid water are not among the gases, and a mixture that would leave soot is
  refused.
* Stays before a flame goes out, and above all times to ignition, show how pressure,
  warmth and air act; their size is not to be relied on. The published rates were made
  for the speed of flat flames, but with other laws for how heat and gases spread: with
  those here they give propane 0.25 m/s for 0.41 measured, methane 0.24 with two steps
  and 0.05 with one for 0.36.
* The speed of a flat flame is right where its factor is set, within 1 %. One factor for
  all mixtures would not do: lean propane would run nearly twice too fast. Elsewhere
  it was held against other measurements (`flame_range`; the window says whether a case
  lies inside):

| Fuel | Set at | Held against | Farthest off |
|---|---|---|---|
| Kerosene (RP-3) | air ratio 0.67 to 1.25, 450 K, 1 atm | 400 to 480 K, 0.25 to 1 bar; Jet A-1 at 473 K, 1 to 6 bar | 11 %, lean at 6 bar |
| Methane | 0.63 to 1.43, 298 K, 1 atm | to 500 K; to 20 atm | 25 %, rich and heavy |
| Propane | 0.63 to 1.43, 298 K, 1 atm | to 500 K; to 1.5 bar | 12 % |
| Hydrogen | 0.33, 0.56, 1.0 and 1.43 (373 K), 1 atm | to 473 K; to 2 bar | 18 % |

  Air behind a compressor of 4 to 6 bar is a little warmer than was measured, 480 to
  530 K: the window then says that the speed is a trend.
* Nitric oxide of `flame` is what the gas would hold after a long time. Real flames
  leave far less. `nitric` follows the thermal way in time instead.
* The many steps of a real flame can be read from a file:
  [reaction-schemes.md](reaction-schemes.md).

## In the window

**Flame** (`forms/flame.rs`, `kangal-cmd-analysis/src/forms/flame/`) asks for fuel,
air ratio, oxygen of the air, temperatures, pressure, heat lost and power. It always
gives temperature, smoke, amounts and the curves over the air ratio; speed, going out
and igniting when switched on: the speed for all fuels, the others for methane and
propane. It is a study of numbers alone, without a part. Its sentences tell too little air, much carbon monoxide, a flame near going out, and
that rates of one or two steps show a trend.

The adiabatic values are held against O. A. Marzouk, Engineering, Technology &
Applied Science Research 13(4), 2023: methane 2224 K and hydrogen 2379 K in air of
298 K at 1 atm.

## In a flow

`kangal_flow::Burning` makes the steady flow solver one of slow gas with a density of its
own in each cell. Carried are the share of the stream of fuel, the fuel not burnt, the
carbon monoxide (with two steps) and the heat held, chemical heat included; density
follows from mixture and temperature at the pressure of the room.

* **Mixing.** Eddies mix fuel and air at 4 times their rate of dying (Magnussen and
  Hjertager 1977). With rates chosen, the slower of the two counts, so a flame can go
  out. The first 200 rounds burn by mixing alone, which lights it.
* **Light.** One equation for the light in all directions (P-1), a grey gas whose
  absorption is the Planck mean of steam, carbon dioxide and carbon monoxide
  after the fits of the TNF workshop. The walls take up the share typed.
* **Rising.** Where the study lets warm fluid rise, hot gas does.

A trend and not a number: carbon monoxide, unburnt fuel, whether a flame just stays
alight. Left out: gas that falls apart in the heat (some 100 K too hot where fuel and
air just match), soot and its light, drops, nitric oxides, flames over time. Heat and
gases spread alike, the thickness of the smoke is that of air, and the second constant
of Magnussen and Hjertager, for a flame not lit yet, is not used.

It is checked against balances by hand in a duct (`burning_tests.rs`) and the gas flame of a
burner in a round chamber measured by Garréton and Simonin 1994 (verification problem
"flame-in-a-chamber", 15 % on three gas temperatures).
