# Design note: Winding and curing

Fibres wound on round bodies, resin that cures, corners of laminates that close. Three
studies of numbers alone (Winding, Curing, Cured Corner) and the switch *The plies are
wound on a round body* of a Thin Part.

| Part | Place |
|---|---|
| Formulas | `crates/kangal-wound` |
| What the studies ask for and give | `crates/kangal-model/src/analysis/forms/wound` |
| Engines, words, help | `crates/kangal-cmd-analysis/src/forms/wound` |
| Wound plies on the elements of a wall | `crates/kangal-cmd-analysis/src/forms/thin/wound.rs` |

## Winding

A stretched fibre keeps `r sin a`, the least radius it reaches (`a` between fibre and
meridian). The band, `B` wide, touches the opening `r0` with its edge.

- **Thickness** (`band.rs`): every fibre of the band has a least radius of its own, so
  `t(r) = t(R) S(r) / S(R)`, `S(r) = asin(min(r, r0 + B) / r) - asin(r0 / r)`. It is thickest
  at `r0 + B` and thin at the opening itself. The usual formula of one line has no bound where
  the band turns, so it is not used. `S` is exact on a flat end; on a dome it holds as far as
  each fibre follows its own free way.
- **Angle**: the mean of the fibres by the length each lays there, `cos a = (B / r) / S(r)`, with
  `r - r0` for `B` below `r0 + B`.
- **Turn** (`turn.rs`): `L tan a / R` along the cylinder, a straight line over a flat end, an
  integral over half an ellipse whose end is taken away by a change of variable.
- **Pattern** (`pattern.rs`): `n = 2 pi R cos a / B` bands are needed, `N >= n` taken. A circuit
  goes on by `k` places; `k p = 1` or `-1` by `N` lays a band beside another after `p` circuits
  and fills every place once. The five with the least turn to add are told.
- **First size** (`netting.rs`): the fibres alone carry the pressure.

Openings that are not alike are refused with the friction the fibre would need.

## In a Thin Part

The Layup says the order, the materials and which plies are hoops (90 degrees). Hoops lie on
the cylinder alone. Every other ply becomes a quarter, a half and a quarter at plus, minus and plus
the angle: the bands of both ways are woven, and one way on top of the other would twist an open
wall when it is pulled. They have the thickness of
their radius, whatever angle the ply has in the Layup. The axis is that of the first
round face under the plies; a wall that is not round about it is refused, and so is a place
inside the opening. The drawn solid keeps its even thickness: the elements have the wound one.
The angle turns by 90 degrees within one width of the band, so six elements or more
belong over two widths at the opening.

## Curing

Through the thickness of a plate whose faces follow the oven, 20 cells over the half.
`dq/dt = (k1 + k2 q^m)(1 - q)^n`, or the law of the epoxy 3501-6, whose constants are by the
minute and which jumps at `q = 0.3`. A step cures each cell in parts of at most a hundredth at the
mean temperature, then takes a backward step of heat with exactly the heat of what was
cured, up to four rounds; it is halved when a cell cures by more than 0.05 or warms by more than
5 K. The glass point follows `T0 + (T1 - T0) l q / (1 - (1 - l) q)`. The part keeps its shape
from the last time the middle falls below it.

Heat of the reaction, glass points and shrink of a real resin are asked for: no open source
that was read confirms them. The heat that stands in the window is an example.

## Cured Corner

With the strains free of stress `el` along the bend and `et` through the wall, each
`(1 + alpha dT)(1 + shrink) - 1`, a wall that turns by `b` turns by `b (1 + el) / (1 + et)`. Radius,
thickness and stiffness drop out. `b` is 180 degrees less the inside angle; the open text that
was read calls it the enclosed angle, which is the same at 90 degrees only. The tool turns by
`b (1 + et) / (1 + el)`. In a drawn solid with its Layup, Plies in Body has the same strains
(warming and `Lamina::shrink`) in its elements.

## Known answers

`crates/kangal-wound/tests/known.rs`, worked out apart:

- Radius 100, opening 20, band 10: thickness 1.778317 (at 60), 3.139925 (40), 8.139264 (30, the
  most), 2.141724 (20.5) times that on the cylinder; the volume of the layer is that of its
  strip.
- The turn over half a ball is half a turn, over a flat end a straight line.
- Length 500 with flat ends: 61.5624 bands needed, best 64 with 21 on and beside after 3,
  1.17048 degrees to add.
- 70 MPa, 2000 MPa, 15 degrees: 1.875644 and 3.374356 mm; 54.7356 degrees needs no hoops.
- The epoxy at 450 K: 0.53062, 0.83650, 0.96639 cured after 10, 30, 60 minutes. Plates of 5, 20 and
  40 mm pass the oven by 0.587, 9.263 and 39.111 K; the heat adds up.
- A corner of 90 degrees, 35e-6/K through the wall, 160 K, 0.5 % shrink: closes by 0.961647
  degrees; drawn with 120 inside 0.641098, with 60 inside 1.282195.

In the window: `session_wound_tests.rs`, and `session_wound_layup_tests.rs` with half a drawn
cylinder, whose wound plies pull like +30 and -30 degrees laid by hand.

## Not there

Ways held by friction, openings that are not alike, bodies that are not round, the shape of the next
layer on a heap; strength of a vessel with an inner skin; voids, resin that flows; stress from
a stiffness that grows as it cures; friction between part and tool; tapes laid by machines.

## Sources

1. S. Koussios, Filament Winding: a Unified Approach, thesis, TU Delft 2004: free ways.
2. NASA report 19870017604, equations 4.1a, b and table 4.1: the epoxy 3501-6, after W. I. Lee,
   A. C. Loos, G. S. Springer 1982.
3. R. Landgraf et al., arXiv 1310.8264, equation 26: the glass point after DiBenedetto.
4. Materials 16 (2023) 4844, equation 2: corners, after Radford and Rennick 2000.

Thickness by `S`, pattern, first size, the plate and the angle that counts at a corner are derived
in our own words from these.
