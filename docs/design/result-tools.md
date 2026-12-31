# Result tools

Crate `kangal-post`: reads results on a mesh and returns plain data. It knows
neither documents nor drawing, nor which kind of study a result comes from.

## The three things every tool takes

- **`Model`**: a mesh checked once (elements of any shape, linear or parabolic, any
  number of blocks), with search trees that are built on first use. Keep it as long as
  the result is shown. Elements are counted over all blocks in order.
- **`ResultField`**: name, unit, step, and a scalar, vector or tensor per node,
  per element, or per element node (not averaged). Its numbers are checked:
  count and finite. A tensor says whether its shear is that of the tensor
  (stress) or twice that (strain as the solver gives it); the strain field of
  `kangal-fe` needs `Shear::Engineering`.
- **`Measure`**: the number to read: a component, length, von Mises, Tresca,
  principal value, mean or safety factor, in an axis system if given. The field
  is interpolated first and the quantity taken of the result, so a component in
  cylindrical axes is right between nodes as well.

## Tools

| Tool | Gives |
|---|---|
| `Model::locate`, `probe` | element, natural coordinates and value at a point |
| `Path` | points on a line or polyline with their length; values, none outside the solid |
| `Section` | triangles in a plane; `Sheet::paint` gives values, `Sheet::outline` closed loops |
| `Section::pieces`, `middle`, `distance` | what a plane leaves in several places, one by one, and where each lies |
| `cut_away`, `elements_behind` | the solid behind a plane, trimmed, or as whole elements |
| `iso_surface` | the surface of one value |
| `extremes` | n highest and lowest, a distance apart, elements or faces left out |
| `in_axes`, `principals`, `safety_factor` | components, principal values and directions, factors |
| `resultant`, `integral`, `flux`, `nodal_resultant` | force and moment, integral and average, flow, sum of nodal forces |
| `linearise` | membrane, bending and peak along a line through a wall |
| `combine`, `compare`, `envelope` | sums of results, differences, the worst of several |

## How it works

- **Points.** A tree over element boxes finds candidates; Newton's method
  inverts the element's map. The box of a curved element is that of its control
  points, which holds the whole shape. A point outside goes to the nearest point
  of the skin if a reach is given: a point picked on the exact face of the part
  lies slightly off the mesh.
- **Cuts.** A parabolic tetrahedron is cut as eight, whose corners are its
  nodes. Corners of a cut are found on the lines between nodes with the true
  field and the true shape, so they are exact there; between them the triangle
  is flat. Each corner is named by its two nodes, so neighbours share it without
  comparing positions, and the outline is the set of sides used once.
- **Planes along element faces.** A node on the plane counts as in front of it.
  A face in the plane is then taken once, from the element behind it. Outer
  faces with the solid in front are added for a section, so a section along
  either end of a part is that end face.
- **Sums** use 16 points per triangle, exact for a parabolic stress, a parabolic
  arm and a parabolic face together.

## Conventions

- Force over an area: what the material on the side the area looks to exerts on
  the material behind it. Sections look along the plane's normal, faces outward.
- Point on the axis of a cylindrical system: the radius has no direction there;
  x of the system stands for it, and `in_axes` lists such places.
- Between two elements the lower number gives a value that jumps.
- Extremes are looked for where the field has values, not between nodes.
- `compare` is the difference of a quantity. The quantity of the difference is
  `combine` with factors 1 and -1.
- Von Mises, Tresca and the safety factor are refused for a strain.

## Limits

- One strength per safety measure: with several materials read each body apart.
- A cut inside one curved element is flat between its corners; areas are second
  order in the element size.
- A surface of equal value that closes inside one sub-tetrahedron, without
  separating nodes, is not seen.
- Node fields averaged across two materials hide the jump at their border.
  Use values per element node there.
