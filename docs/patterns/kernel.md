# Pattern: kernel (`kangal-kernel`)

Exact geometry. Every solid an operation returns is valid, or the operation
returns an error. Never a broken solid, never a weakened checker, never values
taken from the display mesh.

## Layout

- An operation goes into `kangal-kernel`. Only what several operations stand on
  (curves, surfaces, bodies, intersection, booleans) belongs in `kangal-geom`:
  every change there compiles everything above it again.

- A small operation is a flat module listed in `src/lib.rs`.
- A large one is a directory `src/<op>/` with `mod.rs`, helpers (`poly.rs`,
  ...) and `tests.rs` (`#[cfg(test)] mod tests;`). `mod.rs` opens with `//!`
  docs naming its design note (`docs/design/<op>.md`).
- Tolerances come from `crate::tol` (`LINEAR`, `PARAM`, `ANGULAR`, `CLOSE`,
  `MODEL_SIZE`); no new literal tolerances in operation code.

## Public operation

```rust
pub fn chamfer(solid: &Solid, edges: &[EdgeId], spec: &ChamferSpec)
    -> Result<Chamfered, ChamferError>
```

- Inputs by reference. Several options go in a `<Op>Spec` struct with
  constructor and `with_*` builder methods and a `validate()`.
- Body in this order:
  1. `spec.validate()?`; reject empty input.
  2. `check_solid(input).map_err(OpError::InvalidInput)?`.
  3. Check every id against the solid (`UnknownEdge(id)`).
  4. Build, preferably from existing kernel operations (tool solids plus
     booleans).
  5. `check_solid(&result).map_err(OpError::InvalidResult)?`.
  6. Check the result does what was asked (faces kept, none consumed).
- Result struct: `solid` plus provenance for every face (an enum saying where
  it came from: `Input { face, modified }`, `<Op> { edge, .. }`,
  `Corner { vertex }`, ...) and the new edges. Its doc comment says
  "Passes [`check_solid`]". Simple builders (`prism`, `revolve`) return
  `Vec<FaceTag>` instead.

## Errors

One enum per operation, `#[derive(Clone, Debug, PartialEq)]`, hand-written
`Display` and `impl std::error::Error` (no `thiserror`). Usual variants:
`NoEdges`, `BadValue(&'static str)`, `UnknownEdge(EdgeId)`,
`InvalidInput(Vec<Defect>)`, `Unsupported { .., what: &'static str }`,
`DoesNotFit { faces }`, `Boolean(BooleanError)`, `InvalidResult(Vec<Defect>)`.
Variants carry element ids so the core can name the faces to the user.

## Tests

- In the operation's `tests.rs`, small fixtures (`bx`, `cyl`, `edge(&s, a, b)`
  found by end points).
- A `valid(input, &result)` helper: `check_solid`, `check_solid_deep`,
  provenance length equals face count, closed, watertight tessellation; return
  the volume and compare it with the analytic value.
- Long random runs are `#[ignore = "long fuzz run; run by hand"]`.
- Timing or profiling code stays out of normal builds (behind a test, an
  ignored test or a cargo feature).

## Do not

- Use platform APIs, threads that wasm lacks, or new dependencies.
- Know about documents, features, names or text keys; that is the core.
