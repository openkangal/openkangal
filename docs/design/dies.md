# Dies, screws, threads and blown sheets by formula

Code: `kangal-dies`; `kangal-model/src/analysis/forms/{dies,blown_sheet}.rs`;
`kangal-cmd-analysis/src/forms/dies/`. The same laws in a flow study:
[fluids-that-change.md](fluids-that-change.md); filling of moulds: [moulding.md](moulding.md).

Two studies of numbers alone, for the time before anything is drawn.

## Dies and Screws

Units inside: mm, N, MPa, s. The law of the liquid is `kangal_flow::Shear`; it holds in any
set of units that fits together. In the window viscosities are in Pa·s as everywhere.

* **Round bore and slot.** The stress grows straight from the middle to the wall. Summed by
  parts the flow is `Q = (π R³/3) (g − ∫ (τ/τw)³ dg)` and `Q = (w h²/4) (g − ∫ (τ/τw)² dg)`
  over all rates up to `g` at the wall. So every law goes without being turned round, and a
  yield stress needs nothing of its own.
* **Rectangle.** `div(m grad u) = −G` in a quarter of the section, on 12 and 24 cells along
  each half side, carried on to cells of no size. The viscosity of the last round is taken
  whole, but half on a logarithmic scale for liquids that thicken. With a known flow the
  slope of the pressure is set anew in each round.
* **Outlets of one room** have one pressure; it is sought until they pass the flow together.
* **Measured curve:** a line through the logarithms gives K and n. Rates a capillary tells
  are raised by `(3n + 1)/(4n)` with the slope of the curve at each point.
* **Screw:** drag forward and pressure back in a shallow channel, for a plain liquid.
* **Thread:** speed `v0 D^(z/L)`, pull `3 m Q ln D / L`, for a plain liquid without weight
  and cooling. Above 20.218 it swings by itself.

Told as remarks: walls pulled with more than 0.1 MPa (melts slip), loss that warms the
liquid by more than 10 K, short channels, slots that are none, rates beyond the measured ones.

## Blown Sheet

The free bubble is evenly thick and sticks where it touches; the volume stays. A cone of half
angle `b` keeps `(1 + sin b)/2 (r/R)^(1/sin b − 1)`, the upright wall of a trough of width `w`
keeps `2/π exp(−4y/(π w))`, and a corner left round with radius `q` keeps
`(2 q/w)^(4/π − 1)` of what there was when the floor was met. A balloon of rubber with
`W = c1 (I1 − 3) + c2 (I2 − 3)` takes `p = 2 t/(r x³) · 2 (x² − x⁻⁴)(c1 + c2 x²)`.

## Tests

Closed forms of the law of powers in slot, bore and three outlets, a paste in a bore, the
flow through square and flat rectangles against a separate calculation and a published table,
the pressure of a balloon with its highest and lowest, the thickness left in cones and a
trough, a drawn thread and a metering zone.

## Left out

* What is lost where a channel begins, slip along walls, and melts that remember how they
  were stretched: no case with a known answer.
* How much a strand swells behind the die. The number of a slow plain liquid is known, but
  the outline has to move with the mesh of a slice, which no engine here does yet; for melts
  it would be a lower end only.
* A sheet blown with its real law into a drawn mould; sagging and blowing of a hose; glass.
