# Options of the sketched and transforming features

What the solid commands of Part Design offer beside their basic values, how the
options are built, every command at a glance (§7), and what is not built (§8). The
dress-ups (fillet, chamfer, draft, shell, thickness), the sketcher and sheet
metal have notes of their own.

Rules for every option here:

- The basic rows come first; no option costs a click in the simple case. A refinement few features need sits behind the
  **More** heading ([options.md](options.md), "More"), which opens by itself on
  a feature that uses one.
- Every stored field of an option has a default that means the option is off.
- An empty box is no error; values that cannot be built are said in the note
  row before OK.

## 1. Thick profiles and drafted sides of Pad and Pocket

`Extrusion.thin: Option<ThinProfile>` is the data Shaft and Rib have.
`extrude/thick.rs` offsets the profile's curves to both sides
(`Thickness1`, `Thickness2`, or half of the first to each with Neutral
Fiber), closes them to a wall and extrudes that. An open profile is fine
there, so the analysis of a closed profile and Reverse Side are off. **Merge
ends** lengthens the open ends along their tangents until they meet material;
the lengthened wall is then cut back to the room between. It takes Dimension
limits only (`err_thin_merge_dimension`): with a limit that depends on the
body, wall end and pad end would each need the other first.

`Extrusion.draft` (radians) drafts the finished tool's side faces about the
sketch plane (`extrude/taper.rs`, `kangal_kernel::draft`): positive narrows away
from the sketch, on both sides of it when both limits have a length. The
outline keeps its size in the sketch plane. A picked direction is refused
(`err_draft_direction`). Drafted Filleted Pad stays as the command that also
rounds.

## 2. What a profile can be

`Extrusion.profile` and `Revolution.profile` (`ProfileSource`):

- absent: the whole sketch;
- `Elements`: some outlines of the sketch, each given by one of its elements
  (the **Outlines** box under More). An element that is gone is an error with
  the reason, not a silent smaller pad;
- `Geometry`: a planar face of the body, or a planar curve or face of a
  surface workbench. `sketch` then holds the feature that made it, so the
  update order and "parents" need no special case.

`profile_source::find` turns each into sketch elements in a plane, so the
tools have one path (`Found`). Side faces are named after the element
numbers, which for a face follow its boundary; a boundary with more edges
than before may renumber them.

The dialog's boxes are `profile_box.rs`. A sketch in the box is not replaced
by a face clicked by the way: empty the box first.

Shaft and Groove: a face or curve has no axis of its own, the Axis box waits.

## 3. Holes and threads

- **Screw size** and **Fit** set the diameters (`screw_holes.rs`: the ISO
  clearance diameters in three fits, counterbores for socket heads,
  90 degree countersinks for flat heads). The size's name is kept
  (`Hole.screw`) and counts only while the values are its own, so a typed
  value simply is no screw's. A hole without a name is read
  by its values; where two sizes have the same hole, as 21 mm for M18 loose
  and M20 close, the size of the first choice is taken. A
  plain hole of a loose diameter is no screw's until one is chosen in the
  dialog: the usual 10 mm is also the loose fit of M8. A
  size no such head is made for sets the hole and says so.
- **A hole at every sketch point** (`Hole.all_points`): one tool per
  standard point of the positioning sketch. The first point keeps the
  hole's own face names, the others are copies numbered by their element, so
  a chamfer on one survives. Flat supports only
  (`err_hole_points_curved`). It is not remembered for the next hole.
  A finished sketch picked before or in the dialog of a new hole
  (`HoleCommand::take_sketch`) becomes its positioning sketch as it is, with
  this option on; a sketch of circles and nothing else counts by their
  centres (`hole::place_of`). A face or point picked after it gives the hole a
  sketch of its own again.
- **Countersink depth** types the cone by its depth.
- **Thread standards**: inch coarse and fine, parallel pipe
  (`kangal-standard/src/thread/inch.rs`; nominal sizes and pitches from the public standards),
  with the 55 degree form for pipe. **Left-hand thread** for holes and
  Thread/Tap.

## 4. Patterns

- **Unequal spacing** (`SpacingMode::Unequal`, `AngularMode::Unequal`,
  `steps`): each spacing can have its own value; a missing one is the usual
  Spacing. The dialog shows one at a time (Spacing after instance n). The
  parameters are `FirstDirection\Step.n`, `SecondDirection\Step.n` and
  `Step.n`; formulas on them are set in the Formula dialog, not in the row,
  because one row stands for all of them.
- **Staggered rows** (`RectPattern.stagger`): every other row of the second
  direction moved along the first, by half the spacing or by a distance.
- **Rows along the axis** (`CircPattern.axial`): the circular pattern again in
  rows, every other one turned by half a spacing, each a step farther from the
  axis on a cone. This staggers holes round a pipe, which the stagger of a
  rectangular pattern, a distance along a straight direction, cannot. **Open area**: of one Hole its section
  times the instances; typed, it gives the holes in a row. It is no parameter:
  the count it gives is.
- **Rotation angle** (`RectPattern.rotation`): both directions turned in
  their plane, right-handed from the first to the second; needs both
  references.
- **Keep specifications** drills a Hole again at each place, with its own
  up-to limit.

## 5. Multi-sections Solid with guides and a spine

In `multi_sections/guided.rs`: with
a guide, a spine or an end not relimited, the skin is the one of the
Multi-sections Surface, closed to a solid by its end planes. Without them the
solid is skinned without that machinery, and its faces and names are its own. A skin
that does not close is refused (`err_ms_not_closing`).

## 6. Booleans

**More bodies** (when a boolean is made): further bodies on the same target, each a
feature of its own, one undo step. **Operation** (when edited): Add, Remove,
Intersect or Assemble of the same two bodies without making the feature
again. The feature keeps its name.

## 7. Every command

"After" is what happens on editing: unless said otherwise the same dialog opens with
every value, a change is one undo step and later features follow.

### Sketched features

| Command | Takes | Options | Remembers | Ours, better: keep |
| --- | --- | --- | --- | --- |
| Pad, Pocket | sketch, planar face, planar curve or surface; outlines of a sketch; selected before or after | five limit types on both sides with offsets, mirrored, direction, reverse side; thick profile, draft, outlines | nothing | pick boxes in any order; limits by click; Hint row on loops; live preview; formulas in the rows |
| Drafted Filleted Pad / Pocket | sketch | draft, neutral, three radii, second limit | nothing | one preview for the three steps |
| Multi-Pad, Multi-Pocket | sketch | two lengths per region | nothing | regions found by themselves |
| Shaft, Groove | as Pad | two angles or up-to limits ([revolve.md](revolve.md) §8), reverse, any line or face as axis, thick profile, merge ends; face, curve and outlines | nothing | axis from faces, frames and edges |
| Hole | face, plane, curved face, edge, lines, point | five types, five limits, bottom, anchor, direction, thread; bottom of its own at a limit, taper by a second diameter, tolerance, screw size and fit, every sketch point, sink depth, thread standards, hand | all values but places | placement by edges and points at the click; positioning sketch comes back to the dialog; size found from the diameter |
| Thread/Tap | cylindrical face, limit face | dimension, support depth, up to plane; hand; thread standards | nothing | type found from the face |
| Rib, Slot | sketch; edge, sketch or curve as path | three controls, thick, merge ends, move to path | nothing | tangent edges join the path |
| Stiffener | sketch | from side, from top, two thicknesses, reverse | nothing | open ends are prolonged; several ribs in one sketch |
| Multi-sections Solid, Removed | sketches, planar faces | order, closing point, reverse, four couplings, tangent faces; guides, spine, relimitation | nothing | sections clicked in order with preview |
| Remove Face | faces | faces to keep | nothing | works on imported solids |
| Replace Face | surface, plane, face; faces | side | nothing | none |
| Remove Lump | faces | remove or keep | nothing | either box alone is enough |
| Solid Combine | two sketches | direction per profile | nothing | none |

### Bodies

| Command | Takes | Options | Remembers | Ours, better: keep |
| --- | --- | --- | --- | --- |
| Body | nothing | none | - | complete for its simple case |
| Define In Work Object | body, feature, set | none | the state is saved | features after it shown grey |
| Add, Remove, Intersect, Assemble | bodies, or any feature or face of one | more bodies, another operation | target is the body in work | default target; preview; the result goes in work |

Union Trim is described in [union-trim.md](union-trim.md).

### Patterns

| Command | Takes | Options | Remembers | Ours, better: keep |
| --- | --- | --- | --- | --- |
| Mirror | features or the current solid; plane, face | plane or face | nothing | several features, patterns of patterns |
| Rectangular Pattern | features, current solid | three spacings, rows on both sides, keep specifications, removed instances; unequal, staggered, rotation, holes kept, along a curve | nothing | overlap note; instances removed by a click |
| Circular Pattern | the same | four modes, crown, radial alignment, rows; unequal angles | nothing | the same |
| User Pattern | sketch, points, block graph | anchor, keep specifications | nothing | positions from a block graph; sketch edited from the dialog |

### Transformations

| Command | Takes | Options | Remembers | Ours, better: keep |
| --- | --- | --- | --- | --- |
| Translation | body in work; plane, face, edge, line, points | three definitions, any axis system through Direction | nothing | direction from the selection |
| Rotation | the same; axis, elements, points | three definitions | nothing | the same |
| Symmetry | point, line, plane, face | type found from the reference | nothing | type shown before OK |
| Scaling | point, plane, face, frame | ratio | nothing | none |
| Axis To Axis | two axis systems, part origin | none | nothing | part origin as a system |
| Affinity | origin, plane, direction | three ratios | nothing | empty boxes mean the part's frame |

### Reference elements

| Command | Takes | Options | Remembers | Ours, better: keep |
| --- | --- | --- | --- | --- |
| Geometrical Set | features to move | name, father, features | set in work | made with features in one step |
| Point | coordinates, curve, plane, centre, surface, tangent, between | reference point, ratio or distance, reverse | nothing | type from the selection |
| Line | points, direction, curve, surface, bisecting | lengths, infinite, mirrored | nothing | type from the selection |
| Plane | all usual definitions, mean, equation | offset, angle, reverse | nothing | type from the selection; tangent plane at a point |
| Planes Between | two planes | count | nothing | in the reference group |
| Axis System | point, lines, planes | reverse for each axis | nothing | all boxes optional |

### Settings

Tools > Options ([options.md](options.md)) holds the length a pad and the depth a pocket
start with, keep specifications for new patterns, and whether the More rows start open.

## 8. Not built

- Pad and Pocket: up-to limits together with merged ends.
- Multi-Pad and Multi-Pocket: thickness, up-to limits and draft per region.
- Thread: the turns as faces of the solid ([hole-extras.md](hole-extras.md) §8).
- Rib and Slot: twist along the path.
- Multi-sections: couplings by picked points.
- Mean Dimensions of toleranced values.
- Settings for the limit type to start with, thick profiles, thread standard and screw
  fit (a hole starts with the last one's values), and pattern counts and spacing.
