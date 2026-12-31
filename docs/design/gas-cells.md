# Fuel cells and electrolysers

A study of numbers (`gas_cell`) for cells with a membrane whose gases come from outside, computed by `kangal_battery::gas_cell`. Form `kangal-model/src/analysis/forms/gas_cell.rs`, window
`kangal-cmd-analysis/src/forms/gas_cell/`. [Batteries](batteries.md) hold their charge inside and are other studies.

`V = E - u - i d/s - i r - u_c`: without loss `E = 1.229 - 0.85e-3 (T - 298.15) + 4.3085e-5 T (ln p_H2 + ½ ln p_O2)` in atm with the steam taken off; the slow side by oxygen on platinum, both ways; the membrane by its water; the
contacts; the supply of oxygen where its largest current is given. The side of the hydrogen is left out: 1 to 3 mV at 1 A/cm². An electrolyser adds the losses. Heat is counted against liquid water, 1.4812 V.

Along the channels (`along.rs`): 20 pieces, hydrogen and air the same way, one voltage, the oxygen in the middle of each piece, its largest current with its share. Hydrogen is pure, so only its amount counts.

It holds from 50 to 100 °C; a gas so dry that the membrane does not conduct is refused.

## Known answers

80 °C, 1.5 bar, saturated, 150 cm² of platinum, 25 um, 2 A/cm² at most: 0.831690 V at 0.1 A/cm² to 0.661120 V at 1.9; an electrolyser of made-up numbers 2.486714 V and 66.1226 kWh/kg; gases of 50 cells at 100 A
(`gas_cell/tests.rs`). They test the sums: no measured cell was compared.

## Left out

Numbers for electrolysers, for which no open source was confirmed: they are typed, and refused until they are. Hot cells, flooded pores, ageing, the cell in a mesh.

Sources: Energies 18, 1754, 2025; arXiv 1811.09811.
