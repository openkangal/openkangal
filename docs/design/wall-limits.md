# Design note: Limits through a Wall

Vessels, pipes and housings are often judged not by their largest stress but by the mean and the bending of the stress through their walls.
`ana_wall_limits` does that with the limits of the user: the program ships none, for those of published rules are bought, and an example with
made-up numbers says so in its name.

## Parts

| Part | Does |
|---|---|
| `kangal-post`, `linearise.rs` | splits a stress along a line into mean, bending and peak; `linearise_widening` does it on a cut around an axis, which is wider outside |
| `kangal-walls` | reads the file (`rules.rs`); forms the sums, one number of each, and holds it against its limit (`judge.rs`) |
| `kangal-cmd-analysis`, `wall_limits/` | reads the studies along the lines and turns the stress into the axes of the wall; tables and words |
| `commands/results/wall_limits.rs` | the window |

## Rules it keeps

- Tensors are added first and the number is formed last. A range is the number of the difference of two tensors, over all pairs of states,
  the empty one among them.
- "Strict" keeps the bending of the two stresses in the wall and of the two shears through it, and drops that of the stress through the wall
  and of the shear in it. The means stay.
- The program cannot see whether a stress goes away by yielding: the user says it for each study (warmth, forced ways) and for each line (at
  a change of shape, where bending counts with the range).
- `S` is straight between the rows of the file and an error outside them. Of several loads the lowest of their strengths counts, of a range
  that of the weaker state.
- The wall axes: x along the line; y around the axis of a body of revolution, else the direction in the wall with the largest stress of all
  loads together.
- The widening cut counts from a thickness of a tenth of the radius on: below that it moves the mean by less than 1 %.

## The file

JSON: `name`, `edition`, `number` (`mises` or `shear`), `bending` (`strict` or `all`), `S` (by material: `T` in °C, `S` in MPa), `cases`
(`name`, `k`), `checks` (`take`: `Pm`, `PL`, `PL+Pb` or `P+Q`; `limit`: a formula; `range`; `name`), `sums` (`name`, `factors` by group, one
number or two for a load that helps or hurts, `for` a check or `all`) and `own` (`name`, `value`, `limit`: formulas). Formulas have units and
may read `Pm`, `PL`, `PLPb`, `PQ`, `S`, `k`, `T` and `t`. A member that is not known is refused, so a misspelt one does not pass unseen.
The analysis keeps the text of the file, not its place.

## Doubts it tells

Shear at an end above 5 % of the stress (a free side has none); outside over inside radius above 1.5; a line off the plane through the axis;
groups of a sum that no study has.

## Left out

- How far a local mean stress reaches along the wall; the report says that it is not checked.
- More than six loads with two factors in one sum: refused. Choosing the factor by the sign of one component is not built.
- Studies that do not add up, such as nonlinear ones.
- The factors of any rule for tests and rare cases: not confirmed, so not even in the example.
