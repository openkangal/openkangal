# ADR-0012: One mesh, a block for each shape of element

- **Status:** Accepted (2026-12-30).

## Context

Every engine read the first block of a mesh and took it for tetrahedra. Swept and
layered meshes need bricks, wedges and pyramids, several of them in one body.

## Decision

1. **A mesh has a block for each type of element.** Elements, element sets and
   side sets count through all blocks. Code goes through `Mesh::elements`,
   `Mesh::element` and `Mesh::outer_faces`, not through a block by its number.
2. **An engine takes all shapes or refuses by a sentence**, never the first block
   alone.
3. **The type of an element says how it is computed**: its points, whether it has
   inner movements or a mean change of volume. That is no setting of a study.
4. **A face with four sides is cut in triangles** for pictures, sections and
   contacts of heat, about its middle where neighbours must agree.

## Consequences

- Tetrahedra keep their own fast code and give the numbers they gave before.
- The nonlinear studies, impacts, the adjoint and cracks take tetrahedra only for
  now and say so.
- The error of the other shapes is estimated from the means at the nodes, not from
  patches: a plainer number ([error-estimate.md](../design/error-estimate.md)).
