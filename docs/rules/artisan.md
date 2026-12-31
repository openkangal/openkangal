# Artisan: graphs of a part

**Belongs here:** only what is about the graph: inputs, lists, trees, maths, clusters, canvas, running. Shapes belong to
their workbench; a block of a shape is a thin wrapper.

**Where:** `kangal-artisan` (engine, no document), `artisan_*` in `kangal-model` (blocks of geometry),
`kangal-cmd-texture` (buttons and help), canvas in `kangal-app`; tests in `kangal-commands/tests/texture`.
Notes: [core](../design/artisan-core.md), [what is covered](../design/artisan-coverage.md), [wires](../design/canvas-wires.md).

## The standard

| Of | What holds |
|---|---|
| Block and command | The same operation, the same options, the same result to the last digit |
| Same in, same out | A block reads nothing but its inputs; chance has a seed on a port |
| Fault | The block says what is wrong; those behind it wait, the rest runs |
| Missing block | A graph with a block of a missing plugin opens and keeps its data |
| Wires | The person draws them; the program never changes one unasked |
| Limits | Nodes, values and time have bounds that are told, not met as a standstill |

## With every change

- [A new block](fitting-together.md#a-new-block-of-artisan).
- One item, a list, a tree, an empty branch.
- The table in [artisan-coverage](../design/artisan-coverage.md) is brought up to date.

## Tests

`kangal-artisan/tests`, `every_node_is_well_formed`, `every_block_is_a_known_node_type_and_named_once`,
`artisan_command_results_tests.rs` (block against command), `every_example_opens_and_makes_a_valid_solid`,
`every_geometry_node_has_help_for_each_port`.

## Who else is touched

Published numbers and points become parameters of the part; agents find blocks by words (`map/blocks.rs`).

## Judged here

- A wish for a shape in a graph: is there a command? Then wrap it. If not, the command comes first.
- A block for one job is a cluster in the person's library, a macro block, or a block of a plugin.
