# ADR-0001: Our own B-rep geometry kernel

- **Status:** Accepted (2026-11-15, project owner)
- **Context:** A CAD program needs a solid modelling kernel. Options considered:
  1. Our own B-rep kernel in pure Rust.
  2. `truck`, an existing pure-Rust B-rep library (immature booleans and fillets).
  3. OpenCascade through C++ bindings (mature, but LGPL, heavy to build, hard on wasm).
  4. Hide the kernel behind a trait and decide later.
- **Decision:** Option 1. The kernel is written in this repository (`kangal-kernel`).
- **Why:** Full control and full ownership of the licence; no C/C++ toolchain; runs on
  wasm; the kernel can be shaped around persistent naming and incremental update.
- **Consequences:** Booleans, fillets and NURBS are large, risky pieces of work that we
  carry ourselves. To contain the risk: analytic surfaces before
  free-form, a validity checker on every result, fuzzing, and operations that fail
  with an error instead of returning an invalid solid.
