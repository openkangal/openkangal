# Pattern: solver (`kangal-solve`)

The solver knows nothing about sketches. The caller builds a system of
parameters and equations, solves it and reads a report.

## Shape

```rust
let mut sys = System::new();
let x = sys.param(1.0);              // unknown
let o = sys.fixed(0.0);              // known value
sys.add(Equation::new(Kind::..., tag)); // tag: the caller's constraint id (u32)
let report = sys.solve(&Options { diagnose: true, ..Options::default() });
```

- A constraint is a variant of `equation::Kind`: a residual `f(x) = 0` with an
  analytic gradient. A dimension value is an `Affine` (linear form over
  unknowns plus a constant), so parameters and formulas can drive it.
- A point is `(ParamId, ParamId)`. Distances are signed: the caller passes the
  sign of the current side so a solve never flips a shape over.

## Failing

No `Result`. Failure is data in `Report`:

- `status()`: worst of `Iso`, `Under`, `Over` (redundant), `Inconsistent`
  (nothing moved).
- `converged()`, `dof()`, `determined(p)`, `redundant()`, `conflicting()`;
  the last two return the caller's tags, sorted and deduplicated.
- Diagnosis lists are filled only when `Options::diagnose` is on.

## Adding a constraint kind

1. Variant in `Kind`, residual and analytic gradient.
2. Add it to the finite-difference gradient test.
3. Tests in `tests/` (not in `src/`): build with the small `Sk` helper (tags
   count up), assert `converged()`, `status()`, the exact tag lists and
   positions with `near()`.
4. Extend the random corpus (`tests/corpus.rs`, deterministic LCG) if the kind
   can appear in generated sketches; keep `corpus_size` right.

## Do not

- Read sketch or document types; the core maps sketches to systems
  (`kangal-sketch/src/constrain/`).
- Fail by panic or by returning partial positions as solved.
