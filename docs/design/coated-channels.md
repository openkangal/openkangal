# Coated channels

A study of numbers (`coated`) for a gas, thin in air, that reacts on the wall of round channels, computed by `kangal_burn::coated`. Form `kangal-model/src/analysis/forms/coated.rs`, window
`kangal-cmd-analysis/src/forms/coated/`.

The stream is that of a pipe without swirls, `2 v (1 - r²)`; the gas spreads across it, and the wall takes `k c`. 200 rings, way by steps of the second order that damp the sharp start. Beside it stands the answer by
hand, `exp(-2 k_all L / (r v))` with `1/k_all = 2 r / (3.6568 D) + 1/k`, which takes too little near the inlet. `k` is typed for one temperature with its barrier, or comes from the part of all hits that stays,
`g √(R T / (2π M))`. Of a thick coat `tanh f / f` works, `f = √(k s / D_s)`.

Refused: a Reynolds number above 2100, and a wall without its number. Told: how much holds the gas back in the stream, a stream that is still finding its shape, a sticking part that holds on an empty wall only.

## Known answers

What is left for walls of 1 and 10 `D/r` at three ways, the fall far from the inlet (7.3136 for a perfect wall, M. Woerner 2026), the part of a coat, a sticking part (`coated.rs`).

## Left out

Walls whose places fill up, several gases, the warmth of the reaction, and such a wall in a flow study.
