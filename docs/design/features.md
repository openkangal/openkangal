# Design note: sketch-based features on one body solid

How the features of a part work: the one solid of a body and its sketch-based
features (§1 to §8), transformations (§9), edge fillets (§10), what all feature
dialogs share (§11), bodies and boolean features (§12), patterns (§13), the
update engine (§14), tree operations (§15), geometrical sets and reference
elements (§16), projected sketch elements (§17), axis systems (§18) and
parameters (§19). Names through booleans: [naming.md](naming.md). The booleans:
[booleans.md](booleans.md) §12 and §13. Code: `crates/kangal-model/src/`
(`build/`, `body.rs`, `extrude.rs`), the dialogs in `crates/kangal-cmd-part/`.

## 1. One solid per body

Every sketch-based feature of a body adds to or removes from the
body's **single** solid, in update order:

| Feature | Body before | Result |
|---------|-------------|--------|
| Pad | none | the pad's tool |
| Pad | solid `S` | `unite(S, tool)` |
| Pocket | none, first material of the body | the pocket's tool, as **negative material** (below) |
| Pocket | none, after a pad that failed | refused at OK; in the tree: failed: `err_pocket_no_body` |
| Pocket | solid `S` | `subtract(S, tool)`; `Empty` → failed: `err_pocket_empty` |

**Negative material.** The first feature of a body
that adds or removes material sets the body's sign (`build::body_sign`; a
sheet metal feature gives material): a
Pocket, Groove, Hole, Slot or Removed Multi-sections first makes a body of
negative material, in PartBody too. Its solid is the removed material: a
later removal unites with it, a later addition cuts it (a pad in such a body adds nothing to the part). Booleans give positive material. A body
holds one sign; patterns and dress-ups in a negative body still act on its
solid as on positive material (not measured). The dialog's
check (`feature::body_takes`) follows the same rule, so a pocket that begins
a body is offered at OK. A body whose first removal failed refuses an
addition with `err_negative_no_body`. Measured.

`build::build` keeps, per body, an `Arc<Body>` (`body::Body { solid, faces:
Vec<FaceName> }`) while it walks the features. The body of a feature is the
body whose section holds it (`Document::body_of`; several bodies and the
update order: §12). Results:

- `Build::shapes`: one `Shape` per body with material (`Shape::feature` is the
  **body**); `Build::shape(f)` maps a pad or pocket that updated to its body's
  shape (`Build::members`), so `click_sub(pad, ..)` and `list_subs Pad.1`
  work on a feature.
- `Build::planes`: the plane of every sketch as resolved **at its place in the
  order** (a sketch on a face sees the body as it was when the sketch came);
  `build::sketch_plane` reads it first.
- `Build::inputs`: the body before every pad / pocket. Previews and
  redefinition of up-to limits use it (`build::extrusion_tool(.., editing)`).
- `Build::errors` (i18n key) and `Build::details` (the faces involved, in
  words); `Build::error_text` joins them for the tree tooltip and MCP.

### Failed features

A feature whose tool or boolean fails leaves the body as it was (its
`members` entry is missing, so `Build::shape(f)` is `None`) and is listed in
`errors`. Later features are still applied to the last good solid; those that
depend on it fail with `err_upstream` (a sketch on one of its faces finds no
such face). `BooleanError` variants become user words (`body::failure`):
`Unsupported` → `err_bool_unsupported`, `FaceFace` / `EdgeFace` →
`err_bool_undecided`, `Imprint` / `Classification` → `err_bool_face`,
`InvalidInput` → `err_bool_input`, `Assembly` / `InvalidResult` →
`err_bool_result`, `Touching` → `err_bool_touch` (a tool touching a face
along a line or curve, a wall of no thickness, booleans.md §15); the detail names the faces as a face box shows them
(`Pad.1\Side.2; Pocket.1\EndCap.1`, `body::face_label`: feature, role and
element, `[n]` for a piece of a split face, the instance of a pattern's
copy), which is the face `Face(Pad.1:Side.2)` over MCP. A
dress-up whose tool booleans fail names the selected edges by their faces
and gives the boolean's reason without the kernel's numbers
(`body::boolean_reason`, a `w_bool_*` phrase; never `face 25 of A` or
"inconsistent classification"); a Shell refused by a boolean does the
same. A detail with no named face prints nothing, not "()". The display numbers of a
selection box (`Shaft.1 Face.4`) are not used: they count the faces of the
body as shown, which change with every feature, while a failure is kept in
the update cache and shown later. A broken solid is never shown: every
result comes from a boolean (which checks it) or a prism.

The update runs only when the features changed (`Session::refresh` compares
them with the ones the build was made from), and then only what changed (§14).

## 2. The tool and its limits (`extrude.rs`)

The profile is every closed outline of the sketch; one inside another is a
hole. An outline that crosses itself has no inside: it is refused with the
place (`sketch_analysis::crossing`).

Direction: a pad goes along the sketch normal, a pocket against it (the default; for a sketch on a face the normal points out of the material, so a
pocket goes into it); Reverse Direction flips both. With Normal to profile
cleared, a line, straight edge or plane (its normal) gives the direction
(`Extrusion::direction`, Dimension limits only). The **first limit** ends
the extrusion along that direction, the **second** behind the sketch.
Mirrored extent (Dimension only) uses the first limit on both sides.

| Type | End |
|------|-----|
| Dimension | exact height `length` (may be negative; first + second must be > 0) |
| Up to plane | the plane of a plane feature or of a planar face of the body before the feature |
| Up to surface | a face: a planar one, extended, or a curved one (below) |
| Up to next / last | a face of the body found as below, then like Up to plane |

`Offset` moves an up-to limit along the extrusion direction.

**Exactness.** A limit plane parallel to the sketch gives an exact height:
the tool is one prism. An inclined plane: the prism is made long enough to
pass the plane (from the profile outline, plus a margin) and intersected with
a *half-space* — a box built by `prism` on a square of the limit plane, one
face exactly on it, holding everything on the sketch side. `intersect` is
exact; the new face is the cap of the side it limits (`EndCap` / `StartCap`,
element from its neighbouring side faces). No distance comes from a
tessellation.

**Up to next / last.** A probe prism from the sketch along the side's
direction past the body's box is intersected with the body; among the faces
of the result that come from the body (operand B):

| Command, type | Candidate faces (outward normal `n`, direction `d`) | Chosen |
|---------------|------------------------------------------------------|--------|
| Pad, next | `n · d < 0` (where it meets material) | nearest |
| Pad, last; Pocket, next / last | `n · d > 0` (where material ends) | nearest (next) / farthest (last) |

Up to next first tries short probes, from twice the profile's size and
twice as long each time, and goes past the body's box only when none finds
a face that stops the side: a probe through the whole body met faces far
beyond the nearest one, and an intersection the kernel could not decide
there failed a bolt hole on a flange. Up to last does
the same back from beyond the far end of the body: the probes run from
`full - length` to `full`, so faces far from the last one (a saddle
fillet near the sketch plane) are not intersected. A
message that names faces leaves out the probe's, which
have no names.

Faces at the sketch plane are ignored. A planar face limits by its plane; a
cylindrical, conical, spherical or toroidal face by its surface, the tool
trimmed exactly where it crosses it (docs/design/up-to-surface.md; other
surfaces: `err_limit_surface_kind`). On a stepped body the two differ (test
`up_to_next_and_up_to_last_differ_on_a_stepped_body`). Errors keep the dialog
open: `err_limit_unreachable`, `err_limit_behind` (the limit is behind or
crosses the profile), `err_limit_parallel`, `err_limit_missing`,
`err_limit_no_body`, `err_limit_not_covered` (a curved limit that part of the
profile never meets).

**Open profiles.** A sketch that is one open chain is closed
by the material (`extrude::open_profile`, measured). The
material side is on the right of the chain seen along the extrusion
direction (so the left of the line as drawn for a pocket, seen along the
sketch normal); **Reverse Side** (`Extrusion::reverse_side`, row
`f_reverse_side`, shown only while the profile is open; a closed profile
ignores the flag) takes the other side. The chain runs from
the free end of the element drawn first.

- A **pocket** takes the whole side: the chain runs on along its end
  directions out of a square far around the body and is closed along the
  square, so everything on that side within the limits is removed.
- A **pad** is closed by the segment between the chain's ends, which must
  lie on the material (a point just beyond it, either side of the sketch
  plane, is inside the body): the pad fills the gap between the chain and
  the material. The region must be on the chosen side, else
  `err_open_profile_side` (Reverse Side toward the material is refused).
- Without material the profile is refused: `err_open_profile_no_material`.
  Several open chains, or open and closed curves together, stay
  `err_open_profile`.

The dialog shows only the rows a type needs; the Type rows are
`FieldValue::Choice { options, selected }` (i18n keys), a generic field the
GUI shows as a combo box and MCP as `{"type": "choice", "options": [...]}`.

## 3. Names through booleans

`body::from_history` names every result face by its history source:

- a face keeps the **name of the input face it lies on** (A's for merged
  faces: the earlier feature), split or not, flipped or not; so a pocket's
  walls and floor are named after the pocket (`Side` by sketch element,
  `EndCap` = floor, `StartCap` = the cap at the second limit) and the body's
  faces keep theirs;
- when several result faces share a name (a face split into pieces),
  `FaceName::piece` numbers them `0, 1, …` in a **geometric order**
  (`body::number_pieces`): the centres of the pieces (mean of points along
  their outer loop) sorted along the world axis on which they spread most,
  then the other axes. A face that is whole, or the only piece left, is
  piece 0 — so a top face with a hole keeps exactly its old name;
- edges and vertices stay named by the sorted names of their faces.

`piece` is serialised only when non-zero.

The selection stores `SelItem::Sub { feature: owner, name }`, where the owner
is the feature that made the face (for an edge or vertex, the latest of its
faces' features): clicking a pocket wall highlights Pocket.1 in the tree, and
selecting Pocket.1 in the tree highlights its faces
(`Cx::highlighted_faces`).

### Weak points

- Piece numbers follow the geometry: two pieces that pass each other along the
  sort axis swap names; a piece that disappears renumbers the ones after it.
  References then resolve to the other piece (same surface for planes), not
  to an error.
- An edge between the same two faces twice is ambiguous (`err_ref_ambiguous`):
  there is no index to tell the two apart.
- A face of an earlier feature that is consumed completely loses its name; a
  sketch on it fails with `err_ref_missing` (as it should).

## 4. Display, picking, hiding

The viewport and MCP draw and pick the shape of each standalone body (§12);
Hide/Show on a pad or pocket hides its body.

## 5. Known limits

- Up to surface and Up to next / last limit by planes and by cylindrical,
  conical, spherical and toroidal faces
  ([up-to-surface.md](up-to-surface.md)); not by extruded-spline or other
  free-form faces (`err_limit_surface_kind`). Up to last through a torus is
  refused.
- Thick profiles, drafted sides, profiles other than a whole sketch and
  Multi-Pad / Multi-Pocket are options of the same feature
  ([part-options.md](part-options.md)).

## 6. Shaft and Groove

Code: `crates/kangal-model/src/revolution.rs`,
`crates/kangal-cmd-part/src/commands/shaft.rs`; kernel: [revolve.md](revolve.md).

| Feature | Body before | Result |
|---------|-------------|--------|
| Shaft | none | the revolved profile |
| Shaft | solid `S` | `unite(S, tool)` |
| Groove | none | refused at OK; in the tree: failed: `err_groove_no_body` |
| Groove | solid `S` | `subtract(S, tool)`; `Empty` → failed: `err_groove_empty` |

**Data** (`doc::Revolution`): `sketch`, `axis` (an
`ElementId` of a line of that sketch), `first`, `second` (radians),
`reversed`. The axis is stored explicitly, not as "the sketch's axis":
the dialog fills it with the sketch's Axis element (a sketch has at most one), so a later change of the sketch's axis role does
not silently move the feature; a deleted axis line fails with
`err_axis_missing`.

**Angles.** One kernel revolution: the sketch plane is turned by
`−second` about the axis (a rigid motion; the profile's plane coordinates
and the axis stay as they are) and the profile is revolved by
`first + second`; Reverse Direction negates both (`revolve` with a negative
angle turns about the reversed axis). Positive = right-handed about the
axis direction, which runs from the line's start to its end. The sum must
be in (0, 360°] (`err_revolve_angle`).

**Names.** The kernel's `FaceTag`s give `Side` per sketch element and
`StartCap` / `EndCap` (the caps at the second / first angle, element = the
smallest id of the region's outer loop) exactly as for a prism, so the
boolean history naming of §3 applies unchanged: a full turn has only side
faces (seams are edges of one face with itself: an edge name lists that face
twice); a sketch on a cap follows when the angle changes (test
`shaft_names_survive_a_dimension_change`).

**Dialog** (`ShaftCommand`, one type for both): First angle (360°), Second
angle (0°), Profile (box, `SelFilter::Sketch`), Axis (box,
`SelFilter::SketchLine`), Reverse Direction. Choosing a profile fills the
Axis box with the sketch's Axis; without one the Axis box becomes active and
the prompt says what to pick (OK says `err_no_axis`; no note row: a missing
input is not an error while the dialog is open, §11). The Axis box takes
`SelItem::Element` of
the profile's sketch: the viewport picks the shown line under the cursor
while the command waits for a `SketchLine` (`Session::click_sketch_element`;
MCP `click_element` with `sketch`); the box shows `Sketch.1\Axis.5`
(`Pick::Element`). The tool is built once per update in `sync` (preview and
the note read it); a refusal is the `f_revolve_state` note (§11) with the
reason and the element (`err_revolve_crosses_axis (element 3)`), an
unusable sketch the Sketch Analysis rows Pad shows (`pad::state_rows`).

**Errors in user words.** `RevolveError::CrossesAxis` /
`SpindleTorus` name the element (`element 3`); `Empty` →
`err_open_profile`; `BadAngle` → `err_revolve_angle`; `BadAxis` →
`err_axis_not_line`.

**Other axes and profiles.** Besides the sketch line, the axis may be a
reference line (`axis_line`), an arrow of an axis system (`axis_frame`, §18) or
another element (`axis_ref`); an axis must lie in the sketch plane. Thick
Profile (`thin`), up-to limits of the angle and other profiles are in
[revolve.md](revolve.md) and [part-options.md](part-options.md).

**Not built:** picking a line of the profile's sketch while redefining (the
consumed sketch is hidden, so the view cannot offer its lines; the stored axis
stays, and the agent path works). A profile crossing the axis is refused and so are spindle tori (kernel).

## 7. Chamfer, the first dress-up feature

**Data** (`FeatureKind::Chamfer(Chamfer)`): `objects`
(`ChamferObject::Edge(faces)` by the sorted names of the faces that meet
there, or `ChamferObject::Face(name)` for all its edges except seams, in
selection order), `mode` (`LengthAngle` / `TwoLengths`), `length1`, `angle`,
`length2` (both values are kept whatever the mode), `reversed`, `propagation`
(`Tangency` / `Minimal`). The names are those of the body *before* the
chamfer, so they survive rebuilds that keep those faces (a taller pad, a
pocket elsewhere). `users_of` lists the chamfer under every feature its
names mention; it appears in the tree under the body (depth 2, no sketch).

**Update** (`dress_up::chamfer`, called by `build::apply`): resolve the
objects in the input body (an object that no longer resolves fails naming
it), call `kangal_kernel::chamfer::chamfer`, name the result from
`ChamferFace`: an input face keeps its name, a chamfer face is
`Role::Chamfer` with `element` = 1 + the index of the object its edge was
selected through (the smallest one when collinear pieces merged), 0 for
edges added by propagation; a corner triangle is `Role::Corner` element 0;
equal names get pieces in the geometric order of §3. Later features use
these names like any other (a sketch on a chamfer face, a pocket through the
part keeps the chamfer).

**Reverse and propagation on top of the kernel.** Without a reference face
the kernel puts length 1 on the face that uses the first edge of each chain
in its own direction; Reverse (`reversed`) puts it on the other face of
every chain. `propagation` goes to the kernel as it is: Tangency adds the
edges that continue a selected edge tangentially, Minimal keeps only the
requested ones and closes the chamfer with a step face where it stops at a
tangent continuation (named `Role::Corner`).
`err_chamfer_reverse` remains for a reference face the kernel cannot use.

**Errors in words.** `DoesNotFit` → `err_chamfer_fit` with the faces;
`Unsupported` / `UnsupportedVertex` → `err_chamfer_unsupported` /
`err_chamfer_vertex` with the faces and the kernel's reason; `BadValue` →
`err_chamfer_value`; no body → `err_chamfer_no_body`. All of these refuse
OK while the dialog is open (§11); a chamfer that fails later, because
something before it changed, leaves the body as it was (§1).

**Dialog** (`ChamferCommand`, id `edge_chamfer`; the Sketcher's 2D
`chamfer` keeps its id): Mode, Length 1, Angle or Length 2 (the row follows
the mode), Object(s) to chamfer (one box, `SelFilter::EdgeOrFace`, always
active: a pick adds, a pick of a held object removes it, a click on the box
empties it; it shows the object, or `N elements` through `Pick::Several`),
Propagation, Reverse, and the `f_chamfer_state` note (§11) when the
chamfer cannot be made. The held objects are the selection while the dialog
is open, so the view highlights them. The preview is the whole chamfered
body (`Command::preview_replaces`: the viewport draws it instead of the
body). Redefining (double-click): picks are made on the displayed result;
a chamfer face of the feature being redefined stands for its object (a
click takes it out), and objects named by the feature itself or later ones
are not taken.

Reverse can be set per object (`Chamfer::flipped`). Limiting elements and
chamfer by the fillet engine: [fillet-options.md](fillet-options.md) §9.

**Not built:** see [chamfer.md](chamfer.md) §3 for the edges and vertices the
kernel refuses. The preview during redefinition shows the chamfer's own
result, without the features after it.

## 8. Hole

A hole is a removing feature like a pocket, but its tool is not made from a
profile the user draws: `hole::tool` builds a **meridian** (a closed polygon
in `(r, t)`: distance from the axis, depth from the sketch plane) from the
type and its values, and revolves it a full turn with the kernel `revolve`
(no kernel change). The body subtracts it (`build::apply`, messages
`err_hole_no_body` / `err_hole_empty`).

**Anchor point.** A counterbore's Anchor point row
(`f_hole_anchor`: Extreme, Middle; `Hole::anchor_middle`, written only when
Middle) says where the positioning point is: at the top of the head
(Extreme, the default) or at the counterbore's floor (Middle). Middle moves
the meridian a head depth out of the face, so the head stands above it; a
blind depth still counts from the head's top, an up-to limit reaches as
far as with Extreme. Measured.

**Bottom of an up-to hole.** The Bottom list
(`f_hole_bottom`) of a hole up to a limit has a third entry, Trimmed, the
one it starts with: the limit cuts the
long tool and the bottom has the limit's shape. Flat and V-Bottom
(`Hole::own_bottom`) make the hole a blind one as deep as its **axis** finds
the limit (`hole/bottom.rs::axis_depth`): the depth typed, the plane, the
curved face (`SurfaceLimit::depth_at`), or on several faces the place where
the axis enters what lies beyond them. So such a hole also ends over a step
none of whose faces stops all of it, which Trimmed refuses with
`err_hole_limit_several`. A V bottom's point lies beyond that depth, as in a
blind hole. How the axis enters is not measured.

**Taper by a second diameter.** `Hole::end_diameter` is
the diameter on the axis's depth and sets the taper,
`atan((d - d_end) / 2 / depth)`; the stored angle waits unused. Under an
up-to limit the depth is again that of the axis, so a trimmed hole through
an inclined face has the diameter where its axis leaves it. Not above the
diameter: the hole narrows with its depth.

**Tolerance.** `Hole::tolerance` is a pair of deviations
or a class of ISO 286 for holes (`kangal_standard::iso286`, whose tables end at
500 mm), under More. It cuts nothing. The dialog shows the two sizes it
allows; Generate Dimensions writes it on the diameter
(`drawing_generate/tolerance.rs`), and so it does with the tolerances of
sketch dimensions: degrees for an angle, twice as wide on the diameter of a
turned radius.

**Direction.** The Direction box (`f_hole_direction`,
`SelFilter::Direction`: a line, a straight edge, a sketch line, a plane or a
planar face, its normal) sets `Hole::direction`; empty is Normal to
surface. `hole::tool_at` then builds the hole on the plane normal to that
direction through the positioning point (`hole::oblique`), so the same
meridian, limits and face names apply: the hole is a full round cylinder
along the direction whose top disc is square to its axis (on a slanted hole
part of that disc stands out of the face and cuts nothing), the depth and
the up-to limits count along the axis, and Reverse flips the direction. The
sketch's x, made normal to the direction, stays the meridian's x. Measured with the direction (0, 1, -2): the hole runs along the line from its
start to its end.

**Positioning sketch.** The hole owns a sketch on the clicked face or plane
with one `Point` element: the axis goes through that point, normal to the
sketch plane, against the normal (into the material of a face, whose plane
normal points out of it) or along it with Reverse. The sketch is created
with the hole in one undo step, hidden, and shown under the hole in the
tree (`FeatureKind::profile_sketch`); deleting the hole deletes it
(`Document::delete`). Opening it (the dialog's Positioning Sketch button, or
the tree) lets the user constrain the point; moving it moves the hole
(test `moving_the_positioning_point_moves_the_hole`). The hole uses the
sketch's first point; without one it fails with `err_hole_no_point`.

The Positioning Sketch button is a sub-step of the open dialog: the hole and its sketch are written as the
dialog has them and the command returns `Flow::EditSketch(sketch)`. The
session parks the command (`session_park.rs`): no dialog is drawn while the
Sketcher is open, MCP `get_state` shows it as `parked_command`, and Undo
stops at the step that made the sketch. Finish Sketch puts the command back,
now redefining the hole, and its `sync` reads the support and the point from
the sketch, so the Position box shows the new place. OK folds the whole
command (hole, sketch, sketch edits, last values) into one undo step;
Cancel, or another command started, goes back to the document as it was
before the command (`Document::roll_back_to`). Leaving the sketch any other
way (double-clicking another feature, another document) keeps what was
made as one step. The mechanism is general: a feature with an inner sketch
(User Pattern's positions sketch) returns `Flow::EditSketch` the same way.

**On a curved face.** A click on a face that is
not planar (a cylinder's side, a cone, a fillet) puts the positioning
sketch on the plane tangent to the face at the click
(`Support::TangentAt { face, at }`): `at` is projected onto the face's
surface, its normal out of the material there is the sketch normal, and
the sketch origin is that point (`build::tangent_plane`; the x axis is any
direction square to the normal, the point sits at the sketch origin, so
the frame does not matter). The hole then goes into the material normal to
the face at the click. The tangent plane only touches a convex
face, so the tool's top is raised along the axis by its top radius
(`hole::raise_top`): the tool crosses the face instead of touching it along
a line, and the depth still counts from the tangent plane.
The support follows the face's name through updates; `at` stays where it
was clicked, so a face that moves away from it projects it again. Measured.

**Placed by references.** Edges and points selected with the face become constraints of the positioning sketch. Here
the Positioning references box (`f_hole_refs`) takes them, whatever box
is active but Limit and Direction (`SelFilter::PlaneOrCircle` lets them
through): up to two straight edges or lines (a third replaces the first),
or one point (a vertex, a point feature, a sketch point). On OK each
reference is projected into the sketch as a linked construction element
(`commands::hole::position_by`); a line gets a Distance from the hole's
point with the value measured where the hole was clicked (its side kept
by `constrain::on_current_branch`), a point a Coincident, which also
moves the hole onto it. The sketch update keeps the projections on their
edges, so the hole keeps its distances when the part moves. Redefining
reads them back (`positioning_refs`); a reference let go of loses its
projection. The concentric edge and the references are exclusive: either replaces the other. These are ordinary sketch elements
and constraints. A reference that projects to nothing usable on the
hole's plane says `err_hole_ref`.

**Placing by a click.** A face pick carries no point, so the mechanism got
one: `Session::click_at` / `click_sub_at` offer the pick with the model
point under the cursor in `Cx::pick_at` (the viewport raycasts the display
mesh; the command projects it onto the exact plane of the face, so the
centre is exact on the face). MCP `click_feature` / `click_sub` take an
optional `at`. A pick without a point (tree, plain `click_sub`) puts the
hole at the face centre, or at the origin of a plane. The Position box
(`Pick::Point`) moves only the point on the chosen face.

**Concentric only by a picked edge**. The hole is
concentric to a circular edge only when that edge is picked into the
Concentric edge box; a click on the face, wherever it lands, puts the
point there. With the edge, the positioning sketch gets the edge's
projection and the coincidence, and the hole follows the boss when it
moves or changes radius on an update (test
`a_hole_is_concentric_only_to_a_picked_edge_and_follows_it`); picking it
again lets go of it.
Without an edge the point is free; dimensions given to it in
the positioning sketch are part parameters a formula can drive.

**Meridian.** Corners from the top centre, counter-clockwise: the top disc
(`StartCap` 1, lies on the face and vanishes in the subtraction), then per
type the head: counterbore cylinder (`Side` 2) and shoulder (`Side` 3);
countersink cone (`Side` 4, height `(D_head - D) / 2 / tan(angle / 2)`);
counterdrill cylinder then cone; then the wall (`Side` 1, a cone when
tapered: the radius shrinks by `depth tan(taper)`), the bottom (`EndCap` 1:
flat, or a V cone of the bottom angle **beyond** the depth, which is
measured to the end of the wall), and back up the axis (no face). These
fixed element numbers are the face names later features use; booleans keep
them (§3). Values that cannot make a hole are refused in words before OK
(`err_hole_head_diameter`, `err_hole_head_depth`, `err_hole_head_too_deep`,
`err_hole_taper`, `err_hole_bottom_angle`, `err_hole_diameter`), shown in
the dialog as the `f_hole_state` note (§11).

**Extension** reuses Pocket's limits (§2): `extrude::side_end` on a circle
`Profile` of the hole's diameter. Blind is `LimitType::Dimension`; a
parallel up-to limit gives the depth; an inclined plane makes a tool to
`far` and intersects it with `extrude::half_space` (the cut face is the
`EndCap`). The bottom choice applies to Blind only.

**Thread** (threaded, diameter, depth, pitch, standard, hand) is stored data,
shown in the dialog when Threaded is on, and makes no geometry. The tables:
[thread-table.md](thread-table.md).

**Dialog** (`HoleCommand`): Type first, then Extension and its rows,
Diameter, only the rows of the type, Bottom (Blind), Face and Position
boxes, Reverse, thread rows, Positioning Sketch. Redefinition keeps the
sketch; a new face or position rewrites the point (and drops constraints on
it, which would hold it at the old place).

Screw sizes, a hole at every point of the positioning sketch and countersink
depth: [part-options.md](part-options.md) §3.

## 9. Translation, Rotation, Symmetry of the body

Code: `crates/kangal-model/src/transformation.rs`,
`crates/kangal-cmd-part/src/commands/body_transform.rs`; kernel:
[transform.md](transform.md).

| Feature | Body before | Result |
|---------|-------------|--------|
| Translation, Rotation, Symmetry | none | failed: `err_transform_no_body` |
| Translation, Rotation, Symmetry | solid `S` | `S.transformed(t)`, the same face names |

**Data** (`doc::{Translation, Rotation, Symmetry, Reference}`). A `Reference` is a plane feature, a `SubName` (face, edge or vertex of the
body by topological name) or a sketch element (`sketch`, `element`). It is
resolved at the feature's place in the update (`transformation::resolve`):
sub-names in the body **just before the feature** (`Build::inputs`, the same
`Arc<Body>` the update walks), sketch elements in their sketch's plane as the
update resolved it. A name the body before the feature does not hold is looked up in
the other body it lies on (`build::locate`, §12). A reference to the feature
itself or to one that depends on it is `err_ref_later`. What it gives (`transformation::Geometry`):

| Reference | Translation | Rotation | Symmetry |
|-----------|-------------|----------|----------|
| plane feature, planar face | normal (out of the material) | — | mirror |
| straight edge, sketch line | start → end | axis | half turn |
| cylindrical / conical face | frame z | axis | half turn |
| vertex, sketch point | — | — | point symmetry |

Translation also has `Coordinates` mode (`vector`); both modes' values are
kept, so switching back restores the direction and distance. Rotation is right-handed about the axis direction.

**Point to point and the rotation modes.** `TranslationMode::PointToPoint`
moves by the vector from `points[0]` to `points[1]` (each a point, vertex,
sketch point or frame origin; `Geometry::point`). `Rotation` has a `mode`
(`RotationMode::{AxisAngle, AxisTwoElements, ThreePoints}`), an optional
`axis` and `elements`; `transformation::rotation_of` turns each mode into an
axis point, a direction and an angle, as measured:

- *Three Points*: the axis goes through the second point along
  `normalize((p1 − p2) × (p3 − p2))`; the angle is the one between the two
  vectors (0 to 180 degrees), so the turn takes p1's direction to p3's.
  Points in a line give `err_rot_points_in_line`.
- *Axis-Two Elements*: each element gives a direction about the axis — a
  point the vector from the axis to it, a line its direction, a plane its
  normal (`Geometry::about_axis`) — projected onto the plane normal to the
  axis; the turn about the axis takes the first to the second, signed by
  the axis, so reversing the axis changes nothing. An element along the axis
  gives `err_rot_element_on_axis`.

The kept `angle` is unused outside Axis-Angle (it is not shown).
`FeatureKind::references` and the tree's remap go through
`Translation::used` / `Rotation::used` and `all_mut`, so only the references
of the chosen mode count as inputs.

**Names.** `Solid::transformed` keeps every index, so the result's
`faces` is the input's list unchanged: a face is still `Pad.1\EndCap.1` after
the body moved, a sketch on it follows the move, a pocket on it lands on the
moved body, and redefining the translation moves both (test
`a_pocket_on_a_moved_body_lands_where_expected_and_follows_redefinition`).
The transformation itself makes no faces: `Build::members` lists it (so
`Build::shape` and the tree find its body), `Shape::faces_of` is empty, and
picking a face of the moved body selects the feature that made the face.
Later booleans renumber split pieces by position (§3), as for any feature.

**Dialog** (`BodyTransform`, one type, `Kind` Translation / Rotation /
Symmetry). The first row says how it is defined: Translation's
`f_tr_mode` (Choice: Direction, distance / Point to point / Coordinates), Rotation's `f_rot_mode` (Axis-Angle / Axis-Two Elements /
Three Points), Symmetry's `f_sym_type`
(Info: what the reference gives). Next a read-only Element row
(`f_transform_element`, text) names the body that moves. Then only the rows of that definition: the
reference box (`f_tr_direction`, `f_rot_axis`, `f_sym_reference`) with the
value rows, or X, Y, Z; Point to point's `f_tr_start`, `f_tr_end`
(`SelFilter::RefPoint`); Two Elements' axis with `f_rot_first`,
`f_rot_second` (`SelFilter::RotationElement`); Three Points' `f_rot_point1`
to `f_rot_point3`. A pick fills the active box, then the next empty box of
the definition is active; changing the rotation mode empties the points and
elements (they are different boxes). The box asks for `SelFilter::Direction`, `Axis` or
`SymmetryElement`; `Cx::accepts` classifies the item with
`transformation::item_geometry`, so the view only offers what fits. These
filters take sketch elements of sketches shown in Part Design
(`SelFilter::takes_sketch_elements`; the viewport picks the element under the
cursor, as for Shaft's axis). The preview is the input body moved, drawn
instead of the body (`preview_replaces`, §11); a
refusal (no body, a reference that does not resolve or gives no axis) is the
`f_transform_state` note (§11), and OK is refused with it.
An empty box only makes OK say what to select. A "keep the specification?" question is not asked: the result is always a feature, the
Yes answer (a decision: a No would move the body as a compass move
with no feature, which Part Design here does not offer).

Scaling and Axis to Axis are body transformations of the same kind
(transform.md §7, [axis-to-axis-affinity.md](axis-to-axis-affinity.md)).

**Not built:** transforming a body other than the In Work Object's (§12).

## 10. Edge Fillet, constant radius

Code: `crates/kangal-model/src/dress_up.rs`,
`crates/kangal-cmd-part/src/commands/{fillet.rs, dress_up_command.rs}`; kernel:
[fillet.md](fillet.md).

**Data** (`FeatureKind::EdgeFillet(EdgeFillet)`): `objects` (the chamfer's
`ChamferObject`s: an edge by the sorted names of its faces, or a face for all
its edges except seams, in selection order), `radius`, `propagation`
(Tangency / Minimal), and optionally a variable radius and section options
([fillet-variable.md](fillet-variable.md),
[fillet-options.md](fillet-options.md)). As for the chamfer (§7) the names are
those of the body before the fillet, `users_of` lists the fillet under every
feature its names mention, and it appears in the tree under the body (depth 2).

**Update** (`dress_up::fillet`, called by `build::apply`). Chamfer and fillet
share the frame: `edges_of` resolves the objects in the input body (no body →
`err_fillet_no_body`; nothing to fillet → `err_fillet_no_objects`; an object
that no longer resolves fails naming it), the kernel operation runs, and
`named` names the result from a common `Origin` list: an input face keeps its
name, a fillet face (`FilletFace::Fillet`) is `Role::Fillet` with `element` =
1 + the index of the object its edge was selected through (the smallest when
collinear pieces merged), 0 for edges added by propagation; a sphere patch
where three fillets meet (`FilletFace::Corner`) is `Role::FilletCorner`
element 0; equal names get pieces in the geometric order of §3. The two new
roles keep the chamfer's `Chamfer` / `Corner` for chamfers, so a face's role
says which kind of dress-up made it (`EdgeFillet.1\Fillet.1`,
`EdgeFillet.1 fillet corner face` in messages).

**Errors in words** (fillet.md §1, §3): `DoesNotFit` → `err_fillet_fit` with
the faces; `Unsupported` → `err_fillet_unsupported` with the edge's faces and
the kernel's reason (cones, spheres, tori, plane / cylinder lines, spindle
tori: a radius of half a boss's radius or more); `UnsupportedVertex` →
`err_fillet_vertex` with the vertex's faces and the kernel's reason (mixed
convexity, a chain turning around a sharp edge of the other convexity, an
earlier fillet of another radius, more than three edges at a vertex;
fillet-corners.md); `BadRadius` → `err_fillet_radius`;
`Boolean` → `err_fillet_boolean`. All of these refuse OK while the dialog is
open (§11). At an update as many of its chains as go together are made, with
the warning `warn_dress_left_out` naming the others (fillet.md §7); a fillet of
which none can be made leaves the body as it was (§1).

**Dialog** (`FilletCommand`, id `edge_fillet`, titled Edge Fillet Definition): Radius (default 5 mm), Object(s) to fillet (one box,
`SelFilter::EdgeOrFace`, always active, as for the chamfer: a pick adds, a
pick of a held object removes it, a click on the box empties it; `N
elements` through `Pick::Several`), Propagation, the options of
[fillet-options.md](fillet-options.md), and the `f_fillet_state` note (§11)
when the fillet cannot be made. The dialog is the chamfer's: one generic
`DressUpCommand` (§11) over the `DressUp` description of each feature. The
preview is the whole filleted body (`preview_replaces`). Ribbon: MODIFY group,
before Chamfer.

Face-face and tritangent fillets are features of their own
([fillet-options.md](fillet-options.md) §6,
[fillet-tritangent.md](fillet-tritangent.md)). What the kernel cannot fillet:
[fillet.md](fillet.md) and [fillet-corners.md](fillet-corners.md) §7. The
preview during redefinition shows the fillet's own result, without the features
after it (as for the chamfer).

## 11. What every feature dialog does the same way

Code: `crates/kangal-cmd-base/src/commands/feature.rs`, `crates/kangal-cmd-part/src/commands/dress_up_command.rs`. The
Part Design feature dialogs (Pad, Pocket, Shaft, Groove, Hole, Chamfer, Edge
Fillet, Translation, Rotation, Symmetry) follow one pattern, as do boolean
features and patterns.

**The faces a refusal names are shown.** While the note says why the values
cannot make the feature, or why a pick was refused, the faces it names are
drawn highlighted with the selection: a dialog gives its note as
`Command::at_fault`, and the session turns the faces of the `Failure`'s
words back into items (`failed_faces.rs`). Chamfer, Edge Fillet, Shell,
Thickness and Draft Angle do so.

**What the values make: `Outcome`.** Every dialog computes, from its values
and the document as it is now, one `feature::Outcome`: `Missing(key)` (an
input is still missing), `Failed(Failure)` (the values cannot make the
feature, with the reason and its detail), `Made(_)` (the tool, the moved
body, the dress-up result) or `Noted(_, Failure)` (made, with a warning the
feature will carry: it changes nothing). `sync` computes it after every update; the
preview and the note read it; OK computes it again (the document may have
changed without a refresh) and is refused with its key unless it is `Made`.

**The rule for OK**:

- A missing input (no profile, no axis, no face, no direction, an empty
  objects box) is said on OK only. While the dialog is open it is never an
  error: the prompt says what to pick, there is no note.
- Values that cannot make the feature now are said by the note while the
  dialog is open, and OK is refused with the same reason; the dialog stays
  with its values.
- "Made" means: for a feature that adds or removes material (Pad, Pocket,
  Shaft, Groove, Hole, Rib, Slot, Multi-sections Solid, Removed
  Multi-sections Solid, Stiffener) the tool can be made from the profile,
  limits and values, and it is combined with the body before the feature
  as the update will (`feature::body_takes`): a boolean the kernel cannot
  decide, or a removal that leaves no material, is the note and refuses
  OK, the faces of the feature to come named as it will be
  (`Pocket.3\Side.1`). Checking only the tool would let the preview offer OK
  and the feature then fail in the tree. A
  removal without any material before it (Pocket, Groove, Hole, Slot,
  Removed Multi-sections) is refused at OK with its `err_*_no_body`
    message; a file or an edit upstream that
  leaves it without material still fails it in the tree. The pattern and
  dress-up dialogs name the faces of the feature to come the same way
    (`CircPattern.2\...` with the patterned feature named, not `#0`). For a feature that changes the body in place (a dress-up, a
  transformation) the result itself is made on the body before the
    feature: a chamfer that does not fit is refused at OK.
- A feature that was made at OK and fails later, because something before it
  changed, stays in the tree as failed (§1): the body keeps the solid it had
  before it, the tree and MCP say why, redefining it shows the same note.

**A feature that changes nothing.** A pocket beside the part, a pad inside
it, a body united that lies in the other, ninety holes of a pattern that miss
the plate: the result is the body that was there. That is a warning
(`warn_removes_nothing`, `warn_adds_nothing`, `warn_intersects_nothing`,
`warn_copies_nothing`, `warn_copies_some_nothing` with "90 of 99"), not a
refusal, because the part may change later. `effect.rs` reads it from the
history of the feature's own boolean, without another one: the skin of a
changed body holds a piece of a face of the tool, or has lost a face whole.
Copies of a pattern are told apart by the number in their face names, so a
batch of copies in one boolean is counted as well. Copies of a pad that
reach into each other share faces in a batch; which of them did nothing is
not known then, and none is blamed. So are the pieces of a cut
made at once, the circles of a pocket's sketch and the points of a hole
(`warn_removes_partly`). The note row says it while
the dialog is open and OK takes it; the tree marks the feature,
`warned_features` lists it, and the status line says every warning an action
brings (`session/warnings.rs`), also one that an earlier feature's change
brings to a later one. Not told: a feature on a Generative Texture result,
whose skin is a mesh.

**One note row.** Why the values cannot make the feature is one
`FieldValue::Text` row per dialog, present only while the outcome is
`Failed`: `f_extrude_state` (Pad, Pocket), `f_revolve_state`,
`f_hole_state`, `f_chamfer_state`, `f_fillet_state`, `f_transform_state`.
`Command::text(key, lang)` writes the failure out (`Failure::text`) in the
session's language, with its arguments (the faces, the element). An unusable profile
sketch keeps its Sketch Analysis rows (`f_sketch_state` and the counts, with
the Analyse button) instead of the note (`pad::state_rows`).

**Failure text in the session's language.** A `body::Failure` is an i18n key
and a `Detail`: `Word`s (a face as feature name, role, element and piece; a
sketch element; a separator; the kernel's own reason, developer English the
kernel has no i18n for) written out by `Detail::text(lang)` when shown.
`Build::details` keeps the `Detail`, `Build::error_text(lang, id)` and the
dialogs' notes write it out; nothing in the build, the document or a dialog
holds translated text, so switching the language changes every message.

**One commit.** OK ends in `feature::commit(cx, editing, base, kind)`: one
undo checkpoint, redefine the edited feature or add `base.N`, select only it.
Hole uses `commit_with`, whose closure adds or moves the positioning sketch
inside the same undo step; Pad, Pocket, Shaft and Groove hide their consumed
sketch afterwards, still in the same step.

**One dress-up dialog.** `DressUpCommand<D: DressUp>`: the command, the
Object(s) box (picks, the upstream rule while redefining, "own face stands for
its object"), the highlighting, the preview, the note and OK. A `DressUp`
says what differs: the ids, keys, prompts and base name, the rows above and
below the box, how a row changes the data, the values check, the kernel call
(`dress_up::chamfer` / `fillet`). `ChamferCommand` and `FilletCommand` are
`DressUpCommand<Chamfer>` and `DressUpCommand<EdgeFillet>`; another dress-up
is one more `impl DressUp`.

**Dress-up cost.** The kernel chamfer or fillet runs only when the inputs
changed: the data (objects, values, options) and the body before the feature
(`Build::input`, compared by `Arc` identity: the same `Arc` while that body
is unchanged, §14). A refresh for a selection, a hover or a repeated value reuses the
last result (test `a_dress_up_dialog_runs_the_kernel_only_when_its_inputs_change`
counts the kernel calls).

**Previews.** A command that changes a body in place (a dress-up, a
transformation) previews the resulting body and replaces the body in the view
(`Command::preview_replaces`). A command that adds or removes material previews its
tool, computed in `sync` like every outcome. The tool is drawn **through** the
model (`Visible::preview_through`; the GPU path uses a preview pipeline with
no depth test, the painter path draws it after the sorted model): a pocket's,
groove's or hole's tool lies inside the body, so the depth test hid all of it
but the cap on the sketch face. So Pocket shows the removed volume as Pad
shows the added one.

The boolean features (§12) follow the same rules with `Outcome` and the
`f_bool_state` note; their OK writes the feature into the target body
(`Document::add_to`, `move_to_end`) instead of `commit`, which adds to the
In Work Object's body.

The patterns (§13) follow the same rules with `Outcome`, the
`f_pattern_state` note, `commit` and a cached whole-body preview.

## 12. Bodies and boolean features

Code: `crates/kangal-model/src/{doc/, build/}`,
`crates/kangal-cmd-base/src/commands/body.rs`,
`crates/kangal-cmd-part/src/commands/boolean.rs`. Tests: `session_bodies_tests.rs`.

### The document model (decision)

A part holds PartBody (the **main body**, the first `FeatureKind::Body`) and
any number of further bodies (`Body.2`, `Body.3`, ... from the part-wide
`Body` counter, as for every other feature). The feature list of the document
stays one flat list, now **grouped into body sections**: a body's features are
the features after its `Body` node up to the next `Body` node
(`Document::body_of`, `Document::members`). Origin planes come before the first
body; every sketch and solid feature lies in exactly one section
(`Document::check`). Inside a section the list order is the body's history.

Considered and not chosen:

- a `body` field on every feature: two sources of truth (field and list
  order), and every stored feature changes;
- a list of member ids in each `Body`: the same, and the `Body` kind would
  change from a unit to an object in every file.

With sections, `body_of` follows from the list order: reorder, cut and paste
move a feature inside or between sections, "in work on a feature in the middle
of a body" is an insertion position inside a section, patterns are solid
features of a section, and the update graph starts from the order below.

**Update order** (`Document::update_order`) is not the list order. It
is a topological order (Kahn, smallest list index first, so a part with one
body updates exactly in list order) of these edges: each feature of a section
after the one before it; every `depends_on` reference; the last feature of an
operated body before the boolean feature that uses it. A body sketched on a
face of PartBody and then added to PartBody therefore works: the sketch comes
after the face's feature, the whole of Body.2 before Add.1. Features caught
in a reference cycle fail with `err_cycle` (a cycle can only come from a
sketch or limit picked on a face that itself depends on the body; the boolean
command refuses the cycles it would make). "Before" for the upstream rules
(dress-up objects while redefining, a pad's limits, a hole's support, a
transformation's references) is `Document::is_downstream`: the feature itself
and what must update after it are refused (`err_ref_later`). A feature that
only stands later, on a body drawn afterwards, may be used and then updates
first.

**References to other bodies**: wherever a feature asks for an axis, a
direction, a plane, a point or a limit (Shaft, Groove, patterns, Mirror, Pad
and Hole directions and limits, transformations, Rib and Slot, sections and
tangent faces, the neutral and parting planes of a draft, the limits of a
thread) a face, edge or vertex of any body serves. `build::locate` asks the
body before the feature, then the body that shows the maker of the face at
that point of the update (`Build::reads`; its state is in the step's key, so
the feature follows it). What a dress-up changes stays on its own body.

**In Work Object** (`DocState::in_work`, written only when it is
not the main body): `Document::add` inserts new features at the end of the
in-work body's section (a body node itself goes after all bodies). It is part
of the undo state, so undoing Insert Body gives the previous in-work body
back, and it is saved with the file. In work on a feature
in the middle of a body (inserting mid-history, the result shown up to it) is
in §15.

### Commands

- **Insert Body** (`insert_body`): adds an empty `Body.N` after the bodies,
  makes it the In Work Object, selects it. One undo step, no dialog.
- **Define In Work Object** (`define_in_work_object`, tree context menu,
  `workbench::TREE_MENU`): on a body, or on the last feature of one. The
  in-work body is underlined in the tree, as the sketch being edited is
  (`Cx::underlined`); with one body only, PartBody is not underlined (it could be underlined; here there is nothing to tell apart, and the tree of a
  one-body part stays as it was). In the Sketcher only the sketch is
  underlined. One undo step.
- **Change Main Body** (`change_main_body`): one box (a body, or anything of
  one); the body picked becomes the first of the part (`set_main_body`), its
  section moved in front of the old one's. Names, features and results stay.
  A body that a boolean operates cannot be it (`err_main_body_used`).
- **Insert in New Body** (`insert_in_new_body`): the features picked go into
  a new body, and an Assemble at the place of the last of them brings it back
  into the old one, so the part keeps its shape. Sketches only they use go
  along; what was in work stays in work, or the Assemble does when it was one
  of them. Refused with the feature named: features of several bodies, one
  whose dressed-up or patterned feature stays behind
  (`err_new_body_works_on`), one between them that needs one of them
  (`err_new_body_between`).
- **Add, Remove, Intersect, Assemble** (`boolean_add`, `boolean_remove`,
  `boolean_intersect`, `boolean_assemble`; ribbon group BODIES after
  TRANSFORM: Insert Body and the family `fam_boolean`). One dialog
  (`BooleanCommand`): the operated body box (`f_bool_body`, pre-filled from a
  selected body or a feature of one), the target box (`f_bool_to`, labelled
  To / From / To / To; default: the in-work body, or the main body when the
  in-work body is the one operated), the `f_bool_state` note. A box takes a
  body from the tree, a feature of it, or a face of its displayed solid
  (`SelFilter::BodyNode`). Missing boxes are said on OK only; refused with a
  reason (note and OK): the same body twice (`err_bool_self`), the main body
  as the operated one (`err_bool_main`), a body already operated by another
  boolean (`err_bool_used`), a cycle (`err_bool_cycle`), an operated body
  without material (`err_bool_body_empty`). The preview is the operated
  body's solid drawn through the model (a tool, §11). OK writes `Add.N` (etc.)
  at the **end of the target body**, not into the in-work body; redefining
  with another target moves it to the end of that body. The new feature
    becomes the **In Work Object**: a fillet on the result
  then goes after it, not into the consumed body. Redefining moves the In
  Work Object only when the body in work is the one the boolean now
  consumes. The undo step holds the previous In Work Object.

### Update

| Feature | Target before | Result |
|---------|---------------|--------|
| Add, Assemble | none | the operated body's solid |
| Add, Assemble | `S` | `unite(S, B)` |
| Remove | none | failed: `err_remove_no_body` |
| Remove | `S` | `subtract(S, B)`; `Empty` -> failed: `err_remove_empty` |
| Assemble, Remove of a negative body | `S` | `subtract(S, B)` |
| Add of a negative body | `S` | `S` (the removed material adds nothing) |
| Intersect | none | failed: `err_intersect_no_body` |
| Intersect | `S` | `intersect(S, B)`; `Empty` -> failed: `err_intersect_empty` |

`B` is the operated body's final solid (`err_bool_body_empty` without one).
Kernel refusals become the feature's `Failure` with the faces of both bodies
(`body::failure`). **Assemble** follows the operated body's sign (§1,
negative material): it unites positive material and subtracts negative
material. Remove subtracts either; Add of negative material changes
nothing (all three measured). Intersect with a
negative body intersects its solid (not measured).

**Names.** The result's faces are named from the boolean's history (§3): a
face from the operated body keeps the name it had there (`Pad.2\Side.1`), so a
chamfer after Add.1 on an edge between a PartBody face and a Body.2 face
resolves after any rebuild that keeps those faces (test
`a_chamfer_on_an_edge_between_two_bodies_survives_a_rebuild`).

**Where a feature's result is shown.** `Build::absorbed` records (operated
body, target) for every boolean; `Build::shape(f)` follows it from the body a
feature was built in to the standalone body that shows it, so picking a face
of Body.2 inside PartBody selects `Pad.2` and `Build::shape(Pad.2)` is
PartBody's shape. `Build::shapes` holds the standalone bodies only (an
operated body is never drawn on its own, even when its boolean failed);
`Session::visible()` draws each one that is not hidden, so two standalone
bodies are two solids in the view, in MCP and in export.

### Tree, delete, hide

The tree shows each standalone body at depth 1 with its features, and an
operated body under its boolean feature, one level deeper, with its own
features below it. Deleting a body deletes its features and the boolean that
operates it; deleting a boolean gives the operated body back as a standalone
body (the other way would delete the body with it; here it is kept,
the safer default; later features that named its faces then fail in the
tree). Hide/Show on a feature hides the standalone body that shows it.

Dress-ups and transformations act on the in-work body (or, redefining, on the
body of the feature): a pick on a face of another body is refused with the
note `err_other_body`. The
planes a draft or a thread only refers to may be another body's.
Define In Work Object on a body a boolean consumes stays allowed (the body is changed before the boolean). Its result is shown in the target's
solid, so a dress-up pick there that the body's own final solid does not
have (an edge of PartBody's faces after Intersect) is refused with the note
`err_in_work_consumed`, naming the body and the boolean, instead of failing
as a lost reference after OK; faces and edges of the body's own features
that survive in the result are taken.

**Not built:** transforming a body other than the in-work one. A cycle made by
a sketch picked on a face that depends on its own body shows as failures in the
tree; it is not refused when the sketch is made. Union Trim and Remove Lump:
[union-trim.md](union-trim.md).

## 13. Mirror and patterns

Code: `crates/kangal-model/src/pattern/`,
`crates/kangal-cmd-part/src/commands/pattern.rs`. Tests:
`crates/kangal-commands/tests/part/session_patterns_tests.rs`.
Kernel: `Solid::transformed` (transform.md),
the booleans.

### How instances are made (decision)

A pattern feature (Rectangular, Circular, User Pattern, Mirror) lies in a
body like any solid feature and changes the body's solid in place. It has an
**object**: the current solid of its body (no feature listed, the default) or
a list of features of the same body. A list must not start with a dress-up
(`err_pattern_list_dress_up_first`; transformations,
shells, splits and bodies are refused as objects anyway). A Mirror opened
with nothing selected keeps its object box empty, the current solid; the other patterns still take the body's last
solid feature as their object. It gives a list of **instances**, each a
rigid motion (a mirror for Mirror) with an **instance number**: 1 is the
original, which stays where it is, the copies are 2, 3, ...

| Object | Body before | Result |
|--------|-------------|--------|
| any | none | failed: `err_pattern_no_body` |
| the current solid | `S` | `S ∪ T₂(S) ∪ T₃(S) ∪ …` (kernel union, one copy at a time) |
| features `F₁ … Fₖ` | `S` | for every instance, every `Fᵢ`'s **tool** moved by `Tₙ`, united (Pad, Shaft) or subtracted (Pocket, Groove, Hole) in turn |

- *Current solid*: the copies are the body's solid **at the pattern's place in
  the update** (`Build::inputs`), not the final body: a later pocket is not
  patterned.
- *Feature list*: the tool is the one the feature built at its own place in
  the update (`Build::tools`, recorded by the update for every Pad, Pocket,
  Shaft, Groove and Hole whose tool could be made). It is moved and applied
  to the body **as it is at the pattern**, so a hole patterned on a block
  that grew since still cuts every instance (the feature's specification is not applied again; here the tool is reused, so an up-to limit is the one the
  original found: a copy of an Up to Next pocket ends at the depth of the
  original's limit, moved, not at the next face at the copy's place; with
  Keep specifications, below, a pad or pocket is built again at each
  instance instead).
- Considered and not chosen: re-running each feature's tool at every
  instance (its sketch moved): the same result for Dimension limits at many
  times the cost, and up-to limits would need the limit faces moved as well.
- Refused objects, with a reason: transformations (Translation, Rotation,
  Symmetry, Scaling) and boolean features (`err_pattern_object_kind`), a
  feature of another body (`err_pattern_other_body`), the pattern itself or
  a feature after it (`err_ref_later`), a feature that failed,   whether to
  make its tool or to combine it with the body
  (`err_pattern_object_failed`), a pattern or mirror whose own object
  is the current solid (`err_pattern_object_solid`).
- *Patterns and dress-ups as objects.* A Mirror or pattern among
  the objects is expanded into its own objects at every instance it makes
  (instance 1 at its place, then each copy's motion followed by the outer
  motion), recursively, with its removed instances left out and its Keep
  specifications honoured; a pattern of a mirror copies both sides. An Edge
  Fillet or Chamfer is copied as a **recipe** (`dress_up::Recipe`): for
  every edge it was applied to, a probe (the edge's midpoint, its tangent
  and the normals of its two faces) taken on the solid the dress-up was
  applied to (`Build::inputs`). At each instance the probes are moved by the
  motion, the edge of the body **at the pattern** through the moved point
  with the moved tangent is looked up (`dress_up::edge_at`, tolerance
  1e-6 relative) and the fillet or chamfer is made again on those edges,
  its new faces named after the originals with the instance number
  (`FaceName::copied`). A two-length chamfer keeps its lengths on the same
  faces: the side is flipped when the motion swaps which face the first
  length lies on (a mirror), and a chamfer whose edges would flip
  differently is refused for that copy (`err_pattern_chamfer_sides`).
- *Order.* The pieces are applied in the tree's order of their features
  (`Document::index`), whatever order they were picked in, so a hole
  copied after the pad it cuts and a fillet after both; a piece that equals
  another (the same feature at the same motion, a pattern's instance 1 and
  the feature itself both listed) is applied once. With a dress-up among
  the pieces the instances are applied one at a time (no batches).
- *Partial result.* A dress-up copy whose edge is not found
  (`err_pattern_dress_up_edge`: the body is not symmetric there) or that
  the kernel refuses is **left out**; the rest of the pattern is made and
  kept, and the pattern is marked failed with
  `err_pattern_dress_up_left_out`, naming the dress-up, the instance and the
  reason (the dialog's state row shows the same while editing). Dropping the whole pattern for one
  missing fillet would lose the useful result.
- Coincident copies: an instance whose motion equals the original's or an
  earlier one's (a total angle of 360° with "Instance(s) & total angle")
  is not made; Complete Crown divides 360° by the count.
- Limits: at least one instance per direction, at most 1000 instances in all
  (`err_pattern_too_many`); spacings and lengths greater than 0
  (`err_pattern_spacing`); an angle that is not a number is refused.

**Kernel.** Copies that touch (spacing = size, a shared face) or overlap go
through the ordinary union; the booleans handle coincident faces
(booleans.md). A union the kernel refuses is a failed pattern with the
kernel's reason and the faces involved (`body::failure`), never a partial
result.

**Batches.** Applying every instance by its own boolean made the
cost grow with the instance count times the size of the body (each boolean
checks, charts and reassembles the whole body). The instance operations
(every copy, and in each copy every object, in the sequential order) are
grouped into **batches** (`pattern::batches`): operation `k` joins the first
batch of its kind (add or remove) after the last batch holding an operation
it may meet, or starts a new batch at the end. Two tools may meet when
their boxes do and, looked at closer, their skins do: long bent tools
(helical grooves side by side) have boxes that meet while the tools are far
apart, so each skin is covered with small boxes, one per triangle and per
short piece of an edge, grown by twice what the surface or curve stands off
there, and none of one may meet one of the other
(`kangal_kernel::boolean::regions`; a tool inside another meets it too). Boxes
(`pattern/batches.rs`, `safe_box`) surely hold the tool (edges sampled and grown by what
their curve can bulge between samples; spheres and tori whole; plane,
cylinder and cone faces lie within the hull of their edges) and are grown by
1e-3 mm, so tools that touch or nearly touch meet. An operation therefore
only moves past operations whose regions are apart from its own, which
commute, and the tools of one batch are apart from each other: the batch is
one boolean with the tools side by side as one solid of several lumps
(`Solid::side_by_side`, face names concatenated). Instances that overlap or
touch each other stay in their order, in separate batches, exactly as the
sequential path applies them. Where three or more batches in a row add
material (a wheel of blades whose feet run into each other), their tools are
first united with each other, neighbours first, and the part meets the whole
once: a face several of them share is named after the first, as it is one by
one, and the growing part is not worked through again for every copy. When
the copies make no solid without the part between them (they touch along an
edge only), the batches are applied one by one. If a batch's boolean fails or leaves no
material, or a Keep-specifications tool cannot be made, the whole pattern is
applied again sequentially, so a failure is reported as before (same key,
same faces). Piece numbers are given by geometry after every boolean
(§3), so the names do not depend on the grouping; `tests/pattern_batches.rs`
builds the realistic parts both ways (`pattern::set_batching`) and checks
the same solid (volume, box, check) with every face, edge and vertex name at
the same place, and the same update errors. The order of faces and edges in
the solid may differ between the two paths; nothing reads that order, since
references hold names, not indices.

### Face names of instances

`FaceName` has `instance: Option<Instance>`, with
`Instance { of, number }`. A face of copy `n` is named
`{ feature: the pattern, role, element, piece, instance: { of: the feature
that made the original face, number: n } }`: `feature` is the pattern, so
picking a copy's face selects the pattern, the tree highlights its faces,
and a chamfer on such a face depends on the pattern (`users_of`); `of` keeps
the copies of `Pad.1\Side.1` and `Pocket.1\Side.1` apart. The original keeps
its names. A boolean then names pieces as usual (§3). Rectangular instance
numbers run along the first direction first: `n = 1 + i + j·N₁` (`i`, `j`
from 0); circular `n = 1 + k`, both with the object in the first row (Position of Object in Pattern, below); Mirror's copy is 2; a User Pattern's copies
follow the points of its sketch in element order.

Weak points: a copy of a copy (a mirror of a patterned body) keeps
only the last pattern and the face's own feature in its name, so copies of
different instances of the first pattern share names and are told apart by
piece (geometric order, §3); changing the first direction's count renumbers
the instances of the second row.

### Removed instances

Every pattern stores `skipped`: instance numbers (2 or more) that are not
made. The dialog has
the rows Instance (a number), Remove / Restore (a button) and Removed (the
list), so agents and the GUI set it alike. The command's overlay also lists
every instance but the original as a handle (`Overlay::handles`, in number
order): the view draws a ring at each (a filled point too while the instance
is made) and a click on one calls `Session::click_handle(index)` (journal
`ClickHandle`), which removes or restores that instance. `Document::check` refuses a stored number beyond the count.

### Update order and checks

`depends_on` of a pattern: its object features, the features its references
name (direction, axis, mirroring element) and a User Pattern's sketch.
`Document::check` also refuses objects that are not in the pattern's body and
skipped numbers out of range.

### User Pattern

`user_pattern`, the third member of the Patterns family. `UserPattern {
positions, anchor, objects, skipped, keep_specs }`: copy `1 + k` is the object
translated from the anchor to the `k`-th point element of the positions'
sketch, in element order, construction points included
(`pattern::user_points`). No turn. The anchor is a point
reference (a point, a vertex, a sketch point, a `Frame` origin); empty, it is
the object's centre of gravity (`pattern::position_of` / `centroid_of`: the
body's solid, or the objects' tools weighted by volume)
projected onto the sketch plane. An object without volume (dress-ups only)
has the centre of its box (`pattern::centre_of`). So a sketch on
the plane of the original's profile moves it in that plane. A point at the
anchor gives a copy on the original and is not made (`keep`). The count is
not stored: `Document::user_pattern_count` reads the sketch, so `check` does
not bound a removed number for it (a point deleted from the sketch later must
not make the file invalid). The dialog: Positions (`SelFilter::Sketch`,
active first), Anchor (`RefPoint`, optional with the note "the object's
position"), the object, Keep specifications, the instance rows. A sketch and
features selected before the start fill Positions and the object; the
selection is then not offered box by box. The positions' sketch depends on
nothing new: moving a point reruns the pattern (its key holds the sketch).

### Crown Definition

`CircPattern::crown: Crown { circles, mode, spacing, thickness,
radial_alignment }`, written only when not the default (one circle). Modes
`CircleSpacing` (the step is `spacing`) and `CrownThickness` (`thickness /
(circles − 1)`); with `SpacingThickness` the step is
`spacing` and the count follows, `floor(thickness / spacing) + 1` (the
thickness reaching the last circle; a small tolerance keeps an exact multiple
in), as Spacing & Length of a rectangular pattern. The dialog then shows the
spacing and the thickness, not the Circle(s) row. This rule is not measured. The radial direction runs from the axis to the centre of the
object's box, perpendicular to the axis; an object on the axis with more than
one circle is refused (`err_pattern_crown_on_axis`). Instance numbers: `1 + k +
c·n` for angular instance `k` on circle `c` (`n` angular instances), so the
first circle keeps the numbers of a pattern without crowns. Transform of
instance `(c, k)`: aligned, `translation(c·step·radial)` then the turn of `k`
steps; without radial alignment, the translation that takes the object's
centre to its turned and offset place (the instance keeps the original's
orientation; this also applies to the first circle).
The dialog adds a Crown Definition heading with its Parameters, Circle(s),
Circle spacing or Crown thickness and Radial alignment rows after the axial
rows. The instance count (`CircPattern::count`) is the product, at most 1000.

### Position of Object in Pattern

The tab of that name: the original need not be the first instance.
`PatternDirection::row` (Row in direction 1 / 2), `CircPattern::row` (Row in
angular direction) and `Crown::row` (Row in radial direction), each 1 to the
count of its direction, 1 by default and then not written. Instance `i` (0-based) of a direction lies `i − (row − 1)` steps
from the original, so the others are laid on both sides of it; a circular
row turns them both ways, a radial row puts circles inside and outside the
original's. Numbers: the cells run in grid order (first direction or
angular first, as above); the original's cell is instance 1 and the others
are 2, 3, .. in that order (`pattern::number_of`). A row past the count fails the pattern
(`err_pattern_row`); the dialog keeps it within the count as the count is
lowered. Rows are stored values, not parameters, and the Rotation angle
that turns the whole grid is in part-options.md §4.

### Keep specifications

`keep_specs` on Rectangular, Circular and User Pattern (a row "Keep
specifications"). It needs features as the object (`err_pattern_keep_specs_solid`
for the current solid), and on a User Pattern one feature only. Each instance of a Pad
or Pocket is not copied: its
tool is built again by `extrude::tool_moved`, the extrusion's own code with
the profile plane moved by the instance's motion and the limits resolved
there against the body at the pattern's place (the pattern's input). Up to
Next / Last probe from the moved profile, so a post over a stepped block
reaches a different face at each instance; Up to Plane / Surface use the
named plane or face, unbounded, as the original does (an inclined target
gives each instance its own length; a parallel one the same). A Shaft or
Groove has no limit and is copied; a Hole is drilled again at each place
(part-options.md §4). A failing instance fails the pattern with
the reason of the extrusion and the instance number (`#3`). Face names are
those of a copy (`FaceName::copied`), so later features find instances again.

### Explode (`Document::explode_pattern`, explode.rs)

Every instance but the first becomes features of its own and the pattern goes.
The listed features are pasted once for each copy (`paste_with`: their sketches
come along, links among them go to the copies of the same instance, formulas
are copied). A pasted sketch lies on the xy plane of a hidden axis system by
numbers (§18) equal to the original's frame moved by the copy's motion, so a
turned instance needs no other case; its projected elements stay as drawn.
Threads carried by the instances are copied with them. Faces named as a
pattern's instance (`FaceName::instance`) in later features and in the colours
get the names of the new features. Refused with the feature's name: a mirror
(no sketch draws the other hand), a pattern of the whole solid, a feature that
does not move with its sketch (a direction when the pattern turns, an axis or a
path outside the sketch, a nested pattern), a feature that lists the pattern.
OK updates the changed part once and refuses when a feature fails that did not,
or when the body's volume changes by more than 1e-6 of it: limits are found
anew at each place, as with Keep specifications.

## 14. Update engine

Code: `crates/kangal-model/src/{update.rs, build/}`,
`crates/kangal-core/src/session_update.rs`, `crates/kangal-app/src/update_diagnosis.rs`.
Tests: `session_update_tests.rs`, `app_update_tests.rs`, MCP
`an_agent_reads_and_answers_the_update_diagnosis`.

The update runs only what changed, and its result is the same as a full
rebuild.

### The dependency graph

The graph is the one §12 defines: the update order (`Document::update_order`)
with its edges (a feature after the one before it in its body, every
`depends_on` reference, the last feature of an operated body before its
boolean). It is computed **once per change of structure**: the document
keeps it (`update::OrderCache`, memory only, not in `DocState`) with the
structure it came from (per feature: id, body or not, `depends_on`, operated
body). A call compares the structure (linear, no sort) and returns the kept
order, so a changed value (a length, a sketch's geometry) costs no new
order; `precedes` uses the kept positions. A cloned document starts with the
clone of the kept order; a structure that differs computes it again.

### Keys (decision)

Each feature's result is stored under a **content key**, a 128-bit value
made in update order:

- the **definition key**: the feature's id, its name (failure messages name
  features) and everything its kind stores, written with `Debug` (every field;
  floats to the last bit, NaN as NaN). A sketch's kind holds its geometry and
  constraints, so they are in it. `hidden` and unknown file fields are left
  out (they do not change what the feature makes);
- for every feature in `depends_on`: that feature's key (a plane's or body's
  definition key; `missing` for an id not in the document), the body that
  shows it at this point (`Build::home`) and the key of that body's state at
  this point. A sketch on a face therefore reads the face's body as it is
  where the sketch updates; a boolean reads the operated body's final state;
- for a solid feature or boolean (not a sketch): the key of its own body's
  state just before it.

A body's state key starts as the body's definition key and becomes the key
of each feature applied in it (made or failed). A feature's result is a
function of what its key covers, so equal keys mean equal results, and a
changed feature gives every feature after it a new key **by construction**:
there are no dirty flags, no command says what it changed. Undo, redo and
"set a value back" find the earlier keys and run nothing.

A sketch whose projected or intersected elements the update moved is keyed,
for what follows it, by its definition **as moved** (the session writes the
moved sketch back into the document, sketch-projection.md). So the document as
written back (reached again by undo, redo or the same value typed again) has the
same keys, and the features after the sketch do not run again.

The key is two SipHash-1-3 runs (std's `DefaultHasher`, fixed keys, different
domain bytes) over the same words: 128 bits, no new dependency. Inputs are
not adversarial (the user's own part), so two different definitions give the
same key with probability about n²/2¹²⁹ for n stored results; that is the
accepted risk (comparing whole definitions would cost the memory of a second
copy of every feature). The hash may change between Rust releases: results
kept from one run to the next ([kept-geometry.md](kept-geometry.md)) are then
not found, and computed.

What a feature reads was checked by hand (`extrude`, `revolution`, `hole`,
`dress_up`, `pattern`, `transformation`, `body::combine`): the document's
definitions, the sketch planes and tools of the features it references
(`Build::planes`, `Build::tools`), their success (`Build::members`), the
body before it, and for a face support the body that shows the face. The
randomised test below checks the claim.

### What is cached, and the bound

`update::UpdateCache`, owned by the Session (never by the Document or the
file; kept for the next opening by
[kept-geometry.md](kept-geometry.md)):

- per feature key, the **step**: a sketch's plane or failure; a solid
  feature's or boolean's tool (where `Build::tools` keeps one), its body
  after it (an `Arc<Body>`, shared with the next feature's input) or its
  `Failure` (key and `Detail`);
- per body state key, the body's **shape** (solid, tessellated mesh, pick
  index), so an unchanged body is not tessellated again.

`build::build_cached(doc, cache)` walks the update order as `build` did and
replays each step into the `Build` (inputs, tools, members, planes,
absorbed, errors, details), so the `Build` is the one a full rebuild makes;
`build::build(doc)` is the same walk with an empty cache. **Bound**: at most
1024 steps and 32 shapes beyond those the latest update used; the least
recently used go first, never one of the latest update (a document bigger
than the bound keeps all its own results). The memory of a step is mostly
its body solid; consecutive steps share them through `Arc`.

The session counts the features it **ran** (`Session::update_runs`, MCP
`get_state.update.feature_runs`); a step taken from the cache is not
counted. Planes and body nodes are not features that run.

### Previews

Command previews (a feature being defined, the dress-up and pattern
previews) do not run the update: they apply the tentative feature to
`Build::input`, the body before it, which the cached update provides. The
dress-up and pattern dialogs keep their own one-entry cache (data plus the
input `Arc`, §11). They are **not folded in**: the tentative feature is not in the document, has no id or place in the update order, and its result is
not a step anyone after it reads; a second key scheme for it would buy
nothing over the `Arc` comparison. That comparison survives rebuilds that do not
touch the body before the feature (the step's `Arc` is the same).

### Manual update

Tools > Options, Update:
Automatic (the default) or Manual (`o_update`, `Options::manual_update`,
stored with the preferences as `"update": "automatic" | "manual"`).

- **Manual only defers the run.** `Session::refresh` compares the document
  with the one the build came from (`built_from`) as before; in Manual mode
  `Session::defer_update` decides whether the change may wait. It may when
  the document holds the same features in the same order with the same In
  Work Object and some feature's definition key (§14 keys) or deactivation
  differs. Then nothing runs, `cx.build` stays the last build (the view, the
  measures and the exports use it), and the session keeps the features **to
  update**: the changed ones and, again and again, their users
  (`users_of`), the solid features after a changed solid feature in its body
  and that body's boolean. A change nothing reads (a name, Hide / Show)
  changes no key: the ordinary refresh runs and the cached update runs
  nothing. A parameter change goes the same way: what it writes into
  features (formulas) changes their keys, and a feature whose formula it
    breaks or mends (it fails where it stands, without its definition
  changing) is marked too; it does not update at once.
- **Update** (`update`, Ctrl+U, a button in the quick access bar, Edit >
  Update) runs the ordinary cached update (`build_cached`) with whatever
  waited, and the marks go. It is greyed out, with the reason
  `search_why_up_to_date`, while nothing waits (always in Automatic mode).
- **Structure updates at once.** A feature added, deleted or moved, a new
  In Work Object: the update runs at once, with everything marked (a new
  sketch needs its plane, a new feature its input).
- **Undo** back to the built state finds the document equal to the build
  and clears the marks; Redo marks again. Switching to Automatic updates on
  the next refresh.
- **Not updated is allowed**: Save writes the definitions (the
  file reads back up to date), Export and Measure use the last built shape.
- **Tree:** a to-update feature's icon gets an amber mark with a circular
  arrow (`tree_icons::Marks::to_update`) and the row's tooltip says so
  (`tree_to_update`). A failed feature keeps the red mark.
- **MCP:** `get_state.needs_update` and `get_state.to_update` (names in tree
  order); agents run the command `update`.

Chosen differences from the usual way: an added feature updates everything and there is no local update of one feature.

### The update stops at a failure

The update stops at the first feature that fails (the usual way, measured on a reference program: the valid pad after an open-profile pad stays not up to date, and the body's volume stays at the block's). The update
here does the same, as one rule for every kind (`build::build_in`):

- a feature **fails** when its step gives no result: an error with no
  result kept. A solid made with something left out (a note, the result
  kept) and a sketch whose lost links keep their last geometry
  (`err_p3d_lost`) do not stop anything;
- a failure **stops its body**;
- a feature is **not updated** (`Build::not_updated`) when it is in a
  stopped body, when it reads (`depends_on`) a failed or not updated
  feature or a stopped body, when a feature it reads lies in a stopped
  body (`Build::home`), or when it is a boolean whose operated body
  stopped. A not updated feature stops its body in turn. It
  runs nothing and has no result: the body shows the result of its last
  good feature;
- a feature left out for a broken formula fails where it stands: what
  comes after it in its body, and what reads it, are not updated;
- what reads none of that still updates: another body, a geometrical set
  on the origin planes, a sketch on a plane.

A not updated feature is not a failure: Update Diagnosis lists the failures
only, the tree draws the amber "to update" mark on it (the mark of manual update) with the tooltip
`tree_not_updated`, and MCP has `not_updated` on its tree row and
`not_updated_features` in `get_state`. When the failure is fixed (Edit,
Deactivate, Isolate, Delete, or any edit), the next update reaches the
features after it; a failure further on is then listed. The rule is a function of the document, so the
incremental update and a full build agree on it.

The message `err_upstream` ("An input failed" below) is only reached by a
feature whose reference is missing or ambiguous for another reason.

### Failures and Update Diagnosis

A failed feature keeps the body as it was before it and stops the update
there (above); the tree marks it. **Update
Diagnosis** (`update_diagnosis`, Tools menu, tool search, tool library):
a window listing each failed feature, in tree order, with the reason
(`Failure` and `Detail`, written in the session's language when shown), a
line saying that the update stopped there when features wait, and the
buttons in this order: Edit... (closes the window and redefines the
selected feature; a sketch opens in the Sketcher), Deactivate (the ordinary
Deactivate), Isolate (a sketch whose projected or intersected
elements follow 3D geometry keeps them as ordinary geometry, one undo step;
offered only for such a sketch) and Delete (the ordinary Delete with its rules and dependents, one
undo step; the window keeps the failures left and closes when none is),
then Close. The command is greyed out, with the reason
`search_why_no_failures`, while nothing has failed. The window does not isolate
a surface result into a datum. What the buttons change
is journaled so a macro replays it: Delete and Deactivate as the click that
selects the feature and the ordinary command, Edit as `Activate`, Isolate
as its own step `{"step":"isolate","feature":N}`.

Rules (`Session::note_failures`, after every refresh):

- it opens when the failed features include one that was not failed after
  the last action that could open it (the known set; on an update error it opens by itself);
- never while a command runs (a dialog's preview changes no build; a
  sticky command's commit waits for the command to end) or in the Sketcher
  (it opens once the sketch is left);
- never twice for the same unchanged failures: Close keeps the known set;
- reading a file (or New) empties the known set, so a file with a failing
  feature opens it at once;
- while it is open its rows follow the failures.

It is Session state (`Session::update_diagnosis`, `diagnosis_rows`,
`diagnosis_select / edit / deactivate / isolate / delete / close`), so the
window and MCP see the same thing: `get_state` has `failed_features` and
`not_updated_features` (always) and `update_diagnosis` (rows with
`isolatable`, selected) while it is open; the MCP tool `update_diagnosis`
opens, edits, deactivates, isolates, deletes and closes.

### An unsolved sketch

A sketch is solved by the Sketcher while it is edited; outside it, its
constraints change without the user looking at it: a formula or a
parameter edit moves a dimension (`Document::apply_relations`,
`set_param_value`), the update moves projected elements
(`projection::update`). Each of these solves the sketch and, when the
solve fails, writes nothing back (`constrain::solve`): the stored
dimension values follow the relation (the relation is the truth), the
geometry keeps its last solved state.

The update then decides (an inconsistent or over-constrained
sketch after an update is an update error on the sketch). The sketch step of the build solves a copy
of the sketch as it stands (`constrain::unsolved`, with its linked
elements as the update moved them); when the status is `Inconsistent`
(conflicting values, an element that would collapse, no convergence) the
sketch fails with `err_sketch_unsolved`, its detail naming the conflicting
constraints as MCP and the tree name them (`Radius.5; Radius.7`; the
blamed elements when no constraint is named), and `Build::unsolved` keeps
what the solve blamed. Its plane is still given (the Sketcher, measures),
but the update stops at it: every feature that reads its profile or points
(Pad, Pocket, Shaft, Groove, Hole, User Pattern positions, a reference to a
sketch element) and what follows in its body are not updated. An
over-constrained sketch (status `Over`: every constraint can be met but
some repeat others, purple in the Sketcher) fails the same way, with
`err_sketch_over` naming the redundant constraints (checked, whose
update fails on a line with two lengths, equal or not).

Only a repeated dimension fails it, judged by the
constraints written rather than by the numbers (`constrain::repeated_dimensions`,
checked):

- Repeated geometric constraints alone update: for example, a point both
  fixed and coincident with the origin. The Sketcher still shows them purple.
- An angle repeats others only when explicit direction constraints already
  tie its two lines. Those constraints are horizontal, vertical, parallel,
  perpendicular, a line on a line or an axis, a fixed line, or another angle.
  A horizontal and a vertical line with an angle between them fail. The same
  angle updates when the first line is held horizontal only by its points
  (from the origin, its end on the H axis).
- A distance between two lines counts as one equation: the parallelism it
  brings does not repeat one the lines already have. Two vertical lines with
  a distance between them update, also with a Parallelism beside the distance.
  The usual offset command removes that Parallelism; OpenKangal's does not add
  it.
- Any other dimension fails when the solve finds it redundant.

Nothing is stored: the state is derived from the document at every update
(cached with the sketch's key), so undo / redo, save / reopen and journal
replay give it back, and removing the cause (the formula changed back, the
conflicting dimension deleted in the Sketcher) clears it. In manual update
mode the value follows at once and the error appears at Update. Edit in
Update Diagnosis opens the sketch, where the Sketcher shows the conflict in
red as today. MCP: the sketch's tree row carries `update_error` and
`unsolved` (`conflicting` constraint names, `elements`).

### An input failed

The update stops at a failure (above), so a feature after a failure is not
updated rather than failed; this message is given where a reference is missing
for another reason.

A feature that fails only because an earlier one did says so and names it
(`build::input_failure`): a feature that finds no material in its body
(Pocket, Groove, Hole, Chamfer, Edge Fillet, patterns, transformations,
Remove / Intersect, Up to next) while an earlier solid feature of that
body failed; a boolean whose operated body has no material because one of
its features failed; a lost reference or a failed input while one of the
features it refers to failed. They report `err_upstream` ("An input of
this feature failed to update") with the failed features as detail (those
that failed for their own reason, not the ones that only report a failed
input themselves), instead of "pad or shaft something first".

### Correctness and work, tested

- After random edits (fixed seeds, a small LCG: change a radius dimension,
  a pad's or pocket's length, a pattern's count, a new pattern, delete,
  undo, redo, a new body with a block added to or removed from PartBody, a
  boss sketched on a face, a new pocket) the incremental `Build` equals a
  fresh `build` after every step: errors and details, members, planes,
  inputs, tools, bodies, absorbed, shapes (solid, face names, mesh).
- Counting, on PartBody with 30 features (a block and 14 sketch + pocket
  pairs): changing the last pocket runs 1 feature; changing the pad runs 15
  (the pad and the 14 pockets, not the sketches on the xy plane); undo then
  redo runs 0; setting the value back runs 0; Hide/Show runs 0. An edit of
  Body.2's pad runs 1 feature, after Add.1 joins the bodies 2 (the pad and
  Add.1), and the last PartBody pocket before Add.1 then reruns Add.1 too.
- The bound, the order cache and the keys have their own tests.

### Not built

- The window lists failures only; it is not offered for features that need an update in manual mode.

## 15. Tree operations

Code: `crates/kangal-model/src/tree_ops.rs`, `crates/kangal-core/src/session_tree.rs`,
`crates/kangal-cmd-general/src/commands/tree_ops.rs`,
`crates/kangal-app/src/parents_children.rs`. Tests: `session_tree_tests.rs`,
`session_update_tests.rs`, `app_tree_ops_tests.rs`, MCP
`an_agent_reorders_deactivates_and_pastes`.

The specification-tree operations on features: Define In Work
Object on any feature, Reorder, Deactivate / Activate, Parents/Children,
Cut / Copy / Paste, Delete with dependents and Rename. Every operation that
changes the document is one undo step and goes through a Session entry
point (`run`, the dialog events), so the journal records and replays it.

### Dragging in the tree (`session/tree_drop.rs`)

A feature row dragged onto another one moves after it, as Reorder does; with Ctrl a
copy goes into the body or set of the row it is dropped on. A line under the row (a
frame for a copy) and a note beside the cursor say what happens, or why it cannot be
done, before the button is let go; Esc gives up. The session carries out the ordinary
commands, so refusals, the undo step and the journal are theirs. While the block
editor is open a drag still carries the feature to it.

### In Work Object on a feature (decision)

`DocState::in_work` may name a **feature of a body** as well as a body. The last feature of a body stands for the body and is stored as the
body (`Document::set_in_work`), so a stored feature is always one in the
middle of a body (`Document::in_work_feature`).

- The features after it in its body are **not applied**, and so is every
  feature that depends on one of them (`Document::after_in_work_features`,
  `Build::not_applied`). The body shows its state at the in-work feature;
  a boolean operating that body takes that state. Not applied is not a
  failure: the tree draws them greyed (dimmed, in italics), Update
  Diagnosis does not open.
- New features go right after it and become the In Work Object
  (`Document::add_to`, `insertion_index`); so does Paste. A boolean goes
  to its target's insertion point.
- Deleting the in-work feature makes the feature before it (or the body)
  the In Work Object.
- The tree underlines the in-work feature, also with one body.

The engine needs nothing new: the update runs on the document **without**
the features that are not applied (`build::build_cached` filters them out),
so the features before the in-work feature keep their keys, and moving the
In Work Object back to the end gives every later feature the key it had:
0 features run when the cache has them (test). The session rebuilds when
the features **or** `in_work` changed.

### Reorder

`reorder` (tree context menu "Reorder..."): a dialog with the box
Feature (`f_reorder_feature`), the box After (`f_reorder_after`: a feature,
or a body to put it first) and the note `f_reorder_state`. Within its body
or into another body. `Document::plan_reorder` tries the move on a copy
and refuses with a reason:

- a body, a plane: `err_reorder_kind`; the feature itself as After:
  `err_reorder_self`;
- a sketch absorbed under its feature (a pad's profile, a hole's
  positioning sketch): `err_reorder_absorbed`. The sketch moves with its
  feature when only that feature consumes it; a free sketch moves on its
  own. A consumed sketch picked as After stands for its feature;
- a move that would put the feature before something it depends on
  (`err_reorder_before_parent`, naming the parent) or after something that
  depends on it (`err_reorder_after_child`, naming the child): the move
  makes a reference cycle in the update order (`depends_on`, the section
  chain). Across bodies a reference to a feature of another body is not a
  cycle and is allowed;
- a boolean into another body (`err_reorder_boolean`: redefine it);
  a pattern's objects out of the pattern's body (`err_reorder_invalid`,
  `Document::check` on the copy).



### Deactivate / Activate

`deactivate`, `activate` (tree context menu; "Deactivate" also in the Update
Diagnosis window beside Edit and Delete). A deactivated feature carries
`deactivated: true` (written only when set) and the update
skips it as if it were absent (it is left out of the filtered document, so
what refers to it reads it as missing: `missing_key` in its key, which keeps
the cache sound). A deactivated feature is not a failure. Mark in the tree:
the **name struck through and dimmed** (chosen over a "( )" overlay: the
tree has no icons yet). With no active children the command deactivates at
once; otherwise its dialog lists them (`f_deact_children`) with the check
box "Deactivate all children" (`f_deact_all`, on). With it off the children
stay active and fail with `err_ref_missing` (Update Diagnosis shows them).
Activate mirrors it with the deactivated parents (`f_act_parents`, "Activate
all parents", on) and the deactivated children
(`f_act_children`, "Activate all children", on; `Document::
activation_children`): with neither the command works at once. Sketches and solid features can be deactivated, bodies
and planes not.

### Delete with dependents

When a deleted feature has children, `delete` opens the Delete dialog:
the objects, the children (`f_delete_children`) and "Delete all children"
(`f_delete_all`, on). With it off the children stay with a **broken
reference** (`Document::delete_with`) and fail with `err_ref_missing`. No
dialog when nothing depends on it. What a feature owns goes with it either
way (a body's features and the boolean that operates it, a hole's
positioning sketch). The Update Diagnosis Delete goes through the same
dialog.

**Dress-ups that also hold other edges.** With "Delete all
children" on, a dress-up (Edge Fillet, Chamfer) that depends on a deleted
feature and also on a feature that stays is **kept** (`Document::delete_kept`,
a fixed point over the cascade); the dialog lists it under
`f_delete_kept` ("Kept, losing the deleted edges"), not among the children,
and opens for it even when there are no children. `Document::delete_targets`
drops from such a dress-up the edges and faces whose names involve a
deleted feature. One that would lose all of them (only a root edge between
the deleted pad and a remaining face) keeps them and fails at update with
`err_dress_up_edges_lost` (the same message when a dress-up's every object
names a deactivated or missing feature). A dress-up whose edges all lie on
deleted features goes with them as before. One undo step brings everything
back.

A broken reference is stored as the id of the feature that is gone: an id
below `next_id` that no feature has. `Document::check` accepts it; an id never
given out (`>= next_id`) is refused.

### Cut / Copy / Paste ("As specified in Part document")

`copy` (Ctrl+C), `cut` (Ctrl+X), `paste` (Ctrl+V): Edit menu, tree context
menu, the shortcut table. Copy takes the selected sketches and solid
features (bodies, planes and boolean features are left out), each
sketch-based feature with the sketch it consumes, their graphic properties
and face overrides (`Document::copy`, `tree_ops::Clipboard`). The clipboard
is the **workspace's**, shared by the open documents and kept by New, Open
and Close (workspace.md); it is not the system clipboard.

Paste (`Document::paste`) inserts copies at the insertion point of the
selected object's body (else the In Work Object's), with new ids and new
names (`Pad.3`; a renamed feature gets its kind's next name). References
inside the copied set go to the copies; a reference outside it is kept
when its feature comes before the place of the paste in the update order
(or is a plane), else it becomes broken (`tree_ops::BROKEN`, id 0) and the
copy fails at update. Cut is Copy, then Delete of what was copied with the
rules above (the dialog when something else depends on it).

**Bodies.** A selected body is copied whole
(`Document::copy_set`): the body, then its features in order, a boolean
among them only when the body it operates is copied too; a feature of a
copied body is taken with it, not on its own. The clipboard holds the
loose features first, then the bodies (`Clipboard::bodies_start`). Paste
inserts the loose ones as above and appends each copied body after
everything else as a new body (`Body.3`; PartBody counts as the first),
whatever is selected; a body copy's references outside the copied set are
kept in the same document (what it read is still there, before it), and
broken in another one. An operated body pasted alone is standalone (the
boolean that absorbed it was not copied). Cut of a body deletes the body
with its features (`Document::cut_set`); PartBody cannot be cut.

**Formulas.** Copy takes the relations that drive numbers of the copied
features (`Document::relations_on`, `Clipboard::relations`). A paste in the
same document gives the copies new relations (`Formula.N`,
`Document::paste_relations`): a reference to a copied feature's number
becomes the copy's, the others (user parameters, features not copied) stay,
so a pasted copy of the parametric plate follows the parameters like the
original. Into another document no relation is carried (the user parameters
they read are the other document's).

### Parents / Children

`parents_children` (context menu "Parents/Children..."): a read-only
session window (`Session::parents_children`), not recorded in the journal.
The selected feature in the middle, its parents left (`Document::parents`:
its `depends_on`: the sketch of a sketch-based feature, a sketch's support,
pattern objects, a boolean's operated body, references) and its children
right (`Document::children`), as boxes joined by lines; a double-click on a
box puts it in the middle (`parents_children_center`). MCP: tree rows carry
`parents` and `children`, and `get_state.parents_children` while the window
is open.

### Rename

The context menu entry "Rename" opens Properties with the keyboard in its
Name row (`Cx::field_focus`). F2 stays the tool library's key; no slow
double-click.

**Names are not in the update key.** The definition key does not hold the
name: nothing a feature makes depends on it (face names use
ids). Failure details keep the feature's id with the name
(`Word::Face`, `Word::Feature`) and are given the names of the moment when
the update replays them (`Detail::with_names`). A rename runs 0 features
(test).

### Not built

- The system clipboard; copying boolean features on their own. Paste Special:
  [paste-special.md](paste-special.md). Pasting between documents:
  [workspace.md](workspace.md).
- A feature after a mid-body In Work Object is redefined against the body
  at the In Work Object, not at its own place.

**Replace** (`replace.rs`, `Document::replace_element`) puts another element in
the place of one, wherever features refer to it. A link is replaced as a whole
in the form it is stored in (`links::Swap`): a plane or a face under a sketch, a
face name in a shell, a sketch as a profile. An element that fits no such place
is refused with the name of the feature. Two sketches number their curves on
their own, so a number kept by a feature (a shaft's axis, one outline of a pad)
or carried by a face (a fillet on one edge) counts as the same curve only when
kind, role, neighbours, direction and side in the drawing agree
(`links/same_curves.rs`); else Replace, and a template's input, are refused with
the feature's name. The new element and what it is made
from keep referring to the old one, so a cycle can only come from elsewhere and
is refused. A sketch or a reference element drawn later in the body than the
feature that is to use it moves in front of that feature, with those it is made
from (`brought_before`); one that stands on a later solid cannot. Delete lists the **exclusive parents** of what is deleted (sketches,
reference elements, curves and surfaces that nothing else uses) and deletes
them when the box is checked; it is off, as a drawn sketch is worth keeping.

## 16. Geometrical sets and reference elements

Code: `crates/kangal-model/src/{reference/, doc/, build/}`,
`crates/kangal-cmd-part/src/commands/reference.rs`,
`crates/kangal-app/src/viewport/elements.rs`. Tests: `session_reference_tests.rs`,
`app_reference_tests.rs`, MCP
`an_agent_builds_reference_elements_in_a_geometrical_set`.

Reference elements, kept measures, sketches that belong to no solid, and
wireframe and surface features need a container that is not a body; another
feature kind (a curve, a surface) only adds a `FeatureKind` and its
resolution.

### The container (decision)

A **Geometrical Set** (`FeatureKind::GeometricalSet`, named `Geometrical
Set.1`) is a second kind of **container** beside the body, stored like one
(§12): a node in the flat feature list whose members are the features after
it up to the next container (`Document::container_of`, `members`,
`section_end`). `body_of` is now "the container, when it is a body": `None`
for a set and its members, so every solid rule keeps its meaning. A set holds
sketches and reference elements, produces no solid, is never an operand of a
boolean and cannot hold a solid feature (`Document::check`:
`chk_solid_in_set`; Reorder: `err_reorder_into_set`; Paste:
`err_paste_into_set`). A new set goes after the other containers (the end of
the list), like a body.

**Nested sets.** A set may sit in another set:
`GeometricalSet { father: Option<FeatureId> }` names the set it is in
(`None`: the part). The list stays flat: a nested set is still a container
of its own section, and only `father` says where the tree shows it
(`Document::tree` puts a set's members, then its child sets, one level
deeper). Hiding a set hides what its nested sets hold (`hidden_in_set`
walks the fathers), deleting one deletes its nested sets, and `check`
refuses a father that is not a set, the set itself or a loop
(`chk_set_father`). Only a set can be a father; a body is not. Insert > Geometrical Set opens a dialog
(`commands/geometrical_set.rs`): Name; Father (a box, the set in work by
default; empty: the part); Features (several, the selection before the tool
by default; sketches, reference elements, surfaces, curves and sets). OK
makes the set, moves the features to the end of its section (a set moves by
its `father`), makes it the In Work Object and selects it, in one undo step
(`Document::{add_set_in, move_into_set, movable_into}`). A click that does
not fit says why in the note row; an empty box is never an error. Reorder does
not move a set into another set, and there are no Ordered Geometrical Sets.

**One placement rule.** `Document::add` asks `home_of` where a new
feature goes, and every command adds through it: a container after the
others; an axis system under the Axis Systems node (§18); a surface, curve
or point result into the set in work (nested or not), else the last set,
else a new one; a solid feature into the body in work, else the main body;
a sketch, a reference element or a kept measure into the In Work Object.
Surface results do not go into the body in work: bodies are not hybrid (open-bodies.md §6).

**Update order.** A body's section is its history (each member after the one
before it, §12). A set is **not** ordered by history: the chain stops at a
set node, and a member follows only what it depends on. That keeps the order
acyclic when a plane made early in a set is used by a sketch of PartBody
whose pad a later plane of the set is built on.

### In Work Object

Define In Work Object accepts a set (a member of a set stands for the set).
`Document::in_work_container` is the set or body in work; `in_work_body` is
`None` while a set is in work.

- **Set in work**: new reference elements and sketches are appended to it.
- **Body in work**: a new reference element goes into the body, after the
  in-work feature, like any feature (§15): a plane in
  a body is part of its history and can be not applied.
- **A nested set in work** takes new elements like a top-level one.
- **Solid features** (every command with `Command::needs_body`: Pad, Pocket,
  Shaft, Groove, Hole, the dress-ups, transformations, patterns, booleans) do
  not start while a set is in work: the notice `err_in_work_set` tells the
  user to make a body the In Work Object. Redefining one is not refused.
- The tree underlines the in-work container once the part has more than one
  container (bodies and sets).

### Reference elements

`FeatureKind::RefPoint(PointDef)`, `RefLine(LineDef)`, `RefPlane(PlaneDef)`
(`reference.rs`), named `Point.N`, `Line.N`, `Plane.N`. Each stores its
**definition**: references (`doc::Reference`: a reference feature or origin
plane by id, a face, edge or vertex by stable name, a sketch point or line)
and values. Its geometry (`Resolved`: a point; a finite line's two ends; a
plane's origin and axes) is never stored: the update resolves it.

| Element | Types |
|---|---|
| Point | Coordinates (from the origin or a reference point), On curve (straight or circular edge, reference line, sketch line / circle / arc: distance or ratio from the start, Reverse), On plane (H, V along the plane's axes from the projection of the origin or a reference point), Circle / Sphere center (circular or elliptic edge, sketch circle or arc, cylindrical face: its frame origin on the axis, spherical face), Between (ratio, Middle Point, Reverse), Tangent on curve (a circle or arc and a direction; Second solution), On surface (a plane or curved face, optional direction and reference point, Length) |
| Line | every type with Start and End: Length type (Length, Infinite, Infinite Start Point, Infinite End Point; an infinite side reaches `INFINITE_LINE_REACH`, 100 000 mm) and Mirrored extent (End on both sides); Point-Point (Start, End extend beyond the points), Point-Direction (a line, an edge, a plane's normal, an axis; Start, End, Reverse), Normal to surface (a plane or any face; Start, End, Reverse), Angle/Normal to curve (curve, optional support plane, point, Angle, Normal to Curve), Tangent to curve (mono-tangent at a point), Bisecting (two lines, optional point, Solution 2), Tangent to two curves (two circles or arcs, or one and a point; Solution 1 to 4) |
| Plane | Offset from plane (Reverse), Parallel through point, Angle/Normal to plane (axis, reference plane, angle; Normal to Plane sets 90 deg), Through three points, Through two lines (through the first, parallel to the second; through both when coplanar), Through point and line, Tangent to surface (a surface and a point; [up-to-surface.md](up-to-surface.md) §5), Normal to curve (curve, optional point), Equation (A, B, C, D, optional point), Mean through points (three or more points in one box), Through planar curve (a whole sketch, a circle or arc: its plane with the origin at the centre, or planar edges fitted; a straight curve gives `err_plane_curve_straight`, a curve off one plane `err_plane_curve_not_planar`) |

A plane's frame follows from its definition (an offset keeps its reference's
axes; three points: origin at the first, x towards the second), so a sketch
on it has a stable frame.

The modes that work from curves and surfaces:

- Curves are straight (an edge, a reference line, a sketch line) or circular
  (an edge, a sketch circle or arc). A point given for a curve is projected
  onto it and must fall within its ends (`err_point_off_curve`).
- Tangent on curve: on a circle the tangent runs along the direction (made
  to lie in the circle's plane) where the radius is normal to it, at two
  opposite points; `other` takes the second, an arc keeps only those within
  it, a straight curve or a direction normal to the circle has none
  (`err_point_no_tangent`). The Curve box refuses a straight curve at the
  click, and the note says why (`err_point_tangent_straight`).
- A curve box takes a whole sketch (a click on it in the tree) as its one
  curve: the only line, circle or arc of its profile, stored as that sketch
  element. A sketch of no curve or of several is refused at the click with
  the reason (`err_ref_sketch_no_curve`, `err_ref_sketch_curves`).
- On surface: from the reference point's projection, along the direction
  in the tangent plane there (default its x axis), by Length; on a curved
  face the result is projected back onto the face, so it is a straight
  distance in the tangent plane, not the geodesic one.
- Angle/Normal to curve: the tangent turned by Angle about the support's
  normal (a circle's own plane by default; a straight curve needs a
  support, `err_line_support`). Tangent to curve is the mono-tangent. Bisecting: through the given point, else where the
  lines meet (skew lines: `err_line_bisect_skew`) or midway between
  parallel ones; solution 1 along `d1 + d2`, solution 2 along `d1 - d2`.
- Tangent to two curves (`bitangent.rs`): circles or arcs in one plane, a
  point standing for a circle without a radius. A line with the unit normal
  `n` touches both when `n . (c2 - c1) = r1 - s r2`: `s = 1` with both on one
  side of it (an open belt), `s = -1` with it between them (a crossed one),
  and `n` to either side of the line of the centres, so up to four. Those
  whose places lie off an arc do not count. Start and End extend it beyond
  its two places, as Point-Point. Refused in words: no circle at all, other
  curves, not in one plane, none of the kind (`err_line_tangent_*`).
- Normal to surface, Tangent to surface and On surface take every face
  (`SelFilter::AnySurface`); on a free-form one the nearest place found
  counts, and where it comes to a point there is no normal
  (`err_plane_tangent_point`).
- Normal to curve and Equation build their x axis from the normal (the
  first of world z, y, x not along it). An Equation plane parallel to a
    standard plane takes that plane's axes instead: H
  along X for a normal along z, Y along x, Z along y; a sketch on
  `0x + 0y + 1z = 28` is drawn as on the xy plane. Mean through points: centroid and
  least-spread direction of the points' scatter matrix (Jacobi), the
  normal turned to follow the points' order round the centroid; fewer than
  three points or all on one line is `err_plane_mean_points`. Its box is
  the first selection box that holds several objects in a reference
  dialog: a pick adds, a pick of a held object takes it out, the box shows
  the count.
- New numbers are parameters: On surface `Length`, Angle/Normal to curve
  `Angle`, Equation `A`, `B`, `C`, `D`, and Start / End of the new lines.

### Resolution, shared

One resolver (`reference::Resolver`) turns references into geometry. The
places that took a plane, a direction, an axis or a point read a feature
through **one function**, `reference::feature_geometry(doc, built, id)` (an
origin plane, or a resolved element from `Build::refs`); no command has code
of its own for it:

- sketch supports and up-to-plane limits (`Support::Plane` now names any
  plane feature: `build::support_plane`, `update_support`,
  `extrude::target_plane`): a sketch on a reference plane; Pad, Pocket and
  Hole up to one;
- `transformation::resolve` and `item_geometry` (`Reference::Plane(id)`
  names any reference feature; the variant name is kept for the file
  format): Translation direction, Rotation axis, Symmetry element, Mirror
  element, pattern directions and axes;
- `Cx::plane_of` (Normal View, the view's plane hit), Measure
  (`measure::element_of`);
- Shaft / Groove: `Revolution::axis_line`, a reference line as the axis (it
  must lie in the sketch plane: `err_axis_not_in_plane`).

A Pad's or Pocket's direction (§2) may be a reference line.

Selection boxes: `SelFilter::{RefPoint, RefCurve, RefCenter, RefLine}` and
the existing `Plane` and `Direction` decide what a box takes
(`reference::accepts`: the same resolver on the final model). The User
Selection Filter treats a point as a point, a line as a curve and a plane as
a surface.

### Dependencies and update

`depends_on` lists every feature a definition names (faces, edges and
vertices by the features that made their faces). A reference element is a
feature of the update like any other (`Step::Reference`): its key holds its
definition, the keys of what it names and the state of the body that holds
a named face at its place in the update order (as for a sketch on a face,
§14), so it reruns when that changes, and only what depends on it reruns
after it. Sub-elements are looked up in that body **as it is at the
element's place**: for an element in a body, the body just before it; for
an element in a set, the body as far as the update has got (its final solid
when the body uses nothing of the set). A lost reference fails with its
reason (`err_ref_missing`, `err_ref_not_plane`, ...) and Update Diagnosis
shows it.

Cycles cannot be made: the dialog tries the definition on a copy of the
document and refuses one that would put the element in a cycle
(`err_ref_cycle`: a plane on the face of a pad sketched on that plane) or
that names the element itself (`err_ref_self`).

### Dialogs

One dialog type, `RefCommand` (`ref_point`, `ref_line`, `ref_plane`; Insert
menu and the REFERENCE ribbon group; Insert Geometrical Set in the BODIES
group). The type row first (`f_pt_type`, `f_ln_type`, `f_pl_type`), then
only the boxes and values of that type; boxes of the same name keep what
they hold across a change of type. Elements selected before the tool starts
fill the boxes when they fit one type (the first type, in list order, whose
boxes take every selected item: two points then Line give Point-Point; a
plane and a point then Plane give Parallel through point). An empty box is
never an error: the note row `f_ref_state` says what is still to select, or
why the values make no element, and OK is refused with the reason. The
preview is the element: a plane's patch sized to the part (a mesh drawn
through the model), a line, a point (the overlay). Double-click in the tree
or the view redefines it; one undo step per OK.

### Tree operations (§15 with the new container)

- Hide/Show on a set hides its members (`Document::hidden_in_set`); their
  own flags stay.
- Delete: a set takes its members with it; an element with children opens
  the Delete dialog; deleting a body never touches a set.
- Reorder: an element or a free sketch moves between sets and bodies (the
  set as After: first in it); a solid feature into a set is refused; a
  sketch of a set used by a pad of a body is not absorbed (it stays in its
  set in the tree and moves on its own).
- Deactivate: elements can be deactivated (their children are offered),
  sets and bodies not.
- Copy / Paste: elements are copied (references inside the copied set go to
  the copies); Paste goes into the selected object's container, refused for
  solid features into a set.
- Properties: name; lines and planes have line colour, thickness and type; a
  point has its colour; a set has a name only.

### Display

`Visible::elements` (`ShownElement`: the resolved geometry, a plane's four
corners sized to the part, the line look) is drawn by the window over the
scene, depth-tested against the solids (renderer.md §8: a point
behind a face is hidden, a line or a plane's frame is cut where a face hides
it; selected and pre-highlighted elements stay visible): a point as a cross, a line with end marks, a plane as a frame;
pre-highlighted under the cursor with its name beside it; pickable in the
view (points and lines first, a plane's frame when nothing else is under the
cursor) and in the tree. MCP `get_state` lists `geometrical_sets` and, for
each element's tree row, its definition and `geometry`.

### Chosen differences from the usual way

- An element of a set that names a face of a body reads that body at the
  element's place in the update order; not from the body's result.
- Redefining is checked against the final model (the preview), the update
  against the element's place.
- A point on a curve stays between its ends; it is not extrapolated.

### Geometry features

A feature whose result is a sheet, a wire or points (Extract, for one;
[open-bodies.md](open-bodies.md) §6) is a **geometry
feature** (`FeatureKind::is_geometry_feature`). It lies in a set, never in a
body: it is added to the set in work, else the last set, else a new one;
`check` refuses one in a body (`chk_geometry_in_body`), Reorder and Paste
refuse moving one into a body. Its result is shown and picked like a solid's
(a `Shape` keyed by the feature) and hidden with its set.

### Not built

Moving a set into another set by Reorder, Ordered Geometrical Sets, drawing
with depth.

## 17. Projected and intersected sketch elements

A sketch's elements made by Project 3D Elements, Intersect 3D Elements and
by snapping to the solid follow 3D geometry: they are stored with a link to
their source (`Sketch::links`), recomputed by the sketch's
update step at its place in the update order, fixed for the solver, and the
sketch depends on the features that own the sources (update order,
Parents/Children, Delete with children). A lost source keeps the element
where it was and fails the sketch (`err_p3d_lost`) while its plane is still
given. Storage, resolution, update, the dialog and snapping are in
[sketch-projection.md](sketch-projection.md).

## 18. Axis systems and frame references

Insert > Axis System, type Standard (`axis_system`, REFERENCE group,
`FeatureKind::AxisSystem(AxisSystemDef::Standard { origin, x, y, z, reversed
})`). A reference element like Point, Line and Plane (§16):
it takes the tree operations, Properties, the update and its failure
reasons from the shared machinery (`RefCommand` with `Kind::AxisSystem`,
`Resolver::axis_system`).

**Where it goes.** A new axis system goes under the part's **Axis Systems**
node whatever is in work, and the In Work Object stays. The node is a
feature (`FeatureKind::AxisSystems`, named `Axis Systems`) made with the
first axis system, before the first body or set; its section (up to the
first container) holds the axis systems. The tree shows it at the part's
level with the axis systems under it; hiding it hides them; deleting it
deletes them.

### Definition (decision)

Every box is optional. The origin is a point reference, else the part
origin. The axes are directions (`SelFilter::Direction`: a line, a straight
edge, a sketch line, a plane's normal, a face's axis, an axis of another
system or of the part origin), each reversed first when asked. Completion
(`reference::complete_axes`): the first given axis in X, Y, Z order is kept;
the next given one (Y after X, else Z; after Y, Z else X) is made
perpendicular to it in the plane of the two; with only one given, the part
axis that follows it (Y after X, ...) is used unless nearly parallel (then
the one after); the third axis is the right-handed product (`z = x × y`,
`x = y × z`, `y = z × x`). With none the axes are the part's. When all three
are given the third must agree with the product: against it is left-handed
(`err_axis_left_handed`), off it by more than 1e-6 is
`err_axis_not_orthogonal`. A Reverse on an axis that is not given flips the
completed axis; the result must stay right-handed. Parallel axes:
`err_axis_parallel`; a zero direction: `err_axis_degenerate`. Left-handed
systems and Set as current are not offered.

**By numbers** (`AxisSystemDef::Euler { origin, at, angles }`): the
origin lies `at` from a point, or from the part origin, along the part's axes;
the part's axes are turned about Z, then about the X so made, then about the Z
so made (`reference::turned_axes`, back by `turns_of`). The six numbers are
parameters. Turning about one axis is this type with one angle, so the type
Axis rotation has no entry of its own.

### Frame references (decision)

One vocabulary for the parts of an axis system and the arrows of the part
origin: `FrameRef { system: Option<FeatureId>, part: FramePart }` with the
parts `Origin`, `X`, `Y`, `Z`, `Xy`, `Yz`, `Zx`; `system: None` is the part
origin (its point and its X, Y, Z axes; its planes stay the origin plane
features). `reference::frame_geometry` gives a point, an unbounded axis
(origin, unit direction) or a plane (`Xy`: x = X, y = Y; `Yz`: Y, Z; `Zx`:
Z, X, like the origin planes). It is carried by:

- `SelItem::Frame` (what a click selects or offers, `Session::click_frame`,
  journal `ClickFrame`), `Pick::Frame` (what a box shows,
  `Session::frame_name`: `Axis System.1\X Axis`, `Z Axis`);
- `Reference::Frame`: every place a `Reference` is read (Rotation axis,
  Translation direction, Symmetry, Scaling, pattern directions and axis,
  Mirror plane, Point / Line / Plane / Axis System definitions, a user
  pattern's anchor) resolves it through `transformation::resolve` and the
  reference `Resolver`;
- `Support::Frame { system, part }`: a sketch on a system's plane, a Pad /
  Pocket / Hole limit up to it;
- `Revolution::axis_frame`: a Shaft / Groove about an axis, which must lie in
  the sketch plane like a reference line;
- Measure (`measure::element_of`: an axis is measured as an unbounded line).

`Cx::accepts` gives a frame part the filters of what it is (a plane part:
`Plane`, `Geometry`, `Measurable`; an axis: `SketchLine`, the direction and
axis filters; a point: the point filters); the User Selection Filter treats
the origin as a point, axes as curves, planes as surfaces. Nothing is special
in the GUI: it reports `click_frame` with the part under the cursor or the
tree row.

### Display and picking

The view draws an axis system like the part origin's arrows (`origin.rs`):
three arrows in the X, Y, Z colours, screen sized at 0.6 of the origin's
(`SYSTEM_ARROW`), letters at the tips, the origin as a dot and the three
planes as faint corner patches between the arrows. The arrows of the part
origin and of every system, and a system's origin, are picked after a
solid's vertices and edges where no face is under the cursor (they are drawn behind faces),
so an edge along an arrow stays an edge; a system's plane patches are
picked when nothing else is under the cursor, like a reference plane's
frame. A hovered part is drawn in the preselection colour with its name, a
selected or held one in the selection colour. In the tree an axis system
has the rows X Axis, Y Axis, Z Axis, xy plane, yz plane, zx plane below it
(drawn by the GUI from `FramePart::TREE`; `Document::tree` is unchanged):
a click selects or offers the part, a double-click edits the system.

### Chosen differences from the usual way

No Set as current and no left-handed systems. The part origin's arrows are
pickable as axes, its origin point is not pickable in the view. The part origin's three arrows hide and show together (Hide/Show on
one of them, or View > Origin Axes; `DocState::origin_axes_hidden`,
renderer.md §8); the part origin has no tree node. The tree rows of the parts
are not drag-and-drop targets.

## 19. Parameters and formulas

Every length, angle and count a feature stores is a feature parameter with a
stable path (`Pad.1\FirstLimit\Length`, `Hole.1\Diameter`,
`Sketch.1\Length.3` for a sketch dimension); user parameters and relations
(formulas) live in the document's parameter table. The full
model, the formula language and the chosen differences from the usual way are in
[parameters.md](parameters.md); this section is what it means for features.

### What a feature stores (decision)

A feature keeps its plain numbers exactly where they were (mm, radians,
counts): a formula is not stored in the feature but in a relation that
drives the number. Every reader of a feature (the update, previews,
patterns, MCP, other programs) reads plain numbers; `params::fields` is the
one table of which field is a parameter, and a test fails when a feature
writes a number to the file that the table does not name.

### Update

`Document::apply_relations` writes the formulas' values into the features
before the update (`Session::refresh`), in the order of what the formulas
read. The incremental update (§14) keys every feature by its definition, so
a changed parameter runs exactly the features whose numbers it drives and
what depends on them; a parameter nothing reads runs nothing. Manual update
marks those features. A feature driven by a formula that cannot be evaluated
(a value out of range, a deleted parameter) fails with `err_formula` and the
formula's reason as its detail: it is updated as if it were absent, the tree
and Update Diagnosis show it like any failed feature.

### Dialogs

Every value row of a feature dialog takes a formula (`=H*2`, or any text
that names a parameter) or a value with a unit (`2 in`). A row driven by a
formula shows its value with the f(x) mark and refuses a dragged value until
the formula is removed; at OK the row formulas become relations on the
feature's numbers (`Cx::committed`, `fields::path_of_key`) in the same undo
step. A sketch dimension's dialog does the same (`DimensionEdit::
param_target`).

### Tree operations

Deleting a feature deletes the relations on its numbers and, with its
children, those that read them; without, they stay and fail as broken.
Renaming a feature changes no formula (they store ids). Copy / Paste in the
same document carries the relations of the copied features (§15, "Formulas");
into another document it does not.
