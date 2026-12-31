# Design note: load scatter

Loads are not the same for every part. Load Scatter takes up to four static cases on one mesh that act together, draws
parts whose loads are each a normal factor about 1, and keeps for every node of the skin the mean and the spread of the
von Mises stress and of the displacement, and how many parts are above a limit there.

* Described as a form (`forms/load_scatter.rs` of `kangal-model`), computed from solutions
  (`forms/load_scatter/mod.rs` of `kangal-cmd-analysis`). Nothing is solved: the stress of a part is the sum of the
  cases times its factors.
* The von Mises stress is taken in each part and then averaged. That of the mean components would be too small.
* No fields are kept for the parts: a node has its count, mean and sum of squares (Welford 1962).
* A part is above the limit when any node is. The share has the exact bounds of `scatter::counted`.

## Limits

* Only loads scatter. Dimensions change the mesh, so that a node is no longer the same place; a mesh that follows a
  changed shape would be needed for that. Materials change how a part of several bodies carries. Parameter Study
  scatters both, for its numbers.
* What does not grow with its load cannot be scaled: residual stresses are refused; contacts and yielding are said in
  the help.
* The factors are independent of each other.

## Tests

`forms/load_scatter/mod.rs`: two pulls along one axis, whose sum has a closed mean, spread and share.
`session_load_scatter_tests.rs`: a bar with one pull, where the spread is the same part of the stress everywhere.
