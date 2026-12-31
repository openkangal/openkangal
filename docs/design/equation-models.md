# Models written as equations

A model as text in the open equation language: classes, parts with joints, equations in any order. It stands in a diagram of
[Blocks over Time](block-diagrams.md) as one of two blocks. **Equations** runs with the other blocks; **Twin** runs beside a
machine and is corrected by what is measured. A third block, **Found System**, makes a linear system of two signals.

| Part | File |
|---|---|
| Text to classes | `kangal-equations/src/{text,read,tree}.rs`, `read/terms.rs` |
| Classes to equations with full names | `flat/` |
| Which equation gives which unknown, what has to be differentiated, in what order | `order.rs` |
| States, first values, events | `model.rs`, `model/` |
| Values corrected by measured ones | `kangal-twin/src/correct.rs` |
| A system from its signals | `kangal-twin/src/found.rs` |
| As blocks | `kangal-blocks/src/models/`, `palette/{models,digital}.rs` |

## What is read

`model`, `block`, `connector`, `record`, `type`, `package`; `parameter`, `constant`, `input`, `output`, `flow`, `discrete`; Real, Integer,
Boolean and types of a library of units; `extends`, changes in brackets, rows of a size known before the run; `equation`, `initial equation`,
`der`, `connect`, `if`, `for`, `when` with `elsewhen`, `reinit`, `pre`, `edge`, `change`, `sample`, `initial`, `assert`; the usual functions.

Refused by name, with the line: functions and algorithms of the text, stream joints, `replaceable`, `inner` and `outer`, parts that are there only on
a condition, imports, foreign code. Nothing in a text runs but its equations. A library written in the language is not shipped; its classes can be
pasted in front of the model as far as they keep to this list. For all others there is the [packed model](exchanged-models.md): free compilers of
the language write one, and it is run under the rules for foreign code.

Limits: a million signs, 2000 unknowns, 20 000 equations, things a hundred deep in each other.

## From equations to numbers

1. Flat: every part is copied with its full name. What stands outside counts more. Joints that are connected are equal, what flows through them adds
   up to nothing, and a joint nobody connects lets nothing through.
2. Each equation gets an unknown, highest derivative first. Before that it is counted: a surplus or a missing equation is named.
3. Where an equation finds none, it and all it was tried with are differentiated once and tried again (Pantelides 1988). More than 20 times: refused.
4. Unknowns that need each other are solved together (Tarjan), by Newton with exact slopes, halved where that does not help.

All states go on, also those that hang on others by an equation that was differentiated. After each step they are put back onto those equations by
the least change. This is the simple stand-in for choosing independent states; being on the circle does not prove that the step was small enough, so the
error of the step is held as for every block.

The first values: what is fixed and the initial equations hold; of the rest the starts that were typed change least. A model begins with its inputs at 0.

Between events relations stand as they are. At an event all conditions are looked at with the values from before; what they set is written together, and it is
looked at again until nothing changes.

## Measured values

From beat to beat the model goes on by four-stage steps with its inputs held. The doubt of the states goes with it by the slopes of the beat (differences), and each
sensor corrects in turn, in the form that keeps the doubt above 0. A parameter that is to be found is a state that does not change.

It says what it is worth: the mean square of the surprises over what was expected, over 200 values, lies near 1 when model and sensors are as told; above 1.5 or
below 0.5 an event says so. A value more than four times off is left out and counted; ten in a row mean that sensor or machine has changed, and nothing is corrected any
more. After 200 beats a state the sensors tell nothing of is named.

## Systems from signals

Least squares, then six rounds in which the output of the system on its input alone takes one of the two places of the measured output: noise in the output pulls
plain least squares always to the same side. A pole that grows is mirrored. The order is the smallest that fits the last third of the course within 1 % of the best.
That these rounds end at the true system was tried, not proven.

## Checks

Pendulum: which equations are differentiated, a quarter of a swing, ten swings; a circuit with two capacitors side by side (`kangal-equations/tests/known.rs`). One store of heat with
noise, a hidden resistance, a system of order 2 (`kangal-twin/tests/known.rs`). The same in diagrams (`kangal-blocks/src/palette/tests.rs`).

## Waits

* Values that come in live. They need a door to the outside that a person opens; nothing opens one now. Courses are read from tables.
* Choosing independent states, stream joints, functions of the text, clocks; a linear stand-in of a model for the gain of a loop comes from the blocks.
* What was found as a new block of its own.
