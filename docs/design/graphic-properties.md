# Graphic properties and the Properties window

The user gives colour, transparency and line style to what is in the
tree through Edit > Properties (Alt+Enter). OpenKangal does the same, and stores
the values in the part.

## The data

One value type, `graphics::Graphics`, every member optional (absent means
inherited):

| Member | For | Values |
|---|---|---|
| `fill` | bodies, solid features, surfaces, faces | red, green, blue 0-255 |
| `opacity` | the same | 0-100 percent (100 = opaque, the default) |
| `line_color` | sketches, curves, points, reference elements | red, green, blue 0-255 |
| `line_width` | sketches, curves | `Thin`, `Medium` (default), `Thick` |
| `line_type` | sketches, curves | `Solid` (default), `Dashed`, `Dotted` |

They live in **one field of the document**, `DocState::graphics`
(`GraphicsTable`): a list for bodies, features and sketches keyed by feature
id, and a list of face overrides keyed by the stable `FaceName`. It is **not**
a member of `Feature`: what a feature builds does not depend on it, the feature
list the update compares is unchanged by a colour, and a colour change never
rebuilds geometry (test `a_colour_change_is_not_a_reason_to_rebuild`). An
override or entry whose face or feature no longer exists is kept in the file
and ignored at display, like other dangling names (a face override survives
an upstream dimension change because the name is stable; test
`a_face_override_survives_an_upstream_change...`). Nothing is written when
nothing is set.

A surface feature (Fill, Join, ...) takes a fill and a transparency like a
body, a curve feature the line properties of a sketch, a point feature a
colour. A click on a piece of a curve means the whole curve; one on a face of
a surface the face. `Visible::solid_lines` holds the line look of every shown
solid. A curve with a thickness or dashes is drawn anew in every frame
(`viewport/line_styles.rs`), since both are measured in pixels; one with a
colour alone stays in the kept picture.

## The faces a colour belongs to

A face painted whole keeps its colour on all pieces when it is cut. A piece, or
a face of a graph, is found by what it was when it was painted, not by its
number (naming.md, "Picks that rest on a number"; `GraphicsTable::looks`). The
Properties window takes over the names of now when it opens.

## Inheritance

Resolved at display, once, in `Session::visible()` (`Visible::solid_looks`, one
`FaceLook` per face of each solid; `ShownSketch::look` for a sketch):

1. the face's own override, else
2. the feature that made the face (`FaceName::feature`; for a pattern's copy
   that is the pattern feature), else
3. the body, else
4. the default material colour (`graphics::DEFAULT_FILL`, fully opaque).

Colour and opacity are inherited independently (a half transparent body keeps
the colours of its features). A selected or pre-highlighted element still shows
the selection colours over the resolved colour; the one exception is the
Properties window itself, whose targets are the selection: while it is open
the views do not paint them in the selection colour (`Command::paints_selection`),
or the colours it previews would be hidden (the tree still shows the selection). The GPU renderer, the CPU
(painter) fallback and the MCP picture all read `visible()`, so they agree.
Transparent faces (opacity under 100) are drawn after the opaque ones with
blending; the GPU path does not write depth for them.

## The window

Command `object_properties` ("Properties"; the read-only document properties
of File > Properties stay the command `properties`). Edit menu, the tree's
context menu and Alt+Enter; in the tool search and the tool library. It opens
on the current selection: bodies, solid features, faces or sketches, several
of one kind allowed (a row shows the common value or "Mixed"). With nothing it
can describe selected it is greyed out and the tooltip says why
(`Session::disabled_reason`).

One window, the feature dialog rules of the project (features.md §11): OK,
Apply, Cancel; the dialog edits a draft table that the view draws live
(`Command::graphics_preview`); OK and Apply write it as **one undo step**;
Cancel drops what was not applied (Apply then Cancel keeps the applied step).
Rows, with `FieldValue::Heading` sections:

- **Feature Properties**: the object, and **Name**, an editable text row
  (`FieldValue::Edit`, set with `Session::set_field_text` or MCP `set_field`
  with `text`). A name must not be empty or used by another feature of the
  part; the row is refused with a reason and keeps its value. A generated
  name (`Pad.3`) skips a name the user already gave.
- **Graphic**: **Look like**, a box: the object clicked gives its look to the
  targets, in the draft like any other row. Taken is the look as drawn, with what
  the object inherits; a target keeps inheriting what comes out alike and gets a
  value of its own for the rest (`GraphicsTable::filled_like`). Filled things give
  to filled ones, lines to lines, a point its colour; the rest is refused at the
  click. There is no link.
  Fill colour (a colour row, below); Transparency 0-100 with a
  "Default transparency" button. For sketches: Line colour (a colour row),
  Thickness and Line type, each with a Default entry.

## Colour picker

Every place a colour is chosen is a `FieldValue::Colour { rgb, default,
mixed, can_default }` row of the generic dialog: the fill and line colours
here, the single-colour background of Tools > Options. The session gives the
colour shown (the inherited one while `default`), whether the selection
differs (`mixed`) and whether "back to the inherited colour" exists
(`can_default`); a front end reports a `Colour` with the new `rgb` and
`default: false`, or `default: true`.

- **Window** (`kangal-app/src/colour_picker.rs`, drawn by `field_grid` for any
  dialog): a swatch with the `#RRGGBB` text ("Default (#…)" while inherited,
  hatched for mixed); a click opens the picker in the row: a
  saturation-value square and a hue bar (the HSV being edited is kept while
  open, so the hue of a grey is not lost), R, G, B fields, a hex field, a
  Default button where offered, a row of the ten standard colours
  (`graphics::STANDARD_COLOURS`) and a row of the last eight colours used
  (newest first, per window, not stored). Every change is reported at once
  (the view previews it); a picker of a closed dialog opens closed again.
- **MCP**: the row is `{"type": "colour", "value": "#RRGGBB", "default",
  "mixed", "can_default"}`; `set_field` takes `"#RRGGBB"` (any case) or
  `"default"`. **Journal**: `Val::Colour { v: "#RRGGBB" | null }`.

No native colour picker and no new dependency.

## Stored form

`Graphics`, `FeatureGraphics`, `FaceGraphics`, `GraphicValues`, `LineWidth` and
`LineType` are described in `kangal-model/src/format/types/document.rs`;
`docs/format/kpart.md` has the generated reference and a hand-written section.

## Limits

* No exact sorting between several transparent bodies: transparent faces are
  drawn after the opaque ones in model order (the painter path sorts by depth
  per triangle).
* Thickness on the GPU path: lines are one pixel wide, so Thick is drawn as
  three offset copies and Thin as a fainter line; the painter path uses real
  stroke widths. The MCP picture draws a styled sketch with its colour, width
  and dashes; faces are not filled in it.
* A name is applied at OK or Apply, not previewed in the tree.

## Not built

Colours of planes, edges and constraints; per-edge line properties; a native
colour picker; copying properties between objects.
