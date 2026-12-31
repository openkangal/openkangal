# Textures, fills and voxels

**Belongs here:** lattices, infills, patterns on faces, bodies told by a distance, meshes and their way back to a solid.

**Where:** `kangal-cmd-texture`, `kangal-implicit` (expressions of distance), `kangal-mesh`, `kangal-voxel`; tests in
`kangal-commands/tests/texture`. Notes: [generative](../design/generative.md), [implicit core](../design/implicit-core.md),
[voxel grid](../design/voxel-grid.md).

## The standard

| Of | What holds |
|---|---|
| Kinds of body | A solid, a mesh and a field are three things; the tree shows which one it is, and commands that need a solid say so |
| Cell size | The person sees how fine it is and what finer costs; a size too coarse for the wall is told |
| Measures | Say from which mesh they come and how sure they are |
| Preview | Coarse and quick, told as such; OK computes the real one |
| Way back | Convert to Solid tells the largest distance from the mesh |
| Size | A mesh of millions of triangles is stored packed and never twice |

## With every change

- [A new command](fitting-together.md#a-new-command), and its block: these tools are used in graphs most of all.
- The result does not hang on the place of the grid: moved by half a cell it is the same shape within the told accuracy.
- With one thread and with many: the same bytes.

## Tests

`tests/texture/*`, `every_pattern_textures_a_plate_and_survives_save_and_redefine`, `every_pattern_is_a_distance`.

## Who else is touched

Printing (supports, plates), mesh files, studies on meshes, Artisan.

## Judged here

- One more pattern: an expression in *Graph* or a block does it today; a command when many use it.
- A picture that hides holes in a mesh is weight 1 for who prints it.
