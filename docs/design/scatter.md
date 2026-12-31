# Share of parts that fail

`kangal_optimize::scatter` answers: when dimensions, loads and materials scatter, how many of a thousand parts fail,
and how sure is that number? Parameter Study asks for the scatter of its inputs and shows the share
([parameter-study.md](parameter-study.md), "Scatter"); Load Scatter draws loads for whole fields
([load-scatter.md](load-scatter.md)).

## Inputs

`Law`: even between two values, normal, skewed (its logarithm is normal), weakest link (Weibull 1951), or measured
values with straight lines between neighbours. The inputs are taken as **independent**; ones that go together
(strength and hardness of one melt) are not covered. `Fixed` is an input that does not scatter. Every law is reached from a number of the normal distribution, so
that far ends keep their digits. Measured values have no ends beyond the measured ones: small shares from them mean
little.

## Three ways

| Way | When | Says |
|---|---|---|
| `drawn` and `counted` | each part can be computed | the share with the exact bounds of Clopper and Pearson 1934: 95 of 100 such counts or more have the true share between them |
| `on_fits` | a run costs minutes | the same on courses through runs (`Trust`), with bounds that also hold when every course is off by twice its error to the bad or the good side |
| `likeliest`, then `around` | small shares | the likeliest failure (Hasofer and Lind 1974; Rackwitz and Fiessler 1978; steps as Zhang and Der Kiureghian 1995), and a count around it weighed by likelihood |

A `Share` says on what it was counted. Courses are refused when they do not foretell their own runs
([parameter-study.md](parameter-study.md), "What matters") and when more than 1 % of the parts lie outside the runs.

`likeliest` alone gives the share for a flat limit; `around` corrects a bent one. Both see one place of failure: a
limit with several gives too small a share. The share says nothing of what the computation itself leaves out.

## A design that stays good

`stays_good` looks for the place of the inputs where the mean of the goal and so many of its spreads beside it are best,
while no more than an allowed share of the parts breaks a limit. The parts are drawn once, as numbers of the normal
distribution, and moved with the design, so that two designs are compared on the same parts and the goal has no noise.
The best design without scatter is judged the same way and told beside it. Everything is read from courses.

## Known answers

Strength less stress, both normal: distance and share in closed form. The sum of two exponentials: `e^-s (1 + s)`. The
bounds for no failure among n: `1 - 0.025^(1/n)`. A hundred repeats with the true share inside the bounds. A limit on
load over width through a fitted square law against its closed share.
