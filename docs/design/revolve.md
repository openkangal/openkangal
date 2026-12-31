# Design note: revolution (Shaft / Groove)

- **Code:** the kernel in `crates/kangal-kernel/src/revolve.rs`; the features in
  `kangal-model` (`revolution.rs`, [features.md](features.md) §6).
- Builds on [kernel.md](kernel.md) (data model, seams and poles),
  [sketch-arcs.md](sketch-arcs.md) §3 (profiles) and the shape of `prism.rs` (Pad).
- **Rule:** a valid solid (checked by `check_solid` before it is returned) or
  a `RevolveError`.

## 1. API

```rust
pub fn revolve(
    plane: &Plane,            // the sketch plane
    regions: &[Region],       // profile::regions(&profile::find_loops(..))
    axis_origin: DVec2,       // the axis, in the plane's coordinates
    axis_dir: DVec2,
    angle: f64,               // radians, (0, 2π]; negative turns the other way
) -> Result<(Solid, Vec<FaceTag>), RevolveError>;

pub use prism::FaceTag;       // Side { curve }, StartCap { outer }, EndCap { outer }

pub enum RevolveError {
    Empty, BadAngle, BadAxis,
    CrossesAxis { curve },    // the profile must lie on one side of the axis
    SpindleTorus { curve },   // an arc or circle pinched to a point on the axis (§4)
    InvalidResult(Vec<Defect>),
}
```

`FaceTag` is the prism's: one tag per face in order; `Side { curve }` names
the profile curve (index into the curves given to `find_loops`), `StartCap`
lies in the sketch plane (angle 0), `EndCap` at `angle`; both carry the
curves of the region's outer loop. So the features name faces exactly like
Pad (`Generated { feature, Side(curve) / StartCap / EndCap }`).

## 2. Construction

The profile is mapped to meridian coordinates `(r, h)` (distance from the
axis, height along it; the side of the axis is the side of the farthest
profile point, points within `LINEAR` of the axis are on it) and every loop
is turned so the material is on its left. A frame `F` has `z` along the
axis and `x` towards the profile; every surface uses `F`'s axes, so its `u`
is the angle of the revolution.

| Profile segment | Surface | Notes |
|-----------------|---------|-------|
| line ⟂ axis | plane | full turn: disc / annulus with circle loops (no seam) |
| line ∥ axis | cylinder | on the axis: no face |
| oblique line | cone (frame at the segment's start, `radius = r`) | reaching the axis: apex vertex |
| arc / circle centred on the axis | sphere | ends on the axis: poles |
| arc / circle off the axis | ring torus | `major ≤ minor + LINEAR`: §4 |
| spline, ellipse | rational B-spline: circle ⊗ spline, exact | `revolve_spline.rs`; full turn periodic in `u`; part of a turn that reaches the axis lies on the whole surface, which has the pole |

- Corners off the axis sweep parallels (full circles, or arcs `[0, angle]`);
  corners on the axis are single vertices (poles, apexes) — no degenerate
  edges, as in `primitive.rs`.
- **Full turn:** each profile edge at angle 0 is the seam of its face (used
  twice); planar faces have no seam. Outer loops give the outer shell; every
  hole of the profile gives a **void** (a ring-shaped cavity).
- **Partial turn:** profile edges at 0 and at `angle`, two planar caps
  (outward normals pointing away from the swept angle); a segment on the
  axis is one edge shared by both caps. One shell per region.
- **Orientation:** a face is reversed when its surface normal points into
  the material (outward = right of the profile direction in `(r, h)`); every
  loop is then turned so that it runs counter-clockwise (outer) / clockwise
  (holes) relative to the outward normal — in the plane for planar faces, in
  the parameter plane (signed area of `uv::loop_uv`) for curved ones. This
  avoids a case table per surface kind and pole.

## 3. Tests (`revolve.rs`)

Pappus volumes (`∫ r dA · angle`) at 360°, 90°, 180°, 270°, 1e-3 rad and
360° − 1e-3 for: a tube, a cylinder touching the axis, a cone, an oblique
tube, a sphere (half disc), a torus (circle), a profile with an arc bulge, a
profile with a hole (void for the full turn), a quarter disc (dome); Euler
characteristics and shells; errors (crossing the axis, touching it, bad
angle / axis, empty); an axis anywhere in a tilted plane, negative angles;
booleans: a shaft united with a box, a coaxial groove subtracted from a
cylinder (closed forms), a revolved torus crossed by a cylinder (marched,
identities).

## 4. Limits

- An arc whose circle reaches the axis (`c.x <= rho`, the centre off the
  axis) would lie on a horn or spindle torus, which is no surface of a face.
  The arc is turned as a rational curve instead: the same exact B-spline
  face a profile spline gets, with a pole where the arc ends on the axis (a
  lemon's tip). Its profile edges stay circles. Refused is only what would be
  pinched to a point: an arc or a circle that touches the axis between its
  ends, or ends there running along it (`SpindleTorus`,
  `err_revolve_spindle`).
- A profile crossing the axis is refused (Shaft / Groove need the profile on
  one side; a closed profile crossing it would sweep itself).
- The caps of a nearly full turn (360° − ε) are close planes; the result is
  valid, but a later boolean may find them within the tolerance.

## 5. How Shaft and Groove are built

Like Pad / Pocket (`extrude.rs`): profile → `regions` → `revolve` with the
sketch's axis line (a construction line or a sketch axis) and the angle(s)
(two angles: revolve by `a1 + a2` from the profile rotated by `−a2`, or
revolve twice and unite); names from the `FaceTag`s; Shaft =
`unite(body, revolved)`, Groove = `subtract(body, revolved)`, with the
history naming of booleans.md §12.

**Open profile ending on the axis.** A sketch that is one open
chain whose two free ends lie on the axis is closed along the axis
(`revolution::revolved_profile`): the closing segment is named after the
axis element. Without material around it a chain with an end off the axis
is refused (`err_revolve_open_off_axis`). Measured:
`k3_shaft_open_ends_on_axis` (a cylinder), `k3_shaft_open_arc_ends_on_axis`
(a sphere), `k3_groove_open_ends_on_axis`, `k3_shaft_open_one_end_off_axis`
(refused).

**Open profile closed by the material (`revolution/open_side.rs`).** With material before the feature any open
chain can be turned.

- A **shaft** fills the gap between the chain and the material: the segment
  between the ends must lie on material, as for a pad (features.md §2).
  Only one side can be filled, so there is no Reverse Side to choose.
- A **groove** takes everything on one side of the chain, as a turning tool
  does. Each end is carried on along its direction to the axis or to a
  frame far around the body; a line is lengthened, so its face stays one.
  The frame is the half plane on the chain's side of the axis, and the two
  ways back along it close the two sides. The side **toward the axis**, the
  one whose way passes fewer corners away from it, comes first (of a facing
  cut, the side of the axis's start); **Reverse Side**
  (`Revolution::reverse_side`, `f_reverse_side`) takes the other, also of a
  chain that ends on the axis. The row shows for an open profile only.

The dialog has the option too; which side it takes first is not known
(no case could be made by automation), so ours is a rule of our own.

## 6. Axis from the body

Besides a sketch line (`axis`), a reference line (`axis_line`) and an axis
of an axis system (`axis_frame`), the Axis box takes a straight edge of the
body or a cylindrical or conical face (any line can be the axis). It is stored as `axis_ref: Reference::Sub` and read on the body as
it is before the shaft (`transformation::resolve(..).axis()`, the same
reading Rotation and Circular Pattern use), so it follows the stable name
of the edge or face when the part changes. The box keeps its
`SelFilter::SketchLine`: `Cx::accepts` lets edges and faces through when
their geometry suits an axis (vertices never). The axis must lie in the
sketch plane (`err_axis_not_in_plane`); an edge that is not straight or a
face without an axis is `err_revolve_axis_ref`. `axis_features()` names the
feature behind the edge, so the history checks (no shaft before its axis)
apply as for a reference line.

## 7. Thin Shaft and Thin Groove

`Revolution.thin: Option<ThinProfile>` (`thickness1`, `thickness2`,
`neutral`, `merge_ends`) is the Thick Profile. The profile's curves,
less points and the sketch line used as the axis, go through
`thin_profile::thicken` (shared with Rib / Slot, rib_slot.md §3): an open
chain becomes a closed band with square ends, a closed one a band along its
outline. The bands are revolved as usual. Names: `Side` of each element on
the first side, `OtherSide` on the second, `Side` of the end element for a
square end, caps by role; `body::number_pieces` numbers names that repeat.
Thickness1 and Thickness2 are parameters (`Thickness1`, `Thickness2`).

Merge ends (`kangal_kernel::revolve_merge::merged_end`): each open end is
drawn out straight along its outward direction, far past the body but
never across the axis, as a rectangle in the sketch plane, and revolved by
the same angles. A shaft keeps the part of that extension the body closes
off (`stiffener::fill` from the far end, seeded half way round at the end
face): the wall runs on until it meets the material. A groove keeps the
lumps of `intersect(extension, body)` that touch the end face: the cut runs
on until it leaves the material. An end with no material ahead is refused
(`err_rib_merge_no_material`); an end already in (shaft) or out of (groove)
the material adds nothing. Extension faces are named after the end's
element (`Side`, `OtherSide` for the right side, caps by role).

Limits: a thin profile that crosses the axis after thickening is refused by
`revolve` as a thick one would be; Merge ends on an end that turns into the
axis stops at the axis.

## 8. Up to a face, up to the next one

A side turns by its angle, or up to something (`Revolution::first_stop`,
`second_stop`: `TurnStop::{UpToNext, UpToFace(Support)}`). The dialog has the
type of each side under More; the angle row of a side that has a limit goes.
There is no Up to last: a turn comes back to where it began, so "last" would be
the back of the profile's own start.

Each side is a tool of its own from the sketch plane
(`revolution/stopped.rs`), in the order angles, faces, next, so that a later
one knows the room that is left; the two are united.

*Up to a face* (`up_to/turn.rs`). Every point of the profile runs on a circle;
its first two crossings with the surface (plane, cylinder, cone, sphere, torus,
beyond the face's edges) are found on it. A plane through the axis is met by
all points at one angle, and the side is turned by exactly that. Otherwise the
tool turns to halfway between the last first crossing and the earliest second
one; in that turn each circle crosses once, so the tool on the start's side of
the surface is the answer. Refused with a reason: the profile starts on the
limit, a point never meets it, a point meets it again too early.

*Up to next.* The tool goes round as far as there is room; what is outside the
body (a shaft) or inside it (a groove) and holds the start is the answer. It is
refused when the far end is still there (some points meet nothing) or when a
point enters the kept piece through a face of the body: it was stopped before
and the piece only reaches there round the obstacle.

With Thick Profile both work; Merge ends does not go with them.
