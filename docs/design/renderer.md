# Design note: GPU renderer for the 3D view

The 3D view is drawn by the GPU. It replaces the painter of
[ADR-0005](../adr/0005-painter-renderer.md), which stays as the fallback.

## 1. Why

A painter projects triangles on the CPU, sorts them by depth and draws them with the egui
painter. It works everywhere, but without a depth buffer intersecting or interleaved
geometry can be drawn in the wrong order, and large models are slow. Booleans, fillets
and assemblies produce exactly that kind of geometry.

## 2. Decisions

1. **wgpu through eframe.** eframe 0.37 already renders with wgpu by default
   (Vulkan / DX12 / Metal natively, WebGPU or WebGL2 in browsers). We use the same
   device; no second graphics stack.
2. **Our own offscreen target.** The 3D scene is drawn into our own colour texture
   with a `Depth32Float` depth buffer and 4× multisampling, then composited into
   egui's frame. This keeps us independent of how egui's own render pass is set up
   (it has no depth buffer and no MSAA by default), and later gives us room for an
   object-id buffer for picking and for section views.
   - Drawing happens in the paint callback's `prepare` step, where we own a command
     encoder. The `paint` step draws one textured quad with premultiplied alpha.
   - The offscreen target is cleared to transparent, so the egui background (the
     gradient) and the Sketcher grid drawn before it show through.
3. **What the GPU draws:** solids (faces), their edges, inactive sketches, origin
   plane symbols, and the translucent preview of the active command.
4. **What stays on the egui painter** (2D, drawn on top): the background gradient
   and the Sketcher grid (below the 3D image), the sketch being edited with its
   selection highlight, the rubber band, the snap marker, the H / V read-out and the
   axis triad (above it). These are screen-space and need line widths above one pixel.
5. **Orthographic camera shared with picking.** The camera (target, rotation, scale
   in points per millimetre) is the one the painter uses; the GPU gets the
   same view as a matrix. CPU picking (ray against the display mesh) is unchanged and
   independent of the renderer. Vertices and edges are picked by their screen
   distance; of several within one pixel of the nearest (one behind the other along
   the view, as the two outlines of a box in a standard view) the **front one** is
   taken (`viewport::frontmost`), so a click in Back View on an edge
   picked before from the front adds the edge the user sees instead of toggling the
   hidden one off. A vertex or edge **in front of the face under the cursor** (of
   another solid, or of a nearer part of the same one) takes the click only within
   the pixels it is drawn on (`DRAWN_RADIUS`, 2), not the whole pick radius (6,
   vertices 7): the cursor on a face shows that face, and an outline in front a few
   pixels off must not take it. The edges and vertices of the
   face itself keep the whole radius; so do wires and points, which lie on faces.
6. **Depth.** Depth range is fitted to the scene each frame (bounding sphere around
   the camera target), so `Depth32Float` keeps sub-micrometre resolution for parts
   and remains usable for large assemblies.
7. **Edges over faces.** WebGPU forbids depth bias on line topologies, so the bias
   goes on the faces instead: the face pipeline pushes faces slightly back and edges
   are drawn with `LessEqual`. A slanted face goes back by as much as it falls away
   over a pixel, at most three pixels (`pushed` in `scene.wgsl`). The slope bias of the
   pipeline did the first without a bound: a wall seen almost edge-on went back by
   a centimetre and more, and a light part below a dark one shone through along its edges
   (`gpu/dark_tests.rs`).
   **Faces that coincide.** A surface and the solid closed from it, both shown, lie
   on each other, but their triangles differ. The shape made later is seen: each
   shape has a layer (`kangal_core::face_layers`), found from what it was made from, and
   a layer goes back by half a pixel more than the one before it, by up to two on a
   slanted face. Where neither was made from the other, a surface lies behind a solid.
   There are four layers behind the first; a longer row of surfaces shares the last.
   The vertices carry the layer; the painter and the picture of the agent interface
   (`kangal-mcp/src/shade.rs`) use the same numbers. Two solids in one place, or two
   surfaces of which neither was made from the other, have no order of their own.
8. **Shading.** By default one light fixed in view space,
   `0.35 + 0.65 · max(n·l, 0)` ([view-display.md](view-display.md) changes it); lit with the
   normal of the bent face at each corner (`kangal_kernel::shading`: exact on
   cylinders, cones, spheres and tori, the mean of the triangles about the
   corner on free-form faces). A preview has no solid at hand: it is lit with
   the mean of its triangles everywhere, which looks as the result will. The
   normal is read inside the triangle (`centroid`): past its border it would
   make a pixel beside an edge flash.
9. **Preview.** Drawn after opaque geometry with alpha blending, depth test on,
   depth write off.
10. **Buffers.** Solid vertex buffers are rebuilt only when the model or the
    selection changes (the session's build generation and the selection are the cache
    key). Plane symbols and inactive sketches are rebuilt every frame (they depend on
    zoom and are small).
    How they and the faces hide each other: §8, "Depth".
11. **Fallback.** When no wgpu render state is available (unit tests without a
    GPU, or an eframe build using another backend) the painter path is used. Both
    paths draw the same scene; the screenshot tests cover the GPU path.

## 3. Shaders

One WGSL module. The main pipelines:

| Pipeline | Topology | Vertex | Notes |
|----------|----------|--------|-------|
| `faces` | triangles, back faces culled | position, normal, colour, layer | depth bias; opaque |
| `preview` | triangles, back faces culled | position, normal, colour | blended, no depth write |
| `lines` | line list | position, colour | `LessEqual` |
| `blit` | triangle strip (quad) | none | samples the resolved offscreen texture into egui's pass |

Settings of the view ([view-display.md](view-display.md)) reach the shader as
uniforms whose defaults are the constants above. The pipelines are in
`gpu/pipelines.rs`, once for the smoothing in use; the drawing of a picture is
in `gpu/pass.rs`. Several views and the magnifier are slots with a target,
uniforms and dynamic lines of their own. Where a section is on, faces are drawn
by pipelines that discard; without one the shader is as it was.

## 4. Limits

- WebGPU lines are one pixel wide; wider edges and larger vertices are drawn as strips
  and dots ([view-display.md](view-display.md) §7).
- No shadows and no ambient occlusion.

## 5. Tests

- The screenshot tests render through the GPU path (the harness creates the app with a
  wgpu render state) and compare with reference images; intended differences are
  reviewed when the images are regenerated.
- They run on a software rasterizer (egui_kittest prefers a CPU adapter for
  reproducible images), so they say nothing about speed.

## 6. Performance

Measured on a laptop with Intel UHD Graphics and a GeForce GTX 1650 Ti, release build, model: one pad of 812 circles, 204 624 triangles.

| What | Benchmark | Result |
|------|-----------|--------|
| Scene pass while orbiting, 1920 × 1080, 4× MSAA, waiting for the GPU every frame | `gpu::bench::scene_pass_benchmark` | Intel UHD (integrated): 8.3 ms (≈ 120 fps); GTX 1650 Ti: 1.0 ms |
| UI layout and per-frame view work while orbiting | `app::snapshots::orbit_layout_benchmark` | 0.26 ms |

Total ≈ 8.6 ms per frame on integrated graphics, inside the 16.7 ms of 60 fps.
Vertex buffers are uploaded once per model change; orbiting only rewrites the
uniform buffer. Run both with
`cargo test -p kangal-app --release --features snapshots -- --ignored --nocapture`
(`KANGAL_GPU_BENCH=discrete` picks the discrete GPU for the scene pass).

## 7. What is drawn, when it is drawn again, and when the GPU fails

**One visibility rule.** `Session::visible()` (kangal-core) says what the 3D view
shows: the solids drawn as built, the solids the running command's preview
stands for (`replaced`: a feature being redefined, a body a dress-up previews
whole; not drawn but still pickable, since an Edge Fillet takes their edges),
the reference planes, the sketches (with the hidden flag, the one being edited
and the one a running dialog shows, `Command::shown_sketch`; the active one is
marked, the Sketcher draws it on top) and the preview, with `preview_through`
when it is a tool (a pad's, pocket's, shaft's, groove's or hole's): drawn
through the model, with no depth test on the GPU and after the sorted model
by the painter, so a pocket's removed volume shows inside the body
(features.md §11; a body preview, `replaced`, is depth-tested). The GPU path, the
painter path, picking and the MCP `render` picture all read it; none of them
decides visibility on its own. The MCP picture draws the origin at a fixed fraction of
the picture, since it has no zoom (§8).

**The scene cache.** The GPU path keeps the solid and preview vertex buffers
between frames, keyed by `(Session::generation, selection, held items, feature
being redefined, view mode)`. `generation` increases whenever what is drawn may
have changed: every `refresh` (the build, the preview and the hidden flags are
recomputed there) and every `Session::cancel`, which ends a command without a
refresh (Esc, the MCP `cancel` tool, a command that cannot start after ending
the running one); without that the cache would keep a dead command's preview. Plane
symbols and inactive sketches are rebuilt every frame (they depend on the
zoom); their vertex buffer is rewritten in place while it is large enough, and a
new one is made half as large again as the lines.

**Camera requests.** `Cx::view_requests` is a list, applied oldest first by the
viewport, so two requests made before the window draws are both carried out
(entering a sketch from Pad's "Analyse sketch" asks for the normal view and
then the reframe; an agent can enter and leave a sketch between two frames).
Entering the Sketcher from Part Design asks `Save` then `NormalTo`; leaving it
asks `Restore`. The viewport saves the view the camera is going to (not one in
the middle of an animation) and drops the saved view whenever, after the
requests, the workbench is not the Sketcher; loading a document clears pending
requests and asks `FitAll`. So a view saved for one sketch can never come back
later, in this document or another.

**When the GPU fails.** `gpu::init` installs a handler for wgpu's uncaptured
errors (wgpu's default panics) and a device-lost callback; both write to the log
and set a flag (`gpu::Health`). The GPU objects are created inside a validation
error scope: if that fails, the view never turns the GPU path on. The
application reads the flag every frame: on an error or a lost device it switches
the view to the painter path (`Viewport::disable_gpu`) and reports
`Session::display_failed("note_gpu_error" | "note_gpu_lost")`, which the status
bar keeps showing (its tooltip names the log file). The offscreen target is
clamped to the device's `max_texture_dimension_2d` (stretched by the
composite).

A card that is full refuses memory in the middle of the work, and solvers of ours may be what
fills it. No buffer is mapped as it is made, since wgpu panics when such a one is refused;
all are filled through the queue (`gpu/upload.rs`). What a frame needs is made inside error
scopes: when something is refused the frame stays empty, everything made for it is let go,
and the next one asks for less (`Viewport::draw_less`, `viewport/plain.rs`): first without
the finer meshes of the zoom, then with half the vertices each time, the heaviest bodies as
boxes. Only when nothing is left to save the painter draws. It has a bound of its own, 4
million vertices for the scene and 6 million for all that lies over it: egui draws the window
from one buffer, and a product of 36 parts that filled the card ended the program there with
25 million. egui's own renderer still
panics when it is refused memory: for a few small buffers as the window opens, and for the
way of its triangles to the card in any frame. That is not ours to change.

The log (`logger.rs` over `kangal_core::diag::logger`, a `log` backend of our own) writes
warnings and errors, and panics, to stderr and to `openkangal.log` next to
`preferences.json` (on the web: the browser console through eframe's
`WebLogger`); release builds on Windows have no console.

**A lost device.** The rest of the window is drawn with the same device, so the
painter does not help when the device itself is gone (a driver reset, a graphics
card taken away). `app/window.rs` holds the application in a `Window`: on a loss
the window closes, also when a draw on the dead device panics first, the
application is kept, and `main` opens another window on a new device with it:
the documents, the undo history and the port for agents are as they were, and
the status bar says what happened. `App::moved_to` gives up every texture and
every time of the old window, whose clock starts anew: whoever keeps one adds it
there (`leave_window`). As soon as the loss is known the old window draws empty
frames, since egui's renderer panics when it takes triangles to a dead device.
Before the next window opens the application and the solvers give the old device
back (`App::let_go_of_device`, `kangal_card::let_go`): Direct3D 12 gives a program
one device for each card, and while something holds a removed one it makes no
other. That window asks only the interface of the platform, for up to three
seconds, and all others only when it does not answer (`adapter::after_a_loss`).
Its first picture is a sentence; the pipelines of the 3D view are made after it.
The log has a line for each of these steps. A device lost within 20 seconds of its
window's opening is not tried again; the painter is used as before. The next
window uses the event loop of the first one (eframe keeps it for the thread, and
winit can run one again on Windows, macOS and Linux; a second one it refuses
everywhere). If that window does not open all the same (no device left, a system
that does not allow it) it is not tried again: `app/next_window.rs` writes the
unsaved work to the recovery records, starts the program anew with the saved
documents, and that run asks about the records. If it cannot be started, a
message says so, and that the work was kept. The web
page has its one canvas: there the note asks for nothing more.

## 8. The origin

Tools > Options > Origin display (`OriginDisplay`: Axis, the default; Planes;
Both) says how the part's origin is drawn. `Session::visible()` carries it:
`origin_axes` (the arrows, in the visible space by the document's
`origin_axes_hidden` like any hidden element: shown in the normal space,
in the swapped space only when hidden) and `plane_squares` (squares instead
of patches), next to the planes themselves (hidden planes are left out). The GPU path, the painter path and the MCP picture read those and
nothing else, so hidden arrows are neither drawn nor picked.

**Hiding the arrows.** Hide/Show on a selected arrow of the part origin, or
View > Origin Axes (a check item, no selection needed), switches
`DocState::origin_axes_hidden`: one undo step, saved with the
part. The three arrows go together; the planes keep their own Hide/Show. Hidden arrows are in the
swapped space, where they are picked and shown again. Selection boxes still
take the axes by name. With the arrows hidden, Axis display draws only the
plane patches; there is no separate "None" origin display.

- **Axis** (`viewport/origin.rs`): three arrows from the origin, 90 screen
  points long, with a head (a flat triangle across the arrow as seen) and the
  letters X, Y, Z at the tips. The colours are `origin::AXIS_COLORS` (red,
  green, blue), which the compass uses as well. Each reference plane is a
  small corner patch between its two arrows. It begins a tenth of an arrow
  beside both of them, so that the three planes stand apart and are not read
  as one box: four edges in a clearer colour, a faint fill, stronger when selected or
  hovered (a hovered plane also gets an outline in the pre-highlight colour).
- **Planes**: squares up to 70 points along their axes, apart in the same way (outline only).
- **Both**: arrows and squares.
- **Size.** Everything is screen sized (points divided by the zoom scale, as
  the squares always were), so the origin is readable at any zoom and does not
  grow with the model. The MCP picture has no zoom: arrows are 20 % of the
  model's extent in the picture, a patch goes to 45 % of that, a square to 78 % of
  an arrow (the proportions of the window).
- **Picking.** A patch or a square is picked as its plane (sketch support, dialog references, tree highlight). The arrows are
  picked as the part's X, Y and Z axes (`FrameRef` without a system,
  features.md §18) after a solid's vertices and edges, where no face is under the cursor;
  a hovered or selected arrow is drawn again over the scene in the
  pre-highlight or selection colour.
- **Axis systems** are drawn by the same code (`frame_arrows`) at 0.6
  of the size (`SYSTEM_ARROW`), over the scene, with letters, a dot at the
  origin and faint corner patches for their planes; their origin, arrows and
  patches are picked as points, axes and planes.
- **Depth.** The origin, the axis systems and the reference elements
  (features.md §16) are depth-tested against the solids like any other
  wireframe: what lies behind a face is hidden in the shaded
  modes, what lies in a face or on an edge stays visible, and nothing is
  hidden in wireframe (the rule of the hidden lines, `layers().faces`).
  - The part origin's lines (arrows, patch edges, squares) go through the
    GPU depth test, pulled `SYMBOL_SLACK` (1.5 screen points) toward the
    viewer so that an arrow lying on an edge wins over the edge (pushed behind the
    faces, fragments of such arrows would be left).
  - The planes of the origin are pushed the same way behind the faces
    (`plane_slack`): on a flat part they would run over the whole drawing. A
    selected plane, and every plane a running command can take, is pulled
    forward and stays in sight.
  - What the egui painter draws (the painter fallback's origin lines, an
    axis system's arrows, a reference element's lines and a plane's outline)
    is cut into visible pieces: `Viewport::visible_pieces` samples the
    segment every 4 screen points with a ray test against the display mesh
    (`occluded`: a face more than `SYMBOL_SLACK` in front hides) and draws
    the runs of visible samples.
  - What is drawn in one piece is hidden as a whole as soon as a part of it
    is behind a face: a patch's faint fill (corners, edge middles and
    centre are tested), a reference point's cross, an axis system's origin
    dot, an end mark of a reference line. A letter is hidden when its tip
    is, or when a face lies in front of a corner or the centre of the
    letter by more than twice the letter's size (a letter beside a tip on
    an edge stays, one over a face in front of its tip goes).
  - Selected, held and pre-highlighted elements, planes and frame parts stay
    visible through solids (the highlight rule of edges).
  - A reference element hidden by a solid is not picked where it is hidden.
  - The MCP picture is a wireframe (all edges, no faces), so nothing hides
    its origin there.
- **Sketcher.** The sketch axes H and V are unchanged. The 3D origin behind
  the sketch follows the option.

The specification tree shows an icon before every name (`tree_icons.rs`): the
ribbon icon of the command that makes the kind, drawn by the same code at the
size of the tree text; own drawings for part, body and plane; a neutral dot
for a kind without an icon. A failed feature has a red mark on its icon, a
deactivated one a grey mark (the name stays struck through and dimmed); hidden,
deactivated and not-applied rows draw the icon dimmed.

## 9. Light background and the view palette

Tools > Options > Background is Dark gradient (the default), Light gradient,
Single colour or Two own colours (`options::Background`, `background_color`, and
`background_top` for the upper one of two). `Background::is_light` (mean luma of the top and bottom colours above 140 of
255) says which variant of the view colours is used. They live in one table,
`viewport::Palette` with `DARK` and `LIGHT`, picked by `viewport::palette`
(the swapped visible space, dark green, always takes `DARK`): wireframe
edges, sketch lines and free elements, origin planes, reference elements,
sketch points, the Sketcher grid (colour and alpha of major and minor
lines), the sketch's H and V axes, the compass, and the text of the
specification tree drawn on the view (`text`, set on a light background
only). Nothing else checks the background: what lies on a face (edges of
shaded solids), on a plate (measure labels, value fields, the bottom bar) or
is an accent (selection, pre-highlight, axis colours) keeps its colour.

Lines and points of a measure (`measure`) and the end line of a curvature comb
(`comb`) are yellow on a dark view and brown on a light one; the labels of a
measure stay black on yellow plates. In a tree drawn on the view a chosen row
keeps the text colour of the selection, and the row under the mouse gets a thin
veil of the text colour (`App::write_on_view`). On a single colour of the user's
weak text is mixed with that colour, not with the colour of the window.

## 10. Which graphics interface the window uses

On Windows the window takes DirectX 12 before Vulkan, the card of its own before the built-in one (`gpu/adapter.rs`).
Reason: with Vulkan driver 457.20 of a GTX 1650 Ti a new depth buffer can stay unusable. After a change of the window's size
everything that takes part in the depth test was missing until the size changed again. Measured with
`gpu/resize_tests.rs`, where every target gets memory of its own (this brings the fault out): Vulkan lost 148 of 277 pictures,
DirectX 12 none of 718. Other depth formats, a stored depth, a separate or awaited first clear and waiting for the card did not
help. Drawing speed is the same (1.40 against 1.38 ms per frame, 204,624 triangles). `WGPU_BACKEND` or `WGPU_POWER_PREF` set by the
user turn the choice off.
