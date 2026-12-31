<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Shape by computing

Where material must be: optimised shape, sensitivity, result to part.

**Begin.** From a computed static study: add Optimise Shape to the map and connect it; ana_shape_to_part makes a body of the result.

**Tools.** `tool_sets {"on": "analysis"}` lists those that are not in the first set.

**Limits.**

- The result is a proposal: draw it as a clean part and compute that.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Analysis › STUDIES**

- `ana_case_shape`: Adds a case that takes away the material of a body that its loads do not need
- `ana_case_adjoint`: Shows for every place of the surface, and for every parameter of the design, how a result of a computed study changes when it moves
- `ana_case_even`: Adds a case that moves faces of a body until the stress along them is even: a fillet or a hole without a peak
- `ana_case_improve`: Adds a case that moves chosen faces of a body step by step until a result is better: less stress, stiffer, or lighter at the same result
- `ana_case_weigh`: Sets up to four adjoints side by side: which dimension helps one result and harms another, and which way improves all of them
- `ana_case_cell`: Adds a case that finds the stiffness, expansion and conductivity of a lattice, a honeycomb, a layered block or a filled resin as if it were one even material, and on request the frequencies it does not let pass
- `ana_case_mixture`: Adds a case that finds stiffness, expansion and conductivity of a filled plastic, a ply, a cloth in resin or a metal of grains, by formula
- `ana_case_heat_path`: Adds a case that finds where the material of a body must stay to lead its heat away

**Analysis › SHAPE**

- `ana_keep_material`: Marks faces at which an Optimise Shape case leaves the material

**Analysis › Moving Faces**

- `ana_moving_faces`: Says which faces an Even Out Stress or an Improve Shape case may move

**Analysis › FIBRES IN RESIN**

- `ana_mixture_layers`: Types how the fibres lie in each layer of a moulded wall, to see how it shrinks and bows when it cools

**Analysis › SOLUTION**

- `ana_shape_to_part`: Puts the body an Optimise Shape, Even Out Stress or Improve Shape case worked out into its part
- `ana_lattice_from_result`: Fills the analysed body with a pattern whose walls or struts are thick where a result is high and thin where it is low
- `ana_cell_material`: Puts the constants of a lattice, a honeycomb, a layered cell or fibres in resin into your library as a material with directions

## Then

[Find the best size](best_size.md), [Strength](strength.md), [Lattices and textures](lattice.md). More: [the chapter of the guide](../analysis.md).
