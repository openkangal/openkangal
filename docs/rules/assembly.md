# Assembly and motion

**Belongs here:** components, their places and constraints, clash and distance, sections, exploded views, motion of
mechanisms, bills, versions of a product.

**Where:** `kangal-cmd-assembly`, `kangal-connect` (faces that touch), `kangal-motion`, `asm_*`, `clash`, `kinematics` in
`kangal-model`, `workspace_*` in `kangal-core`; tests in `kangal-commands/tests/assembly`.
Notes: [assembly](../design/assembly.md), [clash](../design/clash.md), [large products](../design/large-products.md).

## The standard

| Of | What holds |
|---|---|
| Size | A product of many equal parts costs as much as its different parts. Shapes, meshes and checks belong to the part; a component is a place |
| Place | What is fixed stays; an update moves as little as possible; a contradiction names the constraints |
| Clash | A pair is *clash*, *touch*, *clear* or *not decided*, and *not decided* is said with what is known. It is never told as clear |
| Distance | The measured one, whatever a quicker check asks for |
| Files | A component that is not there or not loaded is told and keeps its place |
| Motion | The same joints give the same motion for the picture, the clash check and the loads |

## With every change

- [A new command](fitting-together.md#a-new-command). Agents get what the tree shows.
- Tried on a product with sub-assemblies, equal parts, one part mirrored and one not loaded.
- With 500 components: opening, turning, a section, and memory, looked at.
- An answer must not depend on how busy the computer is ([lesson 4](lessons.md)).

## Tests

`tests/assembly/*`, tests of `clash` in `kangal-model`, `every_body_stands_at_its_place_under_the_name_of_its_instance` for files.

## Who else is touched

Drawings of products, bills, connections of an [analysis](analysis.md), STEP files, the vault.

## Judged here

- A slow product: first ask what is kept once more than needed, then what is computed again.
- A clash that is told although the parts only touch: weight 3; a clash that is missed: weight 1.
