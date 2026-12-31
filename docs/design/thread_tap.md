# Design note: Thread/Tap (Part Design dress-up)

- **Code:** `crates/kangal-model/src/thread_tap.rs` (checks, resolved geometry,
  cosmetic lines), `crates/kangal-cmd-part/src/commands/thread_tap.rs` (dialog),
  `crates/kangal-model/src/thread.rs` (thread tables, shared with the Hole).
- **Behaviour:** Thread/Tap. A cylindrical face of the body gets
  a thread specification: diameter, depth, pitch, hand, optionally an ISO
  size. The solid is not changed. The view draws the thread as a thin
  helix on the face with a circle at each end.
- **Rule:** a thread either resolves to a `ThreadGeometry` or gives a
  one-line reason. It never changes the body, so it never breaks a later
  feature.

## 1. Data

`FeatureKind::ThreadTap(ThreadTap)`:

| Field | Meaning |
|-------|---------|
| `lateral` | the cylindrical face (a `Reference::Sub` face name) |
| `limit` | the planar face or plane where the thread starts |
| `reversed` | the thread runs the other way from the limit |
| `diameter` | Thread Diameter: minor diameter of a thread, nominal diameter of a tap |
| `depth` | Thread Depth, used by the Dimension bottom |
| `pitch` | axial length of one turn |
| `left_handed` | Left-Threaded |
| `standard` | `ThreadStandard`: `Custom`, metric coarse or fine, inch coarse or fine, parallel pipe |
| `bottom` | `Dimension`, `SupportDepth` or `UpToPlane` (`ThreadBottom`) |
| `bottom_limit` | the plane of an Up-To-Plane bottom; cleared otherwise |



Thread or Tap is not stored. It comes from the face: the inside of a hole
(the face's cylinder is reversed) is a tap, the outside of a shaft a thread.

## 2. Build

A thread is its own step in `build_in`, not a solid step: it takes the body
as it stands, resolves the thread and records it in `Build::threads`. It
leaves the body and its state key alone, so later features do not rebuild
when a thread is added, edited or deleted. A failing thread is reported
under its feature id like any other; the body goes on.

`thread_tap::resolve` checks, in this order, each with its own message:

1. a body before the feature, lateral and limit filled (and the bottom
   plane for Up-To-Plane);
2. no reference to a later feature;
3. the lateral face is a cylinder. Its axial range comes from its boundary
   edges, sampled at 32 points each;
4. the limit is planar, square to the axis and at one end of the cylinder,
   or beyond one end with no material between at the support's radius
    (as the end face of a chamfered shaft). The test
   is `kangal_kernel::boolean::point_in_solid` at four points just outside
   the support's radius, half way between the limit and the end: all must
   be outside the body. The distance from the limit to the face is the
   thread's `lead_in`;
5. the direction (against the limit's outward normal, or along it when
   reversed) points into the support;
6. pitch > 0;
7. the depth, counted from the limit: Dimension is more than the lead-in
   and not more than the lead-in plus the support height (the message
   gives that length); Support Depth is that length; Up-To-Plane needs a
   square plane on the cylinder, between its near and far ends;
8. a thread diameter below the support diameter, a tap diameter above it;
9. with a standard: the stored diameter and pitch name a row, and that row
   fits the support (the message names the row).

The resolved geometry keeps the origin on the axis at the limit, the
direction, the support diameter and height, the depth, the values, the
size name, and the cosmetic lines. The helix is drawn on the support
radius, so it is visible on the face, from the lead-in to the depth: 24 segments per turn, at least 6 and
at most 1536 in all. The circle of the thread diameter is drawn on the
limit face, and the support circle at the depth.

## 3. Tables and the size list

The metric tables are ISO 261/262 coarse (29 sizes) and ISO 261 fine (31 sizes,
M1.6x0.2 to M64x4), plain tables from the standard's values (`kangal_standard::thread`),
sorted by diameter, then by falling pitch. The inch and pipe tables are beside
them ([part-options.md](part-options.md) §3). The rules below are stated for the
metric form.

- Thread Diameter of a size: `d3 = d - 1.226869 P` for a thread, `d` for a
  tap (the usual convention).
- A size fits a shaft of diameter `D` when `d2 < D <= d`, with the pitch
  diameter `d2 = d - 0.649519 P`. Below `d2` the flanks would be cut away;
  a 10 mm stud lists M10 only, not M12. It fits a hole when
  `D1 <= D < d`, with `D1 = d - 1.082532 P`: a 5 mm hole lists M6, an
  8.5 mm hole M10.
- A test proves the rows that fit any support form one run. The dialog's
  size list is therefore a slice of the static name table, and the chosen
  index is offset by the start of the run.
- Choosing a standard picks the fitting size nearest the support.
  Choosing another face makes a size that no longer fits jump to the
  nearest one that does. Typing the diameter or the pitch makes the
  standard None (as in the Hole).
- With None the values follow the support until the user types the diameter or
  pitch or picks a standard (`thread::custom_default`): a tap gets the metric coarse size whose tap
  drill is nearest the hole (M2 x 0.4 in a 1.6 mm hole), a thread the
  size whose diameter is nearest the shaft (Thread Diameter its minor
  diameter); when no coarse size fits, that pitch with the diameter the
  support asks for. A redefinition keeps its values. A thread with no
  standard that does not fit the support by the rule above is kept, and
  the note row names the support diameter and the range that fits
  (`thread::custom_misfit`); OK still takes it, but for a tap that does not
  go into its hole, which is refused with its tap drill
  (thread-table.md, "A thread belongs to its hole"). The Hole's Threaded rows
  follow the hole diameter the same way.

The Hole uses the same tables.

## 4. Dialog

Thread/Tap Definition, rows in order: Geometric Definition (Lateral Face,
Limit Face, Reverse Direction, Type read-only), Numerical Definition
(Standard, Size with a standard, Thread Diameter, Support Diameter
read-only, Bottom Type, Thread Depth or the bottom plane box, Support
Height read-only, Pitch, Right-/Left-Threaded), then the note with the
reason when the thread cannot be made.

The dialog opens with its boxes empty and no error. Picking a lateral face
that is not a cylinder of the body is refused in the note, and the box
stays empty. After the lateral face the Limit box becomes active; choosing
Up-To-Plane makes the bottom box active. The preview is the cosmetic
thread (an `Overlay` with `curves`), not a mesh.

## 5. Elsewhere

- **Tree:** named `Thread.N`, with its own icon. Double-click redefines it;
  Delete, undo and save work as for any feature.
- **Parameters:** Diameter, Depth and Pitch are feature parameters, usable
  in formulas.
- **Patterns and Mirror**: a copy of a
  threaded hole is threaded. A pattern that copies the feature whose face a
  thread is on (the lateral face's `FaceName::feature`, an original face)
  carries the thread to every copy: `pattern::patterned` gives the
  placement of every copy of every tool piece (`pattern::Placement`: source,
  instance, motion; `direct` when the copy's faces are named after the
  source's alone), the update keeps it with the pattern's cached step
  (`Step::Solid::placed`) and `build::thread_copies` moves each thread of
  the body before the pattern with the placements of its feature into
  `Build::thread_copies` (`ThreadCopy`: pattern, thread, instance, the
  copy's face under its copied name when the body has it, the moved
  `ThreadGeometry`; a mirror turns the hand). A pattern of the current
  solid carries every thread of the body and every copy made so far. A
  thread is also accepted as an object: it stands for its feature, which
  the pattern copies with the thread (listing both copies the hole once).
  A thread on a face of an earlier pattern's copy is refused as an object
  (`err_pattern_object_thread`): pattern that pattern instead. Nothing new
  is stored: the copies are derived at every update, so files are
  unchanged. "Last solid feature" still skips a thread. The pattern's dialog preview does not draw the threads, and a copy of a copy
  (a pattern listing another pattern) has no face name (`face` is
  `null`).
- **MCP:** the tree row carries every stored field and, from the build,
  type, size, support diameter and height, start and direction. `depth` is
  the tree nesting as on every row: the stored Thread Depth
  is `thread_depth`, the length the thread has after its bottom type
  `threaded_length`, and `copies` lists the pattern copies (`thread`,
  `pattern`, `instance`, `face`, `start`, `direction`, `hand`); the pattern
  row lists the same under `threads`. A face that carries a thread has
  `thread` in list_subs (`{feature}`, plus `pattern` and `instance` for a
  copy). The Hole row carries its thread when it has one (its depth as
  `thread_depth`). The overlay JSON gives `curve_segments`.
- **View:** the copies are drawn like their thread, in the selection colour
  when the thread or the pattern is selected.
- **View:** `paint_threads` draws every shown thread in a violet line
  colour (the selection colour when selected), dimmed where hidden behind
  the solid. The thread being redefined is drawn by the overlay instead.

## Several faces

`ThreadTap.more` puts the same thread on more faces of the same size; the list
of holes counts them ([hole-extras.md](hole-extras.md) §5 and §6).

## 6. Not built

- There is no thread analysis (Tap-Thread Analysis).
- The standards are ordered No Standard, Metric Thin Pitch, Metric Thick
  Pitch. The list here follows `ThreadStandard::ALL` (Custom, Coarse, Fine,
  then inch and pipe), which the Hole shares.
- Sizes that do not fit are left out of the list rather than greyed.
- The cosmetic lines cannot be picked in the view; pick the thread in the tree.
