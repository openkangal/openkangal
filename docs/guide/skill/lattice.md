<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Lattices and textures

Bodies filled with gyroids or struts, hollowed, patterned skins.

**Begin.** In a part with a body: gt_tpms_fill, gt_lattice_fill or gt_surface_texture; gt_convert_mesh makes the triangles for a printer.

**Limits.**

- Such a body is a field, not faces: convert it before export.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Part Design › FIELDS**

- `gt_tpms_fill`: Fills a body with a lattice wall (gyroid, Schwarz P, diamond, I-WP, Neovius or F-RD) and keeps a solid skin
- `gt_lattice_fill`: Fills a body with a beam lattice (cubic, body- or face-centred cubic, octet truss or Kelvin cell) inside a solid skin; its struts can be thicker near chosen faces
- `gt_shell_field`: Makes a hollow wall inside the boundary of a body, or grows or shrinks the body, as an implicit body
- `gt_infill`: Fills a body as a 3D printer does: thirteen patterns by density or cell size, with a skin at the sides, the top and the bottom
- `gt_field_boolean`: Combines an implicit body with a body or another implicit body: union, subtract or intersect, blended if wanted
- `gt_graph`: An implicit body from any expression written as JSON, with named parameters
- `gt_voronoi_fill`: Fills a body with Voronoi cell walls from seeded random points, inside a solid skin

**Part Design › SURFACE**

- `gt_surface_texture`: Puts a pattern (knurl, dimples, bumps, grooves, ribs or Voronoi cells) into chosen faces of a body, as a depth along their normal
- `gt_image_texture`: Maps a grayscale PNG image onto chosen faces as a relief: white stands out by the depth, black stays

**Part Design › MESH**

- `gt_voxel_grid`: Samples a body or a mesh, such as a 3D scan, into a grid of voxels that hold the distance to its surface
- `gt_convert_mesh`: Meshes an implicit body for export to a tolerance, sharp edges kept, and checks it is closed
- `gt_bake`: Copies a Generative Texture result into a static mesh that no longer follows its source
- `gt_convert_solid`: Rebuilds a Generative Texture result as a real solid: exact faces where the texture follows the part's faces, flat facets elsewhere

**Part Design › FROM A MESH**

- `gt_mesh_fit`: Finds the plane, cylinder, sphere or cone a clicked place of a mesh belongs to, and makes its plane, axis, centre and circle
- `gt_mesh_align`: Turns and moves an imported mesh: until its datums lie on the axes and planes of the part, or until it lies on the body it is a scan of
- `gt_mesh_deviation`: Shows how far a mesh lies from a body, a surface or another mesh: colours, mean, largest and the share within a tolerance
- `gt_mesh_patch`: Fits a free-form surface to the area of a mesh around the places clicked
- `gt_mesh_curve`: Draws a curve on a mesh through the places clicked
- `gt_mesh_pull`: Bends a surface that nearly lies on a mesh until it does, keeping its border if asked

## Recipe: A block filled with a gyroid

```jsonl
new_document {}
run_command {"command":"sketch"}
click_feature {"feature":"xy plane"}
run_command {"command":"rectangle"}
sketch_point {"x":0,"y":0}
sketch_point {"x":30,"y":20}
run_command {"command":"exit_sketch"}
run_command {"command":"pad"}
set_field {"key":"f_length","value":20}
ok {}
run_command {"command":"gt_tpms_fill"}
set_field {"key":"f_gt_cell","value":10}
set_field {"key":"f_gt_wall","value":1.5}
ok {}
save_file {"path":"gyroid.kpart"}
```

`gt_convert_mesh` turns the result into a triangle mesh for a 3D printer. Start with a coarse tolerance.

## Then

[Manufacturing check](manufacture.md), [Files and exchange](files.md), [Shapes by blocks](blocks.md). More: [the chapter of the guide](../generative-texture.md).
