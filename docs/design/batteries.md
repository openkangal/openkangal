# Design note: batteries

How long a pack of drawn cells lasts and how warm it gets, whether a cell that
overheats takes the others with it, what a cell gives from its layers, and what it
loses with the years. How a kind of study is described:
[../patterns/study-kinds.md](../patterns/study-kinds.md).

| Part | Where |
|---|---|
| Cells, packs, layers, ageing, runaway | `crates/kangal-battery/` |
| What the studies ask for and give | `crates/kangal-model/src/analysis/forms/battery/` |
| Drawn bodies as cells, results, texts, help, icons | `crates/kangal-cmd-analysis/src/forms/battery/` |
| Heat of the cells in a study of heat | `crates/kangal-cmd-analysis/src/engines/heat_losses.rs` |
| Round cells among the standard parts | `crates/kangal-standard/src/families/cells.rs` |

Units inside: V, A, ohm, s, W, J, K; capacity in Ah, charge from 0 to 1. A current is
positive when the cell is discharged.

## The circuit of a cell

`V = U(charge) + (T - 298.15 K) dU/dT - I R0 - Σ u`, `du/dt = (I R - u) / t`. The
resistances stand in tables over charge and temperature, straight between the points;
outside, the ends hold, and that is told. A step takes the exact answer at a constant
current, so a pulse is right for any step. Heat: `I² R0 + Σ u²/R - I T dU/dT` (D. Bernardi
et al., J. Electrochem. Soc. 132 (1985) 5).

The cells of the library are single makes named by size and kind. Their sources and what
is not known of them stand with them in `library.rs` and in every result. The heat of
entropy is known for none of them and left out; a table of one's own can have it.

**From a measured discharge**: `R0`, `R1` and the open voltage at some charges by least
squares, the time `t1` by search. One steady current cannot tell `R0` from the open
voltage and is refused.

## The pack

Cells beside each other share a row; the rows follow each other. Each step solves the
rails of a row with the joints of its cells as one equation with two neighbours for each
cell. A current feeds a row at one end or at opposite ends. A power is met by the current
at which `I V` is that power; when no current does, the pack is too weak and the run ends.
It also ends when any cell reaches its lowest or highest voltage, is empty or full.

Heat: each cell is one lump with a resistance from its inside to its skin, cooled by a
film on the drawn skin or by a resistance to a plate. A coolant that carries off a finite
W/K gets warmer from cell to cell in their order. Heat between cells is left to the study
of heat, which takes the kept course of each cell (Heat over Time) or its mean (Steady
Heat), body by body, by name. It does not come back: the pack keeps its own temperatures.

What went into the load, the wiring and the cells is compared with what the cells lost,
and the heat likewise; more than 1 % apart is told.

## From the layers

The single particle model with electrolyte: S. G. Marquis et al., J. Electrochem. Soc. 166
(2019) A3693. One round particle for each electrode, the salt through both electrodes and
the separator. Materials and usual values: C.-H. Chen et al., J. Electrochem. Soc. 167
(2020) 080534; electrolyte: A. Nyman et al., Electrochim. Acta 53 (2008) 6356.

Told: above twice the capacity in an hour the particles no longer work alike; only the
reactions follow the temperature; where the salt runs out the model ends. When the
negative electrode falls below 0 V against lithium in charging, metal can settle.

## Ageing

| Cell | At rest | In use |
|---|---|---|
| nickel, manganese, cobalt | `(7.543 V - 23.75) 1e6 exp(-6976/T) d^0.75` | `(7.348e-3 (V̄ - 3.667)² + 7.6e-4 + 4.081e-3 DOD) √Q` |
| iron phosphate | `1654 exp(charge) exp(-4148/T) √d` | not known here |

J. Schmalstieg et al., J. Power Sources 257 (2014) 325, 2.05 Ah, 35 to 50 °C; E.
Sarasketa-Zabala et al., as given in Appl. Sci. 10 (2020) 5330. `Q` is reckoned in rounds,
so that a cell of another size is not said to age faster. Left out because the constants
could not be compared with a source: the rise of resistance, and use of iron phosphate.

## Heating that feeds itself

Four reactions (film, negative electrode, positive electrode, electrolyte) by T. D.
Hatchard et al., J. Electrochem. Soc. 148 (2001) A755, and G.-H. Kim et al., J. Power
Sources 170 (2007) 476, measured with graphite and cobalt oxide. The contents go with the
capacity. The heat of a cell is typed, or the larger of what the reactions gave and the
electric energy in it. A cell counts as run away when half of its positive electrode has
reacted and it once heated itself by 20 K a minute above 150 °C. The speed alone misleads:
the film gives it for a moment, and a heater stopped there would show a pack that holds.

Against the oven tests of a cobalt cell: at 145 °C it holds, as measured; at 155 °C it runs
away after 34 minutes, measured 51. The model has no electrolyte that boils off.

Between two drawn cells a gap filled with conductivity `k`:

* cylinders: `G = 2π k L / acosh((4w² - D₁² - D₂²) / (2 D₁ D₂))`, `w` from axis to axis;
  they see `D L (√(X² - 1) + asin(1/X) - X)`, `X = w/D`, of each other;
* blocks: `G = k A / gap` over what faces.

Other shapes, and cells that lean, are refused. Air counts with 0.042 W/(m K) and lets
radiation through; a barrier fills the gap and stops radiation.

Three runs: as given, heat and paths times 1.3, and divided by 1.3. The 1.3 is a rule of
this study, not a measured spread. `Heat that may pass` is searched for with the larger
heat. **Not in it**: vented gas, ejected particles, fire, currents from the cells beside,
barriers that melt. So "it spreads" is a strong sign and "it stops" is needed, not enough;
the result and the help say so.

## Known answers

In `crates/kangal-battery/tests/`: a pulse and the rest after it, a constant current and a
constant power (closed); two unlike cells on two rails (closed); wiring; one lump warming
up; a coolant that gets warmer; the capacities measured for the 18650 cell at four rates;
constants fitted back; the layers at a slow current and twice the area; the oven tests of a
cobalt cell at 145 and 155 °C (which runs away, not when); balances of energy.
