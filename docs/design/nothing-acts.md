# When nothing acts

A study whose load, speed or voltage is 0 gives a clean picture and a clean sentence. Such an
answer must not pass for good news. The rule:

- Nothing at all acts: the study is refused, with what to type.
- A part does nothing, or a part of the judging has no value: the study is computed as before, and
  the result names it.
- A 0 that somebody wants among other loads stays allowed.

## Where it is decided

| Question | Place |
|---|---|
| Which settings make a load idle? | `LoadForm::idle_without`; only what is asked for counts. Loads that multiply their settings stand in `MULTIPLIED` |
| Does a load do nothing in this study? | `Study::is_idle_load` in `idle_loads.rs`; a table over time counts by its largest value |
| What drives a study? | `StudyKind::driven` in `kangal-model/src/analysis/forms/acting.rs` |
| Has the study it judges any stress? | `kangal-cmd-analysis/src/nothing_acts.rs`, before anything is computed |
| May the result say that it is good? | `good` and `FormValues::say_good`: they ask for the value that is judged; without one the sentence says that nothing acted |

`acting.rs` has a line for every load and every study: what drives it, or in words why it needs
nothing. Two tests walk through all of them, so a new one without a line fails.

A study that judges the result of another one (fatigue, welds, cracks, creep, scatter, added up
cases) is refused when the largest value that goes in, times its factor, is 0. A crack under a typed
pressure and a weld root with typed forces have something of their own and are computed.

Factors of buckling are refused where the state has no strain at all; a part that is only pulled
still answers that it does not buckle.

## Levels

A voltage, a pressure at an opening or a temperature of 0 is a level as any other. Levels drive by
their difference. So openings of one pressure drive no flow, and electrodes of one voltage no
ceramic. In an Electric Field one voltage on all bodies does make a field, against the room around;
only when all are 0 there is none. That study is still computed, as its capacitances are right.

## What is named

Bodies without a yield strength beside plies, bars and coats, in a Buckling study and in Wheel
Strength; insulators without a strength; metals without a permeability in waves and conductors, and
without a resistivity in a study of heat with current; windings without a resistivity; the largest
current of a cell; a class of shear of 0 at a weld.

A new verdict uses `say_good` wherever the value it judges can be 0 because nothing acted.
