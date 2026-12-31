# Composites

**Belongs here:** plies on a skin, their order, directions, ends and flat patterns, winding, the calculator of a laminate.
What a laminate bears is a [study](analysis.md).

**Where:** `kangal-cmd-composite`, `kangal-composite` (stiffness, failure), `kangal-layup` (draping, flats),
`kangal-wound`; tests in `kangal-commands/tests/surface/session_layup*`. Note: [composites](../design/composites.md).

## The standard

| Of | What holds |
|---|---|
| Direction | Every angle says from which axis and seen from which side; a mirror or a turned skin keeps the meaning |
| Order | The first ply is the one on the mould; the list, the core sample, the book and the study agree |
| Draping | The turn of the fibres and the places where cloth does not lie are shown |
| One source | Design and analysis read the same layup; nobody types it twice |
| Book | Every ply once, with material, angle, outline and area |

## With every change

- [A new command](fitting-together.md#a-new-command).
- **Checks of balance**: a symmetric layup does not warp when warmed, a balanced one does not twist when pulled, plus and
  minus exchanged gives the mirrored answer ([lesson 5](lessons.md)).
- Turned over, mirrored, in other units, and with a ply taken out in the middle.

## Tests

`session_layup*_tests.rs`; `rules_tests.rs`, `progressive_tests.rs` in `kangal-composite`, against textbook laminates.

## Who else is touched

Shell studies, thickness and weight, ply drawings, files for the cutter.

## Judged here

- A wrong angle or side is weight 1: the part would be built so.
- A layup rule of one firm is a rule in a table, not code.
