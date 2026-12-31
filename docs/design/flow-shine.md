# Walls that shine in a flow, and the sun

Between painted walls near room temperature light carries 5 to 6 W/(m² K), as much as still
air. A wall that lets no heat through is then not as warm as the air at it, and a sheet in the
sun is far warmer. **Walls shine at each other** in a flow with heat takes this in.

## Ways

* **From patch to patch**, through clear fluid (the usual one). `kangal_heat::sight` finds how
  much up to 700 patches of the walls and the openings see of each other, past all that stands
  between; `kangal_flow::shine` throws the heat to and fro in each round of the temperature.
  Openings are black and as warm as what would come in there, or as typed; round a body the
  rest of the view is open. Walls that slip and the mirror of a stream are mirrors.
* **By its mean over all directions**, where the fluid swallows light (`shine/light.rs`, which
  flames use too): one equation for the light, one more pair of terms in that of the heat. Up to
  15 % too much for hot gas before cold walls where light gets farther than a third of the
  room; refused where the fluid is nearly clear or light gets no farther than a cell.

Walls are grey and shine evenly to all sides. In the equation of a wall its own shine stands
beside the film, straight about its last temperature (`with_shine`, `Transport::lit` for a wall
whose other side is a body), so it always calms the rounds. A given temperature stays; its
shine is only told.

## Sun

A way and a strength, or a place and a time (`flow/sun.rs`): its place by the short formulas of
the US Naval Observatory, good to 0.02 degrees; its strength under a clear sky by the reviewed
formulas of SAND2012-2389, a mean of places that may be 10 % off. A wall takes up the beam where
nothing is in the way, as much of the sky and the ground as it sees, and what other walls throw
back. Glass is one number for all of it.

## Where it is

Setting: `FlowShine` in `kinds/flow_shine.rs`, rows in `commands/flow_rows/shine.rs`; the load
**Shining Wall** (`forms/shining.rs`) for faces that differ. Case: `flow/case/shine.rs`, what the
patches are and see `flow/shine.rs`, `flow/shine/views.rs`. Result: `WallValue::shine`,
`Flow::shone`; the remarks tell what the walls lose, what leaves, and what does not balance.

## Checked

`walls-that-shine` (two plates 441.03 W/m², a wall before a film 322.40 K, a plate in the sun
342.84 K), `gas-that-swallows-light` (0.571 and 0.211 of the heat of clear gas), two long tubes
through mirrors (567.0 W/m²), the sun on two days.

## Not built

Light by directions, so no pane of glass inside, no bands of wave length and no gas that swallows
little; shine that is thrown back as by a mirror; laws of moist air or smoke by wave length; a
gas under pressure, sections and parts that move; the sun that moves while the flow is followed
over time; handing the shine on to a thermal study; a picture of it on the skin.
