# Design graph: change, compute, judge, again

**Belongs here:** blocks that vary a design, read its studies, choose among bought things, compare and search; rounds and
their history. **Not here:** the physics, nor the shapes.

**Where:** `kangal-cmd-graph` (`chain/`), `kangal-loop` (rounds), `kangal-optimize` (search), `design_loop` in `kangal-model`;
tests in `kangal-commands/tests/analysis/session_study_chain_tests.rs` and beside it.
Notes: [design loop](../design/design-loop.md), [goal search](../design/goal-search.md), [market items](../design/market-items.md),
[format](../format/kgraph.md).

## The standard

| Of | What holds |
|---|---|
| Wires | Studies come unconnected. The person draws every wire |
| Ports | Each says its quantity and unit; two that do not fit are refused with the reason |
| Stamp | A block runs again when something it read has changed, and only then |
| Rounds | A round has an end that is seen before it starts; Stop keeps what was found |
| Failed design | One design that cannot be built or computed is a row with its reason, not the end of the search |
| Best | Judged on the mesh and by the limits that were told; what was not checked is said |

## With every change

- A new kind of study is a block by itself; its ports are looked at ([a new block of the design graph](fitting-together.md#a-new-block-of-the-design-graph)).
- A template is general: bracket, pipe, cooler. A chain for one machine is a file or a plugin.
- Opened, run, stopped, saved, opened again: the results are still there and still right.

## Tests

`every_kind_is_a_block_of_its_own`, `every_kind_has_ports_with_names_of_their_own`, `every_template_goes_in`,
graph format tests.

## Who else is touched

Parameters of parts, all studies, catalogues, the run list, other computers.

## Judged here

- A search that names a design best which breaks a limit is weight 1.
- "Connect it for me" is answered by an example, not by wires the program guesses.
