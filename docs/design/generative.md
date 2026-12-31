# Design note: generative design (Artisan and Generative Texture)

The entry point for generative design. The workbenches are described in
[artisan-core.md](artisan-core.md) and [implicit-core.md](implicit-core.md).
This note fixes the names and says where each piece lives and what is out of
bounds.

## 1. Names

Use exactly these names, in the UI and in the docs.

| What | Name in the UI | Name in the code | Tree name |
|---|---|---|---|
| Node-graph workbench (visual parametric design) | **Artisan** | crate `kangal-artisan`, workbench id `artisan` | Artisan.1, Artisan.2 … (one graph = one feature) |
| Voxel and implicit workbench (fields, lattices, TPMS, meshing, conversion) | **Generative Texture** | crates `kangal-implicit` (kernel), `kangal-mesh` (mesh bodies and meshing), workbench id `generative_texture` | |
| Voxel solver | | crate `kangal-voxel` | |
| Topology optimisation | a command | crate `kangal-topology` | |

Rules:
- **No names of other products** in the UI, in identifiers, in documents or in
  commit titles.
- **Keep "texture" out of crate and type names.** In the renderer code, texture
  already means a GPU image (`wgpu::Texture`). "Generative Texture" is a UI name
  only.
## 2. How a design becomes a solid

1. **Artisan graph.** It is one feature in the history. Its inputs come from the
   model through "Reference from Part", which uses stable ids. Its outputs go to a
   Geometrical Set or a new Body through "Output to Part".
2. **Field.** Scalar and vector fields are values on the graph's ports.
3. **Implicit body (Generative Texture).** It stays live, and only a display mesh
   is shown. Booleans, offsets and shells done here cannot fail.
4. **Mesh body.** It comes from a Convert to Mesh feature that re-runs on update
   and shows its tolerance and deviation.
5. **B-rep body.** It comes from a Convert to B-rep feature with a face budget.
   Converted faces are named from the generator id, the region and the surface
   type, never from output order.
6. **Ordinary features, drawings and export.** A body joins PartBody through
   ordinary Add/Remove. "Bake" freezes a snapshot on purpose.

## 3. Licence bounds

These may be dependencies:
- egui-snarl (MIT/Apache);
- manifold-rust and Manifold (Apache-2.0);
- fast-surface-nets, petgraph and incremental-topo (MIT/Apache);
- the 3MF specs and lib3mf (BSD-2);
- Graphite (MIT/Apache).

These may be read for ideas only, and no code may be copied from them:
- Fidget, libfive, Blackjack and Keeter's mpr (MPL; mpr's demo GUI is GPL);
- Blender, CGAL and libigl (GPL, or MPL/GPL);
- the DTU top88 and TopOpt_in_PETSc codes (all rights reserved);
- websites whose terms forbid automated copying.

Two patents of another firm bear on conversion (US 11886165, US 10896541). To stay clear
of them:
- convert from the live implicit body, not from a mesh split by contact with the
  input solids;
- never make converted surfaces the editable thing; the generator stays the
  thing that is edited.

The `threemf` crate writes only basic 3MF, so the beam-lattice and volumetric
extensions need our own writer.

## 4. Where things are

| Item | Path |
|---|---|
| Artisan core | [artisan-core.md](artisan-core.md) |
| Generative Texture core | [implicit-core.md](implicit-core.md) |
