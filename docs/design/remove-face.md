# Remove Face and Replace Face

The defeaturing dress-ups. **Remove Face** takes faces out of a
solid (a boss, a pocket, a hole, rounds) and heals the gap by carrying the
neighbouring faces on over it, as if the faces had never been made.
**Replace Face** replaces faces by a surface (a plane or a GSD surface):
the neighbours run up to the surface, material is added where the surface
lies outside the solid and taken away where it lies inside.

Both work on any body, including an imported dead solid (`Solid.n`, a
STEP import): the faces are named `Imported` with a fixed index, so the
feature survives updates. That is how a dead solid is
edited.

## 1. Kernel (`kangal_kernel::defeature`)

```rust
pub fn remove_faces(solid, faces) -> Result<Healed, DefeatureError>
pub fn replace_faces(solid, faces, sheet, reverse) -> Result<Healed, DefeatureError>
```

`Healed` holds the solid (passes `check_solid`), the provenance of every
face (`Input { face, modified }`, `Extended { neighbour }`,
`Replacing { face }`) and `also_removed`, the input faces that were not
asked for and are gone too (a hole in the top of a removed boss).

The faces asked for are taken group by group (connected through edges).

1. **Strips.** A group that is a strip between two faces (a round or a
   chamfer along an edge, a chain of them) goes through
   `shell::remove_faces` (the step of Shell's faces to ignore): the strip
   collapses into one edge where the two neighbours, refitted, meet. Exact,
   no booleans.
2. **Gaps by volume.** Any other group: let `R` be the group, `N` its
   neighbours (faces sharing an edge with it), `Hn` the material side of
   the surface of `n`, `L` the box around `R` with a margin of half its
   size.
   - `R` inside every `Hn` (a round on a convex edge, a corner blend, a
     pocket, a hole): the lumps of `L ∩ ⋂Hn − S` that hold a piece of `R`
     and touch no face of `L` are the gap; they are added.
   - `R` outside every `Hn` (a boss, a rib, a round in a concave corner):
     the lumps of `S ∩ L ∩ ⋂¬Hn` that hold a piece of `R` and touch no
     face of `L` are taken away.
   - Neither (a group spanning convex and concave edges): both are tried.

   A gap lump that touches `L` is open: the neighbours, extended, do not
   close over the faces (`DoesNotClose`; the top of a straight rib, whose
   sides never meet). The side is judged at points inside the faces of
   `R` (from the display mesh, projected onto the exact surfaces; only
   the side is taken from them, no geometry).

   Half-spaces: a plane by a split with a square larger than the region
   (`plane_cutter`); a cylinder, cone, sphere or torus by its finite
   solid reaching past `L` (as Up to Surface builds it), intersected or
   subtracted. A free-form neighbour (a fillet sweep, a B-spline face, an
   extruded spline) is refused with its name (`UnsupportedSurface`):
   remove it with the group.
3. **Replace.** The neighbours of the faces bound a column `L ∩ ⋂Hn`; the
   sheet splits it into the material side (`below`) and the other
   (`above`). The lumps of `below − S` that hold a piece of the faces are
   added, the lumps of `S ∩ above` that hold a piece of them are taken
   away. The material side is the side opposite the faces' outward normal
   as seen from the sheet (`material_side`), turned by `reverse`
   (the orientation arrow). A sheet that does not cross the column
   is `NotCovered`.
4. **Checks.** No face asked for is left (`Kept`), no face of the box,
   `check_solid`.

## 2. Core

`FeatureKind::RemoveFace(RemoveFace { faces, keep })` and
`FeatureKind::ReplaceFace(ReplaceFace { surface, faces, reverse })`.
Solid steps of their own kind (`is_tool_feature`, as Split):
the body's solid goes in, the healed solid comes out; a pattern cannot
copy them. They work on any body, also on an imported datum solid that
has no history.

Names: an input face keeps its name, an extended neighbour too; a new
face on a neighbour's surface takes the neighbour's name as a further
piece; a face on the replacing surface is the surface's face copied by
the feature (copy 2), as for Split.

Faces to keep (the second box): a face the heal would take away too
(`also_removed`) fails the feature naming it (`err_remove_face_keep`); a
face in both boxes is refused. A face that no longer resolves is named in
a warning and the others are removed.

## 3. Dialogs

Remove Face Definition: *Faces to remove*, *Faces to keep*. Replace Face
Definition: *Replacing surface* (a plane, a planar face or a whole
surface), *Faces to remove*, *Reverse direction*. Both open at once with
the first box active; an empty box is never an error (OK says what is
missing). The preview is the healed body.

## 4. Remove Lump

`FeatureKind::RemoveLump(RemoveLump { faces, keep })`,
`kangal_kernel::defeature::remove_lumps`: the solid's shells are grouped
into lumps (an outer shell with the voids inside it); a lump holding a
face in `faces` goes, and with `keep` given every lump holding none of
those faces goes too. Faces keep their names. A lump both removed and
kept is refused (`err_remove_lump_both`), removing every lump too
(`err_remove_lump_all`). On the ribbon it sits in the Boolean family; Remove Face, Replace Face and
Solid Combine are in the SURFACE-BASED group's menu, so CREATE and
MODIFY keep every button at about 1300 points.

## 5. Limits

- The faces to remove are not propagated by themselves; here the heal takes the faces
  inside the gap with it (`also_removed`) but does not add faces that
  bound the gap from outside it: pick the whole boss.
- Free-form neighbours are refused (there is no half-space for them), except
  a flat B-spline (the planes of a trimmed-surface IGES or STEP file),
  which is taken as its plane.
- Replace Face: the column over the faces lies on the side of each
  neighbour the faces are on (the material side across a convex edge,
  the other side across a concave one: the upright of an L bracket).
- While a Remove Face, Remove Lump or Shell is redefined the view shows
  the body with the feature applied, so faces it removed cannot be picked
  again; empty the box or undo and pick again. The input could be shown while editing; there is no such roll-back display.
- A group whose neighbours meet only far away (a very sharp wedge) can
  reach the box margin and be refused as open.

## 6. A surface that is too small

When Replace Face finds that the sheet does not cover the faces, it runs the
sheet on past its border and tries again (`defeature/run_on.rs`). The gap g is the
largest distance, along the sheet, from the outline of the faces to the sheet; it
is run on by `1.2 g + 1` mm, then by three times that, as neighbours that lean
outwards need more. The feature says by how much (`note_replace_face_run_on`).

- One face goes on as one face: a plane or a round surface with a larger piece of
  itself, a free-form one refitted over its own knots with the end spans longer
  (the same polynomials), by at most 0.3 of the last span.
- Several faces, or a free-form one that must go farther, are extrapolated along
  the whole border: by their own equation, else with a bend that fades out, else
  straight. Two sides that both need it leave a notch at their corner, so a sheet
  of several faces may still be refused as not covering.
