# Design note: a face limit must stop the whole profile

- **Code:** `crates/kangal-kernel/src/up_to/stop.rs` (the check),
  `crates/kangal-kernel/src/up_to/mod.rs` (tangent rays),
  `crates/kangal-model/src/extrude.rs` (candidates, `side_end`, `stops`),
  `crates/kangal-cmd-part/src/commands/hole.rs` (the Limit box).
- **Builds on:** [up-to-surface.md](up-to-surface.md) (the trim of a
  curved limit), [features.md](features.md) §2 (Up to next / last),
  [booleans.md](booleans.md) (History: where each result face comes from).
- **Rule:** an extrusion limited by a face is built to the face's surface,
  which reaches beyond the face. It is accepted only when the face itself,
  not its extension, stops every ray of the profile where that matters.
  Otherwise the dialog stays open with a message that says so.

## 1. What the user sees

- **Up to next** sorts the faces the profile meets by depth and takes the
  first one that stops the whole profile. A nearer face that covers only a
  part (a flange face beside a 45° port) is skipped; if none works the
  message of the nearest face is shown.
- **Up to last** does the same from the far end.
- **Up to surface** on a face checks that face only. Up to plane (and a
  reference plane) is never checked: the whole plane is the limit.
- A face that covers only part of the profile gives `err_limit_partial`:
  "The limiting face covers only part of the profile ...". A curved face found by Up to next / last whose surface part of the
  profile never meets (`err_limit_not_covered`, a shell's inner round
  beside the floor) counts as such a partial face too.
- **Several faces:** when Up to next / last finds no single face
  and two or more of the faces it tried each stop part of the profile, the
  extrusion stops on each of them (stepped Up to next: see
  `kangal_kernel::up_to::stepped`; with an offset
  see [extrude-ends.md](extrude-ends.md) §3). Only when part of the
  profile passes beside them or under an overhang is the message
  `err_limit_several`: "No single face stops the whole profile: each of
  these faces stops only part of it ..." followed by the faces. For a pad it is
  given only when every ray meets material (`up_to::air_through` is false);
  when air runs past the body all along the profile, rays that meet nothing
  cannot be stopped by any face, and the nearest face's `err_limit_partial`
  stays the message. A pocket or hole is not checked so: its rays that meet
  no material change nothing.
- **Hole:** the Limit box of Up to surface takes a plane or a planar,
  cylindrical, conical, spherical or toroidal face. A pick it
  cannot take sets `err_limit_surface_kind` (Up to surface) or
  `err_limit_plane_kind` (Up to plane) in the dialog instead of being
  ignored. The prompt says which kind it waits for.
- **Hole Up to next as an equal-diameter tee** works: the rays
  tangent to the other bore count as touching it twice, so the tee stops on
  the bore instead of being refused.

## 2. The check (kernel)

`up_to::stop(tool, ends, solid, spec)` takes the side-alone tool, its end
faces on the limit and the body's solid. A ray whose end lies off the face
is wrong only when the feature then adds or removes the wrong material, so
one boolean decides, by what is left of the tool's end faces (History
tells which result faces come from them):

| Feature | Limit | Wrong end | Boolean | End faces left when |
|---|---|---|---|---|
| adds (Pad) | entering (Up to next) | no material beyond | `tool ∪ solid` | air beyond |
| adds (Pad) | leaving (Up to last) | no material before | `tool − solid` | air before |
| removes (Pocket, Hole) | leaving | material beyond | `solid − tool` | material beyond |
| removes (Pocket, Hole) | entering | material before | `tool ∩ solid` | material before |

More than a sliver (1e-6 of the end area plus `tol::LINEAR`) left is
`Stop::Partial`. For Up to next the crossed volume (adds: `tool ∩ solid`;
removes: `tool − solid`) must also touch the start plane with every lump;
a lump away from it is a ray that met the boundary earlier
(`Stop::Earlier`), so a nearer face should stop it.

A pad ending inside material, or a pocket ending in the air, changes
nothing, so it is accepted: an oversized pocket Up to last still trims an
edge.

## 3. Core wiring

- `limit_faces` gives at most `MAX_CANDIDATES` (8) faces, sorted by depth,
  one per source face. Each carries the side: Pad Up to next enters,
  everything else leaves.
- `side_end` checks each candidate at offset 0 (the offset is added after),
  then builds the end at the limit's offset. For Up to next / last a
  limit-behind refusal of a later candidate counts as partial.
- Hole uses `Kind::Pocket`, so its effect is Remove.

## 4. Tests

- Kernel `up_to::tests`: an equal tee (`πr²·77 − 8r³/3`), the 45° port
  beside the flange (Partial; a small boss on the flange is Whole), two
  faces sharing the port toward the cube, a hole through a plate into a gap.
- Session `session_up_to_surface_tests.rs`: `t11_b_*`, `t11_c_*` (two),
  `t11_d_e_*` (toward the cube now `err_limit_several`), and a pad Up to
  next whose face stops it whole.
- Stepped limits: kernel `air_runs_through_only_when_some_rays_meet_no_material`;
  session `t12_f_*`: the 30 x 40 web onto boss 2 at 90 degrees (exact
  volume) and at 75 (its corners pass beside the boss: `err_limit_partial`
  naming the cylinder alone; the end faces run along the web and stop no
  ray), a stepped target (`err_limit_several` naming both faces), and the
  web's Dimension limit into the tilted boss, after which the bore Up to
  last leaves the material on the boss end face and on the web's corner
  (`err_limit_several`, a right refusal) while its positioning sketch
  follows the end circle cut into an arc.

## 5. Several faces

Up to next of a pad whose rays each meet a different face first (a
stepped floor) or of a pocket whose rays each leave the material through
a different face (a stepped underside) is built, not refused
(`up_to::stepped`, `End::Faces`). The long prism `long` of the side
reaches beyond the body:

- pad: the lumps of `long − solid` that touch the start plane are the
  material added (the air in front of the profile up to the faces);
- pocket: the lumps of `long ∩ solid` that touch the start plane are the
  material removed.

Such a lump that reaches the far end of `long` is open (a ray never meets
the body, or never leaves it): refused (`err_limit_several` or
the single face's message). A lump bounded by a face of the body that
turns back toward the start plane winds round the body instead of
ending on faces each ray meets first (the air beyond a near face joined
to the air before a far one): refused. Otherwise the tool, built to the
far end, loses `long − region` (one subtraction; a second limit behind
the sketch plane keeps its part), and the new end faces on the body's
faces are named as end caps of the region they close (`name_caps`).

The Pad and Pocket Limit boxes see every element (`SelFilter::Geometry`)
and refuse what they cannot take in words (`err_limit_plane_kind`,
`err_limit_surface_kind`: an edge, a vertex, a curved face for Up to
plane), as the Hole's Limit box does.

## 6. Limits

- Up to last on several faces (each ray to the face it leaves through last) and
  an offset on a limit of several faces are refused with `err_limit_several`; a
  Hole's circle on several faces too.
- `air_through` counts air that winds between two parts of the body at
  different depths as running through, although every ray may meet one of
  them; such a profile gets the single-face message instead of the
  several-faces one.
- The MCP filter text of the Hole Limit box (`SelFilter::Geometry`) is generic.
- Every candidate costs one or two extra booleans.
- Up to last does not check material beyond its face (a body part past the last
  face along a different ray); it relies on the depth order.
