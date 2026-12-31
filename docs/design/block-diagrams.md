# Blocks over time

Signals, controllers, machines and heat drawn as blocks and wires and run over time. A study of the analysis (`blocks`, "Blocks over
Time"), drawn on the canvas of the design graph. Crate `kangal-blocks` computes; it knows no documents.

| Part | File |
|---|---|
| What a block is | `kangal-blocks/src/part.rs` |
| Signals, control | `signals/` |
| Shafts, rods, heat | `joints/` |
| Equations of a diagram | `system.rs`, `dense.rs` |
| A step, a run with its events | `step.rs`, `run.rs` |
| Gain and phase of a loop | `gain.rs` |
| Blocks as they are drawn, wiring | `palette/` |
| Packed models in it | `outside.rs`, `worker.rs` |
| The study | `kangal-model/src/analysis/forms/blocks.rs`, `diagram.rs`; `kangal-cmd-analysis/src/forms/blocks/` |
| Drawing it: edits, undo, journal | `kangal-core/src/diagram.rs` |

## Two sorts of wire

A wire between numbers goes one way and an input takes one. A wire between joints (a shaft, a rod, a place with a temperature) holds for
both sides: what is joined has one speed or one temperature, and torques, forces or heat flows add up to nothing. Any number of joints
meet. A block with one joint has it at both sides so that it can be wired from either. Wires may go round, which a graph that is
computed once refuses; so the edits of a diagram have their own `connect`.

## Equations

Joined joints are one node. Gears, levers and racks tie nodes with a fixed ratio, so a train of gears with its inertias is one unknown and
no equation is left to be differentiated. Loops of numbers without a state in them are solved together with the step.

The step is a one-step implicit formula of order 4 with an error estimate of order 3 (an ESDIRK, stiffly accurate). It was taken instead of
a formula over several steps because nothing from before an event may be used after it, and events are frequent here.

## Events

A block tells numbers whose change of sign is an event: a relay at its band, a stop that is touched, a clutch that begins to slip. The
moment is found inside the step, the step ends there, the blocks change their state, and it goes on. Several blocks may change at one
moment, one after the other; more than 100 rounds at one moment, or events that crowd together without end, stop the run with the
names of the blocks. Moments that are known before (steps, beats) are not searched: the step ends on them.

A clutch and dry friction have three states: stuck, slipping one way, slipping the other. Stuck is a condition on the speed and not a
steep curve.

## Gain and phase

A Loop Cut lets its input through. After the run the equations are made linear at the state the run ended in, the loop is opened there, and
its gain is worked out over the frequency; delays count exactly. The gain margin is where the phase is -180 degrees, the phase margin where
the gain is 1. Limits and sticking are as they are at that moment. Blocks that change only at beats have no slope: they are named in the
results. Margins do not say that a loop is stable; its course does.

## What is kept

`Study::diagram` is the graph and its layout. The stamp of the study has the blocks, wires and names, not where they stand. Curves are
thinned to 1000 pieces, each with its first, lowest, highest and last point. Numbers for sensors and goals are those of the first Look At
block; margins are the smallest of all loops.

## Models written as equations

Equations, Twin and Found System: see [equation-models.md](equation-models.md). A block may put its states back after a step (`Part::put_back`).

## A coil that pulls, and iron that remembers

Pull Magnet holds the linkage as its state, not the current: a blow does not make it jump. Iron that Remembers is a row of cells, each held back by a friction of its own; the heat
of a loop falls out of the steps and needs no rule. Both stand alone in a diagram; inside a computed field iron does not remember yet
([moving fields](moving-fields.md)).

## Packed models

See [exchanged-models.md](exchanged-models.md).

## Waits

* Mechanisms and the networks of heat and flow within a loop: their solvers have to go on by a step that is asked for from outside.
* A chart of states, curves read from a picture, fitting a part to measured data.
* Joints for current, magnetic flux and liquids; tables of a coil over its gap; a motor with magnets.
* Rules that set a controller, poles of the closed loop.
* Losses in gears.
