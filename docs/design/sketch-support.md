<!-- SPDX-License-Identifier: AGPL-3.0-or-later -->
# Design note: Change Sketch Support

- **Code:** `crates/kangal-cmd-base/src/commands/sketch_support.rs` (the
  dialog), `crates/kangal-cmd-part/src/modules/part_design.rs` (registration,
  tree menu, text), `Session::enabled` (greyed out for a selection
  without a sketch).
- **Builds on:** [features.md](features.md) §12 (update order of
  bodies) and §15 (tree operations), [naming.md](naming.md) (a face support by name),
  [sketch-projection.md](sketch-projection.md) (linked elements).

## 1. What the user sees

A sketch is moved to another plane or face with Change Sketch Support. OpenKangal has no
per-object submenu in the tree's contextual menu, so the entry
**Change Sketch Support...** sits right after Definition; it is greyed
out when the selection holds features but no sketch. Tool search finds
it too. It is not on the ribbon: it is reached from the tree,
and the Part Design SKETCH group holds only the Sketch button.

The dialog (title **Sketch Positioning**) has two selection boxes:

- **Sketch**, filled from the selection; when empty a click on a sketch
  fills it and moves on to Reference;
- **Reference**, the new support: an origin plane, a reference plane, a
  plane of an axis system, or a planar face of a solid (`SelFilter::Plane`).

An empty box is not an error while the dialog is open; OK says what is
missing. When the positioning rows were changed
([sketch-positioning.md](sketch-positioning.md)) an empty Reference keeps the
support the sketch has. A reference that cannot be used is explained in the Note row and
refuses OK; the dialog keeps its values.

## Keep the place

With "Leave the geometry where it is in the part" (`commands/keep_place.rs`) the
elements get the coordinates of the new frame for the place they had. On a
parallel plane that is exact, turned or seen from the other side as well.
Between other planes the sketch is turned over rigidly along the axis that keeps
more of its length, so shapes keep their size. Every constraint is read again on
the moved elements: those among elements stay, those to the axes stay when they
still hold as they are or with H and V exchanged, and go otherwise. The default
is unchanged: coordinates stay.

## 2. What OK does

One undo step (none when the support and axes are already those):

- `Sketch::support` becomes the new `Support` (a face by its
  `FaceName`, so the sketch follows that face from then on);
- the frame is that of a new sketch: on a plane the origin is the
  part origin projected onto it and H and V are the plane's own axes; on
  a face the frame from the feature that made the face
  ([sketch-frame.md](sketch-frame.md)). Elements and
  constraints are not touched by default: they stay in sketch coordinates, so a
  sketch moved between parallel planes stays over the same absolute
  x, y.
- The update then rebuilds the sketch and everything after it (pads,
  pockets, holes, dress-ups on their faces) in the ordinary way.

## 3. Refusals

- **Cycle** (`err_css_cycle`): the support feature is the sketch or is
  built from it, directly or through other features (`users_of`
  followed down), such as a face of the sketch's own pad.
- **After the sketch** (`err_css_after`): the support comes later in the
  sketch's body (a face of a feature after it). With the new support the
  update order would have a cycle through the body's history; the
  message says to choose a support above the sketch or reorder first.
  Tested on a trial copy of the document (`update_order().1`).
- **No plane now**: the reference does not resolve to a plane
  (`build::support_plane`), e.g. a face that is no longer planar.

## 4. Linked elements

Projected and intersected elements keep their links. The update projects
or intersects their sources again onto the new plane
([sketch-projection.md](sketch-projection.md) §3): a source that still
gives an element of the same kind moves it; one that no longer does (an
edge now along the normal, a plane now parallel) leaves the element as
stored and marks the link broken, which fails the sketch with
`err_p3d_lost` while its plane is still given. The user then isolates or
deletes it, as after any other change upstream.

## 5. Chosen differences from the usual way

- Type (Sliding / Positioned), Origin and Orientation are offered by Change Sketch Support and Positioned Sketch
  ([sketch-positioning.md](sketch-positioning.md)).
- The tree menu is flat, so the entry is shown (greyed) for other objects too.
