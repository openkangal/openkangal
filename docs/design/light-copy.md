# Light copy (glTF)

Code: `crates/kangal-exchange/src/export/gltf.rs`,
`crates/kangal-core/src/workspace_step.rs` (the model of a product),
`crates/kangal-cmd-general/src/commands/export.rs`. Tests: `gltf_tests.rs`
beside the code, `session_save_all_tests.rs`.

Somebody who only wants to look needs no exact surfaces. File > Export writes a
part or a whole product as binary glTF 2.0 (`.glb`), which browsers,
presentations and most viewers open. The format is open (Khronos Group, ISO/IEC
12113); the writer is our own, from its specification.

It is written from the model STEP is written from (`Workspace::modelled`), so
both hold the same bodies:

- **Tree and names.** A node for each instance, with its name, its place and the
  part number and description as `extras`. A part with several bodies has a node for each.
- **Each part once.** The nodes of a part used a hundred times point to one mesh.
- **Colours** of bodies and faces, a piece of the mesh for each. glTF wants linear
  colours, ours are sRGB. A material's name goes with the colour of its body.
- **Normals.** Over one face of a solid the mean of its triangles at a point, so
  round faces look round and edges sharp. An imported mesh keeps flat triangles.

## Units and axes

glTF is in metres with Y up, and has no field to say otherwise. Lengths are written
in metres. The model's Z is turned up by one node at the top, so that every place below
it reads as in the program. For the same reason the dialog has no rows for unit, scale and axis.

## Left out

Curves and points: they have no faces, and the status bar names them. Hidden bodies, unless asked
for. Drawings, sizes and tolerances. The file is not read back.

The page with a viewer around it: [hand-over.md](hand-over.md).
