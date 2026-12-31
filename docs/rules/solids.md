# Solids

**Belongs here:** bodies from sketches, dress-ups, patterns, booleans of bodies, and general machine parts made of them:
tubes, frames, wheels.

**Where:** `kangal-cmd-part`, data and build in `kangal-model`, shapes in `kangal-kernel`; tests in
`kangal-commands/tests/part` and `tests/fillet`. Notes: [design](../design/README.md#part-design).

## The standard

| Of | What holds |
|---|---|
| Input | Faces, edges, sketches and planes picked in any order; a face picked by accident is taken out with a click |
| Values | Each is a parameter and takes a formula |
| Preview | The real shape while values change; an old one is never shown as if it were new |
| Refusal | Names the face or edge and the number that would fit where one is known |
| Edit | A double-click opens the feature as it was made; what stands on it follows |
| Speed | The usual feature is there at once; a long one tells what it does and can be stopped |

## With every change

- [A new command](fitting-together.md#a-new-command). A feature tool begins with `cargo xtask new-tool`.
- Tried on a real part (bracket, housing, shaft), not on a cube, and edited afterwards: an earlier size changed, the
  support moved, a feature before it taken out.
- Its block in [Artisan](artisan.md), or the reason why it has none.

## Tests

`session_<area>_tests.rs` with both ways (pick first, command first), errors, undo, save and open;
`session_feature_rules_tests.rs` for what holds for all; `dress_up_after_edits.rs`, `complex_parts.rs`.

## Who else is touched

Names of faces for drawings, assemblies and studies; the flat pattern; checks of [making](making.md).

## Judged here

- A fillet that is refused: which neighbour is in the way, and which class it belongs to. The case alone is not repaired.
- A maker of one machine (motor, choke, antenna, engine) is a plugin unless it passes the
  [test of the name](program-or-plugin.md#the-test-of-the-name). Some stand here today; the list is in the
  [backlog](../BACKLOG.md).
