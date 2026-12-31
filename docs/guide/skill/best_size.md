<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Find the best size

A loop that changes dimensions and keeps the best design within limits.

**Begin.** Save the part and its computed analysis, then new_design_graph; graph_edit adds variable, results, requirement and search; run_command graph_run.

**Tools.** `tool_sets {"on": "graphs,analysis"}` lists those that are not in the first set.

**Limits.**

- Compute the study once by hand first; each round costs a whole computation.
- The part changes only with graph_apply.
- For a plain table of a few values ana_vary (aim strength) is enough.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Design Graph › RUN**

- `graph_run`: Computes design after design until the requirements hold, the values settle, the best is found, or the most rounds are reached
- `graph_documents`: Chooses the analyses whose studies and designs the blocks may use
- `graph_run_once`: Computes one more design
- `graph_chain`: Puts a chain of analyses into the graph: the studies of an analysis as wired blocks, or a template
- `graph_fill`: Lists what the blocks name in the documents, and what else each could name
- `graph_example`: Puts the blocks of a whole design loop into the graph: a thickness that just keeps a stress limit

**Design Graph › DESIGNS**

- `graph_compare`: The designs side by side, as a table and a chart
- `graph_apply`: Gives the dimensions of a computed design to the model
- `graph_put`: Makes what the chain computed the solutions of the studies in the analyses
- `graph_clear`: Forgets the rounds and the designs that were computed

**Menus**

- `new_design_graph`: A graph of blocks that changes a design, analyses it, and goes on from what came out

## Recipe: Design loop

How large can the bore be so that the flange is as light as possible and the stress stays below 120 MPa? The loop changes
the part, computes the study and continues.

```jsonl
open_file {"path":"flange_strength.kanalysis"}
run_command {"command":"new_design_graph"}
graph_edit {"edits":[{"edit":"add_node","type":"loop.variable@1","at":[0,0]},{"edit":"set_option","node":1,"name":"of","value":{"Text":"flange\\Hole.1\\Diameter"}},{"edit":"set_option","node":1,"name":"low","value":{"Number":20}},{"edit":"set_option","node":1,"name":"high","value":{"Number":44}},{"edit":"set_option","node":1,"name":"step","value":{"Number":4}}]}
graph_edit {"edits":[{"edit":"add_node","type":"design.study_result@1","at":[320,0]},{"edit":"set_option","node":2,"name":"study","value":{"Text":"flange_strength\\Static.1"}},{"edit":"set_option","node":2,"name":"number","value":{"Text":"max_von_mises"}}]}
graph_edit {"edits":[{"edit":"add_node","type":"design.study_result@1","at":[320,200]},{"edit":"set_option","node":3,"name":"study","value":{"Text":"flange_strength\\Static.1"}},{"edit":"set_option","node":3,"name":"number","value":{"Text":"mass"}}]}
graph_edit {"edits":[{"edit":"add_node","type":"loop.requirement@1","at":[640,0]},{"edit":"set_constant","node":4,"port":"limit","values":[{"Number":120}]},{"edit":"connect","from":{"node":2,"port":"value"},"to":{"node":4,"port":"value"}}]}
graph_edit {"edits":[{"edit":"add_node","type":"loop.goal_search@1","at":[940,100]},{"edit":"set_option","node":5,"name":"most","value":{"Integer":6}},{"edit":"connect","from":{"node":3,"port":"value"},"to":{"node":5,"port":"least"}},{"edit":"connect","from":{"node":4,"port":"use"},"to":{"node":5,"port":"limits"}}]}
run_command {"command":"graph_run"}
graph_read {}
save_file {"path":"flange_bore.kgraph"}
```

The run computes the study six times and takes a few minutes; a coarser mesh in recipe 5 makes it faster. Afterwards,
`graph_read` lists the `rounds` with their dimensions, whether the limit `holds`, and the `best` round, counted from 0: a bore of
36 mm meets the limit, 40 mm does not. Before the run, it lists the `dimensions` and `studies` that blocks can use. The part
itself does not change until you call `graph_apply`.

## Then

[Strength](strength.md), [Parameters](sizes.md), [Shape by computing](shape.md). More: [the chapter of the guide](../design-graph.md).
