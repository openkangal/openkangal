# Verification of the analyses

`kangal-verify` holds reference problems with known answers and compares the
program with them. The result is [verification.md](../verification.md),
generated, never edited.

## Parts

| File | Holds |
|---|---|
| `problem.rs` | `Problem`: id, physics, source, inputs, checks, status |
| `problems/<name>.rs` | one problem: the derivation of its reference in the comment, its values, its solver |
| `engine.rs` | the only calls of the solvers for one part: `Case` (`kangal-analysis`, loads on faces) and `mesh`/`solve` (`kangal-fe`, for prescribed motions) |
| `assembly.rs` | the same for several bodies (`kangal_analysis::structure`) |
| `geometry.rs` | solids from a profile; faces are named by the profile's curves |
| `sample.rs`, `fit.rs`, `strain_energy.rs` | reading numbers from the nodes; the strain energy by a second, separate integration |
| `study.rs`, `order.rs` | a problem at several sizes, judged; the observed order |
| `table.rs` | the document |
| `kept.rs` | the runs of a problem as text, to go on after a break |

## Rules

- The accepted error is agreed before the computation, from the size of the
  elements and the kind of quantity. A failing problem is a finding about the
  solver, the mesher or the reference. It is never answered by a wider error.
  More than 6 % (or, where the reference is 0, 1e-8) stands with its reason in
  the list `WIDER` of `problems_tests.rs`.
- A check is `exact` when the model tends to the reference under refinement,
  `theory` when the reference is an engineering approximation, `zero` when it
  is a residual that must vanish on every mesh.
- `judged_from` is the first size for which the accepted errors hold. Daily
  tests stop there; the ignored tests and the table use every size. Problems
  that take minutes even at that size stand under `long` in the list of tests.
- Prefer supports and loads that make the closed form exact for the solid
  (sliders on planes of symmetry, plane strain, prescribed turns). Then the
  error is that of the program alone and shows an order.
- Read a value as a mean over a place (an edge, a radius), not at one node:
  the meshes have no fixed nodes.

## Order of convergence

The size of a mesh is taken as `elements^(-1/3)`, because the mesher works to
a target size and grades it. For exact references the order comes from the
errors of the two finest meshes, `ln(e1/e2) / ln(h1/h2)`; for the others from
the differences of three, solving `(h1^p - h2^p) / (h2^p - h3^p) = d1/d2`. No
order is given when only rounding is left or the values go to and fro.

## Adding a problem

1. A file in `problems/` with `problem()`, its line in `problems/mod.rs` and,
   when it is solved, in `tests/problems.rs` (a test says so when it is
   missing).
2. The reference worked out by hand in `problems_tests.rs`.
3. A problem for physics to come is listed with `Status::Open`: data only,
   until its solver is there.  None is open. A solver of
   other physics gets its own function in `engine.rs`.

## Commands

```bash
cargo test -p kangal-verify                                  # the judged sizes
cargo test --release -p kangal-verify -- --ignored           # every size
WRITE_VERIFICATION=1 cargo test --release -p kangal-verify --test write_table write_the_table -- --ignored --nocapture
cargo test -p kangal-verify --test write_table the_table_is_that_of_the_problems -- --ignored
```

The third line takes hours. It writes the table and the number of problems in the README at its end;
the runs of each problem are kept in `target/verification` as they are done. After a break
`WRITE_VERIFICATION=continue` takes them from there: only when the program has not changed since. The
fourth line computes nothing and says which problems the table does not have.

In the second line the table's test also runs, but writes nothing without the
variable.
