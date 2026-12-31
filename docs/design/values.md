# Values: yes and no, texts, choices, measures

Beside the numbers of [parameters.md](parameters.md) a value can say yes or no, be a text, or be one of a
list of choices; a formula can choose between two values, say whether a feature is there, and read what a
kept measure gives.

Code: `kangal-model/src/params/`: `value.rs` (what a value is), `logic.rs` (the grammar and evaluation of
conditions, `if` and `text`), `held.rs` (reading and writing whatever the kind), `switch.rs` (`Active`),
`graph.rs` and `order.rs` (who reads whom, circles), `readers.rs` (deleting); `measure/readings.rs` (the
readings as values), `build/placed_measures.rs` (measuring in place); the dialog `formula.rs` with
`formula_delete.rs`.

## Kinds

| Kind | Held as | Allowed in a formula |
|---|---|---|
| Length, Angle, Real, Integer | mm, radians, number | as before |
| Area, Volume, Mass, Force | mm², mm³, kg, N | as numbers with their dimension |
| Truth (yes or no) | 1 or 0 | `and or not = <>`, the first place of `if` |
| Text | the words in `text` | `= <>`, `+` with a text |
| Choice | the word in `text`, the list in `options` | `= <>` with a word of the list |

No kind turns into another by itself: yes is not 1, and a text that looks like a number is a text.
`text(value, decimals)` writes a number, in mm, degrees or the unit of its kind.

`if(condition, a, b)` needs a and b of one kind. Only the one taken is worked out, so
`if(n > 0, 1 / n, 0)` is no error; both count as read, so whether a formula is allowed never depends on
the values of the day.

A value of its own can be marked important, which puts it on top of the lists, and stand in a folder.
Neither means anything to the update.

## A feature that is there or not

Every feature that can be deactivated has the value `Active`. A formula, a rule or a column of a table can
set it; the feature is then left out as when deactivated by hand, which is refused while something sets it.
The value is the feature's `deactivated`, nothing new is stored. It is listed only where something sets it,
or when the filter or the kind asks for it.

In a table a yes-or-no column takes `yes no true false 1 0`. An empty cell is refused by its row and column;
it is never "no".

## Measures

`Measure.1\Volume`, `Measure.1\Distance`, ... are values nothing can set. The paths are those of
`measure/readings.rs`; `Mass` is there when the measured body has a material.

A measure that is read measures the bodies as they are just after the last feature above it: `after` in the
measure, chosen under More, else the last shape feature made before the measure. Measuring the finished body
instead would make a circle of every measure that sets a later feature of the same body.

`placed_measures::settle` runs before the build: for each measure that is read, in order, the document with
only what the measure needs goes through the cached build, the measure is taken, and the formulas follow. The
steps stay in the cache, so the build that follows runs only what is new. A reading that differs by less than
rounding (1e-12 of itself) changes nothing. The readings are kept in the measure (`values`), so a file opens
with them; those of measures nobody reads are not stored.

A formula with `floor`, `ceil` or `round` of a measured value jumps where rounding tips it over: write
`floor(x + 1e-6)`.

## Order and circles

A value reads what its formula names; a feature its driven values and what it is built on; a measure the
features it measures. What is worked out first follows from that (Kahn), equal ones by their place in the
tree, so the order is the same on every machine.

What is left over is not the circle: it also holds everything behind it. The knots are found by Tarjan's
method and the shortest way round is told, beginning with the value being edited: "A reads B reads C reads
A". A formula that would close a circle is refused before it is stored. In a file made elsewhere the values
in the circle and behind it keep what they held and are marked; what only waits says for which value, the
first cause, not a chain of errors.

## Deleting

A user parameter that formulas, rules, checks or costs read is not deleted without a question. The readers
are listed with their formulas, those behind them as a number. They keep the value it has now (written into
their formulas), or they are deleted too. When a feature goes, what read its values keeps them.

## Not built

- A look-up of a table inside a formula.
- Measures kept in a product, and rules that show a message or stop the update.
- A node graph that gives numbers is not run again between two measures of one update.
- A law, or a node graph, that reads a deleted parameter fails with the reason; it is not in the question.
