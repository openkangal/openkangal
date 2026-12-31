# The air of rooms

What a flow can be asked for beside speeds, pressures and heat when it is the air of a room:
gases that mix into it, its moisture, how old it is and how people feel in it. All are options
of Flow through a Part (the gases of Flow around a Part too), and one load, Gases that Enter.

## Gases that mix

Up to three gases beside the air, each a part `Y` of the mass (`kangal-flow/src/gases.rs`):

    d(rho Y)/dt + div(rho u Y) = div[(rho D + mu_t / 0.7) grad Y]

What is left over is air. `D` is that of the gas in air at 20 °C and 1 bar, taken to the
temperature with the power 1.75 and to the pressure with its inverse. After each round what lies
outside 0 to 1 is cut off, and told when it is more than a millionth of all.

With *Light gases rise* the density is `p M / (R T)` with `1/M = sum Y/M`: the density of the
air (which may follow its temperature) times `M / 28.964`. The gases then have a round with every
round of the flow; without it they are computed once the flow stands. Viscosity, conductivity and
heat capacity stay those of air. Not with a gas that is pressed together, a fuel, moving walls or
several fluids. The search for sensitivities refuses gases whose weight moves the flow.

Kinds stand packed: the first row is a gas, rows without one come last, so that the number of a
gas is the same in the study, the load, the pictures and the results.

## Moisture

`p_sat = 1000 exp(16.6536 - 4030.183 / (t + 235))` Pa, as in the standard on comfort (0.4 % below
the steam tables at 0 °C, 0.5 % above at 100 °C). A humidity typed at an inlet is one at the
temperature of what enters there.

With heat, vapour settles where a wall is colder than the dew point. Heat and vapour cross the
layer at a wall alike (Chilton and Colburn): `g = h/c (D/a)^n`, `n` 2/3 in a turbulent flow and 1
in a laminar one, where both only spread, and what settles is
`g ln[(1 - Y_wall)/(1 - Y_air)]`. It is taken out of the air. Its heat of settling is told and not
handed to the wall; no film runs, no drops dry. Vapour can rise above 100 % in the room: mist is
not computed, and the notes say so.

`kangal_flow::air::Condensate` holds the smooth film of an upright wall in still steam (Nusselt),
with the thickness and the amount that runs down. No study asks for it yet. By how much air in the
steam slows it could not be confirmed and is left out.

## Age

A value that is 0 in what enters and grows by one second each second. The mean over the room
twice over is the time in which all its air is changed, whatever way it takes; the age of the air
that leaves is volume over flow. Their ratio is 1 for a plug, 0.5 for stirred air. A room without
a way out is refused.

## How people feel

Mean vote and dissatisfied people after Fanger as in ISO 7730, draught by the model of the same
standard. Two sets of numbers for the draught are in print; the study says which. The
temperature of the clothes is found by halving.

- Values are means over the air at 0.1, 0.6 and 1.1 m above the floor, which is the lowest place
  of the room against *Down*. The picture shows the vote in every cell.
- The walls are felt with their mean temperature by area.
- A person who moves feels 0.3 m/s more for each met above 1.
- The swings of the speed come from the turbulence; 40 % without one. They are kept within the 10
  to 60 % the formula knows.
- Outside 10 to 30 °C, 1 m/s, 0.8 to 4 met, 2 clo, 2700 Pa or a vote of 2 the notes say so.

## Known answers

`air_tests.rs`: three rooms of the standard, humidity and dew points, the draught, the film.
`gases_tests.rs`: the weight of air with helium, the age in an even stream, what settles against
what the air lacks.

## Left open

Heat of settling into the walls, mist and drying; radiation to a person by direction; gases in
liquids; the mixture's own viscosity and heat capacity; gases with moving walls.
