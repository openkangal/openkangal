# All checks in one list

Code: `crates/kangal-model/src/params/judged.rs` (asks them),
`crates/kangal-core/src/workspace_checks.rs` (the parts of a product),
`crates/kangal-cmd-general/src/commands/knowledge/all_checks.rs` (the window).
Tests: beside the code, and `session_all_checks_tests.rs` under
`crates/kangal-commands/tests/{general,assembly}`.

A check (`design-table.md`) is a condition over the values of a part, with a sentence
for when it does not hold. The tree shows each by itself. Tools > All Checks asks all
of them and lists those that do not hold, with the values they read now.

- **Three states:** violated, cannot be evaluated, satisfied. A check over a value that
  is gone is in the second and never counts as satisfied: silence would pass for
  a yes.
- **The place** is the features whose numbers the condition reads. A parameter of the
  person's own has no place, so the features that follow it stand for it.
- **In a product** the parts and products below are asked, each document once. A click
  selects its instances at the level of the product itself.

Example, the test: a wall of 2 and a width of 40, with width at most 50, wall at
least 3, width above wall. One row: wall at least 3, wall is 2.

## Not built

- Checks are written in parts. A product has no parameters of its own to check, and a
  set of rules that is kept once and used in many parts does not exist.
- The parts are asked when the window opens, not again while it is open.
- A click on a part inside a sub-product selects nothing; the row names the part.
