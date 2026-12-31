# Design note: Rib and Slot (Part Design sketch-based features)

- **Code:** `crates/kangal-kernel/src/rib/` (`mod.rs` the sweep and its frames,
  `piece.rs` the B-spline pieces, `glue.rs` the joints, `path.rs` edge
  chains, `merge.rs` merged ends, `tests.rs`), `crates/kangal-model/src/rib.rs`
  (profile, center curve, control, names, messages; used by both tools),
  `crates/kangal-cmd-part/src/commands/rib.rs` (the dialog, `RibCommand::new(slot)`).
- **Behaviour:** Rib and Slot. A planar profile is swept along
  a center curve; Rib adds the swept solid to the body, Slot subtracts it.
  Everything but the boolean is shared: `Slot` is the `Rib` struct.
- **Rule:** a rib or slot returns a solid that passes `check_solid`, or a
  one-line reason. Never a broken solid.

## 1. The sweep

`kangal_kernel::rib::sweep(plane, regions, path, spec)` sweeps the closed
regions of a profile (holes stay holes) along a `CenterCurve` (a chain of
lines, circular arcs and B-spline curves, open or closed, tangent
continuous).

- **Frames.** Keep angle uses a rotation-minimizing frame (constant along a
  line, the turn about the axis along an arc, double reflection along a
  B-spline). Pulling direction makes the frame's normal the direction made
  square to the tangent. Reference surface uses the surface normal at the
  nearest point instead. A direction along the tangent is `Parallel`.
- **Anchor.** The profile keeps its place relative to the frame at the
  anchor: where the profile plane crosses the curve (the crossing nearest
  the profile's middle), or the start of the curve when Move profile to
  path is on. Moved, the profile's normal goes along the start tangent;
  a profile whose plane holds the start point within the box round its
  outer loops already lies there and turns about the start (square to
  the curve already, it does not move at all: the result equals the one
  without the option), any other profile is carried with its sketch's
  origin to the start point. No crossing
  is `ProfileOffPath`.
- **Exact pieces.** A line along which the motion is a translation square
  to the profile gives a prism (planes, cylinders, extrusions); an arc
  along which the motion is the turn about its axis gives a revolve
  (cylinders, cones, spheres, tori). Everything else gives one B-spline
  face per profile element, within `APPROX` (0.0001 mm) of the true
  sweep. The frames are worked out at 256 points of a curve, more on a long one
  (64 a turn of the curve or the twist), and the sections are the fewest whose
  surface keeps to all points between them. There are always such points: where
  half of them as sections are not enough, the points are doubled (up to
  65536) and the sweep is made again.
- **Joints.** Pieces are glued at their common sections; the matching
  caps are dropped. An open curve ends in planar caps `StartCap` and
  `EndCap`; a closed curve has none, and its frame must come back to
  itself (`Twisted` otherwise).
- **Self-intersection.** A profile that reaches past the centre of
  curvature (a bend tighter than the profile is wide) is refused as
  `SelfIntersects` before any surface is built.

**Twist** (`Rib.twist`, `SweepSpec::with_twist`): the section also turns about
the tangent, evenly over the length of the curve, right-handed along the
travel. The turn is nothing where the profile is placed, so the profile keeps
the place it was drawn in. Every piece of a twisted sweep is a B-spline piece
through sections (within the same tolerance); a closed curve takes whole
turns only (`err_rib_twisted`).

## 2. The center curve

- **A sketch:** its non-construction curves must form one chain joined end
  to end (lines, arcs, splines; open or closed). The chain is travelled
  from the end nearer the profile's middle.
- **One sketch curve** (an element pick): the chain through it.
- **An edge** of the body: `kangal_kernel::rib::edge_path` takes the edge and
  follows, at both ends, the one edge that continues it with the same
  tangent, as long as exactly one does; it closes when the chain comes
  back to its start (the rim of a boss is a closed circle). Lines, circles,
  ellipses and splines convert exactly; intersection curves are refused.
- A chain with a corner is `NotTangent` when the sweep takes no corners
  ([tubes.md](tubes.md) §2), one with a gap `NotJoined`.

## 3. Thick Profile

Without Thick Profile every curve of the profile sketch must belong to a
closed region (`err_rib_open_profile`). With it the profile chains (lines
and arcs joined end to end, or circles) are offset: Thickness1 to the left
of the curve, Thickness2 to the right, or Thickness1 split evenly with
Neutral Fiber. An open chain closes with straight ends; a circle becomes a
ring. A thickness of 0 overall, or an offset that crosses itself, is
refused in words.

The thickening lives in `kangal-model/src/thin_profile.rs` (`thicken`,
`sides`), shared with Thin Shaft and Thin Groove (revolve.md §7): it
returns the regions, the face names and the open ends (their corners and
outward direction) that Merge ends carries on.

## 4. Merge ends

Each open end of the sweep is carried on straight along its end tangent:
`kangal_kernel::rib::merged_end` extrudes the end section far past the body.

- **Rib:** the extension is cut back with `stiffener::fill` (far face: the
  far cap); the air the body closes off is kept, so the rib runs on until
  it meets material. An end already in the material adds nothing; an end
  with no material ahead, or with part of it running on into the air,
  stays as it is (Merge rib's ends extends an end only up to
  existing material).
- **Slot:** the extension is intersected with the body; the lumps that
  touch the end section (a face from the extension's near cap) are kept,
  so the slot runs on until it leaves the material.

The extension's faces carry the sweep's tags (the side faces are named
like the sweep's), the body's faces keep their names.

## 5. Dialog

Rib Definition / Slot Definition (one `RibCommand`, keys `f_rib_*` /
`f_slot_*`). Rows: Profile (box), Thick Profile, Thickness1, Thickness2
(hidden with Neutral Fiber), Neutral Fiber, Merge ends, Center curve (box),
Profile control (Keep angle, Pulling direction, Reference surface),
Selection (box, only for the last two), Move profile to path, Note.

Move profile to path is greyed under Keep angle (it goes only with Pulling direction and Reference surface): `field_enabled` says
so, and choosing Keep angle turns it off. The build moves the profile
whenever the stored option is set.

The dialog opens at once with its boxes empty; a sketch selected before is
the profile. Each pick fills the active box, then the next empty box is
active; picking what a box holds empties it. Changing the profile control
empties the reference box. OK with an empty box says what is missing and
keeps the dialog. The consumed profile sketch is hidden (same undo step).

## 6. Names

Every face swept by a profile curve is `Side` with the curve's element
(`OtherSide` for the second offset of a thickened curve; the closing ends
of an open thick chain are `Side` of their end element). The caps are
`StartCap` and `EndCap` with the lowest element of the profile. Several
faces with the same name (a curve swept through several pieces) get piece
numbers. Merged ends name their extension faces the same way.

## 7. Patterns, mirror and parameters

A pattern or Mirror copies a rib like a pad (unite) and a slot like a
pocket (subtract). Parameters `Thickness1` and `Thickness2` take formulas.

## 8. Messages

`err_rib_*` keys serve both tools: no profile / center / reference, open
profile, thickness, thick profile crossing itself, thick profile kinds,
center curve kind, chain, broken, not tangent, parallel pulling direction,
profile off the path, self-intersecting sweep, twisted closed sweep,
reference direction / surface kinds, and a
generic failure. `err_slot_no_body` and `err_slot_empty` are the slot's own.

## 9. What is stored

The `Rib` and `Slot` feature kinds hold the same `Rib` object (`sketch`, `center`,
`control`, `reference`, `move_profile`, `merge_ends`, `thick`, `thickness1`,
`thickness2`, `neutral`, `twist`), with the `ProfileControl` enum. Sample:
`crates/kangal-core/tests/samples/slot_rib.kpart`, a block with a curved slot and a rib
round the rim of a boss.

### Modelled threads

A closed axial profile along a helix with the pulling direction along its
axis sweeps a ridge or a groove of any number of turns. Added to a shank or
taken from a bore, its faces meet the coaxial cylinder and the end faces
along curves solved line by line ([intersections.md](intersections.md) §5,
"A graph over one parameter"), in both hands and also where the thread runs
out through an end face. Let the profile overlap the cylinder: one that
ends exactly on it lies on it only within `APPROX` and is not tested. Tests:
`base_tests/thread.rs`, volumes against the strips of the profile turned
about the axis.

## 10. Limits

- Merge ends for a rib uses the fill: an end that lies partly in the
  material and partly in the air, or whose run-on meets material with
  only part of its section, is kept as it is.
- A circle in the profile is swept as two half arcs (the joints between
  pieces and the B-spline pieces stay simple), so every face it sweeps
  comes in two halves, `Side.1` and `Side.1[1]` for the first piece, and
  so on.   The
  halves are faces like any other (Thread/Tap, Shell, sketches on them
  work); the booleans do not join them
  because the line where they meet is not the seam line of either half's
  surface (booleans.md §8), and on a torus piece it cannot be (its seam
  is fixed by the torus). Joining them needs a rib profile split at the
  seam lines of its pieces' surfaces.
- The B-spline pieces are approximations within `APPROX`; volumes of
  general sweeps are exact only to that tolerance.
- A center curve from an intersection edge (two curved faces) is refused.
- Partially overlapping coplanar faces in the union (a rib cap flush with
  a face of the body) may be refused by the boolean.
