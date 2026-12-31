# The turbulence of a flow

`kangal-flow/src/turbulence/`. The law of the wall and the first cells are the same for all
equations (`layer.rs`); each set is a file of its own behind the trait `Equations` (`mod.rs`).

## Which equations

| `Turbulence` | File | For | Not with |
|---|---|---|---|
| `Sst`, the usual ones | `usual.rs` | most flows | |
| `Quick`, one for the added viscosity | `quick.rs` | bodies in a stream | flames |
| `Tunable`, two with four factors | `tunable.rs` | fitting a flow that was measured | |
| `Stresses`, one for each of six | `stresses.rs` | cyclones, strong swirl | fast gases, zones that turn, sectors, moving walls |

- **Usual**: k and omega with a limit to the shear stress, Menter's form of 2003.
- **Quick**: Spalart and Allmaras with a turning that never vanishes. The branch of the source
  for values below zero is left out: the equation is solved so that none comes up. What stands
  for `k` and `omega` is read off the added viscosity and the strain, to begin other equations.
- **Tunable**: after Menter, Matyushenko and Lechner. No factor touches the layer on an even
  wall. For that the constant that makes omega has to be worked out with the number of Schmidt
  *blended* in each cell; with the unblended one the friction of a pipe comes out a third too
  large as soon as the factor for separation is not 1. With 1, 1, 0, 0 they behave as a model of
  k and epsilon, so there is none of its own.
- **Stresses**: the blend of two sets for the pressure that the resource below prints, with
  omega. What the added viscosity would give stays in the matrix of the velocities, and the
  difference to the real stresses goes to the load, or pressure and velocity come apart. A
  steady flow begins from a settled one of the usual equations.

## What more they take in

`Corrections`, each off unless switched on:

- **Bends**: swirl and bent walls damp what is made or feed it (Smirnov and Menter; for the
  quick equation the form of Shur and others). The factor is smoothed over the neighbours and is
  one in the cell at a wall. Without it the result tells in which part of the room it would
  differ from one by more than a fifth (`TurbulentFields::bent`); above 5 % the study proposes it.
- **Corners**: a part of the stress across the main flow, linear in it, that drives fluid into
  the corners of a duct. It goes to the load, half of each new value.
- **Warm layers**: what warm fluid above cold takes from the fluctuations, and gives them below,
  in k and omega. Only where warm fluid rises.

- **Where layers turn** turbulent: [flow-onset.md](flow-onset.md).

Laminar flow has none of all this, and how a result changes with the walls is known for laminar
flow only.

## How much hangs on the choice

`flow/opinions.rs` in `kangal-analysis`: from the finished flow the others are computed in the
same cells, the single stresses only where swirl or bends matter. Each force, loss or amount is told with all values
and how far they lie apart. That is a span between opinions, no bound, and their mean means
nothing: it is never given.

In a Parameter Study the model and its factors are values as any other
(`eddies.model.Tunable.leaves`).

## Known answers

Friction of a long smooth pipe, solved to the wall on one line of cells, by a computation written
apart (`turbulence_kinds_tests.rs`):

| u* R / nu | cells | usual | tunable | as k and epsilon | quick | law |
|---|---|---|---|---|---|---|
| 550 | 90 | 0.02766 | 0.02698 | 0.02685 | 0.02685 | 0.0263 |
| 2350 | 110 | 0.01849 | 0.01767 | 0.01776 | 0.01852 | 0.0180 |
| 19 000 | 140 | 0.01179 | 0.01131 | 0.01140 | 0.01195 | 0.0116 |

Even shear until nothing changes: the six stresses in both sets, and the made over what dies away
(2.0909 and 1.5); closed forms of the factor for bends in five flows; the share of warm layers at
which nothing grows (0.25 and 0.15). A plate at five million a metre: 0.002683 by the usual
equations and 0.0027056 by the quick one (`problems/flow/turbulent_plate.rs`).

## Not covered

- Cross flows in a square duct and a tall warm room: no numbers found that could be checked.
- Later forms of the stresses in corners, with a part square to the wall.
- A law of the wall for walls the pressure rises along, and for hot ones.
- Beginning again from the single stresses: they are made anew from k and the strain.
- Passages of blades are computed with the usual equations.

## Sources

The turbulence modeling resource, tmbwg.github.io/turbmodels (one equation, k and omega,
separate stresses, corrections, plate, pipe). Menter 1994 and 2003; Spalart and Allmaras 1992;
Smirnov and Menter 2009. Warm layers: Joo, arXiv 2512.01308, after Rodi.
