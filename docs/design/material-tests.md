# Material from Test

Laws of a material from measured curves. The pure part is `kangal-calibrate`, the
window `kangal-cmd-general/src/commands/material_test/` (command
`material_from_test`).

## Reading

`Test::read` takes two columns in named measures and gives engineering strain
and engineering stress in MPa. True stress becomes engineering stress with the
volume kept. In shear the strain is the tangent of the angle. Points of one
strain become their mean. The text of a file goes through `kangal_matdata::csv`.

## Fits

Every fit is a `Fit`: the law, its curve beside the points, the mean and the
largest difference as parts of the largest measured value, and notes that the
window shows.

* **Metal** (`metal.rs`). The elastic line goes through what lies between a
  tenth and four tenths of the 0.2 % proof stress; both are found by turns, so a
  strain that is off by the settling of the grips does not matter. Points after
  the largest force are left out: the bar necks there. A pressed specimen gives
  the same true curve and has no such end. Falling runs become their mean,
  because the library refuses a falling curve. Formulas: Swift `k (e0 + e)^n`,
  Voce `s0 + q (1 - exp(-b e))`, Ludwik `s0 + k e^n`. "Best" fits all three and takes the
  least score (`score.rs`: `N ln(rest / N) + 2 k + 2 k (k + 1) / (N - k - 1)`, Akaike 1974
  corrected for few points; within 2 of the least the one with fewer constants).
* **Rubber** (`rubber.rs`). Neo-Hooke, Mooney-Rivlin and Yeoh are linear in
  their constants; for Ogden only the exponents are searched. Pairs of Ogden are
  kept to `m a > 0`, which makes the law stable (Ogden 1972). Each difference is
  weighed by the measured stress plus a twentieth of the largest one. "Best"
  takes the law with the fewest constants whose difference is within 15 % (and
  0.2 points) of the smallest, among those stable where it was measured.
* **Stability** (`stable.rs`). After Drucker: the two by two stiffness of true
  stress over logarithmic strain, the volume kept, is positive in every
  direction. The range is searched from no strain outwards, down to a fifth and
  up to ten times the length.
* **Relaxation** (`relaxation.rs`). The times of the branches are spread evenly
  on the logarithmic scale, three for two decades, at most six. Only the shares
  are fitted, none below zero.
* **Relaxation at several temperatures** (`shifted.rs`). Each curve is moved along the
  logarithm of the time onto the one before, to later times only, where at least three points
  overlap. The times are those at the lowest temperature. Through the moves goes the formula of
  Williams, Landel and Ferry, or an activation energy when there is only one move or the formula
  has a constant below zero.
* **Settled loops** (`cycles.rs`). Half swing of stress over half swing of plastic strain:
  `R + sum C / g tanh(g e)`. The rates `g` are searched among twelve and then refined, the rest
  is linear and never below zero; the score says how many parts. It goes into the special law of
  the material (`special-laws.md`). Loops without a mean stress say nothing of the drift, and the
  window says so.
* **Creep** (`creep.rs`). `A s^n exp(-Q/RT) t^p` on logarithms. With one
  temperature Q has to be given; the law then holds at that temperature.

## Into the library

OK writes values of quality `Measured` with the source typed and a note that
names the law and its difference. What was not measured says so: the bulk
modulus of rubber (a thousand times the shear modulus, `Estimated`), Poisson's
ratio of a new metal (`Example`). Values of the same kind are replaced; the
curve of a metal joins those at other temperatures. A new material never takes
the place of one with the same name.

## Checked

The tests make curves from known laws and get the laws back. No fit is held
against a published measurement: a search found no freely readable table of the
tests of Treloar (1944).

## Not built

Tests with unloading, so neither the softening of rubber after its first
stretch nor the kinematic share of a metal; a test with a mean stress for the
drift; necking corrected to true stress.
