# What the Artisan workbench covers

- **Goal:** over time, everything a full visual programming editor for CAD can do.
- **Rule:** the workbench *uses* modelling abilities, it does not own them. A new
  ability goes into the kernel (`kangal-geom`, `kangal-kernel`, `kangal-mesh`,
  `kangal-implicit`) and becomes a command of its own workbench; its block is a thin
  wrapper over the same operation with the same options. Only what is about the
  graph itself (inputs, panels, lists, trees, maths, conditions, clusters, canvas)
  lives here.

## How to read it

- **State:** *have* (block and, where it applies, command), *no block* (the command
  exists, the block does not), *missing* (command and block, or a part of the
  graph itself).
- **Home:** the workbench that owns the ability (PD Part Design, GSD Generative
  Shape Design, FF Freeform, GT Generative Texture, GEN general tools, ART the
  graph workbench).

The scope was drawn from public documentation on the data trees, lists and canvas of
visual programming editors, published component lists, open-source node editors and
papers, read for behaviour and paraphrased.

## 1. Parameters and data types

| Ability | State | Home |
|---|---|---|
| Number, whole number, yes/no, text, slider | have | ART |
| Part parameter read; dimension read or driven | have | ART |
| Part geometry by reference, dropped from tree or view | have | ART |
| Curve, surface, body values | have | ART |
| Drop-down of named values | have | ART |
| Panel to type and read many lines | have | ART |
| Angle, colour, date, picture inputs | missing | ART |
| Mesh and field as data types | have | ART |
| Box as a data type | missing | ART |
| Material and density | have | GEN |
| Read a table file (CSV) | missing | ART |

## 2. Maths and text

| Ability | State | Home |
|---|---|---|
| Arithmetic, rounding, trigonometry, comparison, logic, expression | have | ART |
| Domains: make, bounds, remap, curve mapper | have | ART |
| Domains: split, contains | have | ART |
| 2D domains | missing | ART |
| Sum, product, mean, running totals | have | ART |
| Logarithm, exponent, modulo, inverse trigonometry, degrees and radians | have | ART |
| If / choose between streams | have | ART |
| Random numbers and noise with a seed | have | ART |
| Expression with any number of named inputs | missing | ART |
| Text: join, split, format, replace, length | have | ART |
| Matrices, complex numbers | missing | ART |

## 3. Lists, sets and trees

| Ability | State | Home |
|---|---|---|
| Item, length, reverse, shift, sort, cull by pattern, dispatch | have | ART |
| Series, range | have | ART |
| Graft, flatten, simplify, explode, branch; input flags | have | ART |
| Matching longest, shortest, cross; by path or by order | have | ART |
| Path mapper (rewrite paths by a rule) | have | ART |
| Swap rows and columns (flip matrix), trim paths, unflatten, prune | have | ART |
| Merge, entwine (streams to branches), tree statistics | have | ART |
| Partition, sub list, split, insert, replace, repeat, duplicate | have | ART |
| Cull by index or every n-th, weave | have | ART |
| Sets: distinct values, union, intersection, difference, position of a value | have | ART |

## 4. Vectors, planes and fields

| Ability | State | Home |
|---|---|---|
| Point, vector between points, unit, length, cross, dot, plane by normal, point on plane, distance, grid | have | ART |
| Plane from three points, from axes; take apart; offset; turn | have | ART |
| Angle between vectors, turn a vector | have | ART |
| Closest points of a set, remove duplicates | have | ART |
| Polar points; polar and triangular grids | have | ART |
| Plane between two planes | have | PD |
| Plane square to a curve, plane that touches a surface | have | GSD |
| Random points on a face, in a body | have | GSD |
| Fields: point, line, spin; merge, evaluate, trace a line | missing | GT |

## 5. Curves

| Ability | State | Home |
|---|---|---|
| Line, circle, arc, rectangle, polyline, spline, offset (plane, space), join, corner, projection, divide, evaluate, analyse | have | GSD |
| Helix, spiral, spine, curve of a face, boundary of a surface | have | GSD |
| Parallel on a surface | have | GSD |
| Connect curve | have | GSD |
| Split a curve, extrapolate | have | GSD |
| Trim two curves | have | GSD |
| Invert a curve or surface | have | GSD |
| Extremum | have | GSD |
| Near, pieces | have | GSD |
| Polygon, ellipse, slot outline | have | SK |
| Text outlines | have | SK |
| Curvature, control points, corners, closest point with parameter | have | GSD |
| Rebuild, fit, simplify a curve | missing | FF |
| Geodesic, catenary, contours at distances | missing | GSD |

## 6. Surfaces

| Ability | State | Home |
|---|---|---|
| Extrude, sweep, pipe, variable pipe, divide | have | GSD |
| Revolve, fill, sections, between two curves, offset, network, sphere, thicken | have | GSD |
| Blend, trim | have | GSD |
| Cylinder | have | GSD |
| Split, join, extrapolate | have | GSD |
| Untrim, extract, healing | have | GSD |
| Rebuild and match a surface | no block | FF |
| Evaluate at (u, v), curvature, closest (u, v) | have | GSD |
| Part of a surface by (u, v) range | have | GSD |
| Control point surface from a grid of points | have | FF |

## 7. Bodies

| Ability | State | Home |
|---|---|---|
| Extrude, revolve, loft, cap, box, union / difference / intersection, fillet, chamfer | have | PD |
| Pad and pocket onto a body, by two lengths | have | PD |
| Pad and pocket up to a face, the next or the last | have | PD |
| Pad and pocket with thin walls | have | PD |
| Hole: simple, counterbored, countersunk, blind | have | PD |
| Hole up to a face, drilled for a thread | have | PD |
| Rib along a curve | have | PD |
| Slot, stiffener | have | PD |
| Shell, thickness, draft angle | have | PD |
| Patterns: rectangular, circular, at points; mirror | have | PD |
| Remove a face, sew, split by a plane or surface | have | PD |
| Variable and face-face fillet, fillet over a face, two-length chamfer | have | PD |
| Sheet metal: wall, flange, bend, unfold | no block | PD |

## 8. Meshes

| Ability | State | Home |
|---|---|---|
| Convert body to mesh, mesh to solid, import | have | GT |
| Make and take apart a mesh, normals, edges, boundaries | missing | GT |
| Smooth, reduce, weld, split into pieces, section by a plane | missing | GT |
| Triangulation and cells of points in a plane | missing | GT |
| Quad remeshing | missing | GT |

## 9. Where things meet

| Ability | State | Home |
|---|---|---|
| Curve with curve, curve with surface, surface with surface | have | GSD |
| Plane sections of surfaces and bodies | have | GSD |
| Body with line, plane with plane | have | GSD |
| Union, difference, intersection of flat outlines | missing | SK |
| Split a body into pieces, many tools at once | have | PD |
| Shortest distance between shapes | have | GEN |
| Clash between bodies, point inside a body | have | GEN |

## 10. Transforms and morphs

| Ability | State | Home |
|---|---|---|
| Move, turn, mirror, scale | have | PD |
| From plane to plane, scale by axis | have | PD |
| Keep a transform as a value, combine, invert | missing | ART |
| Bend, twist, taper, stretch, shear, pull | have | GSD |
| Flow along a curve, onto a surface, box to box | missing | FF |

## 11. Subdivision, tilings, tessellation

| Ability | State | Home |
|---|---|---|
| Cells of a face, whole ones | have | GSD |
| Cells cut at the border of the face | missing | GSD |
| Diamond, hexagon, brick, triangle panels | missing | GSD |
| Voronoi cells in a body | have | GT |
| Voronoi cells in a plane, on a face | missing | GT |
| Lattices and periodic fills | have | GT |
| Subdivision surfaces | missing | FF |

## 12. Display and canvas

| Ability | State | Home |
|---|---|---|
| Split view, zoom, find by name, copy, undo, wire types, time per block | have | ART |
| Names, groups with colours, notes | have | ART |
| Geometry of a block in the 3D view, on and off | have | ART |
| Live result while a slider is dragged | have | ART |
| Align, distribute, snap | have | ART |
| Colour by value, dimensions, tags and legends in the view | missing | ART |
| Canvas picture export | missing | ART |

## 13. Clusters and scripts

| Ability | State | Home |
|---|---|---|
| Several blocks as one, kept in the part, in a file of its own | have | ART |
| Versions of a cluster, library folder, settings on its outside | have | ART |
| Repeat until (loops with state) | missing | ART |
| Script block (Macro) | have | ART |

## 14. Optimisation and simulation

| Ability | State | Home |
|---|---|---|
| Seek a value and search over several variables (Goal Search, [design-loop.md](design-loop.md)) | have | ART |
| Results of an analysis as values | have | Analysis |
| Topology optimisation | missing | Analysis |
| Relaxation of nets, particles | missing | GT |

## Geometry in the kernel

Some blocks stand on kernel operations that no command of the workbenches offers in full.

| Block | Kernel | Command |
|---|---|---|
| `curve.divide`, `curve.evaluate` | `wire_walk`: points, tangents and places by length | Points and planes on a curve has part of it |
| `curve.offset_space` | `gsd_wire::curve_offset_3d`, the command's own; corners are rounded or trimmed | 3D Curve Offset |
| `body.edges` | `edge_filter`: edges by type and direction | none: selection by direction |
| `surface.pipe_variable` | `radius_law`: radii at places, smooth between | none: such a law in Sweep, circle |
| `part.output` | `unite_all`: many bodies united in pairs | not needed |
