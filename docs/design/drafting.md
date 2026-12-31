# Drafting

The drawing document of OpenKangal. Views are made from the model, in the one-ribbon layout of ADR-0006. This note describes the layers,
their contracts and how the tools work.

## 1. Layers and contracts

```
part / product documents
        |  (solids, by file and instance)
        v
kangal-kernel::hlr   project(), section()  ->  Vec<ProjectedEdge>, Section
        |  (view-plane millimetres, draw2d::Prim)
        v
kangal-drafting drawing document  (.kdraw: sheets, views, annotations)
        |  Session::drawing_sheet() -> draw2d::Sheet  (sheet millimetres)
        v
kangal-app sheet canvas          kangal-exchange export: PDF, DXF
```

- **`kangal_kernel::draw2d`** is the shared vocabulary: `Prim` (line, arc,
  circle, polyline, text, area), `Pen` (ISO 128 line type, width, colour),
  `Stroke` and `Sheet`. Nothing above the kernel invents its own 2D type.
- **`kangal_kernel::hlr`** takes solids and a `ViewFrame` and returns the
  projected pieces with their visibility, kind (sharp, smooth, silhouette)
  and source edge, all in view-plane millimetres. `section()` also returns
  the cut faces for hatching.
- **`Session::drawing_sheet()`** (`crates/kangal-core/src/drawing_display.rs`)
  is the only thing the canvas and the writers read: the active sheet, fully
  laid out. It returns `None` when the active document is not a drawing.

## 2. Behaviour followed

- A drawing is its own document: its own window and tree, with the
  Drafting workbench. A new drawing asks for the standard (ISO), the paper
  format (A0 to A4) and the orientation, and starts with Sheet.1.
- Views belong to a sheet. The first view is a Front View picked on a
  plane or a planar face of the 3D. Projection views follow from a parent
  view, aligned with it, in first-angle projection under ISO. Isometric
  and auxiliary views are also available. Each view has its own frame,
  scale, name and label.
- Sections and details are views that come from a profile or a circle
  drawn in a parent view. A section is hatched, named A-A and so on. A
  detail is drawn at a larger scale.
- Views are associative. When the 3D changes, the drawing is marked out
  of date, and Update brings the views and their dimensions in line.
- Dimensions and annotations sit on view geometry and move with the view.

## 4. Sheet canvas

`crates/kangal-app/src/sheet_canvas.rs`. When `Session::drawing_sheet()` is
`Some`, the central area shows the sheet instead of the 3D view; the
overlays that sit on the view (tree, bottom bar, floating toolbars) take the
canvas's area through `Viewport::set_rect`.

- **Paper:** white on a grey background with a small shadow, sheet
  millimetres with y up, the origin at the lower left paper corner.
- **Navigation:** drag with the middle button to pan, the wheel
  zooms about the cursor (0.02 to 400 pixels per millimetre), Fit All In
  (and a change of paper size) shows the whole sheet with a small margin.
  The canvas takes the session's camera requests while it shows.
- **Painting** uses egui painter strokes only. Line widths are the pens'
  widths in pixels, at least one. ISO 128 dash patterns are laid along each
  path in pixels and scale with the zoom; a pattern shorter than 4 pixels
  on screen is drawn continuous, and dots are at least a pixel long. Arcs
  and circles are cut into chords no further than a quarter pixel from the
  curve. Hatched areas draw their hatch lines (`sheet2d::hatch_lines`,
  clipped by the even-odd rule); solid areas are one-pixel scan lines,
  which fills any outline with holes. Text uses the interface font, its
  capitals as high as the text's height, turned about its anchor; text
  under 2 pixels is left out.
- **Hover and pick:** the stroke within 5 pixels of the cursor is drawn
  again in the highlight colour. View frames are drawn dashed, the
  selected one solid in the highlight colour. A click reports the smallest
  view frame under the cursor, or none, to `Session::drawing_pick`; a drag
  that starts on a view picks it and reports each frame's step to
  `Session::drawing_move_view`, then `Session::drawing_move_end` when the
  button is released (one undo step for the drag).
- **The contract with the drawing** is in `crates/kangal-core/src/drawing_display.rs`
  and `drawing_pointer.rs`: `SheetView` (a view's name and frame box),
  `drawing_sheets`, `drawing_views`, `drawing_selected_view`, and the three
  events above. The canvas needs nothing else.

## 5. Output: PDF and DXF

Both writers read `draw2d::Sheet` only, and are our own, written from the
PDF 1.4 and DXF references. Shared geometry is in
`crates/kangal-exchange/src/export/sheet2d.rs`: ISO 128 dash patterns (dashed 12d
/ 3d, chain 24d / 3d / 0.5d / 3d, phantom 24d / 3d / 0.5d / 3d / 0.5d / 3d,
with d the line width and at least 0.25 mm), arc sweeps, points and Bézier
pieces, hatch lines, text widths (Helvetica metrics, the layout's measure) and text anchors, the distance from
a point to a primitive, and `sample_sheet()`, a hand-built A4 sheet for
the tests.

Where we draw the dashes ourselves (the window, the picture of a sheet) they come from one
walk along the lines, `export/dashes.rs`: it cuts only what is seen, counts from there and
not from the far end of the line, and draws a line of more than 100 000 repeats through. A line
zoomed in on, or one that leads far off the paper, therefore ends like any other.

File > Print... (Ctrl+P) shows the pages of Export PDF... in the system's viewer,
which prints them (`FileRequest::Print`, `print_pages.rs`; the web version
downloads them). File > Export PDF... and Export DXF... (`drawing_export.rs`) are shown
only while a drawing is active (`Session::menu_shown`). They hand the bytes
to the front end as a `FileRequest::Export`; the drawing is not changed.

**PDF of sheets** (`drw_export_pdf`, `commands/export_pdf.rs`): all sheets, the active one
or those named; black and white (`pdf::in_black`); one file, or one for each sheet
(`FileRequest::ExportFiles`: the front end asks where the first goes and puts the others
beside it under names that are free). The name is the drawing number and the revision the
title block shows (`drawing_display::title_values`). File > Export PDF... stays the way
that asks nothing.

**PDF** (`export/pdf.rs`, `pdf::write(sheets, title)`):
- One page per sheet at its paper size (millimetres to points through one
  page matrix), uncompressed content, a cross-reference table with exact
  offsets. No sheets give one empty A4 landscape page.
- Pens set the stroke colour, the width in millimetres and the dash array.
  Continuous lines have round caps; dashed ones butt caps, so dashes keep
  their length.
- Arcs are cubic Bézier pieces of at most a quarter turn. Solid areas are
  filled by the even-odd rule. Hatched areas are clipped to their loops
  and crossed by their hatch lines, so the hatch ends on the boundary.
- Text is set in Roboto Regular 2.138, the font the app already bundles
  (`crates/kangal-app/assets/fonts/`, Apache License 2.0, which allows
  embedding and redistribution with AGPL code; the licence text is
  `LICENSE-Roboto.txt` there, and the OS/2 embedding bits are checked).
  It is embedded as a subset of the glyphs the drawing uses: a Type 0 font
  with Identity-H encoding over a CIDFontType2 (`/CIDToGIDMap /Identity`),
  its widths in `/W`, the subset in `/FontFile2`, and a ToUnicode map so
  the text is searchable and copyable. Turkish letters and Ø, ±, ° print
  as they are; a diameter sign the font lacks (⌀) borrows Ø.
- The subsetter is our own (`export/ttf.rs`): it reads `cmap` (formats 4
  and 12), `hmtx`, `loca`, `glyf`, `head`, `hhea`, `maxp` and `OS/2`,
  follows composite glyphs to their parts, and writes `glyf`, `loca`
  (long), `head`, `hhea`, `hmtx` and `maxp` with every glyph id kept (unused
  ones empty), so character id = glyph id. The font size makes Roboto's
  capitals as high as the text; the text is then squeezed or widened
  (`Tz`) to the width `sheet2d::text_width` measured, so frames, leaders
  and the DXF file still agree with it. The title in the document
  information is UTF-16 when it is not ASCII.

**DXF** (`export/dxf.rs`, `dxf::write_with(sheet, dims)`; dimensions stay dimensions,
[hand-over.md](hand-over.md)):
- ASCII, release 2000 (AC1015), `$INSUNITS` millimetres. The active sheet
  goes into model space at 1:1.
- The file has handles and owners, the LTYPE, LAYER, STYLE, APPID and
  BLOCK_RECORD tables, the model and paper space blocks, and the root
  dictionary. It has no layout objects; it has not been tried in other programs.
- Layers are VISIBLE, HIDDEN, AXIS and PHANTOM (by line type), HATCH and
  TEXT, each with its line type, so entities draw BYLAYER. Pen widths
  become lineweights (group 370), and colours other than black the nearest
  basic colour index.
- The entities are LINE, ARC, CIRCLE, LWPOLYLINE, TEXT (justified by
  groups 72 and 73), and HATCH (a user-defined one-line pattern, or
  SOLID) with polyline boundary paths. The file is plain ASCII; other
  characters are written as `\U+XXXX`.

**DXF import** (`export/dxf_import.rs`, `dxf_import::read(bytes)`), for
Insert DXF into a sheet (section 9, "Blocks"):
- **Entities read:** LINE, ARC, CIRCLE, LWPOLYLINE and POLYLINE (bulges
  become arcs; meshes are skipped), TEXT and ATTRIB, MTEXT (formatting
  codes stripped, one stroke per line, 5/3 of the height apart), and
  INSERT (scale, rotation, column and row arrays, nested up to 16 deep);
  ELLIPSE and SPLINE as polylines, SOLID and TRACE filled, HATCH whose
  boundaries are polylines (its first family of lines), LEADER, and
  DIMENSION by the block that is its picture.
- **Units:** units by `$INSUNITS` give millimetres.
- **Mirrored entities:** an entity with extrusion -Z is mirrored.
- **Uneven scale:** arcs in a block scaled unevenly become polylines.
- **Pens:** the line type comes from the entity or its layer by name
  (DASH or HIDDEN dashed, CENTER or DASHDOT chain, PHANTOM phantom). The
  lineweight and the basic colour come the same way.
- **Left out:** paper space entities, unless the file has no others. A hatch
  bounded by arcs or curves and other entity kinds are counted in
  `DxfDrawing::skipped`.
- **Errors:** a binary DXF is refused with its reason.

## 6. Hidden-line removal and sections

`kangal_kernel::hlr` (`crates/kangal-kernel/src/hlr.rs`, with `hlr/`) draws
solids as a view sees them. Its answers are exact where the kernel's
geometry allows and sampled only where it does not.

**What is drawn.**

- Every B-rep edge is drawn as its own curve. Seams are left out.
- An edge between faces that meet tangent, within the 0.5° rule, is
  `Smooth`. Where both of its faces are seen edge-on along it, it is the
  part's outline, so it comes as `Silhouette`. It keeps its `source`.
  The top of a rounded block seen from the front is an example.
- Curved faces add their silhouettes, the curves where the normal is
  square to the view. Each is clipped to its face:
  - Cylinders and cones give the generator lines from the closed form.
  - Spheres give the outline circle.
  - Tori and free-form faces give the contour `n·d = 0`, found by marching
    squares over the face's parameter box and refined onto the contour by
    Newton steps. Points are added until every chord is within 0.005 mm.
- A silhouette that runs along an edge of its own face is that edge, and
  it is not drawn twice.
- A silhouette's `source` names its face: the solid, and
  `hlr::silhouette_source(face, k)` (the bit `SILHOUETTE` set, the face, and
  which of its outlines in this view; `hlr::silhouette_of` reads it back).
  The two generator lines of a cylinder or cone are numbered by where they lie
  across the axis in the view (along a direction made canonical), not by the
  face's frame, so a rebuild that turns the frame keeps the numbers. This is
  what lets silhouettes be dimensioned.

**Visibility.**

- Each piece is split where it crosses or touches another piece in the
  view plane (a grid over the samples finds the chords that cross; the point
  itself is then searched on the two curves, `on_curves`). The visibility of an
  edge can change only there.
- Each interval is then tested at three points with a ray toward the eye:
  1. A BVH over the triangles, grown by the tessellation's sagitta, gives
     the candidate faces.
  2. Planes, cylinders, cones and spheres are hit in closed form. Tori use
     the kernel's line–surface intersection. Free-form faces use the
     triangle's hit, moved onto the surface where the signed distance
     changes sign.
  3. A hit counts when it lies inside the face, by the face's
     parameter-plane chart, as the booleans use it.
  4. Hits on the point's own faces are closer than 1e-4 mm and are
     skipped. Silhouette points are moved off their face by a few chord
     tolerances, so a grazing ray does not catch it.
- An edge is also cut where a curved face beside it turns away from the eye
  (`hlr/turns.rs`): the outline of the face starts there and only touches the
  edge, so no crossing tells it. Without this cut a circle of a turned part ran
  from its seam nearly round, was tested on its hidden back alone and lost the
  part of its front that lay in the same piece.
- A curve is tested at more points the more of it lies between two cuts, up to
  nine. If the points disagree (an occluder whose outline is missing), the
  interval is bisected at the change.
- A piece that lies exactly behind another (the back edges of a box seen
  square) counts as hidden; the merging of section 7 then drops it, so it
  is drawn once.

**Output.**

| Piece | Prim |
|---|---|
| Line | `Line` |
| Circle seen face-on | `Circle` when whole and of one visibility, `Arc` (counter-clockwise on the paper) otherwise |
| A curve whose projection is straight (a circle or any planar curve seen edge-on) | `Line` between its extreme points |
| Anything else, including a circle seen at an angle | `Polyline` at 0.005 mm chord, whose points are exact |

Pieces seen end-on (lines along the view) are dropped. Hidden pieces come
only with `HlrOptions::hidden`, and smooth ones only with
`HlrOptions::smooth`. A ViewFrame whose axes are not unit length and
square to each other is refused with `BadFrame`.

**Sections.**

- `section` subtracts from each solid a half-space box on the eye's side
  of the view plane, using the boolean, as Draft's parting plane does.
- Before that, the plane moves along the line of sight onto the nearest
  vertex, or axis of a cylinder or cone parallel to the plane, when one is
  within 1e-5 of the solids' size. A cut line clicked on the sheet lands
  a few micrometres off the centre line it was meant for. A plane that
  close to edges, axes or lines where faces touch makes the boolean fail.
  The move changes no view-plane coordinate.
- The result faces that come from the box and lie on the plane are the cut
  faces. Each is returned as view-plane loops: the outer loop
  counter-clockwise first, then the holes clockwise, with curved edges at
  256 segments a turn.
- What is left is projected with `project`. Its `source` names the input
  solid and the edge of the cut solid.
- A solid wholly on the eye's side gives nothing.
- A boolean that fails gives `HlrError::Cut(solid)`.

**Clipping for detail and breakout views.**

- `draw2d::ClipRegion` (a circle or any simple polygon), `Prim::clipped`
  and `clip_strokes` keep the part of each primitive inside, or outside,
  the region.
- Lines, arcs and circles are cut exactly and stay lines and arcs.
  Polylines are cut segment by segment. A text is kept or dropped by its
  anchor.
- An area is cut as an even-odd region. Its loops' edges on the kept side
  and the region's edges inside the area are chained, so a hatched section
  inside a detail circle comes out round.

**Usual defaults**, as measured on a new view of the reference program:

- `HiddenLineMode = catHlrModeOff`: hidden lines are off.
- `FilletRepresentation = catFilletRepBoundary`: fillet boundaries, that
  is smooth edges, are drawn. The other choices are None, Symbolic,
  Original Edge and Projected Original Edge.

The kernel's `HlrOptions::default()` draws neither. New views of a drawing
therefore ask for `smooth: true`. Original-edge fillet modes are
not supported.

## 7. View dress-up, products, speed and broken views

**Coincident pieces are drawn once.** `project` and `section` merge their
output (`hlr/merge.rs`).

- Pieces are taken in order of preference:
  1. visible before hidden, so a hidden line under a visible one is gone;
  2. pieces with a `source` before those without, so dimensions can follow
     what is kept;
  3. sharp edges, then outlines, then smooth edges.
- A line loses the parts that earlier collinear lines cover. Any other
  piece is dropped when one earlier piece covers all its points.
- The tolerance is 1e-5 of the model's diagonal (at least 1e-5 mm).
- Examples: the back edges of a box seen square are not returned as
  hidden, and the outline of a rounded block over its back edge comes out
  as one line with its source.

**Axis lines and centre marks.** `hlr::axes(solids, frame, overshoot)`
returns `AxisMark { kind: MarkKind::Axis | Center, lines, center, radius,
source }`, to be drawn with the chain pen.

- `Axis`: the axis of each cylinder or cone seen side-on that goes at
  least half round (holes and shafts, not fillets). It runs over the face's
  extent along the axis, plus `overshoot` at each end. Coaxial faces share
  one line where their spans meet. `source` is (solid, face).
- `Center`: a cross along the view's axes on each circle seen face-on that
  is whole or rims such a cylinder or cone. Concentric circles share one
  mark, `overshoot` past the largest. `source` is (solid, edge).
- `overshoot` is in view-plane millimetres; the drawing divides its paper
  value by the view scale.

**Cosmetic threads.** `hlr::threads(solids, threads, frame, opts)` takes a
list of `ThreadCylinder { origin, axis, length, diameter, pitch, internal }`
in model space. Core passes the hole and thread features' threads; a
product moves them with `ThreadCylinder::transformed`. It returns
`ThreadLine { prim, visible, thread }`, to be drawn thin (ISO 6410).

- The thin diameter (`thin_diameter`) is the major one for a tapped hole
  and the ISO 68-1 minor one, `d − 1.082532·P`, for a shaft.
- Seen along the axis: three quarters of the thin circle, at the thread
  end nearer the eye, open in the upper right quadrant (from 100° to 10°).
- Seen side-on: the two thin lines along the thread.
- Other angles draw nothing.
- Visibility uses the same rays as edges. A tapped hole's lines lie in the
  material, so they are hidden unless a section cuts through them. A
  shaft's lines are tested at the surface in front of them, so they show
  where the shaft does. Hidden lines come only with `opts.hidden`.

**Products.** `project_instances(&[(&Solid, Transform)], frame, opts)` and
`section_instances` place each solid by its transform and project them
together. `source.0` is the instance's index.

**Speed.** For parts with thousands of faces:

- Face charts, edge pieces and silhouettes are built in parallel, one item
  per face. Visibility intervals run in parallel too, one item per piece.
  This uses `std::thread::scope` with up to 16 threads, and runs serially
  on wasm.
- Edge kinds use one edge-to-face map per solid instead of
  `Solid::edge_faces`, which scans every face for each edge.
- Marching-square contours skip a face whose normal is more than 15° off
  square to the view at every point of a 13 × 13 sample, which is most
  faces.
- Crossing pairs are each tested in one grid cell, with no hash set.
- A ray tests first the faces whose triangles it hits, and tests each face
  at most once.

**Broken and break-out views.** A broken view is a map of the view plane onto
the paper (`drafting_symbols/fold.rs`, [drawing-views.md](drawing-views.md));
break-out and limited views cut the strokes with `clip_strokes` (section 6).

**Usual defaults** for axes, centre lines and threads. Read from the settings of the reference program, which may hold local changes:

| Setting | Value |
|---|---|
| Generate axis | off |
| Generate center lines | off |
| Generate threads | off |
| Generate fillets | on (boundary) |
| Hidden lines | off |
| Axis size | 30 |

New views should therefore start without axes, centre marks and threads.

## 8. Drafting symbols

`kangal_core::drafting_symbols` is a library of pure functions. Each one
turns points, positions and texts into a `Vec<draw2d::Stroke>` in sheet
millimetres. It holds no document state. The drawing document keeps the inputs,
the dimension and annotation tools call these functions to draw, and the canvas
and the PDF / DXF writers paint the strokes as they paint everything else.

**Style.** `Style` holds every size and pen the symbols share.
`Style::default()` takes the values usual for ISO drawings; the rest come from ISO 129-1 and
ISO 3098:

| Value | Default | Source |
|---|---|---|
| text height | 3.5 mm | usual for ISO |
| tolerance text | 0.7 of the text height (2.5 for 3.5) | ISO 3098 one size down |
| arrow | 2 mm long, 30° included angle, open | usual for ISO |
| oblique stroke | 3 mm | usual for ISO |
| dot | 1 mm across | ISO 129-1 proportion |
| extension line gap and overshoot | 2 mm and 2 mm | usual for ISO |
| dimension line past turned-out arrows | 5 mm | usual for ISO |
| text above the dimension line | 1 mm | ISO 129-1 |
| gap around text and in frames | 0.5 mm | usual for ISO |
| centre and axis lines past the outline | 3 mm | ISO 128-24 practice |
| rounding | 0.01 mm and 0.01°, trailing zeros dropped | usual for ISO |
| pens | thin 0.25, chain 0.18, frame 0.35 | ISO 128 |
| arrow placement | automatic | usual for ISO |

**Modules.**

- `arrow`: the terminators (open, filled, closed, oblique, dot, none),
  `arrows_fit`, and `ArrowPlacement` (Auto, Inside, Outside). Arrows turn
  outside when the line is shorter than two arrows plus one arrow length
  between them. Obliques and dots never turn.
- `tolerance`: `DimText` (prefix, value override, suffix, tolerance) and
  `value_block`, which lays the value out as a `TextBlock`. The tolerance
  forms are:
  - none;
  - `±t`;
  - deviations, stacked upper over lower in the small size, with equal
    deviations written as `±`;
  - limits, which replace the value;
  - an ISO 286 class or fit (`H7`, `H7/g6`), optionally followed by the
    deviations of the first class in brackets.
- `iso286`: the IT1 to IT18 grades and the fundamental deviations up to
  500 mm, for holes A to H, JS, K, M, N, P, R, S, T, U, X and shafts a to h,
  j, js, k, m, n, p, r, s, t, u, x.
  - j has the grades 5 to 7. t begins above 24 mm; below that u is used. x is
    held up to 40 mm: two open tables were found to say the same for all other
    values, above 40 mm only one of x was found.
  - Holes from K up follow the special rule: ES = -ei + delta, for fine
    grades, outside the smallest size range.
  - JS and js are exactly half the zone each way (js7 at 45: 0.0125), as
    in the edition of 2010; older tables round an odd zone down first.
  - `deviations("H7", 25.0)` gives `(0.021, 0.0)`, and `fit("H7/g6", d)`
    gives both classes.
- `dimension`:
  - `linear`, with `Orientation` Horizontal, Vertical, Aligned or
    Along(dir);
  - `angular`, where each line counts both ways from the vertex, so `at`
    picks any of the four angles;
  - `radius`, with an `R` prefix. Inside the arc the line runs from the
    centre; outside it, the arrow points in;
  - `diameter`, with a `Ø` prefix. An `at` outside the circle carries the
    text there;
  - `chamfer`: a leader with a shoulder, written as `2 × 45°`, `2 × 3`,
    a length or an angle;
  - `chained`, `stacked` (parallel, a given spacing apart) and
    `cumulated` (running dimensions: an origin circle, then one arrow and
    one value along each extension line);
  - `extension_line` and `dimension_line` are public for the dimension tools' own layouts.
    Text is aligned with its line, above it, and readable from the bottom
    or the right. When it does not fit between the extension lines it moves
    past the second end, and the line runs on under it.
  - `Dim::text_shift` moves the text along the line, as when it is dragged.
- `gdt`:
  - the 14 ISO 1101 characteristics, each drawn as geometry, never as a
    font glyph;
  - `control_frame`: the cells are twice the text height. The symbol cell
    is square, then come the tolerance (Ø, value, circled M or L) and one
    cell per datum, each with an optional modifier;
  - `control_frame_with_leader`;
  - `datum_feature`: a filled or open triangle on the feature, a leader
    and the square with the letter;
  - `datum_target`: a point (cross), a line (two crosses joined) or an
    area (phantom outline, hatched). Its circle is split, with the label
    below and the area size above.
- `roughness`:
  - `surface_texture` draws the ISO 1302 symbol for any process, material
    removal required (bar) or not allowed (circle), with all around as an
    option.
  - The requirement texts take ISO 1302 positions: a and b under the bar,
    c above it, d right of the vee, e left of it.
  - The legs rise 1.4 h and 3 h at 60°; the long leg is longer when b is
    written. The symbol stands on the surface along any normal.
- `annotation`:
  - `leader`, with any number of break points, and `leader_text`, which
    adds a shoulder with text;
  - `balloon`: a circle at least 1.5 text heights in radius, centred
    text, and a leader ending in a dot or an arrow;
  - `centre_mark`: chain lines, which become continuous thin lines on
    small circles;
  - `axis_line` (the midline of two edges) and `axis_through`;
  - basic `weld` symbols (fillet, square, V, bevel, spot) on the arrow
    side, the other side or both, following ISO 2553 system A. A dashed
    identification line marks a weld on one side only.
- `table`:
  - `Table`: fixed or fitted column widths, alignment, a header rule, and
    growth down from the upper left or up from the lower left (a bill of
    material standing on the title block);
  - `title_block`: an ISO 7200 block 180 mm wide, laid out in four rows
    of 9 mm. Its lower right corner sits at the frame corner. The people
    and departments go on the left, the document type, status, title and
    supplementary title in the middle, and the legal owner, identification
    number, revision, date, language and sheet on the right. Every field
    prints its label. The title and the identification number are written
    in 5 mm, and values too long for their cell shrink to fit.

**Not built.** Weld symbols have no supplementary symbols or contours beyond
what section 14 lists. The canvas and the writers do not blank behind text. Lay
symbols are passed as text; the ⊥ lay is not in the PDF font.

## 9. The drawing document

### Files

- **Model:** `crates/kangal-drafting/src/drawing.rs` holds the model, its checks
  and the file body.
- **Format:** `crates/kangal-model/src/drawing_format.rs` holds the format types and
  schema. The spec is `docs/format/kdraw.md` and its schema is
  `docs/format/kdraw.schema.json`.
- **Frames:** `drawing_view.rs` (`kangal-drafting`) computes the view frames and
  placement, and projects views through `hlr`.
- **Sources:** `drawing_source.rs` (`kangal-drafting`) holds the resolved sources
  the workspace keeps in `Cx::drawing`.
- **Session** (`kangal-core`): `drawing_session.rs` handles the tree, out of date,
  Update, Delete, enabling and sheet points.
- **Layout:** `kangal-core/src/drawing_display.rs` lays out the sheet.
- **Workspace:** `kangal-core/src/workspace_drawing.rs` covers New Drawing, sync,
  the hand-over of a picked plane, and Save.
- **Commands** (`kangal-cmd-drafting/src/`): `commands/drawing.rs` holds the sheet
  commands and View Properties; `commands/drawing_views/` holds the view
  commands.
- **Module:** `kangal-cmd-drafting/src/modules/drafting.rs`.

### The document

- **File:** a `.kdraw` file.
- **Contents:** a drawing holds its standard (ISO), a list of the documents
  it shows and its sheets, one of which is active.
- **Document list:** each entry has an id and a path relative to the
  drawing, as a `.kproduct` file has.
- **Ids:** sheets and views share one id counter. In the tree and the
  selection, an id is `drawing::item(id)`.
- **Tree:** Drawing > Sheet.N > views. A view whose source is missing or out
  of date shows the problem on its row.
- **Name and properties:** the drawing's name, part number, description and
  custom properties are those of the document. The title block shows them.

### Sheets

- **Paper:** ISO A0 to A4, portrait or landscape. The usual default elsewhere is A0
  landscape.
- **Settings:** a sheet also holds a projection method (first angle under
  ISO), a scale (1:1) and its views.
- **Frame:** 20 mm from the left edge and 10 mm from the others. It has grid
  references: numbers along the top and bottom, and letters (without I and
  O) down the sides.
- **Title block:** 180 x 36 mm in the bottom right corner, after ISO 7200.
  - Its cells: title, created by, approved by, drawing number, revision,
    projection symbol, scale, format, sheet number, date, mass and material.
  - A drawing number or title the drawing leaves empty (or set to its own
    name) comes from the document its views show. The source is the first open view source of
    the sheet, else of the drawing. The drawing number is that part's
    number, and the title is its description, else its part number.
- **Commands:** New, Rename, Delete and Activate Sheet, and Sheet Setup.
  - Delete keeps the last sheet.
  - Activating a sheet is not an undo step.

### Views

- **What a view stores:**
  - its kind;
  - its source, an id in the document list;
  - its `ViewFrame`, scale, position (sheet mm, the view's origin) and name;
  - its letter (sections, details and auxiliary views);
  - its hidden-lines flag;
  - a cache of the projected strokes and the source fingerprint they came
    from.
- **Frames:** a frame looks along -(x × y).
- **Front:** the frame comes from a picked plane or planar face.
  - A face is seen from outside the material.
  - With no 3D window, Front uses the XY, YZ or ZX plane; ZX, the model's
    front, is the default.
- **Projection:** left, right, top, bottom or rear.
  - First angle puts the view on the side it is looked at from, so the view
    from the left goes right of its parent. Third angle puts it on the
    other side.
  - The view is lined up with its parent, 20 mm away.
- **A new view stays on the sheet** and in line with its parent; what does not
  go there is said and the scale or sheet that takes it offered
  ([drawing-views.md](drawing-views.md), "Scale and place of a new view").
- **Isometric:** looks along -(x + y + n) of its parent, or of the model's
  front when it has no parent.
- **Auxiliary:** folds out of the parent about a line at a typed angle.
- **Section:** takes a cut line in the parent, typed or clicked twice.
  - The cut plane holds the line and the parent's look direction.
  - The section view looks along the line's normal, folded out like an
    auxiliary view.
  - It is projected with `hlr::section`; the cut faces are hatched at 45
    degrees with a 2.5 mm pitch.
  - Names run A-A, B-B and so on. The letters are shared with details and
    auxiliary views.
- **Detail:** takes a circle in the parent, typed or clicked (centre, then a
  point on the circle).
  - It is drawn at twice the parent's scale and clipped by the circle with
    `Prim::clipped`.
- **Options:** new views use `HlrOptions { hidden: false, smooth: true }`. View Properties turns hidden lines on.
- **Products:** with a product source, every instance is drawn in place.
- **Moving views:** dragging a view moves the views made from it. A view
  that is lined up with its parent moves only along that alignment.
- **Deleting views:** Delete of a view also deletes the views made from it.

### Associativity

- **Sources:** the workspace resolves every source that is open into
  solids.
  - It does so in `sync_drawings`, after `sync_products`.
  - Each source gets a fingerprint: FNV-1a of its features, parameters and
    product, taken recursively through the products, and whether its sheet
    metal is shown flat.
- **Out of date:** a view is out of date when its cache's fingerprint
  differs from its source's.
  - Then the drawing is out of date and Update is enabled.
- **Update:** reprojects the out-of-date views as one undo step. Selected
  views whose source is open are projected again too, although nothing
  changed: a view keeps its stored lines until then.
- **Closed sources:** a source that is not open does not make the drawing
  out of date. Its views show their cache.
- **Picking in the 3D:** while Front View waits for a plane, a plane or face
  picked in a part's window is handed back to the drawing and fills the
  box.

### The sheet

`Session::drawing_sheet()` returns the active sheet in sheet mm:

- **Frame and title block:** drawn with a 0.7 pen.
- **Views:** scaled and placed, each with its label below it: the name at
  3.5 mm and the scale at 2.5 mm.
- **Callouts in the parent views:** section lines, detail circles and
  auxiliary arrows.
- **ISO pens:**
  - visible: 0.5, continuous;
  - hidden: 0.35, dashed;
  - axis: 0.25, chain;
  - hatch: 0.25.

The canvas calls `drawing_point(p)` while `drawing_wants_point()` is true,
as Section and Detail View do.

### In the app

- **Sheet clicks:** while `drawing_wants_point()` is true, a click on the
  sheet goes to `drawing_point(p)`, in sheet mm, instead of picking the
  view under it (`sheet_canvas.rs`).
- **Tree:** a drawing's tree draws `drawing_tree()` (`drawing_tree.rs`).
  - A click selects a sheet or a view.
  - A double-click on a sheet activates it; on a view it opens View
    Properties.
  - The contextual menu offers the sheet's or the view's commands.
  - A view behind its 3D carries the update mark (`DrawingRow::out_of_date`).
    A view whose 3D was not found carries the failed mark.
- **Files:** Save proposes the extension of the document's
  `DocumentKind` and names its filter after it. File > Open offers
  `.kdraw` with the other documents; Existing Component does not.

### Dress-up

New views draw no axis lines, centre marks or threads; the defaults are off (section 7). View Properties has three rows that turn them on per
view:

- **Axis lines:** `hlr::axes`, the `Axis` marks.
- **Centre marks:** the `Center` marks.
- **Threads:** `hlr::threads` of the source's threads (Thread/Tap features,
  threaded holes) and their pattern copies (`Resolved::threads`), drawn thin, and dashed where
  hidden.

How they are kept and drawn:

- **Cache:** they are stored in the cache (`ViewCache::marks`,
  `ViewCache::threads`) and projected again with the view.
- **Overshoot:** marks run 3 mm of paper past the outline. A change of
  scale therefore projects a view that has marks again.
- **Details:** a detail clips them to its circle.

Threaded holes and the parts of a product draw their threads too (section 14).

### Blocks (Insert DXF)

Insert DXF reads an ASCII DXF file into the active sheet as a 2D block
(`drawing_block.rs`):

- **Request:** the command asks for a file with `FileRequest::Import`.
  While a drawing is active, `Session::import_filter()` makes that a DXF
  filter.
- **Reading:** the bytes come back through `import_file`, which reads them
  with `export::dxf_import::read` and hands the strokes to the command.
- **Placing:** a click puts the block's lower left corner there. OK
  centres the block on the sheet.
- **Storage:** the block keeps its strokes, in the format's generic
  `Stroke` / `Prim` / `Pen`, so the file is not needed again.
- **On the sheet:**
  - it is listed after the views in `drawing_views()`, with `framed: false`;
  - it drags alone;
  - Delete removes it.

## 10. Dimensions and geometrical tolerances

Dimensions, tolerance frames and datum features are stored objects of a view
(`View::dimensions`, `View::gdt`; `drawing_dim.rs`). They take their ids from
the drawing's counter, are kept in the view plane (model mm), and move with
the view.

### References, not coordinates

A dimension refers to projected edges through `GeomRef`:

- **`edge`:** the model edge the projected edge comes from, as
  `hlr::ProjectedEdge::source` gives it (solid, B-rep edge, or a face's
  outline). Every cached edge stores it (`CachedEdge::source`).
- **`point`:** the point that counts (start, end, middle, centre), or the
  whole edge.
- **`last`:** the geometry the edge had when it was last found.

After every projection (`drawing_session::reproject`), `drawing_dim::refresh`
looks each reference up again, in this order:

1. The same edge with the same geometry: nothing changed.
2. Any edge with the same geometry: the model's edges were numbered anew
   (B-rep edge numbers are not stable across a rebuild). The reference takes
   the new number.
3. The same edge, moved: the model changed, and the dimension follows.

Pieces of one edge (split where it turns hidden, clipped by a detail) count
as one: a line from its first to its last point.

A reference found nowhere marks the dimension `lost`. It is drawn from `last`, and the view's tree row reports how many
dimensions and tolerances lost their geometry. A frame or datum on a lost
dimension is lost too.

**Limit of the rule:** when the model's topology changes, the same number may
name another edge of the same shape. Step 3 then follows the wrong edge. Step
2 avoids this whenever the dimensioned edge itself did not move. Persistent
edge names from the kernel would close this; there are none.

### Tools

Every tool takes clicks on the sheet (`drawing_point`):

- A click within 1.5 mm of an edge picks the edge. Lines, circles and
  arcs that come from a model edge or a face's outline are picked; spline
  polylines are not. A circle seen edge-on is a line (section 6), so a
  turned part's rims are picked in its side view.
- **Diameters on outlines:** two outlines of one cylinder
  (the same face, both sides) measure their distance written with Ø, the usual way for a turned part in its side view; the
  Diameter tool on one outline takes the other with it. Front, projection,
  auxiliary and section views share the projection, so all have it (in a
  section, the cut edges are model edges already). The dimension follows
  the outline by its face and side through an update (section 10's
  lookup).
- Once enough is picked, a click on empty paper puts the dimension line
  there. OK puts it 10 mm off what it measures.

| Tool | Picks | Makes |
|---|---|---|
| Dimensions (`drw_dimension`) | 1 or 2 edges | Line: length. Circle: diameter. Arc: radius. Two parallel lines: their distance, square to them. Two other lines: their angle. A line and a circle: centre to line, square to the line. Two circles: centre to centre. |
| Chained, Cumulated, Stacked | 2 or more | Points: a line's end nearer the click, a circle's centre. Stacked lines are 7 mm apart. |
| Angle | 2 lines | The angle on the side of the click. |
| Radius, Diameter | 1 circle or arc | R / Ø. |
| Chamfer | 1 line, optional reference line | length x angle (reference: the view's x). |

**Orientation** (Dimensions and the chains): Automatic, Horizontal, Vertical
or Aligned. Automatic goes by these rules:

- a dimension line put above or below the points measures horizontally;
- one put beside them measures vertically;
- otherwise it measures along the points.

The values are model lengths: the symbols are drawn in the view plane with a
style shrunk by the view's scale (`view_style`). Text, arrows and gaps
therefore keep their paper size (3.5 mm text) at any scale.

**Moving and deleting:**

- A dimension or note is listed in `drawing_views()` after the blocks (not
  framed), so the canvas picks and drags it. A drag moves its `at`.
- Delete removes it.
- Deleting a dimension deletes the frames and datums on it.

### Slanted views

An isometric view (ISO 5456-3) draws lengths and angles by its own measure: an
edge of 100 is 81.65 long on it. `drawing_true.rs` says which views look
aslant and which measures are true all the same.

- **Slanted:** an isometric view; a front view made like a kept view that
  looks along no axis and square at no flat face; every detail, section or
  projection of one. A front view on a picked plane is not.
- **True anyway:** a circle drawn as a circle, its arc length, the distance
  between the two outlines of a cylinder, what Generate Dimensions keeps (it
  compares with the 3D), and a value typed by hand.
- **Refused:** every other dimension, coordinates, hole and point tables, by
  the tool, by Re-route and by Replicate Note, at the click and with the
  reason.
- **Older drawings** keep their numbers. The view's tree row says how many are
  not true, and an agent reads `slanted` on the view and `not_true` on the
  dimension.

Not built: the true length of the 3D edge written in such a view, with
extension lines along the axes.

### Dimension Properties

Dimension Properties takes a clicked or selected dimension. Its rows:

- **Prefix** and **Suffix**.
- **Value:** empty writes the measured value; text replaces it (a fake dimension).
- **Tolerance:**
  - none;
  - plus-minus;
  - deviations (upper not below lower);
  - limits;
  - ISO 286 class or fit. Each class is checked with
    `iso286::ToleranceClass::parse`, and the deviations can be written.
    A fit can be chosen by what it is for (`Fit for`), and the row below says
    the sizes or the play it gives at the size measured. The deviations of
    cd, ef, fg, v, y to zc, their holes and J are not held: they follow from no
    rule to the micrometre, and tables of a paid standard do not go into the
    repository. Such a class is written alone (`z6`); with deviations it is
    refused with the way round (type them, the class as suffix).
- **Arrows:** open (the ISO default), filled, closed, oblique, dot or none.

### Geometrical Tolerance and Datum Feature

**Geometrical Tolerance:** the first click attaches the frame to a dimension
(a click inside its box) or to an edge (at the point clicked). The next click
places it. Its rows:

- characteristic: one of the 14 of ISO 1101, Position by default;
- value;
- cylindrical zone;
- up to three datum letters.

The frame's leader ends on the middle of a dimension line or on the edge.

**Datum Feature:** a filled triangle on the edge or dimension, with its
letter in a square. It proposes the next letter that no datum of the drawing
has yet.

### Not built

- Dimensions between two views: a dimension belongs to one view and is
  measured in its plane.

## 11. Annotations, 2D geometry and the bill of material

`drawing_annot.rs` holds the model, `commands/drawing_annots.rs` the
tools.

### Owners

An annotation belongs to a view or to the sheet where
the active view takes what is drawn. Here the first click decides: the
smallest view box that holds it, or the sheet. A view's annotations
(`View.annotations`) are kept in its plane, in model mm. They move with
the view and are sized by `drawing_dim::view_style`, so they print at
paper size whatever the scale. A sheet's annotations
(`DrawingSheet.annotations`) and tables (`DrawingSheet.tables`) are in
sheet mm.

### Targets

A text, balloon or roughness symbol points at a `Target`. That is
either a `GeomRef` to a model edge with the point picked on it, or a
fixed point. Edge targets follow the edge on Update, the same way
dimensions do: `drawing_annot::refresh` runs with
`drawing_dim::refresh`. A lost edge is counted in the same
"lost their geometry" report and drawn where it last was. Axis lines
between two lines and centre lines of a circle or arc refer to their
edges only, and are drawn from them.

### Tools (DRAFTING ribbon)

- **Annotations:**
  - *Text*: an edge click, then the place, gives a text with a leader;
    a click on empty paper gives a text without one.
  - *Balloon*: numbered with the next free number, or with the BOM row
    of the clicked component.
  - *Roughness*: an edge click, then a click on the side the symbol
    stands on. ISO 1302 process, requirement, method and all-around.
  - *Axis Line*: two lines.
  - *Center Line*: a circle or an arc.
  - *Area Fill*: corner clicks, closed by a click on the first corner
    or by OK. Hatched (angle, spacing in paper mm) or solid.
- **Geometry:**
  - *Line*, *Circle*, *Arc*: clicks, snapped to the ends and centres of
    the view's edges.
- **Tables:**
  - *Bill of Material*: takes a view of a product (the only one at
    once, otherwise a pick). A click places its lower left corner; OK
    stands it on the title block at the right margin.
  - *Generate Balloons*: a product view.
  - *Table*: rows, columns, the cell texts (`|` between cells, `;`
    between rows) and a header row. A click or OK places it.

Every annotation and table is listed in `drawing_views()` without a
frame, so it is picked, dragged (one undo per drag) and deleted like a
dimension.

### Bill of material

`workspace_drawing::bom_of` builds the rows from the product's first
level. Components that use the same document are one row: its part
number, its quantity and whether it is a product. The rows are kept in
the table (`TableContent::Bom`) and taken again on every Update
(`refresh_boms`). `Resolved::solid_rows` maps each projected solid to
its row. A balloon on a component's edge carries its row number, and
Generate Balloons puts one balloon on each row not yet ballooned in the
view. It uses the longest visible edge of an instance of the row and
places the balloon outwards from the view's middle. Deleting the view
deletes its bill of material.

## 12. Generated dimensions and dimension picks

**Generate Dimensions** (`drw_generate_dimensions`) reads the dimensions the
model was made with (`drawing_generate/`, taken with every source refresh into
`Resolved::design`):

- of a sketch, the active dimensional constraints (length, distance, radius,
  diameter, angle); a distance from the axis of a turned feature becomes the
  diameter it makes;
- of a feature, what is not in its sketch: the lengths of a Pad or Pocket to
  both sides, a Hole's diameter, depth and head, the radius of a fillet, the
  length of a chamfer, the spacings of a rectangular pattern;
- of a product, the Offset and Angle constraints between its components, and
  the dimensions of its parts where they stand (off at first: they are many).

Each has a name (`Sketch.1\Length.3`, `Pad.1\FirstLimit`) stored in the
dimension's `generated` member, so a second run adds nothing. A dimension goes
into the first picked view (all views of a model when none is picked) where its
ends project onto edges of the view and the projected value equals the one in
space: only a view that shows it true size takes it. Visible edges go before
hidden ones, and hidden ones can be left out. Equal rounds of one sketch or
feature, with the copies patterns and mirrors made of them, get one dimension
with their number in the view before it (`4x R8`), also where each has a value
of its own in the sketch. One undo step.

What a workshop needs (`drawing_generate/needed.rs` of the model,
`spans.rs`): a sketch is also held by dimensions nobody makes or measures.
Those to construction, to the end of an axis, to the centre of an arc under
half a turn that is no middle of a circle, a slot or a hole, and to a point
where an arc runs smoothly into the next curve are left out (`DesignDim::holds`)
and told with their number; a tick brings them. A joint where the curve turns
back in the measured direction, the narrowest place of a neck, keeps its size.
What such a sketch says by places alone is added: the radius of an arc, the
diameter of a circle (`Sketch.1\Arc.3`). So are the sizes over all of a part
(`Overall\X`), unless a length runs between the same two levels or a round part
is as wide as its diameter. Two lengths between the same levels of the part are
given once, in whichever views they show.

Places (`layout.rs`, `marks.rs`): lengths stand outside the view's box in rows,
the first at the offset and the next at the distance of the options (10 and 7 mm),
the short ones inside, on the side nearest what they measure and on the other
one when that is full. Each takes the first row where its line does not lie
on another, no text meets a text, a line or an edge, and it crosses no line; where
every row crosses one, the row with the fewest. A length too short for its text
has it past the end that leads out of the view. Radii, diameters, angles and
chamfers start at their own place and look round what they measure, an arc within
its own angle. All stay 2 mm clear of the frame, the title block, other views,
tables and the names of the views; the name of the own view moves below them and
must have its room too (`Ground`). What finds no place is not made: the status bar
gives the number and the names.

Turned parts (`steps.rs`): a diameter is given across the rim at the point the
sketch names, or, where a larger step hides that rim, across the two outlines
that end there; equal steps round one axis with the same tolerance get one
dimension with their number (`2x Ø25`).

A length whose zero is not drawn (`datum.rs`): a profile is often measured from
a sketch axis that lies off the part. An end on a face seen edge-on is that
face's line. For a zero without one, the lengths of the part from the same zero
(also of other sketches) are taken together: the one whose face is drawn
nearest to the zero becomes the start, and the others are measured from there.
Their values are the differences, so a tolerance of the sketch is not carried
over. Two lengths between the same levels are given once.

The status bar says how many of the model's dimensions found a place and names
the others by reason (`Why`): given already, the new start, no edge for an end,
on hidden edges only, true size in no view, given without its tolerance, only
holding the sketch, no free place.

**Generate Step by Step** shows the queue one at a time: Next keeps the
one shown, Skip drops it, OK keeps the kept and the shown, Cancel takes
all away (one undo step either way).

**Picks and placing.** A click within 1 paper mm of a line end, an arc's
end or a centre picks that vertex (a reference with a `point`); two
vertices give their distance. While a dimension waits for its place it
follows the cursor in orange (`Command::sheet_hover`, `sheet_preview`).
Dragging a length moves its line across what it measures and slides its
text along the line (`text_shift`); other kinds move whole.

**Thread Dimension** (`drw_dim_thread`): a thread's thin lines carry a
source `[THREAD_SOURCE, thread * 16 + k]`, so a click on one
dimensions the thread across its two lines (side view) or on its circle
(end view), written `M10` (coarse) or `M10x1` (fine).

**Frames** take a material modifier of the tolerance (`modifier`: `M`,
`L`) and of each datum (`A(M)`).

## 13. Editing placed items

**Annotation Properties** (`drw_note_properties`) opens what a text,
balloon, roughness symbol, tolerance frame, datum or area fill says; OK
writes it back as one undo step. A double-click on the sheet with no
command running (`Session::drawing_edit`) opens View Properties,
Dimension Properties or Annotation Properties for what is under it. Text rows of drawing texts hold several lines
(`Command::multiline`).

**Area Fill** fills by default the closed area around a click
(`drawing_region::region_at`): the view's visible edges and 2D geometry
are cut into straight pieces, split where they meet, welded, loose ends
pruned and the planar faces traced; the smallest face around the click is
filled, the separate outlines inside it left out as islands
(`AreaFill.holes`). Corners remain as a choice.

**Renumber Balloons** numbers the balloons of the picked views (else the
sheet) from 1: clockwise round each view, by rows, or to the bill of
material row of the component each points at.

## 14. Threads, marks and tables

**Threads in views.** The cosmetic threads a view draws come from
two sources: Thread/Tap features and every threaded Hole. A
hole's thread is found by its wall faces (named after the hole, element
`hole::WALL`, role Side, a cylinder), so pattern and mirror copies, split
pieces and the hole's Direction option all come along without knowing
how the copy was made. The thread starts at the hole's top (the end
nearest the hole's placement point) and runs its thread depth inward,
never past the wall. A product view walks its components (and the
components of its sub-products) and places each part's threads with the
component's placement.

**Linked texts.** A text may hold `<name>`: a design dimension
(`Pad.1\FirstLimit`, `Sketch.1\Length.3`, as Generate Dimensions names
them), a user parameter, or a property (`PartNumber`, `Description`,
`Material`, `Revision`, `Nomenclature`). The values are taken from the
view's 3D when the text is placed or edited and again at every Update, and
stored with the text (`links`), so a drawing opened without its part still
shows the last values. A name the 3D does not have is written as typed.
Texts have a frame: rectangle, rounded, circle or flag. A roughness symbol
may stand upright on a leader instead of on its surface.

**Bill of material recapitulation and user columns.** Bill of
Material has a Recapitulation option: a second table above the bill with
every part document at every level of the product and its total quantity
(sub-products, with a file or not, are walked through, not listed). Table
Properties (`drw_table_properties`) turns it on or off and adds columns of
the user's own; their texts are kept by part number, so they stay with
their part when Update reorders or drops rows.

**Weld symbols.** Welding Symbol draws ISO 2553 symbols: the arrow
to the joint, the reference and dashed lines, the basic symbol (fillet,
square, V, bevel, spot) on the arrow side, the other side or both, size
and length texts, the finish line (flush, convex, concave), the
all-around circle, the field flag and the tail with the process. With the
number of a weld of the product all but the side is that weld's
(`drawing_weld.rs`, welds.md).

**Coordinates and hole table.** Coordinate Dimension writes
`(x, y)` of a vertex in its view's plane, from the model's origin seen
in the view (`View::model_origin`: a view is centred on the middle of the
part, so its plane's own origin is not the view origin); it follows
the vertex. Hole
Table lists the holes a view shows end on: whole circles whose model edge
borders a hole wall (a cylinder whose material is outside it), concentric
circles merged into one hole of the smallest diameter. Rows are ordered
by size, then left to right; labels are a letter per size and a number
per hole (A1, A2, B1) and are written beside their holes in the view.
Positions are measured from the model's origin or from a vertex picked
with the Origin box. Update finds the holes again.

**Text and annotation tools.** Text with Leader and Flag Note with
Leader share the Text button; Arrow draws a free arrow; Datum Target puts
the ISO 5459 divided circle on an edge or vertex, as a point (a cross) or
a circular area.

**Several views at once (`view_set.rs`).** The Front View can bring the
views from the left and from above, or all five, and an isometric one, in one
undo step. The scale is the sheet's own where all of them fit at it, else the
largest standard one that does; they stand in the middle of the free part of
the sheet. The front view can also look as a named view of the part or product
does (View From 3D); the section and the perspective of the named view are not
taken over.

**Unfolded view.** `drw_unfolded_view` puts the flat pattern of a sheet
metal part on the sheet. It is a `ViewKind::Front` whose `look.unfolded` is
set: `Resolved::shown` gives such a view the flat solids
(`sheet_metal::flat_source`) in place of the folded ones, and views made from
it inherit the flag. Where the view looks square at the pattern, the middle
line of every bend is among its marks (`CachedMarkKind::Bend`) with `UP` or
`DOWN`, angle and inner radius; from behind the two words change places. A
part that lost its sheet metal leaves the view as it was, marked out of date.
Generate Dimensions passes it over.

**Not built:** 2D components kept in a catalogue; the hole table does not list
holes seen side-on. Hole notes, tables with all data of a hole and the check of
the dimensions are in [shop-notes.md](shop-notes.md).

## 15. Interrupted and moved dimensions, notes made again

**Interrupted and moved dimensions.** `drw_dim_interrupt` takes a stretch out
of an extension line between two clicks (`Dimension::gaps`,
`drawing_dim_gaps.rs`). A gap says which line and how far from the measured
point it begins and ends, so it follows the dimension; it is cut out of the
finished strokes, whatever drew them. `drw_dim_reroute` gives a dimension other
edges: it picks with the tool that makes that kind (`DimensionTool::in_view`),
keeps place, text, tolerance and format, and refuses another kind. Where the
old place would read zero across the new edge, the dimension goes to its
default place.

**Notes made again.** `drw_note_replicate` puts a text, balloon or symbol on
each edge clicked, as far from it on paper as the first from its own. The links
of a text are taken from the view it is put in: a text with `<name>`s is the
template, also for views of another part. Balloons take the row of the part
they point at, or the next number; datum targets the next number of their
letter.

## 16. Point table

`drw_point_table` lists the vertices clicked in one view: `TableContent::Points`
with a `GeomRef` per row (`drawing_points.rs`), looked up again at Update as a
dimension's are, measured from the model's origin or a picked point, and tagged
P1, P2 ... in the view.

## 17. A drawing by its things

A person points at a sheet; a script and the journal name what is on it. Both
end in the same events of the `Session` (`kangal-core/src/drawing_pointer.rs`):

| Event | What it does | Step |
|---|---|---|
| `drawing_click(p)` | the point goes to a tool that takes points, else the smallest frame under it is clicked, else nothing is selected | `sheet_point`, `click`, `click_empty` |
| `drawing_click_part(view, name)` | a click where it picks that part of the view | `sheet_point` |
| `drawing_move_view`, `drawing_move_end` | a drag as the hand makes it, frame by frame | one `sheet_move` |
| `drawing_move(item, legs)` | the whole drag | the same |
| `drawing_move_all(moves)` | several things, each its own way: all as one undo step, or none and which one cannot | a group of `sheet_move` |

Sheets, views, blocks, dimensions, notes and tables have ids of one count, and a
`click` takes them as it takes features, also in a replay.

**Parts of a view** (`kangal-drafting/src/view_parts.rs`) are `Edge.3`, `Thread.1`
and `Axis.2`, counted from 1 in the order the view holds them, and their points
`Edge.3.start`, `.middle`, `.end`, `.center`, and of what is round `.left`,
`.right`, `.bottom`, `.top`. The names hold until the view is projected again. The tools know only clicks, so a name leads to a place: along
the edge the first point is taken where a click picks this edge and no vertex is
near. An edge that lies wholly under others, or comes from no edge of the 3D, is
refused with the reason. The journal keeps the point, not the name.

**A drag in legs.** A dimension with automatic orientation turns when it is
pulled past its points, and a move then does something else to it. The step
keeps one leg for each way it measured, so a replay puts it where it was put.

**For agents** no tool is new: those of the sketch and the solid understand a
drawing (`kangal-mcp/src/tools/calls_drawing.rs`). `click_feature`, selection
boxes, `activate` and `drag` take a thing by name or id, `click_sub` a part of a
view, `sketch_point` and `sketch_hover` a place. `get_state` has the sheets with
all that is on them under `drawing` (`state/drawing.rs`), with how many lines a
view has; `list_subs` and `find_subs` of the view give the lines
(`find/drawn.rs`).
