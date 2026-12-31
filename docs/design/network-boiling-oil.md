# Flow Network: fluids that boil, and oil hydraulics

Two additions to the [Flow Network](network.md): circuits of water with steam or
of a refrigerant, and cylinders with the valves that steer them.

## Fluids that boil

`crates/kangal-matdata/src/real/` holds the values, for other solvers too:

| Fluid | Taken from | Range |
|---|---|---|
| Water with steam | IAPWS-IF97 regions 1, 2 and the boiling line; viscosity R12-08, conduction R15-11, surface tension R1-76 | 0 to 350 °C liquid, to 800 °C vapour, to 100 MPa; not the region round the critical point |
| R134a | one function of density and temperature (Tillner-Roth and Baehr 1994); the rest on the boiling line from the NIST Chemistry WebBook | 200 to 369 K where it boils, to 455 K as vapour, to 3.65 MPa |

A result outside these is refused with the name of the point; on the way there
the formulas go on evenly, so that a search finds back (`RealState::inside`).

**Unknowns.** Between the first bubble and the last drop pressure and temperature
are the same, so such a point has pressure and heat content, J/kg
(`solve/layout.rs`, `HEAT`). `Substance::Real` carries the whole state at an end
of a component; everything else asks it as it asks a gas. Pressures of these
circuits are those at the wall and the energy of motion is left out of the heat
content; a gas has total pressures.

**Pipes** (`part/wet.rs`). Friction by Friedel, by Lockhart and Martinelli or by
Müller-Steinhagen and Heck, with the friction factor of the network for each
phase; the vapour runs ahead by (ρ_l/ρ_v)^(1/3); the momentum gained counts. The
values are those in the middle of a piece, so a pipe in which much boils needs
several. The three laws differ by some 40 %, which the result says. A flow at
the speed of sound no longer feels the pressure behind it.

**Holes and valves** pass what both phases in balance reach without losses, the
largest over all pressures on the way. That is too little for a short hole and a
liquid close to boiling, which has no time to boil: the switch *Too short to
boil in* takes it for a liquid. In between, up to a tenth of vapour, the two go
over into each other; that is our own choice.

**Films** (Heat Path, *Of the channel*): Shah where it condenses, Liu and
Winterton where it boils, that of one phase near both ends.

**Heat exchangers** (`exchange/boiling.rs`). For a heat the temperatures of both
streams are known along the way; the conductance it needs is summed over twenty
pieces and the heat is the one that needs what is there. Only for streams
against each other or the same way, without metal between them.

**Rooms with both phases** have two points: liquid leaves at the first, vapour at
the second (`Link::draws`). A closed circuit can be told the mass it holds; its
settled state then finds the pressure (`Network::charges`).

**Machines.** *Compressor by Volume*: ρ V n times the part filled, ideal work over
an efficiency, both also by the pressure ratio. *Steam Turbine*: one nozzle and
one wheel whose torque falls straight with the speed.

## Oil hydraulics

* Air in bubbles, a part X of the volume at one atmosphere: the density and with
  it the stiffness follow; what dissolves does not count (`Liquid::stiffness`).
* Movers (`mover.rs`, `solve/moving.rs`): a rod and a spool have a place and a
  speed as unknowns. A chamber is a full tank whose volume follows the rod, and
  the work of the fluid leaves its energy.
* The ends of the stroke give by 0.01 mm at 300 bar and only push back.
* Rubbing is Fc + (Fs - Fc) exp(-(v/vs)²), turned round within a millimetre a
  second: a loaded rod creeps.
* A four-way valve is four edges that share one spool of second order.
* Reducing, sequence and counterbalance valves open by a sum of three pressures,
  each times a number (`Pilot`).
* While a network settles rods are held where they start.

## Checked against

`kangal-matdata/src/real/tests.rs`: the values printed by IAPWS, and the WebBook.
`kangal-network/src/tests/boiling.rs`: a boiling pipe of 4 m marched outside this
program, the states of a cooling plant between 280 and 320 K, steam through a
turbine, a drum, a closed plant with its charge. `part/wet.rs`: largest flows of a
nozzle, friction, films. `tests/oil.rs`: speeds and pressures of a cylinder
behind a valve by the closed formulas, its own frequency, a pump, a motor.

## Not here

The region of water round the critical point and above 800 °C, plants above the
critical pressure; other refrigerants, mixtures, oil in the refrigerant; air that
dissolves in oil; hoses that give more than their oil (type a smaller bulk
modulus); how a flow lies in a level pipe; metal between streams that boil; a
drawn diagram of the circuit.
