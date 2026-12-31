# Fluids that change, bodies beside them

Code: `kangal-flow/src/fluid/`, `bodies.rs`,
`solve/rubbing.rs`; `kangal-analysis/src/flow/case/matter.rs`, `apart.rs`, `bodies.rs`,
`remarks.rs`; `kangal-cmd-analysis/src/engines/flow/matter.rs`.

## What is asked for

| In the window | Meaning |
|---|---|
| Its values follow its temperature | Viscosity, conductivity, heat capacity and density of a fluid of the library are those at the temperature of each place, at the pressure of the study. For flows well below the speed of sound: the pressure of the flow does not change the density. |
| Viscosity over the shear | Of own values: a law of powers with or without a yield stress, a melt (Cross), or from one viscosity to another (Carreau); with heat, over how many K it halves. |
| Its friction warms it | The work of the shear goes into the heat of the fluid. |
| Heat runs through the bodies too | Each body has the values of its own material. |
| The bodies begin with a temperature of their own | Over time, to see them warm up. |

Neither of the first two goes with a gas that is pressed together or that burns; those
have laws of their own.

## Decisions

* **Heat is carried in temperature**, with the mean capacity between the temperatures of
  the two cells of a face. As the mass balances, this is the balance of enthalpy.
* **Tables** (`OverTemperature`) have even steps; the volume of a kilogram goes straight
  between them, so a perfect gas is met exactly. Beyond the ends the last value stays,
  and a remark says so.
* **An end drawn out by speed or volume** is refused while the density follows: how much
  that is depends on how warm it leaves. A mass or an opening is taken.
* **A closed room of gas** keeps its mass, so its pressure rises; a remark tells by how
  much.
* **Bodies:** a cell of solid belongs to the body it lies deepest in. Where two bodies
  meet, the heat passes both halves of the way and the resistance of their connection
  one after the other. The steps of the cells along a slanted contact have more area than
  it; the resistance is raised by the cosine between them.
* **Connections:** a conductance, a layer of still air, or perfect. Radiation between the
  sides is refused by name. Bodies that touch without a connection pass heat freely.
* **A source of heat** warms the bodies whose faces it is given, evenly by volume, or all.

## What the remarks say

* Values at one temperature: by how much viscosity and density differ over the
  temperatures found, and from where to where the number holds within 5 %.
* A liquid of the library below its vapour pressure (known for water; else below none).
* Friction in passages at Reynolds numbers of 2300 to 20 000: measured in `flow-core.md`.

## Not in the window

Several fluids kept apart by walls are in the solver, with its own tests, and in
`kangal_analysis::flow`, but no command gives them.

## Viscosity over the shear

* **Warmth and shear** (`Shifts`): where the liquid is `a` times as thick at rest as at the
  temperature of the case, a solution or slurry is `a` times as thick at every rate, and a
  melt follows `a m(a g)`: it also begins to thin at a rate `1/a` times as fast. Moulding
  has the second for its melts by the way its law of Cross is written.
* **Rounds that settle.** The part of the new speed that is held back used to grow with the
  viscosity itself. Where pressures or a force drive the flow, a middle hundreds of times
  as thick as the layers at the walls then gained its speed over thousands of rounds. Such
  flows hold back a fifth of the friction they did, a twelfth with a yield stress, and a
  twentieth between walls under a force. The least pull the pressure counts a cell with
  must be no more than that hold: with more of it slow liquids swung ever wider. The speeds
  are solved over groups of cells, for no sweep finds a plug that moves as one. The
  flow has settled only when its viscosity stands too.
  These numbers come from a separate calculation of a channel with 12 and 20 rows of
  cells, an inlet of given speed or given pressures, and a liquid with and without mass:
  laws of powers from 0.3 to 1.4 took 50 to 1500 rounds, a paste 1000 to 2800.
* Laminar and steady only: a turbulent flow, steps in time, moving walls, filters and
  grains are refused by name.
* **The Reynolds number** is that of the plain liquid with the same loss in a round bore
  (`Shear::as_plain`), so that a laminar loss stays 64 over it.
* **Remarks** (`kangal-analysis/src/flow/sheared.rs`): how fast it is sheared at the walls,
  for the law was measured up to some rate only; a pull above 0.1 MPa, where melts slip;
  and what the loss would warm it by when that is not computed.
