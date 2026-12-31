# Design note: Thickness (Part Design dress-up)

- **Code:** `crates/kangal-kernel/src/thickness/` (`mod.rs` the operation,
  `tests.rs`), `crates/kangal-model/src/thickness.rs` (names, messages),
  `crates/kangal-cmd-part/src/commands/thickness.rs` (dialog).
- **Behaviour:** Thickness. Chosen faces move along their
  outward normal by the default thickness, or by their own (other
  thickness faces). A positive thickness adds material, a negative one
  removes it. The neighbouring faces are extended or trimmed to meet the
  moved faces.
- **Rule:** a thickness returns a solid that passes `check_solid`, or a
  `ThicknessError` naming the input faces involved. Never a broken solid.

## 1. Method

```
thickness = offset_solid_stepped(solid, chosen face f: t_f, every other face: 0)
```

It is the topology-keeping solid offset of the Shell
(`docs/design/shell.md` §1.2): every surface is offset exactly by its
face's distance (0 leaves it as it is; free-form faces get a fitted offset
within 0.1·LINEAR, [surface-fitting.md](surface-fitting.md) §5), vertices
are solved where the
offset faces meet, edges are mapped or intersected again. A neighbour of
a moved face keeps its surface and gets new boundary edges, which is "extended or trimmed".

A chosen face tangent to a face with another thickness (a pad side next to
its corner round, a top with a rounded rim) ends in a *step wall* there, as
in the Shell (shell.md §1.3). Apart from the steps the result has the faces,
edges and vertices of the input. A
thickness that would change the topology (a face shrinking to nothing,
faces crossing) is refused with `DoesNotFit`.

A face given twice takes its last thickness. In the feature, a face that
is both a default face and an other-thickness face takes its own
thickness (the others win).

## 2. Naming (kangal-core)

The feature names faces of the body before the thickness:

- `faces: Vec<FaceName>`, the default thickness faces;
- `others: Vec<OtherThickness { face, thickness }>` (the same type as the
  Shell's).

A step wall is a new face, a side of the thickness (`thickness::step_name`:
role `Side`, the element of the thicker of its two faces, pieces numbered).
Every other face is an input face, so it keeps its input name (merged
names stay merged). A sketch or a later feature on a thickened face
follows it. The faces are the dress-up faces of the feature
(`dress_up_faces`): when every one of them is lost upstream, the feature
fails with the lost-face message; when some are lost, the kept dress-up
rules of Delete apply (`docs/design/shell.md` §2.1).

## 3. Dialog

Thickness Definition, opened with its boxes empty (an empty dialog is never
an error; OK waits for faces):

| Row | Key | Meaning |
|-----|-----|---------|
| Default thickness | `f_thickness_value` | Length, default 1 mm, not 0; negative removes material. |
| Default thickness faces | `f_thickness_faces` | Multi-selection box. Faces selected before the command fill it. |
| Other thickness faces | `f_thickness_others` | Multi-selection box. |
| Other thickness | `f_thickness_other_value` | The thickness of the last other face picked. |
| Note | `f_thickness_state` | The refusal of the current input in words. |

Preview, OK and Cancel as for every feature. When redefining, a click on a
face of the result picks the input face it came from (same name).

## 4. Parameters and storage

- **Parameters:** `Thickness` (row `f_thickness_value`) and
  `OtherThickness.<n>`, 1-based in selection order. All are usable in
  formulas; a formula on the Other thickness row becomes a relation on the
  last other face's parameter.
- **Stored:** the feature kind `Thickness` (`docs/format/kpart.md`).

## 5. Dress-up behaviour

As for the Shell (`docs/design/shell.md` §2.1): a Thickness is not
accepted as a pattern or mirror object (`err_pattern_object_whole_body`;
the current solid can still be copied), and Delete keeps it like an Edge
Fillet, dropping only the face names that are lost.

## 6. Refusals

| Case | Kernel | Message key |
|------|--------|-------------|
| No face chosen | `NoFaces` / dialog check | `err_thickness_no_faces` (OK waits) |
| A thickness of 0 | `BadValue` / dialog check | `err_thickness_value` |
| No solid before the feature | | `err_thickness_no_body` |
| A free-form offset that could not be fitted | `UnsupportedSurface` | `err_thickness_surface` + reason |
| A round thinner than a negative thickness, a hole closed by a positive one | `Curvature` | `err_thickness_curvature` + "radius r" |
| Three or more tangent faces with different thicknesses around one vertex | `TangentFaces` | `err_thickness_tangent` |
| Faces that do not meet in a way the offset can build | `Unsupported` | `err_thickness_unsupported` + reason |
| Faces that would vanish or cross | `DoesNotFit` | `err_thickness_fit` |
| An input edge shorter than 1e-3 mm left by an earlier feature (shell.md §4) | `ShortEdge` | `err_thickness_short_edge` |

Each message names the faces in words (`Pad.1 side face 2`, …). The usual
answer to `err_thickness_tangent` is to select the tangent faces too, with
the same thickness.

## 6a. Faces to ignore

`thickness/ignore.rs`: before anything moves the ignored faces are left out
and their neighbours carried on until they meet: rounds and other strips by the
shell's step, details by the healing of Remove Face. The result knows for each face
which input face it is, so names, merged names and refusals still speak of
the faces picked. Refused (`CannotIgnore`) when the neighbours do not meet or
when healing makes a face the input did not have.

## 7. Tests and tolerances

Kernel (`crates/kangal-kernel/src/thickness/tests.rs`), exact volumes to 1e-9
relative, `check_solid` on every result:

- a block's top thickened and thinned;
- faces with their own thicknesses;
- an L bracket's leg thickened at its concave edge;
- a hole and a cylinder face;
- rounded walls thickened together with their rounds;
- one side or one round of a rounded box alone, with its step walls;
- refusals: a thickness larger than the part, a round
  thinner than the thickness, no faces, zero, an unknown face.
- the NURBS top of a block thickened by 1.5 and thinned by 1 (fitted
  offsets; within 1e-7 of Simpson integrals of the exact offset heights,
  `check_solid_deep`, watertight; behind `--features slow-tests`).

Core (`crates/kangal-commands/tests/part/session_thickness_tests.rs`): the empty
dialog, selection first, default and other faces, formulas, undo/redo,
save/open and redefinition, an upstream edit, refusals in words, and the
free-form side of a rib along a spline thickened (slow test). App
(`crates/kangal-app/src/app_thickness_tests.rs`): Thickness from the ribbon with a
clicked face. MCP (`crates/kangal-mcp/tests/tools/dress_up.rs`): an agent thickens
and thins a block.

## 8. Performance

One offset with most distances 0: the cost is the vertex solve, the edge
intersections of the moved faces and `check_solid_deep`.
