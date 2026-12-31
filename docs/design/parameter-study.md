# Parameter studies

An analysis answers one design. A parameter study answers a row of them: it
gives dimensions of the analysed part or product other values, computes the
cases for each, and shows how the results follow. It also looks for the value
at which a result reaches a limit.

## What is kept

`Analysis::parameter_studies` (optional) holds for each study
what is varied (`Varied`: document, parameter, name, a range or a list), how
several parameters go together (`Designs`: every value with every other, or
row by row), the cases, the limit looked for and the table of the last run.
The table keeps a few numbers per case, not the fields: Compute on the design
given to the model makes those.

## Making a design

`workspace::design_trial::DesignTrial` copies the analysed document, and those
below a product, into a workspace of its own. Values are set by the function
the Parameters dialog uses, the features are built again and a product is
updated, so a design is what the user would get by typing the values. The open
documents are not touched. Offered are parameters no formula, table or graph
sets: those would only be overwritten.

A design that cannot be built, loses a face a support stands on, or cannot be
solved keeps its row with the reason, and the next one is computed.

## Values of the analysis

`analysis_numbers.rs` offers the numbers of loads, restraints, kinds of study, meshes and bodies from the way they are
written in a file (`leaves.rs`), so a kind made later has its numbers without more. `Varied::document` is empty, and
the reference has the id of the item and the place of the number in it. Values are in the unit their quantity is held in: a
temperature in K. What does nothing as the analysis is, is not offered: a value a table over time takes the place of,
a setting that is not asked for, a size under divisions.

A number of a connection (`connection_numbers.rs`) is one of them; connections alike with the same value change
together. A material (`material_inputs.rs`) is a list of whole materials, so the file needs no library; the value of a
design is the place in it. Given to the model, all these are a step of the analysis and not of the part.

## Formulas

A formula (`analysis/formula`) is written in the language of the parameters, with units. What it reads stands beside
its text by reference, so names may change. An input can follow from others that are given (no formula reads another);
a result can be worked out from inputs and results. A unit the program has no quantity for stays a number in mm, kg, s.

## Results

`StudyNumbers` keeps every number each case gives for every design, and safety, mass and the values away from false
peaks beside them; of a list longer than 12 the first 12 and the largest, smallest and last. A design can have any
number of limits. The order adds, for each result it reads, where the design lies between the best and the worst of
those that keep all limits, times a weight. A limit on what a design does not give counts as not kept.

## One mesh for all designs

A mesh without a size gets one from the longest side of the part, so a longer design would have coarser elements.
`design_bench/one_size.rs` gives every other design the size of the design the table began with; the table keeps it and
the dialog says it. The stamp of a row is of the analysis without it, so the row still holds when it is given to the
model. Cells of a flow without a size still follow each design; the dialog says that too.

With *The mesh follows the shape* (on for a new study) the designs do not only share the size: they get the mesh of
the design as it is, moved ([mesh-follow.md](mesh-follow.md)). The table says for each how much of its quality the worst
element keeps, or why it was meshed anew. Rows with and without are not mixed: another choice begins a new table.

A design can be computed once more on meshes one step finer (`DesignRow::finer`); the change is told in percent.

## Designs from a table

`parameter_study/sheet.rs` reads a list of designs: heads are the names of what is varied, with or without the unit
a saved table writes behind them, other columns are left out, and a wrong cell is named with its line.

## Plans

Every value with every other soon is too many. `Study::plan` (`analysis/design_plan.rs`) takes a plan in its place, laid
by `kangal_optimize::plans` over the ranges from their first to their last value:

| Plan | Designs for k inputs | Tells |
|---|---|---|
| Star | 2k + 1 | each input alone |
| Corners | 2^k | inputs and what they do together, no bend |
| Part of the corners | a power of 2, as many as asked for or the next that works | as its resolution says |
| Corners and star | corners + 2k + 1; from five inputs on the smallest part of the corners with resolution 5 | a square law |
| Middles of the edges | 12, 24, 40, 48, 56 for 3 to 7 | a square law without a design at all ends |
| Spread evenly | as typed | any smooth course |

A part of the corners is looked for by the rule that no product of inputs shorter than the resolution stays the same;
the search gives the resolutions of the table in the open handbook. The dialog says what is mixed up. Materials go
with every design of a plan of corners, and one at a time in a star. A list has only its own values. No design is
repeated: a computation gives the same again. Designs that fall together by rounding, and those that could not be
computed, are counted in the dialog. A corner that makes no part fails and is left out of what follows.

Sources: Box and Wilson 1951; Box and Behnken 1960; McKay, Beckman and Conover 1979; NIST/SEMATECH e-Handbook of
Statistical Methods, chapter 5.3.

## What matters

`parameter_study/matters.rs` hands the designs that have the chosen result to `kangal_optimize::Trust`:

1. A course is laid through them: the smooth surface of the goal search, a plane, or a square law; or each of them, and
   the one that foretells left out designs best stays (Stone 1974). One with fewer terms that is as good within the
   uncertainty of that error goes before.
2. Each design is foretold from the others alone. That needs no new fit: the errors follow from the matrix of the fit
   (Dubrule 1983; for least squares the same with the hat matrix). The smooth course keeps its lengths meanwhile.
   Several can be left out at once. From nine tenths of the change foretold on (one less the squares of the errors over those about
   the mean) the course is believed, from seven tenths on roughly, below that not: then nothing is ranked.
3. The shares of the inputs in the change over their ranges (Sobol 1993; places as Saltelli 2002, sums of Jansen 1999):
   by themselves, and with all they do together with others. The ranking goes by the second.

Refused with a reason: too few designs, a result that does not change, inputs that changed together (less than a tenth
of one is its own), a design that alone decides a term. Pairs that never changed both at once are named, since their
joint effect cannot be seen. The ranking is one of these ranges: a wider range of an input makes it matter more.

Known answers: Ishigami's function; the closed errors against fitting anew; a square law that comes back.

## Answers

`parameter_study/answers.rs` shows the course itself. Every input stands somewhere (`Way`): one is the axis, one can
have a line for each value, the others are held by sliders. The value there has the band of two foretold errors. No value is
read from a course that is not believed. The designs are also shown as points; a click on one chooses its design. What
goes together is told by two numbers for each input and result: along a line (Pearson) and in order (Spearman).

## Relations

`relations` are pairs of formulas over the inputs, `less` and `more`. A design that breaks one is not computed, and the
dialog counts those left out. A plan keeps its places: nothing is moved, so a plan that loses many designs tells less.
The search for a value ends at a design that breaks one.

## Scatter

`scatter` keeps the law and width of each input that scatters from part to part. `parameter_study/scattering.rs` puts the
chosen design in the middle and reads the share of parts beyond the limits from the courses
([scatter.md](scatter.md)). An even law goes its width to each side; the normal one has it as its spread; a skewed one
keeps the value as its mean; by the weakest place 63 of 100 parts lie below the value, and the width is its shape. Parts outside the designs are not
believed: over 1 % of them, and it is refused. Then the best design that stays good can be looked for and computed.

## Found back

`measured` is a table of values measured on real parts: heads name inputs that were known and results that were
measured. `parameter_study/measured.rs` looks for the inputs that count and are not named, so that the courses come
closest to what was measured (least squares after Levenberg 1944 and Marquardt 1963 from many starts,
`kangal_optimize::found_back`). A miss is divided by the spread of its result over the designs and by the root of how
often it was measured, so no result rules by its unit or its number of points.

- The band of a value is that of a linear course there, 95 %, by Student's law with the values left over.
- What was measured can be blind to an input, or to two that act as a product: they are named and have no value.
- An input at the end of its range is named: the true one may lie beyond.
- Places as good as the best are told too.

The band covers chance alone, not what the computation leaves out.

Not covered: inputs that scatter together, more than one goal at once, places moved to keep a relation, and bands that
take in what was believed before the measurement.

## Computing

`parameter_study::Bench` computes each design in a private session with a copy
of the analysis, by the same function as Compute: every kind of case works
here without further code. The solutions of the design as it is are taken out
of the copy, so none can pass for one of another design.

Cancel stops the design under way and keeps the finished rows. The steps of a
design run under a progress of their own (`progress::apart`), so the bar counts
designs.

## When a table holds

The table has the stamp of the design it began with and of every design in it.
It holds while the present design has one of these stamps. So a row given to
the model does not make the table out of date, but another load does. Rows that
hold are not computed again when values are added.

## Find the value

`parameter_study::search` computes both ends of the range. When only one of
them keeps the limit, a power law through the two (a straight line where a value is
not above zero) gives the next design,
leaning to the side that keeps the limit, until

- the result is within 0.5 % of the limit, on the side that keeps it,
- or the two values are 0.2 % of the range apart, or neighbours for a count,
- or 14 designs are computed.

When both ends are alike, four designs between them are looked at first. The
answer names the last design that keeps the limit and the next that does not.
A search ends at a design that fails, and says which.

## What is shown

The table has a column for each input, the mass, for each case the usual results, every result that is judged, and why
a design is refused and by how much. A file of it has every number. The chart draws the chosen result over the first
input, with a line for each case and for each group of values of the others, and the limit.

A macro sets all this up by names: `set("f_ana_vary_find", ...)`, `set("f_ana_vary_offered", "name")`,
`set("f_ana_vary_results", "name")`, and reads `rows("f_ana_vary_table")` and `shown("f_ana_vary_why")`.

The largest stress at a sharp inner corner follows the mesh and not the
dimension. The tool help says so.
