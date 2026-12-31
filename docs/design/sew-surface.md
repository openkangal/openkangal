# Sew Surface

Boundaries on faces of the body, flat or curved, and sheets cutting through.

Code: `crates/kangal-kernel/src/sew_surface/` (geometry; `skin.rs`: by the border),
`crates/kangal-model/src/sew_surface.rs` (feature: data, build, failure keys),
`crates/kangal-cmd-surface/src/commands/sew_surface.rs` (the dialog),
`crates/kangal-cmd-surface/src/modules/gsd_wire_ops.rs` (ribbon, text),
`crates/kangal-cmd-surface/src/help/gsd_wire_ops.rs` (tool help).

## Behaviour

Sew Surface makes a surface part of the body's boundary. The surface's
free boundary lies on the body's faces, or runs outside the body all
round:

- boundary on the faces, surface outside the body: the material between
  the surface and the body is added (a dome on a lid, a raised pad);
- boundary on the faces, surface inside the body: that material is removed
  (a dent, a scoop);
- the surface cuts the body through: the body is cut by it and one side
  kept, as Split does; *Keep the other side* chooses the side.

A boundary floating inside the body, or partly on its faces and partly off
them, is refused with the reason in the dialog's note row. A closed surface
is refused (Close Surface makes a solid of it). A surface lying on the
body's faces changes nothing and is refused.

The dialog: *Object to sew* (a selection box, filled by a click on the
surface or one of its faces: the whole surface is taken), *Keep the other
side*, and the note row. The feature lies at the end of the body like any
Part Design feature and copies the surface's faces (copy 1), so the new
faces carry names from the surface.

## Kernel

`sew_surface(solid, sheet, keep) -> Sewn { solid, history, added }` uses
only the public boolean, split, close and extrapolate operations:

1. Sample every free edge of the sheet (16 points each) and classify each
   sample: *on* a face (the face chart projects it within `ON_FACE`,
   1e-3 mm), *out* of the solid or *in* it (`point_in_solid`). All out: the
   sheet cuts through, `split` with `keep`. Any in: `Inside`. Mixed:
   `Partial`.
2. Add or remove: points of the sheet's interior grid off the solid's faces
   decide (all outside: add; all inside: remove; none off: `OnFaces`).
3. A boundary on one planar face: the sheet is closed by a cap in that
   face's plane (`surface_solid::close`) and the tool united or subtracted;
   the boolean meets the cap coplanar with the face.
4. Otherwise the sheet is grown past its boundary (`extrapolate_sheet`,
   tangent, a length of 2 % of the sheet's size clamped to 0.05..2 mm,
   2.5 times longer on each of three tries) so that it crosses the solid's
   faces exactly along the boundary, the grown sheet is closed, and the cap
   and the extension faces are checked to lie on the solid's side before
   the boolean. A last fallback splits the solid with the grown sheet.
5. The result passes `check_solid`; its volume must grow for an add and
   shrink for a remove. The history maps every face to the solid (operand
   A) or the sheet (operand B); caps and extensions never survive.

## By the border

`sew_surface/skin.rs` sews what the tools above do not, and every sheet that lies
partly outside and partly inside. No boolean of two solids: only the border of
the sheet is worked on.

1. The skin of the solid is cut along the border. A flat sheet cuts with its
   plane; any other by a narrow ribbon that stands on the skin along every run
   of the border (`gsd_ops::curve_cutter`).
2. The parts are sorted to the two sides of the border: across it the side
   changes, across any other cut (a plane that also cuts elsewhere) it stays.
   Where that does not come out even (a border round the ring of a torus) it is
   refused: `NotParted`.
3. The sheet with the parts of one side bounds a solid, and with those of the
   other side another one. A side made only of pieces of the faces the border
   runs over is the patch the sheet replaces, so the other side is kept: a boss,
   a dent. Where both or neither are patches (a plane across a shaft) the larger
   solid is taken for a sheet outside, else the one *Keep the other side* says,
   by the sheet's normal.
4. The parts and the sheet are joined, closed and checked, also for a sheet that
   runs through the solid elsewhere. The volume must change, and grow for a sheet
   outside.

Known answers: a boss of radius 10 with a flat top 40 from the axis of a shaft of
radius 30 adds 3274.3768 mm3, its border is 63.2917 long. A sheet over and under
the lid of a box changes the volume by the sum of its signed height.

## Limits

- A border that crosses a sharp edge of the body is sewn only for a flat sheet:
  no ribbon stands on the edge.
- The border must lie on the faces within 1e-3 mm; a sheet drawn a little off the
  face (a sketch on an offset plane) is refused as partial. It is not run on or
  trimmed by itself.
- A body with a hollow inside or in several lumps is sewn by the tools above
  only.
