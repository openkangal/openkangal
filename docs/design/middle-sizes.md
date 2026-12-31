# Copy with middle sizes

Code: `crates/kangal-model/src/middle_sizes.rs` (which sizes, and the part with
them), `crates/kangal-core/src/workspace_middle_sizes.rs` (opens the copy),
`crates/kangal-cmd-part/src/commands/middle_sizes.rs` (the window). Tests: beside
the code, and `crates/kangal-commands/tests/part/session_middle_sizes_tests.rs`.

A part is drawn at its typed sizes; a workshop aims at the middle of the limits:

    middle = size + (upper + lower) / 2

| Size | Deviations | Middle |
|---|---|---|
| 20 | +0.3 / +0.1 | 20.2 |
| 20 H7 | +0.021 / 0 | 20.0105 |

- **A copy, not a state of the part.** Drawings, products and analyses read the
  part; a part that is sometimes at other sizes would change all of them.
  Going back is closing the copy.
- **The copy keeps the limits:** each size is plus-minus half its tolerance about
  the middle. A copy of the copy is the same.
- **Sizes that something sets** (a formula, a design table, a rule) stay as they
  are and are named with the reason. They follow what sets them.
- **Its own number:** the part number of the copy is another, so that the two do not
  count as one in a list of parts.

The same list of sizes goes into the tolerance chain (`tolerance-chain.md`).

## Not built

- The copy does not follow the part. A state of the part itself, with the picture and
  the measures switching, needs every reader of the part to say which one it means.
- Lengths that carry no tolerance of their own (pads, general tolerances) stay.
