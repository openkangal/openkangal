# Design note: the view and what it shows

How the model is drawn is in [renderer.md](renderer.md); this note is
about what the user can ask of the picture and of the camera.

## 1. Rules

- The view changes no part. The one thing stored in a document is a named
  view (§5). Everything else is a preference of the user or lasts until the
  program closes.
- The picture without settings is the picture there was: every value starts
  where the constants of the renderer were.
- Every value is a declared row (`kangal-core/src/view_settings/rows.rs`): key,
  page, group, kind with its range, default, when it takes effect. The dialogs
  are filled from the rows, and so can a settings window be (§8).
- A dialog of the view shows a change at once. OK keeps it, Cancel puts back
  what the dialog changed, and another command may start over it.
- The same on the computer and in a browser: WebGL2 is enough, no optional
  feature of the graphics interface is used.

## 2. Styles

`RenderStyle` says what is drawn: faces shaded, only hiding, or not at all;
materials; sharp edges; smooth edges; edges behind faces; vertices; curves on
round faces; transparency. A view mode is a fixed `RenderStyle`
(`RenderStyle::of`), the custom one is the user's.

- An edge is smooth when its two faces run into each other within half a degree
  at its middle (`shading::smooth_edges`).
- Hidden Lines Removed fills only the depth buffer with the faces. A selected
  face is tinted over them, and picking works as in shading. Round faces get
  the outlines no edge gives (`viewport/contour.rs`): the lines of the picture's
  own triangles along which the face turns from the eye, worked out anew when
  the camera moves. They are cut, hidden and widened as the edges are.
- Curves on round faces are lines of equal parameter traced over the triangles
  of the picture.

## 3. Camera

- Previous and Next View: the camera is watched each frame; changes closer
  together than 0.6 s are one step (`viewport/history.rs`), 50 are kept.
- Turn, Roll, Look from Behind turn about the middle of the view; the step is
  a setting. Turn About Axis turns about a line of the model, which stays where
  it is on the screen.
- Normal View on a plane already looked at straight looks from its other side.
- The view angle sets how far the eye is; what lies at the middle of the view
  keeps its size.

## 4. Several views, magnifier, full screen

`Viewport::cam` is always the camera of the view being worked in, so all code
of picking and dragging knows one camera (`viewport/panes.rs`). The view under
the cursor is the one worked in; the one last clicked has a coloured frame and
takes the commands of the camera. Each view and the magnifier have a target,
uniforms and dynamic lines of their own on the GPU (`gpu/pass.rs`, a slot each);
the buffers of the model are shared.

Full Screen leaves out the bars, the docks and the bottom bar. The tree, the
dialogs and the shortcuts stay, and the prompt while a command runs. F11 or Esc
with nothing running leaves it.

## 5. Named views

Stored with the part (`named_views.rs`): name, middle, rotation,
height, perspective, and the planes of the section if one was on. The height is
in millimetres, so a view fits any window. A view without a section leaves the
section as it is. Each change in the dialog is a step of its own in Undo. A product keeps them in its file too (`views`), and there a view can hold an
`Arrangement`: the placement of every component and which are hidden, a scene.
Taking such a view puts the components there (one undo step; a component made
since stays, one deleted is passed over); the constraints may then not hold
until the next Update. The components inside a flexible sub-assembly keep
theirs. An analysis has no place for views yet: there they last until it is
closed, and the dialog says so. The journal leaves the dialog out, as
it does every command of the view: it has no camera to replay.

## 6. Live section

Up to three planes (`view_settings/section.rs`). Together they leave what all of
them keep, or cut a corner out (what only all of them take is gone).

- The shader drops what a plane takes. The filled cut is a face in the plane
  itself, at its own depth, so nothing behind it is seen through it, and it is
  drawn from the side taken away only. It is flat, in the colour of the body or
  a chosen one, with hatch lines on the screen.
- Where a body has material at the plane is counted body by body in the stencil
  (`gpu/fill.rs`): the walls a line of sight leaves it through, less those it
  enters through. So no outline has to be closed, and an edge or a skin that
  lies in the material does not matter. Of parts that overlap the first in the
  tree is seen, in every frame. Only while a section is on the picture has a
  stencil. (Before, the inside of the far wall stood for the cut, at the depth
  of that wall: edges came through it, parts that touch flickered, and crossing
  thin walls showed as hatch from the kept side.)
- The outline is worked out on the processor from the triangles, again only
  when the model or the planes change.
- The preview of a running command is cut too. One that stands for the body
  gets a filled cut and an outline as the body does; a tool drawn through the
  model (a pocket's volume) is only cut.
- Picking follows the picture: a ray counts only where the section leaves
  something (`Section::spans`), the filled cut hides what is behind it and is
  nothing to pick.
- The picture without a window (`render_shaded`) is cut in the same way, pixel by
  pixel (`kangal-mcp/src/shade/cut.rs`), with the framing of the whole model.
- The ring in the view moves the plane while it is dragged (`Command::
  drags_live`); the journal gets the drag once, at its end.

Limits: of a body inside another body's material (an interference) the outline
is seen in the cut, its fill where it comes first in the tree; sheets and transparent faces are cut but not filled; symbols, sketches
and overlays are not cut.

## 7. Appearance, light, accuracy

- Colours of the selection and of what is under the cursor, of edges behind
  faces; width of edges and size of vertices (drawn as strips and dots above
  one pixel); steps in lines smoothed or not.
- One lamp, two, a lamp and a lighter sky, or even light; direction and
  strength; shine. Fading with distance goes into the background's colours. The
  ground is a grid of round millimetres at the lowest point of the model.
- Smoothness: Fast (the body's own mesh), Automatic (the default), Fine, Finest;
  or an exact number, facets per circle or the largest distance from the shape.
  See below.
- While the view moves, edges can be left out. The frame time can be shown.

### Smooth by itself

A round shape must not show corners, at any zoom. One rule says how fine is fine
enough (`view_settings/fineness.rs`), for the 3D view, sketches, drawings and the
pictures an agent takes: what is drawn stands nowhere further off the exact shape on
the screen than a part of a pixel, a third for Automatic, a sixth for Fine, a
twelfth for Finest. Pixels are those of the screen, so a screen of twice the scale
gets twice as fine a picture.

**Bodies.** The mesh of the update takes 64 segments a turn whatever the radius. The
mesh for drawing (`tess_within.rs` of the geometry crate) takes a distance: every edge and
every direction of every face has the segments its own radius needs. Edges that a
regular grid needs alike (the rims of a cone) take the larger number. Faces share
the samples of their edges, so there are no gaps, and the edges drawn are those
samples.

`viewport/finer` keeps these meshes:

- The distance follows from the zoom in steps of two, and a mesh up to eight times
  finer than needed stays. Turning and small zooms make nothing new.
- What is missing is made beside the window; until it is there the old mesh is drawn.
  What comes within 0.3 s, longer in a heavy scene, is shown together, because the
  buffers of the scene are built as one; bodies that look as before are copied from
  the last ones (`again.rs`). What has to be lit on the thread of the window (stripes,
  curves on faces, own meshes) goes from body to body, some 50 000 triangles a
  picture (`lit.rs`). The status line says that the view is made smoother. A batch nobody wants any more is stopped. In the browser, which has no
  threads, one mesh is made a frame while the view rests.
- While the view moves only a mesh four times too coarse is made again.
- A mesh belongs to the shape and not to its place (`ShapeData::from`): 150 screws
  share one. Of several views the closest look counts.
- A body with more than 2000 triangles, so small that its own mesh is six times too
  fine, is drawn with fewer. So is one of more than 50 000 wherever its own mesh would
  do: that says only how its largest round looks, and its fillets are far finer.
- Triangles are saved on free-form faces only, down to a thousandth of the size of
  the body, and rounds are never more than three times as far off as asked, however
  many triangles that takes (`tess_drawn.rs`): rings with corners reach into the parts
  about them. A fitted edge gives up the samples at its knots that nobody sees.
- All meshes together have about 1.2 million triangles, one body 400 000. A body gets
  a share by the root of its own triangles, in every place it stands in, which does not
  depend on the camera; past it, it is drawn less finely. It may have twice the
  triangles of its own mesh while those in sight keep to the 1.2 million, and past
  that the part of them the budget is of their sum: of a crowded product each body
  has less, one looked at alone has as much as before. With what has gone out of sight
  the meshes stay below twice the budget.
- Fast draws the lightest bodies with their own meshes, 600 000 triangles of them
  together, and the others as Automatic does (`finer/fast.rs`).
- Where the own meshes of a scene are past 3.6 million, a body of more than 50 000 is a
  plain grey block until its first mesh is there, and one of more than 250 000 in any
  scene ([large-products.md](large-products.md), "Memory"). The block is a skin over the
  outermost points of the body (`viewport/block.rs`), so it stays inside what is around
  the body; its box would stick out of a round casing. A style without shaded faces shows
  the box.

The previews of commands keep the solids they show (`tess::preview_mesh`) and follow the
same rule. `Mesh::exact` says for each solid where it stands, so the parts Standard Parts
is about to place, and the copies of Define Multi Instantiation, share one mesh for a
part as they will once they are placed (`viewport/finer/preview.rs`). A texture, an implicit result and an imported mesh have no other triangles.
Imported meshes and the coloured skin of an analysis are lit smoothly where
neighbours lean from each other by less than 35 degrees.

**Curves.** Curves of sketches, the rubber line, marked edges and the curves of a graph
are followed anew each frame (`follow.rs` of the geometry crate): halved until no chord stands
further off than the rule allows, but only where they are in sight. So a small arc
zoomed in ten thousand times costs some tens of points. With Fast and Facets per circle
they keep within a pixel.

Cosmetic threads keep 24 pieces a turn in the model and get the arc between two of their
points when they are drawn. The arcs of dimensions in a sketch have the pieces their
radius on the screen needs. The envelope of a curvature comb runs through the exact tips
between its 97 teeth (`comb.rs` of the kernel); it is computed again when the zoom
changes by a factor of about four, and halved six times at the most between two teeth,
because the curvature of a fitted curve can jump. The reference elements (point, line,
plane, axis system) are made of straight lines only, which are exact at every zoom.

**Picking** does not go by the pieces drawn: round edges and sketch curves are measured
from the cursor on the exact curve, and a face is found in the mesh that is drawn.
Measures, files and exports never see a mesh for drawing.

**A limit.** The painter that stands in for a missing graphics card draws bodies and
previews with their own mesh, 64 segments a turn at every zoom. It sorts and paints
every triangle anew each frame on the processor, so finer meshes would cost it its
speed. Curves follow the rule there as well.

## 8. Rows for the settings window

They are rows of Tools > Options as well, made from the same table
(`view_settings/options.rs`): the page keys below stand for *Custom style*,
*Camera*, *Appearance* (with the background), *Light and space* and *Accuracy and
speed*. The options are the one place they are kept, stored as `view_edge_width`,
`view_lights` and so on. All of them take effect at once, but `v_turn_step`, which is used by the next
Turn. Texts are in `modules/view.rs`.

| Key | Page | Group | Kind | Default | Range |
| --- | --- | --- | --- | --- | --- |
| `v_faces` | `view_style` | `vg_faces` | choice | shaded | shaded, only hiding, not drawn |
| `v_material` | `view_style` | `vg_faces` | on/off | off | |
| `v_transparency` | `view_style` | `vg_faces` | whole, % | 0 | 0 to 95 |
| `v_edges` | `view_style` | `vg_edges` | on/off | on | |
| `v_smooth_edges` | `view_style` | `vg_edges` | on/off | on | |
| `v_hidden_edges` | `view_style` | `vg_edges` | on/off | off | |
| `v_points` | `view_style` | `vg_edges` | on/off | on | |
| `v_isos` | `view_style` | `vg_edges` | whole | 0 | 0 to 20 |
| `v_view_angle` | `view_camera` | `vg_projection` | angle | 35° | 5 to 120° |
| `v_animate` | `view_camera` | `vg_moving` | on/off | on | |
| `v_turn_step` | `view_camera` | `vg_moving` | angle | 15° | 0.5 to 180° |
| `v_magnifier_zoom` | `view_camera` | `vg_magnifier` | number | 4 | 1.5 to 20 |
| `v_selected` | `view_appearance` | `vg_colours` | colour | 255 140 0 | |
| `v_preselected` | `view_appearance` | `vg_colours` | colour | 120 230 255 | |
| `v_hidden` | `view_appearance` | `vg_colours` | colour or none | none: the edge's, faint | |
| `v_edge_width` | `view_appearance` | `vg_lines` | whole, points | 1 | 1 to 6 |
| `v_point_size` | `view_appearance` | `vg_lines` | whole, points | 6 | 2 to 16 |
| `v_smooth_lines` | `view_appearance` | `vg_lines` | on/off | on | |
| `v_lights` | `view_lighting` | `vg_light` | choice | one lamp | even, one, two, sky |
| `v_light_side` | `view_lighting` | `vg_light` | angle | 24° | -180 to 180° |
| `v_light_height` | `view_lighting` | `vg_light` | angle | 30° | -90 to 90° |
| `v_light_strength` | `view_lighting` | `vg_light` | whole, % | 65 | 0 to 100 |
| `v_ambient` | `view_lighting` | `vg_light` | whole, % | 35 | 0 to 100 |
| `v_shine` | `view_lighting` | `vg_light` | whole, % | 0 | 0 to 100 |
| `v_depth` | `view_lighting` | `vg_space` | on/off | off | |
| `v_depth_strength` | `view_lighting` | `vg_space` | whole, % | 60 | 0 to 100 |
| `v_ground` | `view_lighting` | `vg_space` | on/off | off | |
| `v_stripe_dark` | `view_lighting` | `vg_stripes` | whole, % | 50 | 10 to 90 |
| `v_stripe_lamps` | `view_lighting` | `vg_stripes` | choice | viewer | viewer, space |
| `v_accuracy` | `view_accuracy` | `vg_accuracy` | choice | automatic | fast (stored `standard`), automatic, fine, finest, facets, distance |
| `v_facets` | `view_accuracy` | `vg_accuracy` | whole | 128 | 12 to 720 |
| `v_sag` | `view_accuracy` | `vg_accuracy` | length | 0.05 mm | 0.001 to 10 mm |
| `v_moving` | `view_accuracy` | `vg_speed` | choice | everything | everything, edges left out, bodies under two pixels left out |
| `v_frame_time` | `view_accuracy` | `vg_speed` | on/off | off | |

## 9. The commands

"Kept" says what a command remembers. The background is set in Tools > Options >
Appearance.

| Command | Takes | Options and defaults | Kept | Again | Not built | Beyond the usual |
| --- | --- | --- | --- | --- | --- | --- |
| Fit All In | nothing | none | | | | keeps clear of the tree and an open dialog |
| Normal View | a plane, a flat face, the active sketch | none | | a second time: the other side | | |
| Isometric, Front, Back, Left, Right, Top, Bottom | nothing | none | | | user-defined standard views: named views do it | glides to the view |
| Zoom Area | a rectangle | none | | | | |
| Reframe On | an object | none | | | | also a double use from problems and the tree |
| Center Graph | an object | none | | | | |
| Hide/Show, Swap Visible Space | objects | none | document | | per view | |
| Specifications, Origin | nothing | on, on | session | | | the tree floats over the view |
| Shading, With Edges, Hidden Edges, Wireframe, Material | nothing | with edges | session | | style per object | one click in the bottom bar |
| Shading, No Smooth Edges; Hidden Lines Removed; Material with Edges; Custom Style | nothing | | session | | dashed hidden lines; a place in the bottom bar | |
| Customize Style | rows of §8 | shaded, edges, vertices | preference | opens as left | | seen while it is set |
| Perspective, Parallel | nothing | parallel | session | | | |
| Zebra, Curvature Comb | the model, curves | Tools > Options; a section cuts zebra too | session | | | |
| Previous View, Next View | nothing | | 50 steps | | | a movement counts once |
| Zoom In, Zoom Out | nothing | a quarter | | | | |
| Turn, Roll, Look from Behind | nothing | 15° | preference | | | |
| Look At | a point, edge, face, plane | none | | | | middle click does it without a command |
| Turn About Axis | X, Y, Z, or a line, edge, round face | Z, 90° | | | a steady turn by itself | the dialog stays for many turns |
| Named Views | the view as it is | next free name | document | list: name, update, delete; in a product with the places of the components | in analysis files | keeps the section too |
| One, Two, Four Views | nothing | one | until closed | | free divisions, a view linked to another | works in the view under the cursor |
| Camera Settings | rows of §8 | | preference | opens as left | | |
| Full Screen | nothing | off | until closed | | | tree and dialogs stay |
| Section | a plane, a flat face, X, Y, Z, the view | middle of the model, filled, hatched, outlined; More: three planes, corner, colour | until closed; in a named view | opens as left | turned by handles, fixed to a moving plane; per product component; filled where bodies overlap | cuts at once, no pick needed; stays under the next command |
| Section On | nothing | | | | | |
| Magnifier | nothing | 4 times | until closed | | | |
| Ground, Depth Effect, Frame Time | nothing | off | preference | | | |
| Appearance | rows of §8 | | preference | opens as left | colour of what needs an update | |
| Lighting | rows of §8 | | preference | opens as left | dragging the lamp in the view | |
| Smoothness: Fast, Automatic, Fine, Finest | nothing | automatic | preference | | | follows the zoom by itself, in sketches too; one click in the bottom bar |
| Display Accuracy | rows of §8 | | preference | opens as left | | Smoothness and the exact numbers in one place |

**Fly** (`Display::fly`, `viewport/fly.rs`): the gesture that turns the model turns
the head about the eye, the horizon staying level; arrows, Page Up, Page Down and the
wheel move the eye along the axes of the view, a share of the distance to the middle
of the view per second. It needs perspective and switches it on.

**Pictures** (`FileRequest::Picture`, `app/picture.rs`): Save Picture of the View and
Print of a part or product draw two frames without the bars and the tree, take the
next one and store it as a PNG, or as one A4 page (`export::picture_pdf`) for the
system's viewer.

The picture the painter draws without a graphics device cuts by whole triangles
and knows one lamp.

## 10. Tests

`kangal-core/src/view_settings/tests.rs` and `named_views.rs` (values, planes,
stored forms), `kangal-commands/tests/general/session_view_settings_tests.rs` (the commands on a
shelled housing), `viewport/tests/picking.rs` (the cursor in a cut part, turning
about an axis), and beside `history.rs`, `cut.rs`, `fine.rs` and
`panes.rs` in the viewport.
