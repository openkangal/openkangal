# Generative Texture

Fill a body with a lattice, hollow it out or add a pattern to its surface. These shapes are defined by a
mathematical field instead of faces, so even a structure with millions of tiny walls is easy to change.

You will find the tools on the **Generative Texture** tab of Part Design.

## Example: a block filled with a gyroid

1. Make a **Pad** of 60 by 40, 20 high.
2. Click **TPMS Fill**. The body is already selected. Choose the type `Gyroid` and set Cell size to `10`, Wall
   thickness to `1.2` and Skin to `2`. The preview shows the structure cut open.
3. If the part has bolt holes or mating faces, click the **Keep out** box, then those faces, and set a Sleeve.
   The material there stays solid.
4. Click OK.
5. Click **Convert to Mesh**, then OK. This can take a minute or two. Make sure that **Closed** says yes. A tolerance
   of `0.1` gives two million triangles and a file of nearly 200 MB, so try a coarser one first.
6. Choose **Export...** in the File menu and save the mesh as 3MF for your printer.

The block had a volume of 48 cm³. The filled version uses 28 cm³ of material, a little more than half.

## Which tool to use

| You want | Use |
|---|---|
| Smooth walls that carry load in every direction | TPMS Fill |
| Struts | Lattice Fill |
| Irregular cells, like foam or bone | Voronoi Fill |
| The infill of a 3D printer, as real geometry | Infill |
| Knurling, dimples or ribs on a face | Surface Texture |
| A picture as a relief | Image Texture |
| A hollow body with an even wall | Shell Field |
| Your own formula | Implicit Graph |

With **Grading**, walls get thicker or cells larger along a direction or near selected faces.

## Example: a printed bracket with its infill

1. Click **Infill**, then the body. Choose the **Type**, for example `Honeycomb`, and a **Density** of `20`. The cell size
   follows from the density and the wall.
2. Set **Wall thickness** to one or two lines of your printer, and the skins at the sides, the top and the bottom.
3. The part is not printed along Z? Click the **Direction** box, then the plane it stands on.
4. Read **Solid under the skin**: the density that really came out. Click OK, then **Convert to Mesh** and export.

| Pattern | Good for |
|---|---|
| Lines, Grid, Triangles, Triangles with hexagons, Honeycomb, Wavy, Cross | Stiff along the build direction, quick to print |
| Cubes on their corner, Quarter cubes, Honeycomb in space | Equal strength in all directions; the cells are closed |
| Rings, Spiral along the outline | Parts that shall bend |
| Tree under the top | Models: holds flat tops with the least material, carries no load |

Under **Thickness** the wall can change along the build direction, near faces you pick, or near the skin. **Lattice from Result**
makes an infill whose walls follow a stress.

## Example: a clean body from a 3D scan

1. **File > Import...** the STL file of the scan and choose its unit.
2. Click **Voxel Grid**, then the mesh. The voxel size is chosen from its triangles. Holes are closed, also a missing
   underside, and loose specks are left out; the dialog says how many and how large.
3. Set **Smooth** to two to five times the noise of the scanner, for example `0.4`. Press OK.
4. Click **Convert to Mesh** for a clean closed mesh, or **Convert to Solid** for a body you can cut and section.

## Example: rebuild a part from its scan

1. Import the scan and click **Fit to Mesh**. Click the mounting face, then OK: a plane lies in it. Do the same with a bore: it
   becomes an axis and a circle with the measured radius.
2. Click **Align Mesh**. Give the plane as **First datum** and the axis as **Third datum**. The scan now stands straight, with the
   bore on the Z axis.
3. For an outline, click **Intersection** (Surface Design), the mesh and a plane. The cut comes as lines and arcs. Open a
   sketch on that plane and take them over with **Project 3D Elements**.
4. Build the part with sketches, pads and holes, with round values in place of the measured ones.
5. Click **Mesh Deviation**, the mesh and the body. Green lies within the tolerance, red stands out, blue is missing.

## Example: a smooth surface over a scan of a soft shape

A handle, a toy or a cast cover has no planes and bores to fit.

1. Import the scan. It must be closed; the clean body of the first example is.
2. Click **Cage Skin** and choose **Scan or body** under **Begin with**. Click the scan.
3. Press **Lay the cage round it**. The window tells how far the smooth surface lies off the scan. Type a length in **Within** and press again for a closer one with more faces.
4. Pull faces and points where you want another shape, then press OK. **Close Surface** makes a body of it.

Sharp edges are rounded off this way: rebuild such parts from fitted shapes.

## Mesh or solid?

For 3D printing, use **Convert to Mesh**. For a STEP file, use **Convert to Solid**. It gives exact faces where the
texture follows the part and flat facets elsewhere. **Bake** freezes a result so that it no longer updates with its
source.

## Troubleshooting

| Problem | What to do |
|---|---|
| Walls disappear in the preview | The preview is too coarse to show them. Reduce Preview cell, or use Convert to Mesh to see the real shape |
| Convert to Solid warns about the budget | The result would have too many facets. Use a coarser tolerance, or keep the mesh |
| Powder cannot escape | It is trapped inside a closed skin. Choose **Faces without a skin** in the fill, or add a Hole through the skin afterwards |
| Voxel Grid says that larger holes are left open | The mesh has a hole over **Close holes up to**. Raise it, or set it to 0 to close all |
| Fit to Mesh finds the wrong shape | Choose the **Shape** yourself, click where the face is long, or raise **Distance tolerance** for a rough scan |
| It takes a long time | Small cells produce many more triangles. Half the cell size means eight times the work |

## A lighter part by its share of solid

In TPMS, Lattice and Voronoi Fill choose **Set by: Share of solid** and type a percentage: the program finds the wall
or the strut that leaves it, also in a small part whose border cuts through the cells. **More** holds what fewer parts
need: cells that run round an axis (tubes, wheels), one side of the wall filled, loose strut ends left out or joined
by a net, and struts too flat for a printer.

## Limits

Sharp edges inside a voxel grid are rounded by about one voxel. A filled part is demanding to analyse, so try a small
block of the structure first.

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Part Design › FIELDS**

| Command | What it does |
|---|---|
| [TPMS Fill](../TOOLS.md#tpms-fill-gt_tpms_fill) `gt_tpms_fill` | Fills a body with a lattice wall (gyroid, Schwarz P, diamond, I-WP, Neovius or F-RD) and keeps a solid skin. |
| [Lattice Fill](../TOOLS.md#lattice-fill-gt_lattice_fill) `gt_lattice_fill` | Fills a body with a beam lattice (cubic, body- or face-centred cubic, octet truss or Kelvin cell) inside a solid skin; its struts can be thicker near chosen faces. |
| [Shell Field](../TOOLS.md#shell-field-gt_shell_field) `gt_shell_field` | Makes a hollow wall inside the boundary of a body, or grows or shrinks the body, as an implicit body. |
| [Infill](../TOOLS.md#infill-gt_infill) `gt_infill` | Fills a body as a 3D printer does: thirteen patterns by density or cell size, with a skin at the sides, the top and the bottom. |
| [Field Boolean](../TOOLS.md#field-boolean-gt_field_boolean) `gt_field_boolean` | Combines an implicit body with a body or another implicit body: union, subtract or intersect, blended if wanted. |
| [Implicit Graph](../TOOLS.md#implicit-graph-gt_graph) `gt_graph` | An implicit body from any expression written as JSON, with named parameters. |
| [Voronoi Fill](../TOOLS.md#voronoi-fill-gt_voronoi_fill) `gt_voronoi_fill` | Fills a body with Voronoi cell walls from seeded random points, inside a solid skin. |

**Part Design › SURFACE**

| Command | What it does |
|---|---|
| [Surface Texture](../TOOLS.md#surface-texture-gt_surface_texture) `gt_surface_texture` | Puts a pattern (knurl, dimples, bumps, grooves, ribs or Voronoi cells) into chosen faces of a body, as a depth along their normal. |
| [Image Texture](../TOOLS.md#image-texture-gt_image_texture) `gt_image_texture` | Maps a grayscale PNG image onto chosen faces as a relief: white stands out by the depth, black stays. |

**Part Design › MESH**

| Command | What it does |
|---|---|
| [Voxel Grid](../TOOLS.md#voxel-grid-gt_voxel_grid) `gt_voxel_grid` | Samples a body or a mesh, such as a 3D scan, into a grid of voxels that hold the distance to its surface. |
| [Convert to Mesh](../TOOLS.md#convert-to-mesh-gt_convert_mesh) `gt_convert_mesh` | Meshes an implicit body for export to a tolerance, sharp edges kept, and checks it is closed. |
| [Bake](../TOOLS.md#bake-gt_bake) `gt_bake` | Copies a Generative Texture result into a static mesh that no longer follows its source. |
| [Convert to Solid](../TOOLS.md#convert-to-solid-gt_convert_solid) `gt_convert_solid` | Rebuilds a Generative Texture result as a real solid: exact faces where the texture follows the part's faces, flat facets elsewhere. |

**Part Design › FROM A MESH**

| Command | What it does |
|---|---|
| [Fit to Mesh](../TOOLS.md#fit-to-mesh-gt_mesh_fit) `gt_mesh_fit` | Finds the plane, cylinder, sphere or cone a clicked place of a mesh belongs to, and makes its plane, axis, centre and circle. |
| [Align Mesh](../TOOLS.md#align-mesh-gt_mesh_align) `gt_mesh_align` | Turns and moves an imported mesh: until its datums lie on the axes and planes of the part, or until it lies on the body it is a scan of. |
| [Mesh Deviation](../TOOLS.md#mesh-deviation-gt_mesh_deviation) `gt_mesh_deviation` | Shows how far a mesh lies from a body, a surface or another mesh: colours, mean, largest and the share within a tolerance. |
| [Patch from Mesh](../TOOLS.md#patch-from-mesh-gt_mesh_patch) `gt_mesh_patch` | Fits a free-form surface to the area of a mesh around the places clicked. |
| [Curve on Mesh](../TOOLS.md#curve-on-mesh-gt_mesh_curve) `gt_mesh_curve` | Draws a curve on a mesh through the places clicked. |
| [Pull to Mesh](../TOOLS.md#pull-to-mesh-gt_mesh_pull) `gt_mesh_pull` | Bends a surface that nearly lies on a mesh until it does, keeping its border if asked. |

<!-- commands: end -->
