# Design note: worst case

A part that has to stand several loads one after the other is as strong as the worst of
them allows, and at every place that can be another one. Worst Case takes the solutions of
cases on one mesh and keeps at every node the largest value and the case it comes from.

* Described as a form (`forms/worst.rs` of `kangal-model`), computed from solutions
  (`forms/worst/mod.rs` of `kangal-cmd-analysis`). The dialog is that of Load Combination
  (`CombinedCase`), with every case taken once.
* Four values: the von Mises stress, the largest principal stress where it pulls, the
  smallest where it presses, and the displacement. Each has a field with the number of its case,
  counted in the order of the list; the first among equals. 0: no case has anything there.
* The factor of a case goes on its stress tensor and displacement before they are looked at, so a
  negative one swaps pull and push.
* Loads that act together are a Load Combination of their own, and can go in: with one for each
  row, a table of combinations is looked at as a whole.
* The table names the cases with their own largest values and the share of the nodes they rule by
  the stress. A case that rules nowhere is named.

## Limits

* The values of one node belong together, those of two nodes need not: they balance no load, so
  they go into no other study.
* All cases need the same mesh, without refinement of their own.
* A case with residual stresses in it cannot go in: they stay as they are, whatever the factor.
* Of a study with steps the last one counts.

## Tests

`forms/worst/mod.rs`; `session_worst_case_tests.rs`: a held bar pulled by one case and bent by
the other. At the held end `6 F L / (b h²)` is more than the pull, near the free end it is less.
