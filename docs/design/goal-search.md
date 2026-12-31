# Goal search over dimensions, `kangal-optimize`

For goals that cost minutes: a study per point. The crate knows numbers only;
the caller changes the part, computes and tells the values.

- `Study`: variables with a range and perhaps a step, one or two goals (least or
  most), limits (at most or at least).
- `Search`: `next(count)` gives points to compute side by side, `tell` takes the
  values or a failure with its reason. `best`, `nearest` (when no point meets all
  limits), `front` for two goals, `course` (a value over one variable by the
  fitted surface) and `effects` (which variable matters). `search` is the loop
  over a function. The state is a value: a window can keep it between points.

## Method

1. First points: the present design, then a Latin hypercube, the best of 200 by
   its nearest pair; `3 d + 2` points, at most half of all.
2. A Gaussian process (Matérn 5/2, a length per variable) for every goal and
   limit; positive values are fitted by their logarithm where that makes them
   more likely (a stress over a thickness does, a squared error does not).
3. Two of three points go near the best one: the least of the fitted goal with
   the fitted limits kept, within a reach that halves after a miss. The third
   goes where the expected gain times the chance to be allowed is largest (Jones,
   Schonlau and Welch 1998). With two goals half the points go where the area
   under the front grows most, a quarter to each end.
4. Points computed side by side keep apart: the next one after the best by the
   surface goes beside it, where the surface is least sure.
5. Three kinds of points have no values. A **failed** one casts doubt halfway to the nearest
   good one: the search keeps some distance, and looks behind it all the same. An
   **unfinished** one, ended by a limit of time or memory or by a stop, says nothing: only
   the place itself, 1 % of the ranges about it, is left out. A **refused** one, a design that
   is certain not to exist, is a bound: seen from the nearest good point, nothing that lies at
   least as far out in every variable that led there is tried. A good point found behind it
   lifts the bound, since the refusal then says nothing of its surroundings. Design graphs
   give no refusals: a part that fails to rebuild may do so for many reasons.
   `Search::tell_again` gives a point without values another answer.
6. Done when the points are used up, or three near looks in a row find nothing
   new.

Verified by: Branin (0.397887), Hartmann in three variables (3.86278), Rosenbrock's
valley with four points at a time, a cantilever sized by hand with a failing region, the front of mass and
displacement of that cantilever against a fine grid.

## Choices

A variable can be one of a set (`Variable::of_choices`): a stock size, a material, an
item of a catalogue. It has no order the search may rely on and nothing between two
choices, so two different ones are a whole range apart and the same one is at no distance
(`place.rs`). The surface then learns what the choices have in common from the other
variables, and nothing from their numbers. The first points take each choice once while
there is room; the near looks change one choice at a time and keep the others; no point
is computed twice, and a search over choices alone ends when all were tried. A refused
point says something only of points with the same choices.

With many more choices than points most are never looked at: narrow them by what is needed
first (`need` of a catalogue).

Verified by: the lightest of eight stock tubes against trying all; a material beside a
thickness against the ratio of density and strength.

## Slopes

A value may come with its slopes along the variables (`Answer::with_slopes`), from an adjoint
or by hand; any of the goals and limits may lack them.

- The surface follows them: the kernel's own derivatives stand beside the values (Rasmussen
  and Williams 2006, chapter 9.4). How far slopes may be off is one more number found by
  likelihood, so slopes that scatter count little.
- Slopes that are wrong everywhere in the same way are **not** found like that: the surface
  bends to them between the points. So each point is held against its nearest neighbour: do
  the slopes tell the way from one to the other better than saying that nothing changes? If
  they do less than half of the times, from four pairs on, they are left out
  (`Search::foretold`).
- The first look has `d + 2` points in place of `3 d + 2`. Fewer still would miss other
  valleys. If the first values come without slopes it is as large as usual.
- A variable of choices has no slopes; those of the others count with every choice, and are
  held against the nearest neighbour with the same choices.
- At most 120 slopes go into a surface, those of the points nearest to the best one: the work
  grows with the third power.

Points until 1 % of the best is reached, by a separate program with the same method, for four
seeds:

| Problem | without | exact | 40 % too large | 30 % scatter | wrong sign |
|---|---|---|---|---|---|
| Cantilever, 2 variables, 2 limits (three seeds without) | 11, 13, 12 | 7, 7, 7, 9 | 8, 7, 7, 8 | 7, 8, 7, 9 | 7, 7, 7, 9 |
| Hartmann, 3 variables | 17, 17, 14, 15 | 8, 8, 12, 6 | 8, 8, 13, 8 | 8, 8, 12, 7 | 14, 14, 32, 14 |

## Steps

With `Settings::by_steps` there is no look around: the search begins at the design
there is and goes along the slopes (`steps/`).

- Around the best point each goal and limit is modelled variable by variable: straight
  where it grows, over the inverse of the variable where it falls (C. Fleury, "CONLIN: an
  efficient dual optimizer based on convex approximation concepts", Struct. Optim. 1
  (1989)). A curvature learned from the values so far is added, so that the model lies
  above them (K. Svanberg, "A class of globally convergent optimization methods based on
  conservative convex separable approximations", SIAM J. Optim. 12 (2002)).
- The best of the model within a box about the point is found through its dual. The box
  is a fifth of each range at first, 1.6 times wider after a good step and half as wide
  after a bad one.
- A step is kept only when the design is computed and truly better: less missed while a
  limit is passed, else a better goal with every limit kept. A design that fails counts
  as a bad step.
- It ends when the box is below 0.2 % of the ranges or no step promises anything.

It takes a handful of designs whatever the number of variables, and finds the nearest good
design, not the best of all. Two goals at once are refused; choices are left as they are.
A goal without slopes sends it back to the search above.

## Used by

The design loop (`kangal-loop`, `goal.rs`; [design-loop.md](design-loop.md)) and the
improvement of lenses (`kangal-optics`, `lens/improve.rs`).
