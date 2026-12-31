# Design note: limits on curved faces, and the tangent plane

- **Code:** `crates/kangal-kernel/src/up_to/` (the trim),
  `crates/kangal-model/src/extrude.rs` (Pad, Pocket), `crates/kangal-model/src/hole.rs`
  (Hole's up-to extensions), `crates/kangal-model/src/reference/mod.rs`
  (`PlaneDef::Tangent`), `crates/kangal-cmd-part/src/commands/reference.rs` and
  `commands/pad.rs` (dialogs).
- **Builds on:** [features.md](features.md) §2 (limits, Up to next / last),
  §16 (reference elements); [booleans.md](booleans.md) (History, the
  guarantee that a boolean gives a valid solid or an error).
- **Rule:** a limit gives the exact solid or a clear error that keeps the
  dialog open. No tessellated surface, no approximate stop.

## 1. What the user sees

Pad, Pocket and Hole stop on a curved face:

- **Up to next / Up to last** pick the face as before (features.md §2: a
  probe prism intersected with the body). When the chosen face is
  cylindrical, conical, spherical or toroidal, the extrusion ends on that
  surface instead of being refused.
- **Up to surface** takes, besides a plane and a planar face, a cylindrical,
  conical, spherical or toroidal face (the Limit box uses
  `SelFilter::RefSurface`; the prompt says which faces it takes).
- **Offset** moves the curved surface along the extrusion direction.
- Typical use: the oil hole of a pillow block. A slot sketched on a plane
  above the housing, Pocket Up to next, cuts through the housing wall and
  stops on the bore; a Hole with extension Up to next does the same. When
  the bore diameter changes, the pocket follows.

## 2. The trim (kernel)

`kangal_kernel::up_to::SurfaceLimit` holds the surface, the start plane
(`origin`, `dir`), whether the profile starts inside the surface, and which
crossing ends the extrusion:

```rust
pub fn new(surface: &Surface, origin: DVec3, dir: DVec3, outline: &[DVec3],
           at: Option<DVec3>) -> Result<SurfaceLimit, UpToError>;
pub fn far(&self) -> f64;                       // how long the tool must be
pub fn trim(&self, tool: &Solid) -> Result<Trimmed, UpToError>;
pub struct Trimmed { pub solid: Solid, pub faces: Vec<TrimFace> } // TrimFace::{Tool(FaceId), Limit}
```

The caller builds an ordinary tool (the prism of the profile, or the
revolved hole) `far()` long and trims it:

1. The surface becomes a finite solid `S`: a cylinder or cone long enough
   to span the tool (a cone clamped at its apex to the nappe that is used),
   the sphere, the torus. A box in front of the start plane clips it:
   `O = S ∩ box` when the profile starts outside the surface,
   `O = box − S` when it starts inside.
2. `E = tool − O`. The lumps of `E` that touch the start plane are what lies
   before the first crossing; the other lumps lie beyond the surface.
3. **First crossing:** the result is the lumps at the start.
   **Second crossing** (the extrusion goes through a convex surface from
   outside, as a pocket through a round boss Up to last, or Up to next whose
   face is the far side): the result is `tool − (the lumps beyond)`.

Which crossing is chosen comes from a point of the chosen face (`at`): the
face centre projected onto the surface. Its surface normal against `dir`,
with inside / outside, says whether the face is where the extrusion enters
or leaves the surface.

The result is checked before it is returned:

| Found | Error | Meaning for the user |
|-------|-------|----------------------|
| a face of the box, or a cap of the finite `S` | `NotCovered` | part of the profile never meets the surface |
| a piece of the tool's far cap | `NotCovered` | a ray of the profile passes the surface |
| the limit face touching the start plane, outline points on both sides | `Crosses` | the profile starts across the surface, or the limit is behind |
| cylinder or cone axis along the direction | `Parallel` | the surface never closes the extrusion |
| a plane, an extrusion (spline) surface | `Unsupported` | the caller handles planes; free-form faces are not offered |
| a later crossing than the second (inside the surface, leaving it a second time) | `Unsupported` | not supported |

and `check_solid` must pass. Every error maps to one TEXT key in core:
`err_limit_not_covered`, `err_limit_behind`, `err_limit_parallel`,
`err_limit_surface_kind`, or the boolean messages (`err_bool_*`), each with
the limit face's name as detail.

Why booleans and not a new sweep: the trimmed side faces, the curved end
face and every edge between them come out of the existing boolean with its
History, so naming (below) and validity come for free, and the intersection
curves are the exact or marched curves the boolean already makes
(cylinder-plane lines and ellipses, cylinder-cylinder marched curves).

## 3. Naming

Faces of the trimmed tool keep the tool's names (`TrimFace::Tool`). The
curved end face is the feature's `EndCap` (Hole: its bottom name); its
element is the cap element of a side face next to it, so a profile with
several regions names each end piece after its region, and
`body::number_pieces` numbers pieces. When the end face lies exactly on the
body's face (a pocket that breaks into a bore), the boolean merges it into
the body's face, which keeps its own name.

## 4. Core wiring

`extrude::side_end` returns `End::Surface { limit, face }` for a curved
limit; `tool_in` trims the prism with it (`extrude::trim`) and names the end
caps. `hole::tool` does the same for Hole's up-to extensions (one call, the
hole's bottom name for the end face). `extrude::up_to_failure` turns
`UpToError` into a `Failure` with the face's words.

## 5. Plane: Tangent to surface

`PlaneDef::Tangent { surface, point }`: the plane tangent to the
surface at the projection of the point onto it.

- **Surface:** a cylindrical, conical, spherical or toroidal face of a solid
  (by its topological name, so it follows the model), or a plane feature,
  an axis-system plane or a planar face: then the plane itself through the
  projected point, with that plane's axes.
- **Frame:** origin the projected point; normal the face's outward normal
  there (out of the material); x the surface's axis (cylinder, cone, torus)
  projected onto the plane, else the first of world z, y, x that is not
  normal to the plane. A sketch on it is therefore stable when the diameter
  changes: the keyway of a stepped shaft follows the shaft.
- **Refused:** a point with no single projection (on the axis of a
  cylinder, cone or torus, at the centre of a sphere, on a torus's centre
  circle) or one projecting onto a cone's apex: `err_plane_tangent_point`;
  another kind of face: `err_plane_tangent_surface`. The dialog stays open;
  empty boxes are never an error (the note row lists what is missing).
- **Dialog:** Plane type "Tangent to surface", boxes Surface
  (`SelFilter::RefSurface`) and Point (`SelFilter::RefPoint`). Selection
  first: a curved face and a point give this type.

## 6. Stored

Up to next and Up to surface on curved faces store nothing of their own: the
limit is the same `Limit` as on a plane. The tangent plane is
`PlaneDef::Tangent`.

## 7. Limits

- Free-form limits (extruded-spline, sweep and B-spline faces) are refused with
  `err_limit_surface_kind`.
- A torus's second crossing, where the rays leave its tube, is taken like a
  cylinder's; a shell's inner round under a boss is such a face. When part of
  the profile misses the tube, Up to next counts that face as stopping only part
  of the profile.
- A face limit must stop the whole profile ([up-to-limits.md](up-to-limits.md)).
- Tangent to surface on an extruded-spline face is refused.
