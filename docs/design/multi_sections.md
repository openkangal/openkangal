# Design note: Multi-sections Solid and Removed Multi-sections Solid

- **Code:** `crates/kangal-kernel/src/loft/` (`mod.rs` the solid builder, `tests.rs`),
  `crates/kangal-geom/src/bspline/skin.rs` (the skin through the sections),
  `crates/kangal-model/src/multi_sections.rs` (sections, tangent faces, names, messages;
  used by both tools), `crates/kangal-cmd-part/src/commands/multi_sections.rs` (the
  dialog, `MultiSectionsCommand::new(removed)`). The commands stand in Sketch-Based
  Features, after Slot.
- **Behaviour:** Multi-sections Solid and Removed Multi-sections
  Solid. Two or more closed planar sections, in order, are joined by a
  skin; the skin and the planar caps of the first and the last section
  bound a solid, added to the body or removed from it. Everything but the
  boolean is shared: `RemovedMultiSections` is the `MultiSections` struct.
- **Rule:** a multi-sections solid returns a solid that passes
  `check_solid`, or a one-line reason naming the section. Never a broken
  solid.

## 1. Sections

A section is a sketch (its one closed profile: one region, no holes; lines,
arcs, circles, splines), a closed planar curve feature (curves joined, a
curve from a table, a boundary; cut where it turns sharply, so that every
corner is one of the section, `loft::cut_at_corners`) or a planar face of
the body before the feature (its outer boundary, the edges converted exactly
to B-spline curves).
Each section is a closed chain of curves in a plane. Refused: fewer than
two sections, an open chain (`NotClosed`), a chain off its plane or with
no area (`NotPlanar`), two sections at the same place (`SamePlace`), a
sketch with several profiles or holes, and other objects. A click on another
object while the Sections box is active is answered with what a section can be.

## 2. Lining the sections up

`kangal_kernel::loft::loft(sections, spec)`.

- **Travel.** At each section, the direction from the section before to
  the section after (at the ends: to the neighbour).
- **Order.** The sections before and after a section lie on different sides of
  its plane. Otherwise the skin would run back through itself, which its cross
  sections alone do not show: refused (`OutOfOrder`, naming the section).
- **Orientation.** Each section is turned to run counter-clockwise about
  the travel. `reversed` is the arrow: all the sections reversed is
  the same solid; only some of them is refused (`Orientation`, naming the
  first one that differs).
- **Closing points.** The anchor is the first section with an explicit
  closing point or with corners (points where the tangent breaks). Its
  closing point is the explicit vertex, else its first corner, else the
  start of its first curve. The other sections are filled from the anchor
  towards both ends: an explicit vertex is kept; otherwise the corner best
  lined up with the direction to the neighbour's closing point or, on a
  smooth section, the point where the ray from its centre in that direction
  leaves it (not its farthest point that way, which on a rounded rectangle is
  another one: equal sections then made a waisted solid). An explicit
  closing point is the start of curve `closing` of the section as given
  (`ClosingPoint` when there is no such curve).

## 3. The skin and the solid

- **Skin.** `bspline::skin` interpolates the sections with the chosen
  coupling: Ratio (by curve length), Tangency (the corners are coupled;
  every section needs as many) or Vertex (every vertex; as many curves).
  Tangency then curvature pairs corners and jumps of curvature
  (surface-options.md §23). The surface is closed in
  `u` (round the sections) and runs through the sections in `v`; two
  sections give a ruled skin. A tangent surface gives the skin's end
  direction at the first or last section (`Tangent` when it lies in the
  section's plane).
- **Twist check.** 24 rows per span between sections are sampled: each
  must keep an area above 1/100 of the smallest section's, keep its
  direction along the travel and not cross itself; every dip in area is
  searched for a collapse to a point (a half turn between the closing
  points). A grid over the surface checks that it does not degenerate.
  Refused as `Twisted`. The crossing test is decided with a tolerance
  scaled to the row (a triangle of height `LINEAR` counts as flat): the
  samples of a straight side lie on one line, and without the tolerance
  rounding makes such sides cross each other, so that sections turned against
  each other (a twisted tower, 8 to 18 degrees a floor) would be refused
  although their skin is sound.
- **Faces.** The skin is cut at `u = 0` and at the rows through the
  corners of the sections (rows closer than 1e-3 merge); each piece is a
  side face. The caps are planar faces bounded by the first and last rows.
  `check_solid` must pass (`InvalidResult` otherwise).

## 4. Dialog

Multi-sections Solid Definition / Removed Multi-sections Solid Definition
(one `MultiSectionsCommand`, keys `f_ms_*`, both titles). Rows, under the
headings Sections, Coupling, Guides and spine, Relimitation, Smooth
parameters:

- **Sections** list (`list_rows f_ms_sections`: `Section: Sketch.2`,
  `Section (reversed): ...`), buttons Add, Add after, Add before, Replace,
  Remove. A pick of a sketch, a curve or a planar face (`SelFilter::Section`) goes
  at the end, or after, before or in place of the selected section when
  that button was pressed first; picking a listed section again takes it
  out. The new section is selected.
- **Selected section:** Reverse, Closing point (0 = automatic, else the
  vertex number), Closing point used (read-only: `Vertex 2 / 4`, or a
  point inside a curve on a smooth section), Tangent surface (a box, first
  and last section only).
- **Coupling** (Ratio, Tangency, Tangency then curvature, Vertices).
- **Guides** (several) and **Spine** boxes (`SelFilter::CenterCurve`).
- **Relimited on start / end section** (on by default), **Angular
  correction** and **Deviation** with their values (parameters
  `AngularCorrection` and `Deviation`).
- Note.

The app shows the Sections heading once: a list right under a heading of
the same name carries the heading beside it (`field_grid`), and the list
is as tall as its rows, one empty row before any section, up to about ten
before it scrolls.

The dialog opens at once with the list empty. OK with fewer than two
sections says what is missing and keeps the dialog. The section sketches
stay shown.

Both kinds are named `Multi-sections Solid.n` with one counter. The two kinds stay distinct in files.

## 5. Names

The side faces are `Side` with element 1, 2, ... (the segment from the
closing point; a segment runs between two rows through the corners), the
caps `StartCap` and `EndCap` with element 1, as every feature's caps are
(`Multi-sections Solid.1\StartCap.1`).
Faces a boolean splits are numbered as pieces.

## 6. Patterns, mirror and parameters

A pattern or Mirror copies a multi-sections solid like a pad (unite) and a
removed one like a pocket (subtract). `AngularCorrection` and `Deviation`
take formulas.

## 7. Messages

`err_ms_*` keys serve both tools, with the section named where it applies
(`section 2: Sketch.3`): no sections, fewer than two, not closed, not
planar, one profile, section kind, same place, orientation, closing point,
coupling (both sections with their vertex counts), tangent and tangent
kind, twisted, a guide or spine that cannot be used, a skin that does not
close, a generic failure;
`err_ms_no_body` and `err_ms_empty` for the removed one.

## 8. Limits

- **Guides, spine and relimitation** are built by the skin of the
  Multi-sections Surface (part-options.md §5).
- **Explicit couplings** (a list of point chains) are
  not offered; the coupling mode applies to all the sections.
- **Smooth parameters** act on the guides and the spine only; the skin runs
  through the sections exactly. Deviation smooths corners and jumps of
  curvature within its value; Angular correction leaves corners that turn more
  than its value, and works within 0.01 mm when it is on alone.
- **Closing point** is chosen by vertex number, not by a pick of a point
  in the view, and a smooth section's closing point (a point inside a
  curve) can only be automatic.
- **Speed:** booleans, tessellation and the measure of trimmed B-spline
  faces (a round section cutting through a block) take seconds; sections
  with straight sides are fast. The session tests with round sections in a
  boolean are behind `slow-tests`.

## 9. What is stored

The feature kinds `MultiSections` and `RemovedMultiSections` both hold the
`MultiSections` object: `sections` of `MultiSection` (`profile`, `closing`,
`reversed`, `tangent`), `coupling` (`SectionCoupling`), `guides`, `spine`,
`relimit_start`, `relimit_end`, `smooth_angular`, `angular_correction`,
`smooth_deviation`, `deviation`.
