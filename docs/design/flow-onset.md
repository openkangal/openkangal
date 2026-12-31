# Where a layer turns turbulent

`kangal-flow/src/turbulence/onset.rs`, `kangal-analysis/src/flow/onset.rs`; rows in
`flow_rows/onset.rs`.

The usual equations make a layer turbulent from the front edge on. `Corrections::onset` puts a
share of the time over them, 0 calm and 1 turbulent. What is made of `k` is multiplied with it,
what dies away no less than a tenth, and `omega` is made as before. In a layer the blend of the
usual equations stays that of the wall, or `k` would turn to its outer constants in the middle of
a calm one.

| `Onset` | How | Not with |
|---|---|---|
| `Everywhere` | as usual | |
| `At` | a line: calm on the walls before it, within three thicknesses of a calm layer | |
| `ByStream` | two equations: the share, and the thickness number at which it will turn, carried along from the stream (Langtry and Menter 2009) | zones that turn, for it sees the speed from outside; flows over time |
| `InPlace` | one equation: the share, with the stir taken in each place (2015) | |

All need the usual equations, smooth walls and thin cells in the film (y+ below 1): the law of the
wall is that of a turbulent layer. A study refuses them otherwise, and with fast gas, flames,
walls that move, a round section, or a flow within a part. `k`, `omega` and both new values are
carried with the second order, for the first moves the place by more than the model errs.

The pieces of the formulas do not meet exactly where they join. That is so in the model. For the
one equation the term for layers that strongly slow down is left at nothing: the source prints
its factor in two ways, and its page is marked as unfinished.

## The stream

A stream loses its stir on the way: `omega = om0 / (1 + 0.0828 om0 x / U)` and `k` goes with it to
the power 1.087. What is typed is the stir at the bodies, so the study works back to where the
stream enters, and refuses a stir that cannot come so far. The result tells what arrived.

## What is read

On each face the friction by strips along the stream: the layer turns between the strip where it
is least and the one where it is highest then. Told are the place, the length, and which part of
the wall is calm. The share itself is in `TurbulentFields::share`.

## Known answer

A smooth plate, stream stirred by 3.35 % at the edge: friction begins to rise at 1.17e5 (by the
stream) and 1.32e5 (in place), and is 0.00415 at 5e5; the drag up to 1e6 is 0.00398, against
0.00425 when all is turbulent (`plate-turns-by-stream`, `plate-turns-in-place`). The numbers are
from the layer equations marched along the plate, written apart. Measured friction was not at hand
as numbers.

## Not built

Turning by the flow across a swept wing, by roughness and by waves; fast gas; the line drawn on
the skin; other lines on each face; the share carried over from one computation to the next, so
each begins with all turbulent and needs about twice the rounds.
