# Surface Texture, Image Texture and Voronoi Fill

Code: `crates/kangal-implicit/src/texture.rs`
(the field leaves), `crates/kangal-model/src/surface_texture.rs` (binding them to
a part), `crates/kangal-model/src/implicit.rs` (generators),
`crates/kangal-cmd-texture/src/commands/gen_texture.rs` (the dialog).

## 1. What the user does

Surface Texture puts a pattern into chosen faces of a body: a diamond or
straight knurl, dimples or bumps on a hexagonal packing, grooves or ribs, or
grooves along Voronoi cell walls. Image Texture does the same with a
grayscale PNG kept inside the part. Voronoi Fill fills a body with walls
between the cells of seeded points, as TPMS Fill does with a TPMS sheet.

All three are Generative Texture implicit bodies: they follow their input on
every update, show a preview mesh, and go through Convert to Mesh and
Convert to Solid like a fill. The dialog is the shared Generative Texture
dialog: Surface Texture opens with its Faces box waiting; a face picked
also fills the body box; a body node picked textures all of the body.

## 2. The field

A texture is a displacement along the surface normal. With `d` the exact
signed distance of the input solid and `t(p) = depth * h(u, v) * w(p)` the
texture leaf (`tex0`):

- cut-in patterns: `d + t` (the surface moves in by `t`);
- raised patterns (bumps, ribs, image): `max(d + t, d - depth)` with `t`
  negative, so the surface moves out by at most the depth.

`h` is the pattern in `[0, 1]` over texture coordinates `(u, v)`. `w` is the
weight of the chosen faces: with `dc` the distance to the chosen faces and
`dr` the distance to all the others, `w = smoothstep((dr - dc) / falloff)`
clamped to `[0, 1]`: 1 well inside a chosen face, 0 wherever another face is
as near, fading over the falloff width. So the texture never reaches past a
chosen face's border, fillets beside it stay smooth, and with falloff 0 it
stops sharply at the edge.

Where `t` is exactly 0 the expression is exactly the input's distance, and
the tracer of Convert to Solid descends through `Add(d, t)` to the input
when `t` is 0 at a point: the untextured faces come back as exact planes,
cylinders and cones.

The texture leaf is Lipschitz-bounded: its interval over a box is its value
at the centre plus or minus a bound on its slope times the box's half
diagonal, clipped to `[min(0, depth), max(0, depth)]`. The octree search
and the sparse mesher use it like any leaf.

## 3. Mappings

- Face UV (default): from the first chosen face's surface. A plane: its own
  frame. A cylinder or a cone: `u` round the axis (arc length on the mean
  radius of the chosen faces), `v` along it.
- Planar: projection along a direction (a plane's normal, a line, an edge;
  none: Z).
- Cylindrical: round a direction through the chosen faces' centre.

Round an axis the number of cells is rounded to a whole number, so the
pattern closes without a seam. The angle uses an own deterministic `atan2`
(no platform maths in the field: the same mesh on every platform and in the
browser build).

## 4. Patterns

All in the unit cell `(u, v) / cell`, `size` the feature's share of the
cell:

- Diamond knurl: two sets of V grooves at plus and minus 45 degrees, the
  deeper of the two.
- Straight knurl: one set of V grooves along `v`.
- Dimples / bumps: spherical caps on a hexagonal packing, diameter
  `size * cell`.
- Grooves / ribs: round-bottomed, width `size * cell`.
- Voronoi: grooves of width `size * cell` along the walls of jittered grid
  points (2D), seeded.
- Image: bilinear samples of the image tiled with width `cell`, white = 1.

### Turned, once, turned over

A pattern can be turned about the normal. On a cylinder it must close: the way
round has to lead from one place of the pattern to the like one, `m` cells along
`u` and `n` along `v` (rows of round marks repeat every √3 cells). The nearest
whole `m`, `n` are taken; the pattern is turned to that way and stretched by
its length over the circumference, evenly in both ways.

A picture can stand once, its middle placed in mm along `u` and `v`; outside
its rectangle the depth is 0. Black can stand out in place of white. A pattern
over a free skin by lengths along it, a depth by a field and a motif drawn as
curves are not made.

## 5. Voronoi cells

One point per grid cell, jittered by up to 0.6 of the cell by an integer hash
of the cell index and the seed (splitmix64), so the same seed gives the same
cells everywhere and in every build. The distance to the nearest wall is
exact: with `s1` the nearest point, `min over k of (|p - sk|^2 - |p - s1|^2)
/ (2 |sk - s1|)` over the 3 x 3 x 3 neighbour cells. Voronoi Fill is
`intersection(in0, |wall distance| - wall / 2)` with the skin and keep-out
zones of the other fills; the surface Voronoi pattern is the 2D version
wrapped round a cylinder's axis when mapped there.

## 6. The image in the part

Image Texture keeps the PNG file in the feature (`surface.image`: its name
and its bytes in base64), so a part travels with its image. Load Image...
asks the front end for a file (`FileRequest::Import` with a PNG filter); the
bytes come back through `Session::import_file`, which hands them to the
dialog. The `image` crate (MIT or Apache-2.0) decodes it to 16-bit luma; at
most 4096 x 4096 pixels.

## 7. Limits

- Faces can be chosen on a part body only; over an implicit input the
  texture covers all of it.
- The preview cell defaults to a sixth of the cell or two thirds of the
  depth, whichever is smaller; a large part is previewed coarser with the
  usual warning, and Convert to Mesh gives the export mesh.
- Textures deeper than a third of the cell need a fine mesh; Convert to
  Solid keeps them as facets.
