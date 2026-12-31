# Design note: Sheetmetal core

- **Code:** kernel `kangal-kernel/src/sheet/`, model `kangal-model/src/sheet_metal.rs`.
- **Behaviour source:** the usual sheet metal practice.
  It holds the measured parameter defaults and the DIN K-factor formula.
- **Further tools:** corners, several edges and height types in
  [sheetmetal-corners.md](sheetmetal-corners.md); cutouts, flanges, hems and bends
  from flat in [sheetmetal-flanges.md](sheetmetal-flanges.md).

## 1. What it does

A part can carry **Sheet Metal Parameters** and be built from sheet features:
- a **Wall** from a closed sketch profile;
- a **Wall On Edge** with an automatic cylindrical **bend** to the wall it starts
  from;
- a **Fold/Unfold** toggle of the part view, which shows the flat pattern.

The flat pattern is exact. Its developed length follows the K factor, and points
map both ways between the folded and the flat state, which tools working across
both (cutouts made in the flat view, holes across bends) need.

## 2. Contracts that must not change later

- **SheetMetalParameters** (one per part; a part-level item above the bodies):
  - `thickness` (T): must be > 0, default 2 mm;
  - `bend_radius` (R, inner): must be > 0, default 4 mm;
  - `min_bend_radius`: default 0;
  - `k_factor`: `KFactor::Din` (the default) or `KFactor::Value(0..=0.6)`, measured
    from the inner side;
  - `relief_l1` (1 mm) and `relief_l2` (2 mm);
  - the bend relief of limited bends: none, square or half round
    ([general-options.md](general-options.md), "Sheet metal");
  - the corner relief ([sheetmetal-corners.md](sheetmetal-corners.md));
  - All of these are parameters, so formulas can drive them.
- **K factor, DIN:** `K = log10(clamp(20·R/T, 1, 100)) / 4`, evaluated when used,
  so changing T or R re-drives K. A typed K is used only when `Value`.
- **Who decides K** (`sheet_metal::bend_k`), for each bend with its own radius and
  angle: the K typed at the bend; the measured bends of the shop
  (`SheetMetalParameters::bends`); the part's own formula of `R`, `T` and `a`
  (`k_formula`); the part's typed K; the DIN rule. The dialogs of the bends, the
  DXF dialog and the sheet metal check say which it was (`bend_factors`).
  - The part holds a copy of the rows of one material with the shop's name, so it
    opens the same everywhere. When the shop says something else, Sheet Metal
    Parameters shows the flat sizes with both; the button takes the new rows, and
    OK makes it one undo step.
  - A bend beyond the rows is refused, or follows the part when that is chosen.
  - A bend pressed shut (R/T up to 0.05) with nobody but the DIN rule to decide
    has no length: the feature is made and carries `warn_sm_bend_length`.
- **Good side** (`SmWall::good`): the flat pattern lies on the plane of the first
  wall with its `EndCap` up; the DXF is drawn from the side that puts the good one
  up or down.
- **Bend allowance:** `BA = θ·(R + K·T)`, where θ is the angle the sheet turns.
  - For a 90° L bracket with outside legs A and B, the flat length is
    `A + B − 2(R + T) + (π/2)(R + K·T)`.
  - Example: A = B = 50, T = 2, R = 4 gives 95.541 mm.
  - The flat lengths are inferred from the measured K and the standard
    neutral-fibre rule. They are not confirmed by a measurement, so the tests carry the formula, not a measured number.
- **Bend record:** every bend stores its axis, R, T, K, θ, inner side and the two
  walls it joins. The flat pattern is computed from these records and never from
  the solid's faces.

## 3. Kernel: `kangal-kernel/src/sheet/`

1. **Plate:** extrude a planar closed profile by T, on the chosen material side or
   symmetric. Reuse the prism code.
2. **Wall on edge with bend:** from a straight edge of an existing wall:
   - the new wall's height, angle and side;
   - a bend whose inner radius is R. Its axis is parallel to the edge, and its
     section (T by the edge length) is swept through θ (reuse the revolve code);
   - the walls are trimmed or extended to the tangent lines and united
     (`boolean::unite_unmerged`: faces of different walls and bends in one
     plane stay separate faces with the bend limits between them so each can carry its own record's name).

   The result passes `check_solid`, and the kernel returns the bend record.
3. **Flat pattern:** a tree with the walls as nodes and the bends as links, rooted
   at the first wall.
   - A bend unrolls to a strip of width `θ·(R + K·T)`.
   - Rigid transforms are composed along the tree. This gives a map from 3D points
     on the sheet to 2D flat points, its inverse, and the flat solid (the plate of
     the flat outline, T thick).
   - Exact: for a 90° L, the flat length equals the formula to 1e-9.

## 4. Core

- **Feature kinds:** `SheetMetalParameters`, `SmWall` (profile, material side,
  sketch position extreme or middle) and `SmWallOnEdge` (edge, height, angle,
  clearance, reverse, material side, a bend with an optional R and K override).
- **Unfold:** a view state of the part, not a feature. The tree shows the folded
  features; the viewport shows the flat solid while unfolded.
- **Commands:** they have dialogs with selection boxes, an empty selection never
  being an error.

## 5. Acceptance

- **Kernel:**
  - an L bracket (A = B = 50, T = 2, R = 4, DIN K) unfolds to 95.541 mm;
  - a U channel (three walls, two bends) unfolds to the sum of its legs and
    bends;
  - mapping a point to flat and back returns the same point;
  - every solid passes `check_solid`.
- **Core:** a bracket made the way a user would.
  1. Parameters T = 1.5, R = 2.
  2. A 80 × 40 base wall from a sketch.
  3. A 30 mm Wall On Edge at 90°.
  4. A second 20 mm Wall On Edge at 90° on the opposite edge.
  5. Unfold, then measure the flat outline.
  6. Change T to 2 and rebuild: the flat length follows the DIN K.
- **wasm:** everything builds for wasm32.

## 6. The model

- **Data:** `SheetMetalParameters` (a top-level item inserted before the
  first body, `Sheet Metal Parameter.1`; `Document::add_sheet_parameters` refuses a
  second with `err_sm_parameters_exist`), `SmWall` (`sketch`, `invert`, `position`
  Extreme or Middle) and `SmWallOnEdge` (`edges`, `height`, `angle`, `clearance`,
  `reverse`, `invert`, optional `radius` and `k_factor`). The face role `Bend`.
- **Parameters:** `Thickness`, `BendRadius`, `MinimumBendRadius`,
  `ReliefRadialLength`, `ReliefAxialLength`, and `KFactor` only while the K factor
  is typed (a DIN K is evaluated from T and R at each update, so a formula on T or
  R re-drives it). A Wall On Edge has `Height`, `Angle`, `Clearance`, and
  `BendRadius` while it has a radius of its own.
- **Angle:** `SmWallOnEdge::angle` is the angle *between* the two walls (90°
  makes an L, 180° would be flat). The kernel takes the angle the sheet turns:
  `θ = π − angle` (`SmWallOnEdge::turn`). Angles outside (0, 180°) are refused.
- **Replay:** the update builds every sheet feature by replaying its body's sheet
  from the body's Wall (`sheet_metal::sheet_at`): Wall → `sheet::plate`, each Wall
  On Edge → its edge found again by name, matched to a wall edge by
  `SheetPart::edge_at`, then `sheet::wall_on_edge`. The kernel's records never have
  to be stored. The update key of a sheet feature includes the parameters' item,
  so a parameter change rebuilds every sheet feature.
- **Rules:** a body has one Wall, its first solid feature; a Wall On Edge must
  follow sheet features only (`err_sm_after_other`); a profile must make one
  area. Several edges, clearance, height types and the corner relief:
  [sheetmetal-corners.md](sheetmetal-corners.md).
- **Face names:** read from the kernel records, by geometry, in creation order:
  a Wall as a pad (`StartCap` and `EndCap` by the smallest outer element, `Side` by
  sketch element); the wall of a Wall On Edge `StartCap.1`, `EndCap.1`,
  `Side.1`..`Side.3`; its bend `Bend.1` (inner), `Bend.2` (outer), `Bend.3` and
  `Bend.4` (ends); on its n-th edge (from 0) the same numbers plus 10n. A side is
  named by its loop edge's `src`, so corners cut later never rename it. A planar face is named by the record that holds a point inside
  it (`SheetPart::planar_face_record`), so coplanar faces (the sides of walls in
  line, bend ends in one plane) each get their own wall's or bend's name; a
  cylindrical face by the coaxial bend whose length holds the face's middle. The
  flat solid is one slab per wall and per bend strip united without merging, so
  its top and bottom faces each lie on one record: a wall's caps, a bend's
  `Bend.1`/`Bend.2` (by which lies at the inner radius when folded); the strip
  limits (the bend lines) are its edges. Each rim face is named after the folded
  face it maps to.
- **Fold/Unfold:** a session view state (`Session::unfolded`, command
  `sm_fold_unfold`), not stored, no undo step. While unfolded, the shape of every
  body with a sheet is replaced after the update by its flat solid
  (`sheet_metal::unfold_shapes`, which lists those bodies in `Build::unfolded`).
  Of the features after a body's last sheet feature the flat view shows round holes square through a wall (below).
  The ribbon button shows the state (`Session::checked`); another document (New,
  Open) opens folded. An edge picked in the flat view for Wall On Edge is taken
  as the folded edge it unfolds from (`sheet_metal::folded_edge`: its ends and
  middle mapped back through the flat pattern); one with no folded edge is
  refused with `err_sm_pick_folded` (fold the part to pick it).
- **Parameters in the tree:** the Sheet Metal Parameters item is a row under the
  part, above the bodies (`Document::tree`). The command opens the part's item
  whether it is active or deactivated (`Document::sheet_parameters_feature`):
  OK edits it (a deactivated item stays deactivated) and never tries to add a
  second one.
- **Commands:** module `sheet_metal`, ribbon tab SHEET METAL in Part Design. Wall
  and Wall On Edge preview by replaying the sheet in a copy of the document with
  the feature written in (`sheet_metal::preview`).
- **Tests:** `kangal-commands/tests/sheet_metal/session_sheet_metal_tests.rs`: the
  bracket of §5 checked against the strip formula, T → 2 re-driving the DIN K, a
  typed K, undo/redo, save/open, a changed base wall, the refusals.

## Not built

Sheet features after other solid features, a stand-alone Bend between two walls,
user flanges, extrusion and rolled walls, conical bends, stamps, joggles, sheet
standards files and recognising a sheet in a solid.

## Holes of other tools

`body_sheet` reads from the finished solid what later features did square through a wall (`sheet_metal/drilled.rs`). Round holes:
hollow cylinders and cones about one axis square to a wall, that reach through its thickness without a gap. The narrowest cylinder,
whole all the way round, becomes a `Cut` of that wall, named after its own face. Other openings of straight sides and arcs, and
rounded or bevelled corners: [Read back](sheetmetal-steps.md#read-back). So the flat pattern, its DXF, the check and the price
know them. Heads (countersinks, counterbores) and everything else stay out, and `not_in_flat` names their features.

## Openings in the flat pattern

`FlatPattern::region` is the outline with every opening. A cut that touches nothing is a hole as it is; one that runs into the edge,
a hole or another cut is worked out by the booleans on a plate of thickness 1, and the outline is read back from its top face
with lines, arcs and splines kept (`plane_region.rs`). Cuts that part the pattern are refused.
