# The `.kdraw` file format

Specification of OpenKangal's native drawing file, **format version 1**.

This document is normative. The field reference (section 4) is generated from
the description in `crates/kangal-model/src/drawing_format.rs` and checked by tests;
the rest is hand written. The same description generates the JSON Schema
[`kdraw.schema.json`](kdraw.schema.json) (draft 2020-12). The design is in
[docs/design/drafting.md](../design/drafting.md). The key words MUST, SHOULD
and MAY are used as in RFC 2119.

## 1. Identity of the format

| | |
|---|---|
| Name | OpenKangal drawing |
| File extension | `.kdraw` |
| Media type | `application/vnd.openkangal.drawing+json` |
| Uniform type identifier (Apple) | `org.openkangal.drawing`, conforming to `public.json` |
| Encoding | UTF-8 text, one JSON document (RFC 8259); a reader MUST accept an optional byte order mark |
| Magic | `"format": "kdraw"` as a member of the top-level object |

The constants are in `kangal_core::drawing` (`EXTENSION`, `MEDIA_TYPE`, `UTI`,
`FILE_TYPE_NAME`, `FORMAT_VERSION`).

## 2. Conventions

The conventions of the part format hold ([kpart.md](kpart.md) §2):
millimetres, JSON numbers as IEEE doubles, right-handed coordinates with Z up,
enumerations as strings, choices with data as externally tagged objects
(`{"Projection": {"parent": 2, "direction": "Left"}}`), member order without
meaning, optional members absent or `null`.

Sheet coordinates are millimetres on paper with the origin at the lower left
corner of the sheet, x to the right and y up. View-plane coordinates are
millimetres of the model in the view's frame.

**Unknown members.** A reader MUST keep members it does not know, in the
envelope, the drawing, every sheet and every view, and write them back
unchanged. A file whose `version` is greater than the reader's MUST be refused
("newer version").

## 3. Structure and rules

```
Envelope           format, version, id, origin, created, modified, written_by, revision
  document         the drawing
    name, part_number, description, properties, standard, next_id, active_sheet, callouts
    style, sheet_notes, changes
    documents[]    the documents the views show: id, kind, name, path
    sheets[]       id, name, paper, orientation, scale, projection, notes
      views[]      id, name, kind, source, frame, scale, position, ident, look, cache
        dimensions[]   id, kind, refs, at, prefix, value, suffix, tolerance, arrow, look, lost
        gdt[]          id, kind, attach, at, lost
        annotations[]  id, kind, at, lost
      blocks[]     id, name, position, scale, size, strokes
      annotations[] id, kind, at, lost
      tables[]     id, content, at
```

**Identity.** The envelope is the part file's envelope. `id` is the permanent
id of the drawing.

**Links by identity.** A view names the document it shows by its permanent
`id`, through the drawing's `documents` table, as a product does
([kproduct.md](kproduct.md) §3): `path` is a hint relative to the folder
of the drawing file. A reader looks for the document as a product reader does:
a document already open with that `id`; else the file at `path`; else the file
named `name` with the kind's extension next to the drawing; else any part or
product file next to it whose `id` matches. A drawing whose documents are not
found still opens and shows what its views last projected.

**Ids.** Sheets and views take their ids from one counter, `next_id`; every id
is unique in the drawing, below `next_id`, and never reused. `active_sheet` is
the id of one of the sheets. A drawing has at least one sheet.

**Views.** A view shows its `source` document through its `frame`, at `scale`
paper mm per model mm, with the frame's origin at `position` on the sheet. A
point `q` of the view plane is drawn at `position + q * scale`. A view made
from another (`parent` in its kind) shows the parent's source; the parent is a
view of the same drawing (on any sheet). A view whose parent is deleted is
deleted with it. A frame's axes are unit vectors square to each other (within
1e-6).

**Looks.** `look` of a view and of a dimension holds what differs
from the plain one: how tangent edges are drawn, a section's cut in steps, its
depth, the parts left whole and the hatching; a dimension's decimals, second
value in inches, frame and arrow side. A reader that finds none draws them
plain.

**Style, notes, changes.** `style` holds the line widths and letter heights of
all sheets; without it the usual ones hold. `sheet_notes` are rows on the
built-in title block of every sheet; `notes` of a sheet stand in the place of
those of the same name, and an empty text takes one away there. `changes` is the
list above the block. What is worked out from them (the rows, the value of a
cell that begins with `=` in a table with `look.formulas`, the values in brackets
after a general surface sign, the ring through `HoleRing.holes`) is not in the
file.

**Shapes.** `shape` of a view holds its breaks, its
limit and what is cut open in it. Breaks and the limit say only how the view is
drawn: its cache keeps the whole projection, and dimensions their true lengths.
`template` of a sheet holds a title block or frame read from a file. All of these
members are optional.

**Cache and associativity.** `cache` holds what the view last projected, in its
view plane, and the `fingerprint` of the source it was projected from. A reader
draws the cache as it is. When the source is open and its fingerprint differs,
the drawing is out of date; Update projects the view again. The fingerprint is
64-bit FNV-1a over the JSON text of the source's features and parameters (and,
for a product, of its structure and of the fingerprints of the documents it
points to), written as 16 lower-case hex digits. A writer MAY leave the cache
out; a reader then projects the view when its source is open.

**Dimensions and associativity.** A dimension, tolerance frame or datum of
a view refers to the view's projected edges through `GeomRef`: the model edge
an edge is the projection of (`source` of a `CachedEdge`: the index of the
solid among the source's solids and of the B-rep edge in it), the point of it
that counts, and the geometry it had when it was last found (`last`). After a
view is projected again, a reader looks every reference up, in turn: the same
`edge` with the same geometry; else any edge with the same geometry (the
edges were numbered anew) and takes its number; else the same `edge`, moved
(the model changed). It then takes the found geometry as `last`. Pieces of one
edge (split where it turns hidden, clipped by a detail) count as one: a line
from the first to the last point. A reference not found marks the dimension
`lost`; it is drawn from `last`. Dimensions are kept in the view plane and are
drawn with their text and arrows at paper size (3.5 mm text, ISO 129-1).

**Annotations and tables.** Texts, balloons, roughness symbols, axis and
centre lines, area fills and 2D geometry belong to a view (`annotations` of
the view, in its plane, model mm, drawn at paper size like dimensions) or to
the sheet (`annotations` of the sheet, sheet mm). A target on an edge, an axis
line and a centre line refer to edges through `GeomRef` and are looked up as
dimensions are. A bill of material (`tables` of the sheet) names its product
view by id; its rows are what the product held at its first level when it was
last updated, and a reader takes them again from the product when it is open.
A bill of material whose view is gone is an error. Their ids come from
`next_id`. They are optional.

**Looks of a view of a product or a cut part.** All optional; absent means as
before. `parts` names parts of the product and says how each is drawn, the last
entry for a name counts; `edges` gives single edges a pen of their own and finds
them by their `GeomRef` as dimensions do; an edge that is not found is drawn as any
other. `corner` and the cut away of a section say which piece of the model is left
out of the view. The table of bends names its view by id as a bill of material
does. In the stored picture `hatch_looks` and `hatch_tilts` go by the pieces of the
hatch; a reader that finds fewer than pieces takes the look by the row.

**What is not stored.** The frame, grid references and title block of a sheet
are generated from its paper, its scale and the drawing's properties; view
labels and callouts are generated from the views. None of them is in the file.

## 4. Field reference

<!-- BEGIN GENERATED FIELD REFERENCE -->

#### Envelope

The whole file: a JSON object. `format` and `version` tell a reader what it holds; the rest is about the file; `document` is the drawing. The envelope members are those of a part file.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `format` | string |  | yes | Always `"kdraw"`. A file with another value is not an OpenKangal drawing. |
| `version` | integer >= 0 |  | yes | The format version the file was written in. This specification describes version 1. |
| `id` | string |  | no | The permanent id of the document: a UUID in text form, given when the drawing is created and never changed by Save or Save As. |
| `origin` | string |  | no | The `id` of the document this one was copied from. Absent for a document that is not a copy. |
| `written_by` | [WrittenBy](#writtenby) |  | no | The program that wrote the file. Informational. |
| `created` | string |  | no | When the document was created: RFC 3339 UTC. The title block shows its date. Absent when the creating platform had no clock. |
| `modified` | string |  | no | When the file was last written, in the same form. |
| `revision` | [Revision](#revision) |  | no | Reserved for a data management system. Readers keep it verbatim and never interpret it. |
| `document` | [Drawing](#drawing) |  | yes | The drawing. |

#### WrittenBy

The program that wrote the file.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `application` | string |  | yes | Program name, `OpenKangal` for this program. |
| `version` | string |  | yes | Program version. |

#### Revision

Revision metadata, reserved for a data management system; every member is optional text, kept verbatim.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `label` | string |  | no | Revision label. |
| `author` | string |  | no | Who made the revision. |
| `date` | string |  | no | When, RFC 3339. |
| `comment` | string |  | no | Change comment. |
| `content_hash` | string |  | no | Hash of the document content. Reserved. |

#### Drawing

The drawing: its sheets and the documents its views show.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The drawing's name. A reader that opens the file names the drawing after the file instead. |
| `part_number` | string |  | no | The drawing number the title block shows, when it is not the name. Absent: the name. |
| `description` | string |  | no | The title the title block shows. Absent: the name. |
| `properties` | object: string to string |  | no | User properties (name to text). The title block shows `Created by`, `Approved by` and `Revision` from here. Default: none. |
| `units` | string |  | no | The units the document is shown and typed in: `mm`, `m`, `cm`, `in` or `ft-in` (feet with inches). The numbers of the file do not follow it: lengths are always mm. Absent: a program shows it in the units its user has chosen. |
| `standard` | [Standard](#standard) |  | no | The drafting standard. Default: `Iso`. |
| `next_id` | integer >= 0 |  | yes | The id the next sheet or view gets; greater than every sheet and view id in use. |
| `active_sheet` | integer >= 0 |  | yes | The `id` of the active sheet: the one new views go on and the canvas shows. |
| `sheets` | array of [Sheet](#sheet) |  | yes | The sheets in tree order; at least one. |
| `documents` | array of [Link](#link) |  | no | The part and product documents the views show, each once. Default: none. |
| `callouts` | integer >= 0 |  | no | How many callout letters (`A`, `B`, ...) were given out to sections, details and auxiliary views; the next view gets the letter after. Default: 0. |
| `style` | [DrawingStyle](#drawingstyle) |  | no | The line widths and letter heights of all sheets. Absent: visible edges 0.5, hidden edges 0.35, other lines 0.25 mm, letters 3.5 mm. |
| `words` | [DrawingWords](#drawingwords) |  | no | How the values of all views are written. Default: as `DrawingWords` with no member. |
| `given` | array of [GivenSize](#givensize) |  | no | Sizes the shop knows from elsewhere: the check of the dimensions does not ask for them. Default: none. |
| `sheet_notes` | object: string to string |  | no | What holds for the whole drawing, by name (`General tolerance`, `Edges`, `Surface`, `Units`, `Copyright` or a name of the user's): a row each on the built-in title block, and what a text says for `<name>`. Default: none. |
| `changes` | array of [Change](#change) |  | no | The list of changes, the oldest first. It is drawn on the title block with the newest next to it. Default: none. |

#### Standard

A drafting standard.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Iso` | `"Iso"` | ISO: first-angle projection by default, ISO 5457 frames, ISO 7200 title block, ISO 128 lines. |

#### Link

A document the views point to. Its identity is `id`; `path` only says where it was last found (the product file's link).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | string |  | yes | The permanent `id` of the part or product file. |
| `kind` | [LinkKind](#linkkind) |  | yes | What the document is. |
| `name` | string |  | yes | The document's name when the drawing was last saved (its file name without the extension). |
| `part_number` | string |  | no | The document's part number when it is not `name`. |
| `path` | string |  | no | Where the file was when the drawing was last saved: relative to the folder of the drawing file, with `/` between folders; absolute only when no relative path exists. Absent while the document was never saved. A reader looks there first, then for a file with this `id` next to the drawing. |
| `revision` | [LinkRevision](#linkrevision) |  | no | The revision of the document the drawing was saved against, as in the product file's link: `label` (`B.2`) and `content_hash` (`sha256:` and hex). Written by a vault at check-in; kept as it is otherwise. |

#### LinkRevision

The revision a link was saved against.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `label` | string |  | yes | The revision and iteration label of the document pointed to: `B.2`. |
| `content_hash` | string |  | no | The content hash of that document then, with its algorithm prefix. |

#### LinkKind

The kind of a pointed document.

| Alternative | JSON form | Meaning |
|---|---|---|
| `part` | `"part"` | A part file (`.kpart`). |
| `product` | `"product"` | A product file (`.kproduct`); a view of it shows every instance placed. |

#### Sheet

One sheet of paper.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id, from the drawing's `next_id` counter (shared with the views), never reused. |
| `name` | string |  | yes | Its name in the tree (`Sheet.1`), unique in the drawing. |
| `paper` | [Paper](#paper) |  | no | The paper format. Default: `A0`. |
| `orientation` | [Orientation](#orientation) |  | no | Default: `Landscape`. |
| `custom` | `[x, y]` |  | no | Width and height in landscape, mm, of a paper that is none of the formats; used in place of `paper`. Absent: `paper`. |
| `no_frame` | boolean |  | no | No frame, grid references and centring marks. Default: false. |
| `no_title_block` | boolean |  | no | No title block. Default: false. |
| `template` | [SheetTemplate](#sheettemplate) |  | no | The title block, or frame and title block, read from a file that take the place of the built-in ones. Absent: the built-in ones. |
| `scale` | number |  | no | The scale new views get and the title block shows: paper mm per model mm, greater than 0. Default: 1. |
| `projection` | [Projection](#projection) |  | no | Where projection views go. Default: `FirstAngle`. |
| `views` | array of [View](#view) |  | no | The views on the sheet, in tree order. Default: none. |
| `blocks` | array of [Block](#block) |  | no | The 2D blocks on the sheet (Insert DXF). Default: none. |
| `annotations` | array of [Annotation](#annotation) |  | no | Texts and 2D geometry of the sheet itself, sheet mm. Default: none. |
| `tables` | array of [Table](#table) |  | no | Its tables and bills of material. Default: none. |
| `notes` | object: string to string |  | no | Notes of its title block in place of the drawing's `sheet_notes` of the same name; an empty text takes one away. Default: none. |

#### DrawingStyle

Line widths and letter heights on paper.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `thick` | number | mm | yes | The width of visible edges, 0.05 to 5. Hidden edges, axes, dimension lines and hatching are half as wide; the frame stays 0.7. |
| `letters` | number | mm | yes | The height of the letters of notes, tables and names of views, 1 to 50. |
| `dimensions` | number | mm | no | The height of those of dimensions and tolerances. Absent: `letters`. |
| `arrow` | number | mm | no | The length of an arrow head. Absent: the height of the letters beside it. |

#### Change

A row of the list of changes.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `letter` | string |  | yes | What it is called: `A`, `B`, ... or a number. |
| `zone` | string |  | no | The field of the sheet's grid the change is in (`C7`). Default: none. |
| `text` | string |  | yes | What was changed. |
| `date` | string |  | no | The day, `2026-12-30`. Default: none. |
| `who` | string |  | no | Who changed it. Default: none. |
| `approved` | string |  | no | Who approved it. Default: none. |
| `version` | string |  | no | The revision and iteration in the vault the row was taken from (`B.3`). Absent: typed. |

#### SheetTemplate

A title block or a whole frame read from a DXF file and kept in the sheet. A text that names a field between angle brackets (`<PartNumber>`) is written with its value.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The name of the file it was read from, without folders. |
| `whole` | boolean |  | no | It is a frame with its title block, placed where the file has it; the built-in frame is not drawn. Default: false, a title block in the lower right corner of the frame. |
| `origin` | `[x, y]` | mm | yes | The lower left corner of its box in the file. |
| `size` | `[x, y]` | mm | yes | The size of its box. |
| `strokes` | array of [Stroke](#stroke) |  | yes | What it draws, from that corner. |

#### Block

A 2D drawing kept in the sheet (a DXF file inserted): its strokes, in its own millimetres with the lower left corner of their box at the origin.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id, from the drawing's `next_id` counter, never reused. |
| `name` | string |  | yes | The name of the file it was read from, without folders. |
| `position` | `[x, y]` | mm | yes | Where the lower left corner of its box is on the sheet. |
| `scale` | number |  | no | Paper mm per block mm, greater than 0. Default: 1. |
| `size` | `[x, y]` | mm | yes | The size of its box, block mm. |
| `strokes` | array of [Stroke](#stroke) |  | yes | What it draws. |

#### Stroke

A 2D primitive drawn with a pen.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `prim` | [Prim](#prim) |  | yes | Its geometry. |
| `pen` | [Pen](#pen) |  | yes | How it is drawn. |

#### Pen

A pen.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `line` | [LineType](#linetype) |  | no | The line type. Default: `Continuous`. |
| `width` | number | mm | yes | The line width on paper. |
| `color` | array of integer >= 0 |  | no | sRGB red, green and blue, 0 to 255. Default: black. |

#### LineType

An ISO 128 line type.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Continuous` | `"Continuous"` | Visible edges, frames, text. |
| `Dashed` | `"Dashed"` | Hidden edges. |
| `Chain` | `"Chain"` | Axis and centre lines. |
| `Phantom` | `"Phantom"` | Adjacent parts, extreme positions. |

#### Prim

A 2D primitive, in the millimetres of what holds it.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Line` | `{"Line": {...}}`, members below | A segment. |
| `Arc` | `{"Arc": {...}}`, members below | A circular arc. |
| `Circle` | `{"Circle": {...}}`, members below | A full circle. |
| `Polyline` | `{"Polyline": {...}}`, members below | A chain of points. |
| `Text` | `{"Text": {...}}`, members below | A line of text. |
| `Area` | `{"Area": {...}}`, members below | A filled or hatched area. |

Members of `Line`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | `[x, y]` |  | yes | Start. |
| `b` | `[x, y]` |  | yes | End. |

Members of `Arc`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | `[x, y]` |  | yes | Centre. |
| `radius` | number |  | yes | Radius. |
| `start` | number |  | yes | Start angle, radians from +x. |
| `end` | number |  | yes | End angle; the arc runs counter-clockwise from `start`. |

Members of `Circle`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | `[x, y]` |  | yes | Centre. |
| `radius` | number |  | yes | Radius. |

Members of `Polyline`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `points` | array of `[x, y]` |  | yes | Its points. |
| `closed` | boolean |  | no | The last point joins the first. Default: false. |

Members of `Text`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | `[x, y]` |  | yes | The anchor point. |
| `height` | number | mm | yes | The cap height. |
| `angle` | number |  | no | Radians, counter-clockwise from +x. Default: 0. |
| `anchor` | [Anchor](#anchor) |  | no | Which point of the text `at` is. Default: `BottomLeft`. |
| `text` | string |  | yes | One line of text. |

Members of `Area`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `loops` | array of array of `[x, y]` |  | yes | The outer loop, then the holes. |
| `pattern` | `[x, y]` |  | no | Hatch angle (radians) and spacing (mm). Absent: a solid fill. |

#### Anchor

Which point of a text its anchor is.

| Alternative | JSON form | Meaning |
|---|---|---|
| `BottomLeft` | `"BottomLeft"` | The left end of the baseline. |
| `BottomCenter` | `"BottomCenter"` | The middle of the baseline. |
| `Center` | `"Center"` | The middle of the text. |
| `TopLeft` | `"TopLeft"` | The upper left corner. |

#### DrawingWords

How the values of a drawing are written, where a dimension does not say otherwise.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `decimals` | integer >= 0 |  | no | Decimals of values, at most 6. Absent: those of the units. |
| `keep_zeros` | boolean |  | no | Trailing zeros are written (`25.00`). Default: false. |
| `comma` | boolean |  | no | The decimal sign is a comma. Default: false. |
| `inches` | integer >= 0 |  | no | Lengths are also written in inches, in brackets, with this many decimals. Absent: not. |
| `arrow` | [DimArrow](#dimarrow) |  | no | The ends of the dimension lines that say `Open` or nothing. Absent: `Open`. |
| `gap` | number | mm | no | Paper between the outline and an extension line. Absent: as the letters are high. |
| `overrun` | number | mm | no | Paper an extension line runs past the dimension line. Absent: as the letters are high. |

#### GivenSize

A size that is given elsewhere than on the drawing.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `source` | string |  | yes | The `id` of the document it is a size of. |
| `what` | [GivenWhat](#givenwhat) |  | yes | Which size. |

#### GivenWhat

Which size of a document.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Place` | `{"Place": {...}}`, members below | Where something lies along a direction. |
| `Radius` | `{"Radius": ...}`, value: number | All rounds of this radius, mm. |

Members of `Place`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `along` | `[x, y, z]` |  | yes | A unit direction of the model. |
| `at` | number | mm | yes | How far along it, from the origin of the model. |

#### Dimension

A dimension of a view. It refers to projected edges, not to 2D points, and is kept in the view plane.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id, from the drawing's `next_id` counter, never reused. |
| `kind` | [DimKind](#dimkind) |  | yes | What it measures. |
| `refs` | array of [GeomRef](#geomref) |  | yes | What it measures, in order: one line (its length), one circle or arc, two references (their distance or angle), or the points of a chain. |
| `at` | `[x, y]` | mm | yes | A point the dimension line (a radius's text) passes through, view plane. |
| `prefix` | string |  | no | Written before the value (`2x`). Default: none (`R` and `Ø` are added by the kind). |
| `value` | string |  | no | Written in place of the measured value. Default: the measured value. |
| `suffix` | string |  | no | Written after the value. Default: none. |
| `below` | string |  | no | Written under the dimension line. Default: none. |
| `tolerance` | [DimTolerance](#dimtolerance) |  | no | Default: `None`. |
| `arrow` | [DimArrow](#dimarrow) |  | no | Default: `Open`. |
| `look` | [DimLook](#dimlook) |  | no | How it is written beyond its text. Default: as `DimLook` with no member. |
| `lost` | boolean |  | no | A reference was not found when the view was last projected: drawn where it last was. Default: false. |
| `text_shift` | number |  | no | How far its text is slid along the dimension line from the middle, mm, view plane. Default: the middle. |
| `generated` | string |  | no | The 3D dimension Generate Dimensions made it from (`Sketch.1\Length.3`, `Pad.1\FirstLimit`), so it is not generated twice. Default: placed by hand. |
| `gaps` | array of [DimGap](#dimgap) |  | no | The stretches of its extension lines that are not drawn. Default: none. |
| `above` | string |  | no | Written over the value. Default: none. |
| `count` | integer >= 0 |  | no | How many rounds like its own the view showed when last projected; more than one is written before the value (`4x`). Absent: not counted. |
| `was` | string |  | no | What it said before the model changed, until somebody confirms the new value. Absent: nothing to confirm. |

#### DimGap

A stretch of an extension line that is not drawn.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `line` | integer >= 0 |  | yes | The line of which measured point, in their order, from 0. |
| `from` | number | mm | yes | Where it begins, from the measured point towards the dimension line, view plane. |
| `to` | number | mm | yes | Where it ends. |

#### DimLook

How a dimension is written.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `decimals` | integer >= 0 |  | no | Decimals of the value, at most 6. Absent: 2. |
| `keep_zeros` | boolean |  | no | Trailing zeros are written (`25.00`). Default: false. |
| `inches` | integer >= 0 |  | no | The length is also written in inches, in brackets, with this many decimals. Absent: not. |
| `frame` | [ValueFrame](#valueframe) |  | no | Default: `None`. |
| `arrows` | [ArrowSide](#arrowside) |  | no | Default: `Auto`. |
| `chamfer` | [ChamferForm](#chamferform) |  | no | How a chamfer reads. Default: `LengthAngle`. |
| `slope` | [SlopeForm](#slopeform) |  | no | How a slope or a taper reads. Default: `Ratio`. |
| `half` | boolean |  | no | Drawn half: one arrow at the first reference, the line ending past the middle. Default: false; a length to a point the view does not show is drawn so in any case. |
| `spacing` | number |  | no | Paper mm between the lines of a stacked dimension. Absent: 7. |
| `slant` | number |  | no | The angle of the extension lines of a length to its dimension line, degrees, 20 to 160. Absent: square to it. |
| `no_extension` | array of boolean |  | no | Two members: the first, the second extension line is not drawn. Default: both are. |
| `beside` | boolean |  | no | The text stands beside the dimension line, on a leader from it. Default: false. |
| `radius` | [RadiusLine](#radiusline) |  | no | Default: `Auto`. |
| `one_unit` | boolean |  | no | Not written in the second unit of the drawing (`DrawingWords`). Default: false. |

#### RadiusLine

How the line of a radius runs.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Auto` | `"Auto"` | From the centre when the text is inside the arc, else outside it. |
| `Centre` | `"Centre"` | From the centre. |
| `Arrow` | `"Arrow"` | Only the end with the arrow. |
| `Kinked` | `"Kinked"` | Bent twice: the centre is too far away to be shown. |

#### ValueFrame

What a value is written in.

| Alternative | JSON form | Meaning |
|---|---|---|
| `None` | `"None"` | Nothing. |
| `Exact` | `"Exact"` | A box: a theoretically exact dimension. |
| `Reference` | `"Reference"` | Parentheses: for reference only. |

#### ArrowSide

Where the arrows of a dimension are.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Auto` | `"Auto"` | Between the extension lines when they fit, else outside. |
| `Inside` | `"Inside"` | Between them. |
| `Outside` | `"Outside"` | Outside them. |

#### ChamferForm

How a chamfer reads.

| Alternative | JSON form | Meaning |
|---|---|---|
| `LengthAngle` | `"LengthAngle"` | `2 × 45°`. |
| `LengthLength` | `"LengthLength"` | `2 × 3`. |
| `Length` | `"Length"` | `2`. |
| `Angle` | `"Angle"` | `45°`. |

#### SlopeForm

How a slope or a taper reads.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Ratio` | `"Ratio"` | `1:10`. |
| `Percent` | `"Percent"` | `10 %`. |
| `Angle` | `"Angle"` | `5.71°`. |

#### GeomRef

A reference to a projected edge of the view.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `edge` | array of integer >= 0 |  | yes | The solid and the B-rep edge it is the projection of (`source` of a `CachedEdge`). |
| `point` | [RefPoint](#refpoint) |  | no | The point of it that counts. Absent: the whole edge (a line's length, a circle's radius; a line's middle and a circle's centre where a point is needed). |
| `last` | [CachedPrim](#cachedprim) |  | yes | Its geometry when it was last found, view plane: drawn while lost, and matched when the edges are numbered anew. |
| `among` | integer >= 0 |  | no | How many edges the view showed when it was last found: while it shows as many, `edge` still is the number of the same one; else the only edge like `last` near it is taken. Absent: not known, and `edge` counts. |
| `crossing` | [GeomRef](#geomref) |  | no | A second line: what counts is the point where the two would meet. Absent: this edge alone. |

#### RefPoint

A point of an edge.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Start` | `"Start"` | A line's or arc's start. |
| `End` | `"End"` | A line's or arc's end. |
| `Mid` | `"Mid"` | A line's middle. |
| `Center` | `"Center"` | A circle's or arc's centre. |
| `Left` | `"Left"` | The point of a circle or an arc farthest to the left, view plane. |
| `Right` | `"Right"` | Farthest to the right. |
| `Bottom` | `"Bottom"` | Lowest. |
| `Top` | `"Top"` | Highest. |

#### DimKind

What a dimension measures.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Linear` | `{"Linear": {...}}`, members below | A length (one line) or a distance (two references; between parallel lines and from a point to a line it is measured square to the line). |
| `Angle` | `"Angle"` | The angle between two lines; `at` is in the angle measured. |
| `Radius` | `"Radius"` | The radius of a circle or arc. |
| `Diameter` | `"Diameter"` | The diameter of a circle or arc. |
| `Chamfer` | `"Chamfer"` | A chamfer line, length x angle against a second, reference line (absent: the view's x). |
| `Slope` | `"Slope"` | How much a line rises against a second, reference line (absent: the view's x). |
| `Taper` | `"Taper"` | The taper of the cone two lines are the outlines of: the change of its diameter over its length. |
| `Curve` | `"Curve"` | The length of an arc, a circle or another curve along it, as projected. |
| `Chained` | `{"Chained": {...}}`, members below | Each pair of neighbouring points, on one line. |
| `Cumulated` | `{"Cumulated": {...}}`, members below | Every point from the first, on one line with running values. |
| `Stacked` | `{"Stacked": {...}}`, members below | Every point from the first, each on its own line, 7 mm of paper apart. |

Members of `Linear`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `orientation` | [DimOrientation](#dimorientation) |  | no | Default: `Auto`. |

Members of `Chained`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `orientation` | [DimOrientation](#dimorientation) |  | no | Default: `Auto`. |

Members of `Cumulated`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `orientation` | [DimOrientation](#dimorientation) |  | no | Default: `Auto`. |

Members of `Stacked`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `orientation` | [DimOrientation](#dimorientation) |  | no | Default: `Auto`. |

#### DimOrientation

The direction a linear dimension measures in.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Auto` | `"Auto"` | From `at`: beyond the points in y horizontal, in x vertical, else along the points. |
| `Horizontal` | `"Horizontal"` | Along the view's x. |
| `Vertical` | `"Vertical"` | Along the view's y. |
| `Aligned` | `"Aligned"` | Along the line through the points. |

#### DimTolerance

The tolerance written with a dimension.

| Alternative | JSON form | Meaning |
|---|---|---|
| `None` | `"None"` | None. |
| `Symmetric` | `{"Symmetric": ...}`, value: number | Plus-minus this value. |
| `Deviations` | `{"Deviations": {...}}`, members below | Upper and lower deviations after the value. |
| `Limits` | `{"Limits": {...}}`, members below | The two limits written in place of the value. |
| `Class` | `{"Class": {...}}`, members below | An ISO 286 class or fit. |

Members of `Deviations`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `upper` | number |  | yes | Upper deviation. |
| `lower` | number |  | yes | Lower deviation, not above `upper`. |

Members of `Limits`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `upper` | number |  | yes | Upper deviation. |
| `lower` | number |  | yes | Lower deviation. |

Members of `Class`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `class` | string |  | yes | An ISO 286 class (`H7`) or fit (`H7/g6`). |
| `values` | boolean |  | no | Write the deviations of the first class after it. Default: false. |

#### DimArrow

How the ends of a dimension line are marked.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Open` | `"Open"` | Two strokes. |
| `Filled` | `"Filled"` | A filled triangle. |
| `Closed` | `"Closed"` | An unfilled triangle. |
| `Oblique` | `"Oblique"` | A 45-degree stroke. |
| `Dot` | `"Dot"` | A filled dot. |
| `None` | `"None"` | No mark. |

#### GdtNote

A geometrical tolerance frame (ISO 1101) or a datum feature indicator of a view.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id, from the drawing's `next_id` counter, never reused. |
| `kind` | [NoteKind](#notekind) |  | yes | What it says. |
| `attach` | [Attach](#attach) |  | yes | What it points at. |
| `at` | `[x, y]` | mm | yes | Where it is, view plane: a frame's lower left corner, a datum square's centre. |
| `lost` | boolean |  | no | What it is attached to was not found when the view was last projected. Default: false. |

#### FrameLine

The second line of a feature control frame.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `characteristic` | string |  | yes | As the first line's. |
| `diameter_zone` | boolean |  | no | The zone is a cylinder. Default: false. |
| `value` | string |  | yes | The tolerance as written. |
| `datums` | array of string |  | no | Its datums. Default: none. |
| `marks` | array of string |  | no | As the first line's. Default: none. |

#### NoteKind

What a note says.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Frame` | `{"Frame": {...}}`, members below | A feature control frame. |
| `Datum` | `{"Datum": {...}}`, members below | A datum feature indicator. |
| `Said` | `{"Said": {...}}`, members below | A size, a surface texture or a text of the part, as written there. |

Members of `Frame`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `characteristic` | string |  | yes | `Straightness`, `Flatness`, `Roundness`, `Cylindricity`, `LineProfile`, `SurfaceProfile`, `Parallelism`, `Perpendicularity`, `Angularity`, `Position`, `Concentricity`, `Symmetry`, `CircularRunout` or `TotalRunout`. |
| `diameter_zone` | boolean |  | no | The zone is a cylinder (Ø before the value). Default: false. |
| `value` | string |  | yes | The tolerance as written (`0.05`). |
| `datums` | array of string |  | no | Primary, secondary and tertiary datums (`A`, `A-B`, `A(M)` with its material modifier). Default: none. |
| `modifier` | string |  | no | The material condition of the tolerance: `M` (maximum) or `L` (least). Default: none. |
| `all_around` | boolean |  | no | It holds all around the outline shown: a circle on the leader's knee. Default: false. |
| `second` | [FrameLine](#frameline) |  | no | A second line under the first. Default: none. |
| `marks` | array of string |  | no | What follows the value: `P10` (projected zone and its length), `F` (free state), `T` (tangent plane), `U0.1` (uneven zone and its offset), each letter in a circle, and `CZ` (common zone). Default: none. |
| `ball_zone` | boolean |  | no | The zone is a ball (SØ before the value). Default: false. |
| `above` | string |  | no | A text over the frame (`4x`). Default: none. |
| `below` | string |  | no | A text under it. Default: none. |

Members of `Datum`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `letter` | string |  | yes | Its letter. |

Members of `Said`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `text` | string |  | yes | What it says; a line break starts a new line. |

#### Attach

What a note points at.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Edge` | `{"Edge": {...}}`, members below | An edge of the view. |
| `Dimension` | `{"Dimension": ...}`, value: integer >= 0 | A dimension of the same view, by id: the middle of its line, else its `at`. |
| `Part` | `{"Part": {...}}`, members below | A note of the part the view shows. What it says comes from the part; only its place is the drawing's own. |

Members of `Edge`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `edge` | [GeomRef](#geomref) |  | yes | The edge. |
| `near` | `[x, y]` |  | yes | The point of the edge it points at, view plane (the nearest point of the edge to it). |

Members of `Part`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `note` | integer >= 0 |  | yes | The id of the note in the part (`notes` of the part file). |
| `at` | `[x, y]` |  | yes | Where it points, view plane, as the part had it last. |

#### Annotation

A text, balloon, symbol or 2D element of a view (view plane, model mm) or of a sheet (sheet mm).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id, from the drawing's `next_id` counter, never reused. |
| `kind` | [AnnotKind](#annotkind) |  | yes | What it is. |
| `at` | `[x, y]` | mm | yes | Where its text or symbol is, in its owner's plane. Lines between edges and 2D geometry do not use it. |
| `lost` | boolean |  | no | An edge it refers to was not found when the view was last projected: drawn where it last was. Default: false. |
| `pen` | [Pen](#pen) |  | no | What a line, a circle or an arc is drawn with. Absent: as a visible edge. |

#### AnnotKind

What an annotation is. Angles are counter-clockwise from the plane's x.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Text` | `{"Text": {...}}`, members below | A text. |
| `Balloon` | `{"Balloon": {...}}`, members below | A balloon (ISO 6433) centred at `at`. |
| `Roughness` | `{"Roughness": {...}}`, members below | A surface texture symbol (ISO 1302). |
| `GeneralRoughness` | `{"GeneralRoughness": {...}}`, members below | The surface symbol for the whole sheet, its foot at `at`; the other values in use on the sheet follow in brackets. Of a sheet only. |
| `HoleRing` | `{"HoleRing": {...}}`, members below | The ring nearest to the centres of the holes, with a stroke across it at each; the holes have no centre lines of their own then. |
| `Arrow` | `{"Arrow": {...}}`, members below | A free arrow. |
| `DatumTarget` | `{"DatumTarget": {...}}`, members below | A datum target (ISO 5459): the divided label circle at `at` on a leader. |
| `Weld` | `{"Weld": {...}}`, members below | A welding symbol (ISO 2553); the reference line starts at `at`. |
| `Coordinate` | `{"Coordinate": {...}}`, members below | The point's coordinates in its view's plane, `(x, y)` on a leader at `at`. |
| `HoleNote` | `{"HoleNote": {...}}`, members below | All the shop needs of a hole, in lines at `at`, made from `hole`. |
| `AxisLine` | `{"AxisLine": {...}}`, members below | The axis halfway between two lines, run 3 mm of paper past their ends. |
| `CenterLine` | `{"CenterLine": {...}}`, members below | The centre lines of a circle or arc. |
| `AreaFill` | `{"AreaFill": {...}}`, members below | A hatched or filled polygon. |
| `Line` | `{"Line": {...}}`, members below | A line. |
| `Circle` | `{"Circle": {...}}`, members below | A circle. |
| `Arc` | `{"Arc": {...}}`, members below | An arc. |

Members of `Text`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `text` | string |  | yes | The text; a line break starts a new line. |
| `leader` | [Target](#target) |  | no | What its leader points at; the text sits on the leader's shoulder at `at`. Absent: no leader, the first baseline starts at `at`. |
| `frame` | [TextFrame](#textframe) |  | no | The frame round it. Default: `None`. |
| `links` | object: string to string |  | no | The values its `<name>`s show, as last taken from the view's 3D: a design dimension (`Pad.1\FirstLimit`), a user parameter or a property (`PartNumber`) to its written value. A name without a value is written as typed. Default: none. |
| `height` | number |  | no | The height of its letters, paper mm. Default: 0, the drawing's text height. |
| `width` | number |  | no | How wide it may be, paper mm: a line that is longer is broken between words. Default: 0, broken only where the text is. |

Members of `Balloon`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `text` | string |  | yes | Its number. |
| `target` | [Target](#target) |  | yes | What its leader points at. |
| `part` | string |  | no | The part whose number it shows, as `key` of a BomRow: Update writes the number the product holds for it. Absent: the text was typed and stays. |
| `more` | array of [BalloonPart](#balloonpart) |  | no | Further numbers on the same leader, each in a circle beside the last, away from the part. Default: none. |

Members of `Roughness`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `process` | [Process](#process) |  | no | Default: `Any`. |
| `a` | string |  | yes | The requirement (`Ra 1.6`). |
| `c` | string |  | no | The manufacturing method. Default: none. |
| `all_around` | boolean |  | no | For all surfaces around the outline. Default: false. |
| `target` | [Target](#target) |  | yes | The edge of the surface; the symbol stands on its target point, square to the edge, on the side of `at`. |
| `leader` | boolean |  | no | The symbol stands upright at `at` and a leader runs to the target. Default: false. |
| `b` | string |  | no | A second requirement under the first. Default: none. |
| `d` | string |  | no | The lay of the surface (`=`, `X`, `M`). Default: none. |
| `e` | string |  | no | The machining allowance, mm. Default: none. |

Members of `GeneralRoughness`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `process` | [Process](#process) |  | no | Default: `Any`. |
| `a` | string |  | no | The requirement. Default: none, the one most symbols of the sheet have. |

Members of `HoleRing`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `holes` | array of [GeomRef](#geomref) |  | yes | The circles of the holes, three at least. |

Members of `Arrow`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `from` | `[x, y]` |  | yes | Its tail, mm; the head is at `at`. |

Members of `DatumTarget`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `label` | string |  | yes | The datum letter and target number (`A1`). |
| `area` | string |  | no | The size of a target area written above the label (`Ø6`). Default: none. |
| `radius` | number |  | no | The radius of a circular target area, mm; 0: a target point (a cross). Default: 0. |
| `target` | [Target](#target) |  | yes | Where the target is. |

Members of `Weld`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `weld` | [WeldKind](#weldkind) |  | no | Default: `Fillet`. |
| `side` | [WeldSide](#weldside) |  | no | Default: `Arrow`. |
| `size` | string |  | no | Written before the symbol (`a5`). Default: none. |
| `length` | string |  | no | Written after the symbol (`4x50`). Default: none. |
| `finish` | [WeldFinish](#weldfinish) |  | no | The shape of the weld's face. Default: `None`. |
| `all_around` | boolean |  | no | Welded all around: a circle at the elbow. Default: false. |
| `field` | boolean |  | no | Welded on site: a flag at the elbow. Default: false. |
| `tail` | string |  | no | The process in the tail (`111`). Default: none, no tail. |
| `seam` | integer >= 0 |  | no | The `number` of the weld of the product it stands for: all but `side` and `target` is as last taken from that. Absent: typed. |
| `target` | [Target](#target) |  | yes | The joint the arrow points at. |

Members of `Coordinate`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `target` | [Target](#target) |  | yes | The point, a vertex of the view. |

Members of `HoleNote`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `target` | [Target](#target) |  | yes | The circle or the outline of the hole. |
| `look` | [HoleNoteLook](#holenotelook) |  | no | What it writes. Default: as `HoleNoteLook` with no member. |
| `hole` | [HoleData](#holedata) |  | yes | The hole as last taken from the view's 3D. |
| `was` | string |  | no | What it said before the hole changed, until somebody confirms it. Absent: nothing to confirm. |

Members of `AxisLine`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | [GeomRef](#geomref) |  | yes | One line. |
| `b` | [GeomRef](#geomref) |  | yes | The other. |

Members of `CenterLine`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `circle` | [GeomRef](#geomref) |  | yes | The circle or arc. |

Members of `AreaFill`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `points` | array of `[x, y]` |  | yes | The corners of the polygon, mm. |
| `pattern` | `[x, y]` |  | no | Hatch angle (degrees) and spacing (paper mm). Absent: a solid fill. |
| `holes` | array of array of `[x, y]` |  | no | Islands left out of the polygon, mm. Default: none. |

Members of `Line`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | `[x, y]` |  | yes | One end, mm. |
| `b` | `[x, y]` |  | yes | The other end, mm. |

Members of `Circle`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | `[x, y]` |  | yes | Centre, mm. |
| `radius` | number |  | yes | Radius, mm. |

Members of `Arc`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | `[x, y]` |  | yes | Centre, mm. |
| `radius` | number |  | yes | Radius, mm. |
| `start` | number |  | yes | Start angle, radians. |
| `end` | number |  | yes | End angle, radians; the arc runs counter-clockwise from the start. |

#### Target

What an annotation points at.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Edge` | `{"Edge": {...}}`, members below | An edge of the view (only in a view). |
| `Point` | `{"Point": ...}`, value: `[x, y]` | A fixed point of the owner's plane, mm. |

Members of `Edge`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `edge` | [GeomRef](#geomref) |  | yes | The edge. |
| `near` | `[x, y]` |  | yes | The point of the edge it points at, view plane. |

#### TextFrame

The frame round a text.

| Alternative | JSON form | Meaning |
|---|---|---|
| `None` | `"None"` | No frame. |
| `Rectangle` | `"Rectangle"` | A box. |
| `Rounded` | `"Rounded"` | A box with round ends. |
| `Circle` | `"Circle"` | A circle. |
| `Flag` | `"Flag"` | A box with a pointed right end. |

#### WeldKind

The basic weld symbol (ISO 2553).

| Alternative | JSON form | Meaning |
|---|---|---|
| `Fillet` | `"Fillet"` | Fillet weld. |
| `SquareButt` | `"SquareButt"` | Square butt weld. |
| `VButt` | `"VButt"` | Single V butt weld. |
| `BevelButt` | `"BevelButt"` | Single bevel butt weld. |
| `Spot` | `"Spot"` | Spot weld. |

#### WeldSide

Which side of the joint is welded.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Arrow` | `"Arrow"` | The arrow side: the symbol on the reference line. |
| `Other` | `"Other"` | The other side: the symbol on the dashed line. |
| `Both` | `"Both"` | Both sides. |

#### WeldFinish

The shape of a weld's face.

| Alternative | JSON form | Meaning |
|---|---|---|
| `None` | `"None"` | Not given. |
| `Flush` | `"Flush"` | Flat. |
| `Convex` | `"Convex"` | Convex. |
| `Concave` | `"Concave"` | Concave. |

#### Process

ISO 1302: whether material is to be removed.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Any` | `"Any"` | Any process. |
| `Removal` | `"Removal"` | Material shall be removed. |
| `NoRemoval` | `"NoRemoval"` | Material shall not be removed. |

#### BalloonPart

A further number of a balloon.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `text` | string |  | yes | The number. |
| `part` | string |  | no | As the balloon's own. |

#### CellsLook

How a table of typed texts looks.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `widths` | array of number |  | no | The widths of the columns, mm; 0: as wide as the texts need. Default: all so. |
| `align` | array of [ColumnAlign](#columnalign) |  | no | How the texts of each column stand. Default: `Left`. |
| `formulas` | boolean |  | no | A cell that begins with `=` is worked out from others (`=B1*2.5`, `=SUM(B1:B4)`; + - * /, brackets, SUM, COUNT, MIN, MAX). Default: false, it is a text. |

#### ColumnAlign

How the texts of a column stand.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Left` | `"Left"` | At the left. |
| `Center` | `"Center"` | In the middle. |
| `Right` | `"Right"` | At the right. |

#### Table

A table of a sheet.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id, from the drawing's `next_id` counter, never reused. |
| `content` | [TableContent](#tablecontent) |  | yes | What it holds. |
| `at` | `[x, y]` | mm | yes | The upper left corner of a table of cells, the lower left corner of a bill of material (it grows upwards from its header), sheet mm. |

#### TableContent

What a table holds.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Cells` | `{"Cells": {...}}`, members below | Typed texts, or those of a file. |
| `Bom` | `{"Bom": {...}}`, members below | A bill of material: the columns Number, Part Number, Quantity and Type, then the added ones. |
| `Holes` | `{"Holes": {...}}`, members below | A hole table: the columns Hole, X, Y and Diameter; each label is also written beside its hole in the view. `at` is its upper left corner. |
| `Points` | `{"Points": {...}}`, members below | A point table: the columns Point, X and Y; each label is also written beside its point in the view. `at` is its upper left corner. |
| `Bends` | `{"Bends": {...}}`, members below | A table of bends: the columns Bend, Direction, Angle, Inner radius and Length; each number is also written at its bend line. `at` is its upper left corner. |

Members of `Cells`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `rows` | array of array of string |  | yes | The texts, row by row. |
| `header` | boolean |  | no | The first row is a header. Default: false. |
| `file` | string |  | no | Where the CSV or tab separated file is the rows were read from and follow. A reader without the file keeps the rows. Absent: they follow none. |
| `look` | [CellsLook](#cellslook) |  | no | Its columns and formulas. Default: as `CellsLook` with no member. |

Members of `Bom`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `view` | integer >= 0 |  | yes | The `id` of the view of the product. |
| `rows` | array of [BomRow](#bomrow) |  | yes | The rows as last taken from the product, in its order. The Number column shows the number of a row; in a list where none has one, its place, from 1 (`2.1` below the second); `-` for one without beside others that have one. |
| `recap` | array of [BomRow](#bomrow) |  | no | The recapitulation as last taken: every part document at every level of the product with its total quantity; drawn as a second table (Part Number, Total Quantity, Type) 5 mm above the bill. Absent: not shown. |
| `columns` | array of string |  | no | Titles of columns added after the standard ones. Default: none. |
| `cells` | object: string to array of string |  | no | The added columns' texts by part number, so they stay with their part when the rows change. Default: none. |
| `look` | [BomLook](#bomlook) |  | no | Its columns, levels, order and pieces. Default: the columns Number, Part Number, Quantity and Type, the first level, in one piece that grows upwards. |

Members of `Holes`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `view` | integer >= 0 |  | yes | The `id` of the view whose holes it lists. |
| `origin` | `[x, y]` |  | yes | Where the positions are measured from, the view's plane, mm. |
| `rows` | array of [HoleRow](#holerow) |  | yes | The holes as last found. |
| `look` | [HoleTableLook](#holetablelook) |  | no | What it lists of them. Default: as `HoleTableLook` with no member. |

Members of `Points`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `view` | integer >= 0 |  | yes | The `id` of the view the points are in. |
| `origin` | `[x, y]` |  | yes | Where the positions are measured from, the view's plane, mm. |
| `rows` | array of [PointRow](#pointrow) |  | yes | The points, in the order they were picked. |

Members of `Bends`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `view` | integer >= 0 |  | yes | The `id` of the unfolded view. |
| `rows` | array of [BendRow](#bendrow) |  | yes | Its bends as last found. |

#### BendRow

A bend line of an unfolded view.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | `[x, y]` | mm | yes | Where its number stands, the view's plane. |
| `length` | number | mm | yes | The length of the line. |
| `note` | [BendNote](#bendnote) |  | yes | What is bent there. |

#### PointRow

A vertex of a view in a point table.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `label` | string |  | yes | `P1`, `P2`, ... |
| `point` | [GeomRef](#geomref) |  | yes | The vertex. |
| `lost` | boolean |  | no | It was not found when the view was last projected: listed where it last was. Default: false. |

#### HoleRow

A hole seen end on.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `label` | string |  | yes | `A1`, `A2`, `B1`: a letter per diameter, a number per hole. |
| `center` | `[x, y]` |  | yes | Its centre in the view's plane, mm. |
| `diameter` | number |  | yes | Its diameter, mm (the smallest of concentric circles). |
| `hole` | [HoleData](#holedata) |  | no | Its data, in a table that lists them. |

#### HoleTableLook

What a hole table lists.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `details` | boolean |  | no | Depth, thread, fit and head of each hole too. Default: false. |
| `by_kind` | boolean |  | no | One row for all holes alike, with their number instead of a place. Default: false. |

#### HoleData

A hole as the part has it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `feature` | string |  | no | The feature that makes it (`Hole.1`; in a product after the name of its part, `Plate\Hole.1`). Absent: none, and the size was measured in the view. |
| `diameter` | number | mm | yes | The hole itself, the core of a thread. |
| `tolerance` | [DimTolerance](#dimtolerance) |  | no | Of the diameter. Default: `None`. |
| `depth` | number | mm | no | How deep. Absent: through, or not known. |
| `through` | boolean |  | no | It goes through the part. Default: false. |
| `thread` | [HoleThread](#holethread) |  | no | Absent: none. |
| `head` | [HoleHead](#holehead) |  | no | Its wider top. Absent: none. |
| `count` | integer >= 0 |  | yes | How many the feature and its copies make. |

#### HoleThread

The thread of a hole.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | `M8`, `M10x1`, `1/4-20 UNC`. |
| `left` | boolean |  | no | Left-handed. Default: false. |
| `depth` | number | mm | no | Absent: as far as the hole goes. |

#### HoleHead

The wider top of a hole; lengths in mm, angles in degrees.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Bore` | `{"Bore": {...}}`, members below | Counterbored. |
| `Sink` | `{"Sink": {...}}`, members below | Countersunk. |
| `Drill` | `{"Drill": {...}}`, members below | Counterdrilled. |

Members of `Bore`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `diameter` | number |  | yes | Its diameter. |
| `depth` | number |  | yes | Its depth. |

Members of `Sink`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `diameter` | number |  | yes | Its diameter at the top. |
| `angle` | number |  | yes | Of the cone. |

Members of `Drill`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `diameter` | number |  | yes | Its diameter. |
| `depth` | number |  | yes | Its depth. |
| `angle` | number |  | yes | Of the cone below it. |

#### HoleNoteLook

What a hole note writes.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `left_out` | array of [HoleNotePart](#holenotepart) |  | no | What it does not say. Default: it says all. |
| `through` | boolean |  | no | `THRU` after a hole that goes through. Default: false. |
| `head_first` | boolean |  | no | The line of the wider top comes first. Default: false. |
| `class` | string |  | no | The class of the thread (`6H`). Default: none. |
| `after` | string |  | no | A line at the end. Default: none. |

#### HoleNotePart

A part of a hole note.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Count` | `"Count"` | How many there are. |
| `Tolerance` | `"Tolerance"` | The tolerance of the diameter. |
| `Depth` | `"Depth"` | The depths of hole and thread. |
| `Core` | `"Core"` | The hole a thread is cut in. |
| `Head` | `"Head"` | The wider top. |

#### BomRow

A part or product the product holds, with how many of it are beside each other.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `part_number` | string |  | yes | Its part number. |
| `quantity` | integer >= 0 |  | yes | How many instances of it. |
| `product` | boolean |  | no | It is a product (an assembly). Default: false. |
| `key` | string |  | no | What tells it from the other rows: the `id` of the document, or `#` and the name of a component of the product's own. Absent in older files. |
| `number` | string |  | no | The number the product holds for it. Absent: none. |
| `level` | integer >= 0 |  | no | How many sub-products it is in. Default: 0, just below the product. |
| `texts` | object: string to string |  | no | What a column can say of it, by name: `Description`, `Nomenclature`, `Revision`, `Material`, `Mass`, `Total Mass` and the properties of the document. Default: none. |

#### BomColumn

A column of a bill of material.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `source` | string |  | yes | What it shows: `Number`, `Part Number`, `Quantity`, `Type`, or a name of `texts` of the rows. |
| `title` | string |  | no | What stands above it. Absent: the name of what it shows. |
| `width` | number | mm | no | Absent: as its texts need. |

#### BomOrder

The order of the rows of a bill of material.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Tree` | `"Tree"` | As the parts come in the product. |
| `Number` | `"Number"` | By number, digits by their value; those without one last. |
| `PartNumber` | `"PartNumber"` | By part number, digits by their value. |

#### BomLook

How a bill of material is shown.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `columns` | array of [BomColumn](#bomcolumn) |  | no | The columns, from the left; those added in the table come after them. Default: Number, Part Number, Quantity and Type. |
| `levels` | boolean |  | no | The rows of all levels, those of a sub-product after its own. Default: false. |
| `order` | [BomOrder](#bomorder) |  | no | The order of the rows of one level. Default: `Tree`. |
| `split` | integer >= 0 |  | no | So many rows at most, then the table goes on beside itself with its header again. Default: 0, any number. |
| `down` | boolean |  | no | The header on top and the rows below it; `at` is then the upper left corner. Default: false. |

#### Paper

A paper format (landscape size): ISO 216, and ASME Y14.1.

| Alternative | JSON form | Meaning |
|---|---|---|
| `A0` | `"A0"` | 1189 x 841 mm. |
| `A1` | `"A1"` | 841 x 594 mm. |
| `A2` | `"A2"` | 594 x 420 mm. |
| `A3` | `"A3"` | 420 x 297 mm. |
| `A4` | `"A4"` | 297 x 210 mm. |
| `AnsiA` | `"AnsiA"` | 279.4 x 215.9 mm (11 x 8.5 in). |
| `AnsiB` | `"AnsiB"` | 431.8 x 279.4 mm. |
| `AnsiC` | `"AnsiC"` | 558.8 x 431.8 mm. |
| `AnsiD` | `"AnsiD"` | 863.6 x 558.8 mm. |
| `AnsiE` | `"AnsiE"` | 1117.6 x 863.6 mm (44 x 34 in). |

#### Orientation

How the paper lies.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Landscape` | `"Landscape"` | The long side horizontal. |
| `Portrait` | `"Portrait"` | The long side vertical. |

#### Projection

The projection method.

| Alternative | JSON form | Meaning |
|---|---|---|
| `FirstAngle` | `"FirstAngle"` | A projection view goes on the side its eye looks towards: the view from the left on the right of its parent (ISO). |
| `ThirdAngle` | `"ThirdAngle"` | A projection view goes on the side of its eye. |

#### View

A view on a sheet: a projection of its source document through its frame, scaled and placed.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id, from the drawing's `next_id` counter, never reused. |
| `name` | string |  | yes | Its name in the tree and in its label (`Front view`, `Section view A-A`). |
| `kind` | [ViewKind](#viewkind) |  | yes | What it is and what it was made from. |
| `source` | string |  | no | The `id` of the document it shows (one of the drawing's `documents`); a view made from a parent shows the parent's. Absent: a view of nothing. |
| `frame` | [Frame](#frame) |  | yes | Where it looks from, in the source document's coordinates. |
| `scale` | number |  | yes | Paper mm per model mm, greater than 0. |
| `position` | `[x, y]` | mm | yes | Where the frame's origin is on the sheet, from the lower left corner of the paper. |
| `ident` | string |  | no | The callout letter of a section, detail or auxiliary view (`A`). Default: none. |
| `hidden_lines` | boolean |  | no | Hidden edges are drawn (dashed). Default: false. |
| `axes` | boolean |  | no | Axis lines of cylinders and cones seen side-on are drawn. Default: false. |
| `center_marks` | boolean |  | no | Centre marks of circles seen face-on are drawn. Default: false. |
| `threads` | boolean |  | no | Cosmetic threads are drawn (thin, ISO 6410). Default: false. |
| `look` | [ViewLook](#viewlook) |  | no | What else it shows. Default: as `ViewLook` with no member. |
| `shape` | [ViewShape](#viewshape) |  | no | What part of its model it shows. Default: all of it, unbroken. |
| `cache` | [ViewCache](#viewcache) |  | no | What was last projected. Default: nothing projected yet. |
| `dimensions` | array of [Dimension](#dimension) |  | no | Its dimensions. Default: none. |
| `gdt` | array of [GdtNote](#gdtnote) |  | no | Its geometrical tolerances and datum features. Default: none. |
| `annotations` | array of [Annotation](#annotation) |  | no | Its texts, balloons, symbols and 2D geometry, view plane. Default: none. |

#### ViewShape

What part of its model a view shows. Breaks and the limit change only how it is drawn: the cache keeps the whole projection and dimensions the true lengths.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `breaks` | array of [ViewBreak](#viewbreak) |  | no | The stretches taken out; what lies beyond moves towards the view's origin. Default: none. |
| `turn` | number |  | no | Degrees by which the axes the breaks are along are turned from those of the view plane, about its origin. Default: 0. |
| `gap` | number |  | no | Paper mm left between the sides of a break. Absent: 4. |
| `line` | [BreakLine](#breakline) |  | no | How the sides of a break and the edge of an outline are drawn. Default: `Zigzag`. |
| `limit` | [Limit](#limit) |  | no | The region it is limited to. Absent: none. |
| `openings` | array of [Opening](#opening) |  | no | The outlines inside which the material in front is taken away. Default: none. |

#### ViewBreak

A stretch taken out of a view.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `axis` | [BreakAxis](#breakaxis) |  | no | Along which axis of the view plane. Default: `X`. |
| `from` | number |  | yes | Where it begins, view plane, model mm. |
| `to` | number |  | yes | Where it ends. |

#### BreakAxis

An axis of the view plane.

| Alternative | JSON form | Meaning |
|---|---|---|
| `X` | `"X"` | The view gets narrower. |
| `Y` | `"Y"` | The view gets lower. |

#### BreakLine

A break line (ISO 128): thin.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Zigzag` | `"Zigzag"` | Straight with zigzags. |
| `Wavy` | `"Wavy"` | As drawn by hand. |
| `Straight` | `"Straight"` | Straight. |
| `None` | `"None"` | Not drawn. |

#### Limit

What a view is limited to.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `region` | [Region](#region) |  | yes | The region shown. |
| `no_edge` | boolean |  | no | Its edge is not drawn. Default: false. |

#### Opening

A broken-out section in a view.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `region` | [Region](#region) |  | yes | Its outline. |
| `depth` | number | mm | no | How far behind the front of the part it is cut. Absent: through the axis of the hole, else of the round body, under the outline. |

#### Region

A region of the view plane, model mm.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Half` | `{"Half": {...}}`, members below | One side of a line. |
| `Circle` | `{"Circle": {...}}`, members below | A circle. |
| `Outline` | `{"Outline": {...}}`, members below | A closed outline. |

Members of `Half`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `keep` | [Side](#side) |  | yes | The side of the line that belongs to it. |
| `at` | number |  | yes | Where the line is: its x for the left and right halves, its y for the others. |

Members of `Circle`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | `[x, y]` |  | yes | Its centre. |
| `radius` | number |  | yes | Its radius, greater than 0. |

Members of `Outline`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `points` | array of `[x, y]` |  | yes | Its corners, three or more; the last joins the first. |

#### Side

A side of a line.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Left` | `"Left"` | Left of it. |
| `Right` | `"Right"` | Right of it. |
| `Top` | `"Top"` | Above it. |
| `Bottom` | `"Bottom"` | Below it. |

#### CutPin

A hole centre a cut line goes through and follows.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `on` | integer >= 0 |  | yes | The point of the cut line that lies on it (0 `from`, 1 `to`, then `steps`), or with `leg` the cut that runs through it (0 the first). |
| `leg` | boolean |  | no | `on` counts cuts, not points. Default: false. |
| `at` | [GeomRef](#geomref) |  | yes | The circle or arc of the parent. |

#### ViewLook

What a view shows beyond its kind.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `tangent` | [TangentEdges](#tangentedges) |  | no | How the edges between tangent faces are drawn. Default: `Shown`. |
| `no_label` | boolean |  | no | No name and scale below it. Default: false. |
| `free` | boolean |  | no | It moves freely, not in line with its parent. Default: false. |
| `hatch` | [HatchLook](#hatchlook) |  | no | The hatching of a section. Default: as `HatchLook` with no member. |
| `cut_only` | boolean |  | no | Section: the cut faces alone, nothing behind them. Default: false. |
| `depth` | number | mm | no | Section: nothing further than this behind the plane is shown, model mm, greater than 0. Absent: everything. |
| `uncut` | array of string |  | no | Section: the part numbers of the components left whole. Default: none. |
| `unfolded` | boolean |  | no | The flat pattern of the part's sheet metal is shown, with its bend lines. Default: false. |
| `ribs_whole` | boolean |  | no | Section: ribs and stiffeners the plane runs along are not hatched. Default: false. |
| `scene` | string |  | no | The name of the named view of the product whose places its components have in this view. Absent: as the product stands. |
| `second` | string |  | no | The named view whose places are drawn thin with two dots besides, of the components that stand elsewhere in it. Absent: none. |
| `parts` | array of [PartRule](#partrule) |  | no | Parts of the product drawn otherwise; the last rule for a part counts. Default: none. |
| `edges` | array of [EdgeRule](#edgerule) |  | no | Edges drawn otherwise. Default: none. |
| `corner` | [CornerCut](#cornercut) |  | no | A quarter or half cut away in a picture. Absent: nothing. |

#### PartRule

How a part of a product is drawn in a view.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `part` | string |  | yes | Its part number. |
| `show` | [PartShow](#partshow) |  | yes | How. |

#### PartShow

How a part is drawn.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Whole` | `"Whole"` | As any other. |
| `Off` | `"Off"` | Not at all; it hides nothing either. |
| `Thin` | `"Thin"` | With the thin pen. |
| `Phantom` | `"Phantom"` | As a neighbour: thin with two dots, and never cut. |

#### EdgeRule

An edge drawn otherwise.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | [GeomRef](#geomref) |  | yes | The edge; it is followed as that of a dimension. |
| `pen` | [EdgePen](#edgepen) |  | yes | Its line. |

#### EdgePen

The line of an edge.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Own` | `"Own"` | As every edge of its kind. |
| `Off` | `"Off"` | Not drawn. |
| `Thin` | `"Thin"` | Thin. |
| `Dashed` | `"Dashed"` | Thin and dashed. |
| `Phantom` | `"Phantom"` | Thin, a long dash and two dots. |

#### CornerCut

What is cut away towards the eye in a picture.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | `[x, y, z]` | mm | yes | The point it is cut down to, in the space of the document. |
| `away` | [CutAway](#cutaway) |  | no | What goes. Default: `Quarter`. |

#### CutAway

What is cut away.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Quarter` | `"Quarter"` | All that is nearer to the eye along both the X and the Y axis of the document. |
| `HalfX` | `"HalfX"` | All that is nearer along its X axis. |
| `HalfY` | `"HalfY"` | All that is nearer along its Y axis. |

#### TangentEdges

How the edges between tangent faces are drawn.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Shown` | `"Shown"` | As any other edge. |
| `Thin` | `"Thin"` | With the thin pen. |
| `Hidden` | `"Hidden"` | Not at all. |

#### HatchLook

The hatching of a section's cut faces.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `angle` | number |  | no | Degrees from the sheet's x. Default: 45. |
| `spacing` | number |  | no | Paper mm between the lines, greater than 0. Default: 2.5. |
| `per_part` | boolean |  | no | Every part of a product has its own angle and spacing, by its row in the bill of material, or by what it touches where the cache says so (`hatch_looks`). Default: false. |
| `thin_black` | boolean |  | no | A cut face less than 1 mm wide on average on paper is filled. Default: false. |

#### ViewKind

The kind of a view. A parent is the `id` of another view of the drawing.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Front` | `"Front"` | The first view: on a plane or planar face of the source. |
| `Projection` | `{"Projection": {...}}`, members below | Projected from a parent, aligned with it. |
| `Isometric` | `{"Isometric": {...}}`, members below | An isometric view: from the front, right and top of its parent. |
| `Auxiliary` | `{"Auxiliary": {...}}`, members below | Looks at the parent perpendicular to a line in it, folded out about that line. |
| `Section` | `{"Section": {...}}`, members below | A section of the source by the plane through the cut line and the parent's line of sight; the cut faces are hatched. |
| `Detail` | `{"Detail": {...}}`, members below | The part of the parent inside a circle, at the view's own scale. |

Members of `Projection`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `parent` | integer >= 0 |  | yes | The view it is projected from. |
| `direction` | [Direction](#direction) |  | yes | Which side of the parent it looks from. |

Members of `Isometric`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `parent` | integer >= 0 |  | no | The view whose axes it starts from. Absent: the model's front (X to the right, Z up). |

Members of `Auxiliary`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `parent` | integer >= 0 |  | yes | The view it looks at. |
| `angle` | number |  | yes | The direction of the line it looks across, degrees from the parent's x axis. |
| `flip` | boolean |  | no | Looks from the right of the line instead of its left. Default: false. |
| `edge` | [GeomRef](#geomref) |  | no | The line of the parent it is square to: `angle` follows it. Absent: none. |

Members of `Section`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `parent` | integer >= 0 |  | yes | The view the cut line is drawn in. |
| `from` | `[x, y]` | mm | yes | The cut line's first point, in the parent's view plane (model mm). |
| `to` | `[x, y]` | mm | yes | Its second point. |
| `flip` | boolean |  | no | Looks from the right of the line instead of its left. Default: false. |
| `steps` | array of `[x, y]` |  | no | The ends of further cuts parallel to the first, in the parent's view plane: each goes through its end and starts where the one before ends. Default: none. |
| `aligned` | boolean |  | no | The further cuts go on from end to end in any direction, each shown turned into the plane of the first. Default: false. |
| `pins` | array of [CutPin](#cutpin) |  | no | The hole centres the cut line goes through and follows. Default: none. |

Members of `Detail`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `parent` | integer >= 0 |  | yes | The view the circle is drawn in. |
| `center` | `[x, y]` | mm | yes | The circle's centre, in the parent's view plane (model mm). |
| `radius` | number | mm | yes | Its radius, greater than 0. |
| `half` | `[x, y]` |  | no | Half the width and height of a rectangle about the centre that takes the place of the circle, mm. Absent: the circle. |
| `outline` | array of `[x, y]` |  | no | The corners of a closed outline that takes the place of both, `center` being the middle of its box. Default: none. |
| `pin` | [GeomRef](#geomref) |  | no | The circle or arc of the parent its centre follows. Absent: none. |

#### Direction

The side a projection view looks from, seen from its parent.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Left` | `"Left"` | From the parent's left. |
| `Right` | `"Right"` | From its right. |
| `Top` | `"Top"` | From above. |
| `Bottom` | `"Bottom"` | From below. |
| `Rear` | `"Rear"` | From behind. |

#### Frame

A view frame: the eye looks along `-(x × y)`; a point `p` of the source is at `((p - origin)·x, (p - origin)·y)` in the view plane.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `origin` | `[x, y, z]` | mm | yes | The point of the source at the origin of the view plane. |
| `x` | `[x, y, z]` |  | yes | The view plane's x axis (to the right on paper): a unit vector. |
| `y` | `[x, y, z]` |  | yes | Its y axis (up on paper): a unit vector square to `x`. |

#### ViewCache

What a view last projected, in its view plane (model mm). A reader shows it as it is; it projects again when the source's fingerprint changed.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `fingerprint` | string |  | no | The fingerprint of the source the cache was made from: 64-bit FNV-1a of the source's features, parameters and product structure, 16 hex digits. Absent: never projected. |
| `edges` | array of [CachedEdge](#cachededge) |  | no | The projected edges. Default: none. |
| `hatch` | array of array of array of `[x, y]` |  | no | The cut faces of a section, each as loops (outer first, then holes) of points. Default: none. |
| `hatch_parts` | array of integer >= 0 |  | no | The part each of `hatch` is cut from: its row, from 0, in the source's bill of material, or the solid's place. Absent: one part. |
| `hatch_looks` | array of integer >= 0 |  | no | Which hatching each of `hatch` has when every part has its own: 0 as given, 1 turned by 90 degrees, 2 and 3 the same at 0.6 of the spacing, 4 and 5 at 1.6, 6 and 7 at 0.4, 8 and 9 at 2.5. Absent: by its row. |
| `hatch_tilts` | array of number |  | no | The direction that takes the place of 45 degrees for each of `hatch`, where a picture is cut. Absent: 45. |
| `marks` | array of [CachedMark](#cachedmark) |  | no | Axis lines and centre marks, when the view asks for them. Default: none. |
| `borders` | array of [CachedPrim](#cachedprim) |  | no | The break lines round what is cut open. Default: none. |
| `threads` | array of [CachedEdge](#cachededge) |  | no | The thin lines of cosmetic threads, when the view asks for them. Default: none. |
| `moved` | array of [CachedMove](#cachedmove) |  | no | How each solid of the source is moved in the scene the view shows, by its number. Default: none is. |

#### CachedMove

How a view shows a part elsewhere than it is.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `shift` | `[x, y]` |  | yes | In the view plane, mm. |
| `turned` | integer >= 0 |  | yes | Parts turned alike have one number. 0: not turned. |

#### CachedMark

An axis line or a centre mark, drawn with the chain pen.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `kind` | [MarkKind](#markkind) |  | yes | What it is. |
| `lines` | array of [CachedPrim](#cachedprim) |  | yes | Its lines: one for an axis, two for a centre mark. |
| `center` | `[x, y]` |  | yes | The circle's centre, or the middle of the axis. |
| `radius` | number |  | yes | The radius of the circle or of the face; of a bend line its inner radius. |
| `bend` | [BendNote](#bendnote) |  | no | What is bent at a bend line. Absent: no bend line. |

#### MarkKind

What an axis mark is.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Axis` | `"Axis"` | The axis of a cylinder or cone seen side-on. |
| `Center` | `"Center"` | The centre of a circle seen face-on. |
| `Bend` | `"Bend"` | The middle line of a bend, in a view of the flat pattern. |

#### BendNote

What is bent at a bend line of a flat pattern.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `up` | boolean |  | yes | Towards the eye. |
| `angle` | number | deg | yes | How far it is bent. |
| `radius` | number | mm | yes | The inner radius. |

#### CachedEdge

One projected edge or piece of one.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `prim` | [CachedPrim](#cachedprim) |  | yes | Its geometry. |
| `visible` | boolean |  | no | False for a hidden piece (drawn dashed). Default: true. |
| `kind` | [EdgeKind](#edgekind) |  | no | What it comes from. Default: `Sharp`. |
| `source` | array of integer >= 0 |  | no | The solid (index among the source's solids) and the B-rep edge it is the projection of, what dimensions refer to. Absent for silhouettes. |
| `pen` | [EdgePen](#edgepen) |  | no | The line it is drawn with. Default: `Own`. |

#### CachedPrim

A projected curve.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Line` | `{"Line": {...}}`, members below | A segment. |
| `Arc` | `{"Arc": {...}}`, members below | A circular arc. |
| `Circle` | `{"Circle": {...}}`, members below | A full circle. |
| `Polyline` | `{"Polyline": {...}}`, members below | A chain of points (free-form curves, ellipses). |

Members of `Line`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | `[x, y]` |  | yes | Start. |
| `b` | `[x, y]` |  | yes | End. |

Members of `Arc`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | `[x, y]` |  | yes | Centre. |
| `radius` | number |  | yes | Radius. |
| `start` | number |  | yes | Start angle, radians from +x. |
| `end` | number |  | yes | End angle; the arc runs counter-clockwise from `start`. |

Members of `Circle`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | `[x, y]` |  | yes | Centre. |
| `radius` | number |  | yes | Radius. |

Members of `Polyline`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `points` | array of `[x, y]` |  | yes | Its points. |
| `closed` | boolean |  | no | The last point joins the first. Default: false. |

#### EdgeKind

What a projected edge comes from.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Sharp` | `"Sharp"` | An edge between faces that meet at an angle. |
| `Smooth` | `"Smooth"` | An edge between tangent faces. |
| `Silhouette` | `"Silhouette"` | The outline of a curved face. |

<!-- END GENERATED FIELD REFERENCE -->

## 5. Versioning

| Version | Change |
|---|---|
| 1 | First version. |

A reader MUST refuse a file of another version, and say so. The sample is
`crates/kangal-core/tests/samples/drawing.kdraw`.
