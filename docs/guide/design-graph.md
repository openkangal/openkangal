# Design graph

When you optimise a design by hand, you change a dimension, run the analysis, look at the result and try again. A design
graph does this for you. Its blocks define what may change, what is measured and which limits must be met.

## Example: how large can the bore be?

You need the flange and its analysis from [Analysis](analysis.md), both saved.

1. With the analysis in front, choose **New Design Graph** in the File menu. The graph is linked to that analysis;
   **Analyses of the Graph** adds others.
2. Double-click the canvas and add a **Design Variable**. Choose the dimension `flange\Hole.1\Diameter` and a range from
   `20` to `44`.
3. Add two **Study Result** blocks, both for Static.1: one for the largest stress and one for the mass.
4. Add a **Requirement**. Connect the stress to it and set the limit to `120` MPa.
5. Add a **Goal Search**. Connect the mass to "least" and the requirement to "limits". Set Most rounds to `6`.
6. Click **Run**. In each round the program updates the part, computes the study and chooses the next value. This takes a few
   minutes.
7. **Compare Designs** shows the rounds in a table and a chart. A bore of 36 mm meets the limit; 40 mm does not.
8. **Apply to Model** transfers the chosen value to the part. Until you do this, your part stays unchanged.

## A quicker way to start

**Example: Thickness for a Stress Limit** inserts a complete loop. Choose your own dimension and limit, then click Run.

## Tips

- Compute the study once by hand first. A loop repeats any mistake in the study every time.
- Use a mesh that is just fine enough, because it is computed again in every round.
- Vary only two or three dimensions at a time. More dimensions need many more rounds.
- Choose ranges in which the part can be built. If a design fails, it is listed with the reason and the search continues.

## Troubleshooting

| Problem | What to do |
|---|---|
| A dimension is not in the list | Make sure the analysed part is open. Giving the dimension a named parameter makes it easier to find |
| No design meets the limits | Compare Designs shows how close each one came. Widen the range, or vary another dimension |
| All rounds give the same result | The study does not depend on that dimension, or its mesh is too coarse to show a difference |

## Limits

The search finds a good design within the range you set. It does not come up with new concepts, and it only knows the
requirements you have entered.

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Design Graph › RUN**

| Command | What it does |
|---|---|
| [Run](../TOOLS.md#run-graph_run) `graph_run` | Computes design after design until the requirements hold, the values settle, the best is found, or the most rounds are reached. |
| [Analyses of the Graph](../TOOLS.md#analyses-of-the-graph-graph_documents) `graph_documents` | Chooses the analyses whose studies and designs the blocks may use. |
| [Run Once](../TOOLS.md#run-once-graph_run_once) `graph_run_once` | Computes one more design. |
| [Insert Chain](../TOOLS.md#insert-chain-graph_chain) `graph_chain` | Puts a chain of analyses into the graph: the studies of an analysis as wired blocks, or a template. |
| [Fill Inputs](../TOOLS.md#fill-inputs-graph_fill) `graph_fill` | Lists what the blocks name in the documents, and what else each could name. |
| [Example: Thickness for a Stress Limit](../TOOLS.md#example-thickness-for-a-stress-limit-graph_example) `graph_example` | Puts the blocks of a whole design loop into the graph: a thickness that just keeps a stress limit. |

**Design Graph › DESIGNS**

| Command | What it does |
|---|---|
| [Compare Designs](../TOOLS.md#compare-designs-graph_compare) `graph_compare` | The designs side by side, as a table and a chart. |
| [Apply to Model](../TOOLS.md#apply-to-model-graph_apply) `graph_apply` | Gives the dimensions of a computed design to the model. |
| [Results into the Analysis](../TOOLS.md#results-into-the-analysis-graph_put) `graph_put` | Makes what the chain computed the solutions of the studies in the analyses. |
| [Clear Rounds](../TOOLS.md#clear-rounds-graph_clear) `graph_clear` | Forgets the rounds and the designs that were computed. |

**Menus**

| Command | What it does |
|---|---|
| [New Design Graph](../TOOLS.md#new-design-graph-new_design_graph) `new_design_graph` | A graph of blocks that changes a design, analyses it, and goes on from what came out. |

<!-- commands: end -->
