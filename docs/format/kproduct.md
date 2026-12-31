# The `.kproduct` file format

Specification of OpenKangal's native product (assembly) file, **format version 1**.

This document is normative. The field reference (section 4) is generated from
the description in `crates/kangal-model/src/product_format.rs` and checked by tests;
the rest is hand written. The same description generates the JSON Schema
[`kproduct.schema.json`](kproduct.schema.json) (draft 2020-12). The design
is in [docs/design/assembly.md](../design/assembly.md). The key words MUST,
SHOULD and MAY are used as in RFC 2119.

## 1. Identity of the format

| | |
|---|---|
| Name | OpenKangal product |
| File extension | `.kproduct` |
| Media type | `application/vnd.openkangal.product+json` |
| Uniform type identifier (Apple) | `org.openkangal.product`, conforming to `public.json` |
| Encoding | UTF-8 text, one JSON document (RFC 8259); a reader MUST accept an optional byte order mark |
| Magic | `"format": "kproduct"` as a member of the top-level object |

The constants are in `kangal_core::product` (`EXTENSION`, `MEDIA_TYPE`, `UTI`,
`FILE_TYPE_NAME`, `FORMAT_VERSION`).

## 2. Conventions

The conventions of the part format hold ([kpart.md](kpart.md) §2):
millimetres, JSON numbers as IEEE doubles, right-handed coordinates with Z up,
enumerations as strings, choices with data as externally tagged objects
(`{"Document": "..."}`), member order without meaning, optional members absent
or `null`.

**Unknown members.** A reader MUST keep members it does not know, in the
envelope, the product, every component and every link, and write them back
unchanged. A file whose `version` is greater than the reader's MUST be
refused ("newer version").

## 3. Structure and rules

```
Envelope           format, version, id, origin, created, modified, written_by, revision
  document         the product
    name, next_id
    documents[]    the documents it points to: id, kind, name, path
    components[]   id, instance, placement, source
      source       {"Document": id} | {"Component": {name, components[]}}
```

**Identity.** The envelope is the part file's envelope. `id` is the permanent
id of the product; it is what another product names when it points to this one.

**Links by identity.** A component that is an instance of a document names the
document by its permanent `id` (the `id` of that part or product file), through
the product's `documents` table. The table's `path` is only a hint: where the
file was, relative to the folder of the product file, when the product was last
saved. A reader that opens a product MUST find a pointed document by its `id`:
a document already open with that `id`; else the file at `path`; else the file
named `name` with the kind's extension next to the product; else any part or
product file in the product's folder whose `id` matches. A file found at
`path` whose `id` differs is not the document. A document that is found nowhere
MUST NOT make the product unreadable: its components stay, marked as missing.

**Placements.** A component's `placement` is rigid: `rotation` is a rotation
(orthonormal rows, determinant +1) and `translation` is in mm, in the frame of
the product or component that holds the component. A point `p` of the
instance's document is at `rotation * p + translation` there. Placements
compose down the tree.

**Components of the product's own.** A `Component` source (New
Component) has no file: its `components` are stored in place, and their ids
are ids of this file.

**Ids and names.** Component ids are unique in the file (nested ones
included), below `next_id`, never reused. Instance names are unique among the
components of one parent; OpenKangal names a new instance `name.n` with `n` one
more than the highest number in use there.

**Cycles.** A product MUST NOT contain itself through the documents it points
to. A program refuses to insert such a component; a reader that meets a cycle
in files changed by hand shows the component as not loaded.

**Limits.** An Offset or an Angle with `limits` lets its value be
anything between the two; a value past one is brought back to that one when the
product is updated. `tangent` of a Contact says that two round faces touch
beside each other or one inside the other.

**Joints.** A rack couples a revolute joint and a prismatic one, a
cable two prismatic ones, and their `phase` says how the two stand to each
other. `stops` end a motion that no command drives; `law` gives the value of
the command at a time.

**Views.** Each of `views` is a place to look from. With an
`arrangement` it is a scene: showing it puts the components it names back where
they were and hides those it lists. It says nothing about how the product is
now; that is what `components` holds.

**Kept clash check.** `clash` is the last check for clashes the
user kept: which pairs were looked at, what was found, and what was said of each
pair. It says how the components lay then, not how they lie now. The components
in `not_checked` could not be looked at, so an empty list of `conflicts` means
"no interference" only when `not_checked` is empty too. A conflict with
`accuracy` was measured on triangles: its value may be off by that
much, and one that may be a clash is called one. A reader that leaves the
check out loses nothing of the product.

**Checks.** A reader refuses (as not a valid product) a file where: a
component id is used twice or is not below `next_id`; a placement is not a
rotation and translation; a component names a document that is not in
`documents`; two siblings have the same instance name; a document is listed
twice; the `limits` of a constraint are not in order or its kind has no value.

## 4. Field reference

<!-- BEGIN GENERATED FIELD REFERENCE -->

#### Envelope

The whole file: a JSON object. `format` and `version` tell a reader what it holds; the rest is about the file; `document` is the product. The envelope members are those of a part file.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `format` | string |  | yes | Always `"kproduct"`. A file with another value is not an OpenKangal product. |
| `version` | integer >= 0 |  | yes | The format version the file was written in. This specification describes version 1. |
| `id` | string |  | no | The permanent id of the document: a UUID in text form, given when the product is created and never changed by Save or Save As. Products that point to this one name it by this id. |
| `origin` | string |  | no | The `id` of the document this one was copied from. Absent for a document that is not a copy. |
| `written_by` | [WrittenBy](#writtenby) |  | no | The program that wrote the file. Informational. |
| `created` | string |  | no | When the document was created: RFC 3339 UTC. Absent when the creating platform had no clock. |
| `modified` | string |  | no | When the file was last written, in the same form. |
| `revision` | [Revision](#revision) |  | no | Reserved for a data management system. Readers keep it verbatim and never interpret it. |
| `document` | [Product](#product) |  | yes | The product. |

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

#### Product

The product: the documents it points to, its components and its assembly constraints.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The product's name. A reader that opens the file names the product after the file instead. |
| `part_number` | string |  | no | The product's part number when it is not its name: what the trees of the products holding it show, and what their instances of it are named after. Absent: the name (for a file opened, the file name). |
| `next_id` | integer >= 0 |  | yes | The id the next component, constraint, mechanism, joint, cut, weld or feature gets; greater than every such id in use. |
| `documents` | array of [Link](#link) |  | no | The documents the components are instances of, each once. Default: none. |
| `components` | array of [Component](#component) |  | no | The components at the top of the product, in tree order. Default: none. |
| `numbers` | object: string to string |  | no | Every number Generate Numbering has given, by what it is of: the document's id, or `#` and the name of a component of the product's own; below a sub-product with that component's id and `/` in front. The entry of a part that is gone stays, so that its number goes to no other part and comes back with it. Default: none. |
| `versions` | [Versions](#versions) |  | no | The versions of the product. The rest of the file is the product as the active one: a reader that knows no versions reads that one. Absent: it has none. |
| `cards` | object: string to [Card](#card) |  | no | What is known of each document without opening it, as it was when the product was last saved with the document open, by the id of what a component shows. A reader that opens every document needs none of them. Default: none. |
| `load_rule` | [LoadRule](#loadrule) |  | no | The rule that last said which components are loaded. It is offered again; it does nothing by itself. Absent: none was given. |
| `constraints` | array of [Constraint](#constraint) |  | no | The assembly constraints, in tree order. Update moves the components just below each constraint's product (`owner`) so that the active ones hold, the deepest sub-products first; a sub-product moves as one rigid body at the level above. Default: none. |
| `mechanisms` | array of [Mechanism](#mechanism) |  | no | The mechanisms: joints between components and the commands that move them. Default: none. |
| `cuts` | array of [ProductCut](#productcut) |  | no | Holes drilled through the parts of the product. The files of the parts do not have them. Default: none. |
| `welds` | array of [Weld](#weld) |  | no | The welds between the parts of the product. Default: none. |
| `next_weld` | integer >= 0 |  | no | The number the next weld gets, at least. Default: 0, none was ever made. |
| `features` | array of [ProductFeature](#productfeature) |  | no | Rows of copies and mirrored components that follow what they are made after, in tree order. Default: none. |
| `clash` | [KeptCheck](#keptcheck) |  | no | A clash check kept with the product, the first one when there are several. Default: none. |
| `more_checks` | array of [KeptCheck](#keptcheck) |  | no | More clash checks. Default: none. |
| `explosions` | array of [Explosion](#explosion) |  | no | Ways of taking the product apart, step by step. They move nothing: the components stand where `components` says. Default: none. |
| `sections` | array of [KeptCut](#keptcut) |  | no | Cuts through the product kept by name. They change nothing. Default: none. |
| `description` | string |  | no | A description. |
| `nomenclature` | string |  | no | The nomenclature: the generic name of the product. |
| `revision` | string |  | no | The revision label. |
| `definition` | string |  | no | What the document is, in a sentence. |
| `source` | [SourceKind](#sourcekind) |  | no | Where it comes from. Default: `Unknown`. |
| `custom` | object: string to string |  | no | Any other key / value properties. Default: none. |
| `units` | string |  | no | The units the document is shown and typed in: `mm`, `m`, `cm`, `in` or `ft-in` (feet with inches). The numbers of the file do not follow it: lengths are always mm. Absent: a program shows it in the units its user has chosen. |
| `parameters` | [Parameters](#parameters) |  | no | User parameters and formulas of the product. A formula may drive the value of an Offset or Angle constraint. Absent when none was ever made. |
| `views` | array of [NamedView](#namedview) |  | no | The views kept with the product under a name, in the order they were made. Default: none. |
| `shop` | [ShopNotes](#shopnotes) |  | no | What the shop was told. Absent when nothing was. |

#### ShopNotes

What the shop was told of the product. It changes nothing of it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `ordered` | array of [OrderedPiece](#orderedpiece) |  | no | The sheet metal pieces cut files were written of. Default: none. |

#### OrderedPiece

A sheet metal piece as it was when its cut file was last written.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `part` | string |  | yes | The permanent id of its part. |
| `body` | integer >= 0 |  | yes | The id of its body in that part. |
| `print` | string |  | yes | A fingerprint of what is cut and bent: another one, and the piece changed since. |

#### ProductCut

Holes alike, drilled through some parts of a product after they were put together. A reader takes them out of the parts at `path` where these are now; other instances of the same documents stay whole.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Unique among the ids of the product. |
| `name` | string |  | yes | `Drilling.1`, ... |
| `points` | array of `[x, y, z]` |  | yes | Where the holes begin, mm, in the frame of the product. Nothing before them is cut. |
| `direction` | `[x, y, z]` |  | yes | The way they go, unit. |
| `targets` | array of [CutTarget](#cuttarget) |  | no | The parts that are drilled. Default: none. |
| `screw` | string |  | no | The screw whose sizes were taken: `M8`. Only said. |
| `tapped` | boolean |  | no | The last part has the hole for the thread. Default `false`. Only said. |

#### CutTarget

What a cut does to one part.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `path` | array of integer >= 0 |  | yes | The part: the instances of documents from the product down to it, each by its id in the document that holds it. |
| `diameter` | number |  | yes | mm. |
| `depth` | number |  | no | How deep, mm, from where the drill touches the part, with a point of 118 degrees beyond. Absent: through the part. |
| `head` | `[x, y]` |  | no | The seat of a screw head: its diameter and depth, mm. Absent: none. |
| `at` | [Placement](#placement) |  | no | Where the part was in the product when it was drilled. Default: at its origin. |

#### HeldCut

The picture of a cut that does not follow its plane and the parts.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `renewal` | [CutRenewal](#cutrenewal) |  | yes | When it is made anew. |
| `planes` | array of [HeldPlane](#heldplane) |  | yes | What each plane cut when it was made. |

#### CutRenewal

When the picture of a cut is made anew.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Follows` | `"Follows"` | At every change: no picture is kept. |
| `OnClick` | `"OnClick"` | When asked; a program says when it is out of date. |
| `Held` | `"Held"` | When asked; it is not compared with the product. |

#### HeldPlane

What one plane cut.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | number |  | yes | Where it stood along its direction, mm. |
| `origin` | `[x, y, z]` |  | yes | The origin of its coordinates, mm, in the frame of the product. |
| `x` | `[x, y, z]` |  | yes | Its first direction, unit. |
| `y` | `[x, y, z]` |  | yes | Its second direction, unit. |
| `bodies` | array of [HeldBody](#heldbody) |  | no | The bodies it met. Default: none. |

#### HeldBody

The faces cut out of one body.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `body` | integer >= 0 |  | yes | The number of the body in the view of the product: its component and its place in it. |
| `faces` | array of array of array of `[x, y]` |  | yes | For each face its outline and then its holes, each the corners of a closed line in the coordinates of the plane, mm. |

#### Weld

A weld between two parts of a product. It stands for metal, not for a body: a reader that shows none loses its mass only.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Unique among the ids of the product. |
| `number` | integer >= 0 |  | yes | What a drawing, a list and a study call it by, from 1. Never used again for another weld of the product. |
| `name` | string |  | yes | `Weld.1`, ... |
| `sides` | array of array of [ElementRef](#elementref) |  | yes | Two lists: the faces of the first part and those of the second. It runs along the edges of one side that lie on the other; a butt weld between the end faces of two plates. |
| `edges` | array of [ElementRef](#elementref) |  | no | The edges a fillet runs along, of either part. Default: none, they are found from `sides`. |
| `bead` | [WeldBead](#weldbead) |  | yes | Its kind and its size. |
| `start` | number |  | no | Left free at its start, mm; not of a closed line. Default: 0. |
| `end` | number |  | no | Left free at its end, mm. Default: 0. |
| `pieces` | [WeldPieces](#weldpieces) |  | no | It is made in pieces. Absent: all along. |
| `on_site` | boolean |  | no | Made where the thing is put up. Default: false. |
| `process` | string |  | no | The process (`135`). Only said. Default: none. |
| `quality` | string |  | no | The quality asked for. Only said. Default: none. |
| `density` | number |  | no | Of the filler, kg/m³. Default: 7850. |

#### WeldBead

The metal of a weld across its line.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Fillet` | `{"Fillet": {...}}`, members below | In the corner between two faces. |
| `Butt` | `{"Butt": {...}}`, members below | Between the ends of two plates, flush with their faces. |

Members of `Fillet`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `size` | [WeldSize](#weldsize) |  | yes | How large. |
| `raised` | number |  | no | How far its face bulges out, mm. Default: 0, flat. |

Members of `Butt`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `groove` | [WeldGroove](#weldgroove) |  | no | How the edges are prepared. Default: `Square`. |
| `gap` | number |  | yes | Between the plates, mm. |
| `land` | number |  | no | The blunt part of the edge, mm. Default: 0. |
| `angle` | number |  | no | Of a V the whole angle, else that of one plate, rad. Default: 0. |
| `radius` | number |  | no | Of the root of a J or U, mm. Default: 0. |
| `depth` | number |  | no | How deep it holds, mm. Absent: through the plate. |

#### WeldSize

The size of a fillet, mm. Throat and leg are not the same: in a right corner a throat of 5 has legs of 7.07.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Throat` | `{"Throat": ...}`, value: number | The height of its triangle, `a`. |
| `Leg` | `{"Leg": ...}`, value: number | Along both faces, `z`. |
| `Legs` | `{"Legs": ...}`, value: `[x, y]` | Along the face of the first part and along that of the second. |

#### WeldGroove

How the ends of two plates are prepared.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Square` | `"Square"` | As they are cut. |
| `V` | `"V"` | Both bevelled. |
| `DoubleV` | `"DoubleV"` | Both from both sides, the land in the middle. |
| `HalfV` | `"HalfV"` | One bevelled. |
| `J` | `"J"` | One with a round root. |
| `U` | `"U"` | Both with a round root. |

#### WeldPieces

A weld in pieces. What is left over is shared by both ends; along a closed line the gaps grow instead.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `length` | number |  | yes | Of one piece, mm. |
| `gap` | number |  | yes | From the end of one to the start of the next, mm. |

#### ProductFeature

Components that an Update brings to places worked out from others. The components themselves are written like any other, with the placement they had last: a reader that does not know features shows the product as it is.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Row` | `{"Row": ...}`, value: [Row](#row) | Copies of components at a number of places. |
| `Twin` | `{"Twin": ...}`, value: [Twin](#twin) | A component that is the mirror image of another. |

#### Row

Copies of components that follow a number and a pitch or the pattern of a part.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Unique among the ids of the product. |
| `name` | string |  | yes | `Pattern.1`, ..., unique among the features. |
| `of` | array of integer >= 0 |  | yes | The ids of the originals; they go together to each place. |
| `motion` | [RowMotion](#rowmotion) |  | yes | Where the places come from. |
| `copies` | array of [RowCopy](#rowcopy) |  | no | The copies there are. Default: none. |
| `left_out` | array of array of integer >= 0 |  | no | The places without a copy, each two whole numbers as `place` of a copy. Default: none. |

#### RowCopy

The copies at one place of a row.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `place` | array of integer >= 0 |  | yes | Two whole numbers: how many steps along the row and how many across it from the originals, which are at 0, 0; on a pattern the number of the pattern's copy, and 0. It never depends on the other copies. |
| `components` | array of integer >= 0 |  | yes | The ids of the copies, in the order of `of`. |

#### RowMotion

Where the places of a row come from.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Spaced` | `{"Spaced": ...}`, value: [Spaced](#spaced) | A number and a pitch of its own. |
| `Pattern` | `{"Pattern": ...}`, value: [OnPattern](#onpattern) | The pattern of a feature in a part of the product: a copy for each of its copies that is not mirrored. |

#### Spaced

A number and a pitch, in the frame of the product that holds the originals.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `settings` | [RowSettings](#rowsettings) |  | yes | The numbers. |
| `line` | [ElementRef](#elementref) |  | no | The element that gives the direction or the axis in place of `axis`: an edge, the axis of a round face, the normal of a planar one. |

#### RowSettings

The numbers of a row. A formula may drive `count`, `spacing`, `angle`, `rows` and `row_spacing`, under the paths `Count`, `Spacing`, `Angle`, `Rows` and `RowSpacing` of the row's id.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `layout` | [RowLayout](#rowlayout) |  | no | Default: `Line`. |
| `count` | integer >= 0 |  | no | The copies beside the original; in a grid those of the first row. Default: 2. |
| `spacing` | number | mm | no | From one to the next. Default: 100. |
| `axis` | integer >= 0 |  | no | 0, 1 or 2: along or about X, Y or Z. Default: 0. |
| `reverse` | boolean |  | no | The other way. Default: false. |
| `total` | boolean |  | no | `spacing`, `row_spacing` and `angle` are for the whole row, shared out. Default: false. |
| `rows` | integer >= 0 |  | no | In a grid: the rows beside the first. Default: 1. |
| `row_spacing` | number | mm | no | In a grid: from one row to the next. Default: 100. |
| `row_axis` | integer >= 0 |  | no | In a grid: 0, 1 or 2, along X, Y or Z. Default: 1. |
| `row_reverse` | boolean |  | no | The other way. Default: false. |
| `angle` | number | rad | no | Around an axis: from one to the next, or as `total` the whole. Default: a full turn. |
| `turned` | boolean |  | no | Around an axis: the copies turn with it. Default: true. |

#### RowLayout

How the places of a row lie.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Line` | `"Line"` | One after the other. |
| `Grid` | `"Grid"` | Rows along a second direction too. |
| `Around` | `"Around"` | Around an axis. |

#### OnPattern

The pattern a row follows.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `component` | integer >= 0 |  | yes | The id of the component that shows the part. |
| `path` | array of integer >= 0 |  | no | For a component that is a product document: the ids of the components that lead to the part, as in `ElementRef`. Default: the component is the part. |
| `pattern` | integer >= 0 |  | yes | The id of the pattern feature in the part. |
| `base` | integer >= 0 |  | yes | The number of the copy the originals sit on; 1 is what the pattern copies. |

#### Twin

A component whose place follows that of its original over a plane.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Unique among the ids of the product. |
| `name` | string |  | yes | `Symmetry.1`, ..., unique among the features. |
| `of` | integer >= 0 |  | yes | The id of the original. |
| `image` | integer >= 0 |  | yes | The id of the component that is its image. |
| `way` | [TwinWay](#twinway) |  | yes | How the image is made. |
| `origin` | `[x, y, z]` |  | yes | A point of the plane, mm, in the frame of the product at the top. |
| `normal` | `[x, y, z]` |  | yes | The plane's normal. |
| `on` | [ElementRef](#elementref) |  | no | The planar face the plane is read from again; `origin` and `normal` then say where it was when the twin was made. |

#### TwinWay

How the image of a component is made.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Mirrored` | `"Mirrored"` | The image is another part: the original mirrored about its own yz plane. |
| `Turned` | `"Turned"` | The image is the same part, turned: the part is its own mirror image. |
| `Moved` | `"Moved"` | The image is the same part at the mirrored place, its third axis turned back: no mirror image. |

#### KeptCheck

A clash check and what it found. It says how the components lay when it was made; a reader need not make it again.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | no | Its id, from the same counter as the components; 0 for the first check of a product. Default: 0. |
| `name` | string |  | no | Its name. Default: empty. |
| `scope` | [ClashScope](#clashscope) |  | yes | Which pairs were checked. |
| `one` | integer >= 0 |  | no | The component of the first selection. Absent: none was needed, or it is the product itself. |
| `two` | integer >= 0 |  | no | The component of the second selection, the same way. |
| `rules` | array of [ClashRule](#clashrule) |  | no | What is done with some of the pairs: the first rule that fits a pair, either way round, counts. Default: none, all pairs are checked alike. |
| `as_drawn` | boolean |  | no | A screw in its thread is told as a clash: both are drawn as plain cylinders. Default: false, it is none. |
| `without_hidden` | boolean |  | no | Hidden components were left out. Default: false. |
| `made_of` | string |  | no | A text that changes with the parts and their places, as they were when it was made. Absent: not known. |
| `clearance` | number |  | no | Pairs nearer than this, mm, are listed too. Absent: only contacts and clashes. |
| `conflicts` | array of [KeptConflict](#keptconflict) |  | no | The pairs with something to report. Default: none. |
| `not_checked` | array of [NotChecked](#notchecked) |  | no | The components the check could not look at: nothing is said of their pairs. Default: none, the check took in all of them. |

#### NotChecked

A component a clash check could not look at.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `component` | string |  | yes | Its instance name when the check was made, below those of the sub-products it is in: `Pump.1\Shaft.1`. |
| `reason` | string |  | yes | Why, in words, in the language the program had: its file was not found, it has no body. |

#### ClashScope

Which pairs of parts a clash check takes.

| Alternative | JSON form | Meaning |
|---|---|---|
| `BetweenAll` | `"BetweenAll"` | Every two parts of the product. |
| `InsideOne` | `"InsideOne"` | Every two parts of one selection. |
| `AgainstAll` | `"AgainstAll"` | The parts of one selection with all the others. |
| `BetweenTwo` | `"BetweenTwo"` | The parts of one selection with those of another. |

#### KeptConflict

Two parts that clash, touch or come near each other.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | integer >= 0 |  | yes | The first part: the id of its component, plus 2^46 times the number of the part among those of a sub-product's document. |
| `b` | integer >= 0 |  | yes | The second part, the same way. |
| `kind` | [ClashKind](#clashkind) |  | yes | What they do. |
| `value` | number |  | yes | mm: minus the penetration depth of a clash, the distance of a clearance, else 0. |
| `volume` | number |  | no | The volume they share, mm3. Default: 0. |
| `accuracy` | number |  | no | How far off the lengths may be, mm: the check took them from the triangles of the parts, not from their faces. Of an `Unknown` one: how far apart the two are at most. Absent: exact, or not known. |
| `late` | boolean |  | no | Of an `Unknown` one: its time was over before it was decided. Absent, the check was cancelled. Default: false. |
| `status` | [ClashStatus](#clashstatus) |  | no | What the user said of it. Default: `NotInspected`. |
| `comment` | string |  | no | What the user wrote about it. Default: empty. |
| `paths` | array of array of integer >= 0 |  | no | Two lists: the ids of the components from the top of the product down to `a` and to `b`. They count before the numbers in `a` and `b`, which change with the order of the parts of a sub-product. Absent: only the numbers are known. |
| `place` | array of number |  | no | The middle of what they share or of the closest points, x, y, z in mm in the axes of `a`. |
| `change` | [ClashChange](#clashchange) |  | no | How it stood to the check before. Absent: there was none. |
| `was` | [ClashStatus](#clashstatus) |  | no | The status it had before it changed. Default: `NotInspected`. |

#### ClashRule

What a clash check does with the pairs of two kinds of parts.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | [ClashSide](#clashside) |  | yes | The one part of the pair. |
| `b` | [ClashSide](#clashside) |  | yes | The other one. |
| `action` | [ClashAction](#clashaction) |  | yes | What is done. |

#### ClashSide

Which parts one side of a rule means.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Any` | `"Any"` | Every part. |
| `Component` | `{"Component": ...}`, value: integer >= 0 | A component, by its id, and all that is below it. |
| `Named` | `{"Named": ...}`, value: string | Parts whose instance name, or that of a sub-product they are in, or part number is this; `*` stands for any letters, large and small ones are the same. |
| `Standard` | `"Standard"` | Parts of the library of standard parts. |
| `Property` | `{"Property": {...}}`, members below | Parts with a property. |
| `SameProduct` | `"SameProduct"` | Parts that are in the same sub-product as the other side. |

Members of `Property`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The name of a property; `Material` is the material. |
| `value` | string |  | yes | What it is; `*` as above. |

#### ClashAction

What is done with the pairs a rule fits.

| Alternative | JSON form | Meaning |
|---|---|---|
| `LeaveOut` | `"LeaveOut"` | They are not checked. |
| `Clearance` | `{"Clearance": ...}`, value: number | Nearer than this, mm, is told too. |
| `Fit` | `{"Fit": ...}`, value: number | They may touch and cross by up to this, mm. |

#### ClashChange

How a conflict stands to the check before.

| Alternative | JSON form | Meaning |
|---|---|---|
| `New` | `"New"` | It was not there. |
| `Kind` | `"Kind"` | It did something else. |
| `Worse` | `"Worse"` | It is deeper, or nearer. |
| `Less` | `"Less"` | It is less deep, or further. |
| `Place` | `"Place"` | As much, at another place. |
| `Unknown` | `"Unknown"` | The pair was not looked at this time. |
| `Gone` | `"Gone"` | It is no more. |
| `Same` | `"Same"` | As before. |

#### Explosion

A way of taking the product apart.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id, from the same counter as the components. |
| `name` | string |  | yes | Its name. |
| `steps` | array of [ExplosionStep](#explosionstep) |  | no | The steps in the order the parts come off; put together, the last one is first. Default: none. |
| `with` | object: string to integer >= 0 |  | no | For the id of a component the id of the one it goes along with in every later step. Default: each part moves in its own steps only. |

#### ExplosionStep

Parts that leave together.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `parts` | array of integer >= 0 |  | yes | The ids of the components. One that is gone is passed over. |
| `along` | array of number |  | yes | The way they go: x, y, z in the axes of the product, one unit long. |
| `by` | number |  | yes | How far, mm. |
| `seconds` | number |  | no | How long it takes when it is played. Default: 1. |
| `turn` | [ExplosionTurn](#explosionturn) |  | no | How the parts turn meanwhile. Default: they do not. |

#### ExplosionTurn

A turn made evenly with the way of its step.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `axis` | array of number |  | yes | What it is about: x, y, z in the axes of the product, one unit long; right-handed. |
| `about` | array of number |  | yes | A point of the axis where the step begins, mm, in the axes of the product. It goes along with the step. |
| `angle` | number |  | yes | How far, radians. |

#### KeptCut

A cut through the product, kept by name.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id, from the same counter as the components. |
| `name` | string |  | yes | Its name. |
| `across` | [CutAcross](#cutacross) |  | yes | What the plane is square to. |
| `at` | number |  | yes | How far along that direction the plane is, mm: from the origin of the product, or from the element. |
| `tilt` | array of number |  | no | The plane turned about its first and then its second direction, radians. Default: 0, 0. |
| `planes` | integer >= 0 |  | no | How many planes. Default: 1. |
| `step` | number |  | no | The distance from one plane to the next, mm. Default: 0. |
| `open` | boolean |  | no | The view is cut open at the first plane. Default: false. |
| `flip` | boolean |  | no | The side the direction points away from is taken away, not the other. Default: false. |
| `slice` | number |  | no | Only a slice this thick, mm, is left of the view. Default: 0, all behind the plane. |
| `held` | [HeldCut](#heldcut) |  | no | Its picture, when it does not follow the plane and the parts. Absent: it follows. |

#### CutAcross

What the plane of a cut is square to.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Axis` | `{"Axis": ...}`, value: integer >= 0 | An axis of the product: 0 X, 1 Y, 2 Z. |
| `Element` | `{"Element": ...}`, value: [ElementRef](#elementref) | An element of a part: a face, an edge or an axis. The cut follows it. |

#### ClashKind

What two parts do.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Clash` | `"Clash"` | They go into each other. |
| `Contact` | `"Contact"` | They touch. |
| `Clearance` | `"Clearance"` | They are nearer than the clearance. |
| `Unknown` | `"Unknown"` | Not decided: the check was cancelled, or, with `late`, its time was over. |

#### ClashStatus

What the user said of a conflict.

| Alternative | JSON form | Meaning |
|---|---|---|
| `NotInspected` | `"NotInspected"` | Nothing yet. |
| `Relevant` | `"Relevant"` | To be repaired. |
| `Irrelevant` | `"Irrelevant"` | Meant to be so. |

#### NamedView

A view of the product under a name, as in a part file (docs/format/kpart.md); with `arrangement` a scene.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The view's name, one of its own in the product. |
| `target` | `[x, y, z]` |  | yes | The point in the middle of the view, mm. |
| `rotation` | array of number |  | yes | The rotation from the product's axes to the view's axes (x right, y up, z towards the viewer): a unit quaternion `[x, y, z, w]`. |
| `height` | number |  | yes | How much of the product the view takes in from top to bottom at the target, mm; greater than 0. |
| `perspective` | boolean |  | no | A perspective view. Default `false`: parallel. |
| `cuts` | array of [ViewCut](#viewcut) |  | no | The planes of the section that was on, at most three. Absent: no section. |
| `corner` | boolean |  | no | `true`: the planes take away only what all of them would take away. Default `false`. |
| `arrangement` | [Arrangement](#arrangement) |  | no | Where the components were. Absent: the view leaves them where they are. |

#### ViewCut

A cutting plane of a named view: the picture leaves out what lies on the side `normal` points to.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `origin` | `[x, y, z]` |  | yes | A point of the plane, mm. |
| `normal` | `[x, y, z]` |  | yes | Unit direction square to the plane. |

#### Arrangement

The places and the visibility of the components of a product, kept with a named view.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `places` | array of [Member](#member) |  | yes | The components, each with its placement (`at`) in the frame of the product that holds each. One that no longer exists is passed over. |
| `hidden` | array of integer >= 0 |  | no | The components that were hidden; the others of `places` are shown. Default: none. |
| `looks` | array of [InstanceLook](#instancelook) |  | no | The instances with a colour or a clearness of their own; the others of `places` have none. Absent: the looks stay as they are. |

#### InstanceLook

The look an instance had in a kept view.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `component` | integer >= 0 |  | yes | Its id. |
| `color` | array of integer >= 0 |  | no | `[r, g, b]`, each 0 to 255. Absent: none of its own. |
| `opacity` | integer >= 0 |  | no | Percent. Absent: none of its own. |

#### Constraint

An assembly constraint (`owner`). Nothing in the file says whether it holds: a reader works that out from the placements and the parts.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id, from the same counter as the components (`next_id`), never reused. |
| `name` | string |  | yes | Its name in the tree (`Coincidence.1`), unique in the product. |
| `kind` | [ConstraintKind](#constraintkind) |  | yes | What it asks. |
| `elements` | array of [ElementRef](#elementref) |  | no | The elements it relates, in the order they were picked (two; three for a Planar angle, the axis last; three or four for a Middle); absent for `Fix` and `FixTogether`. |
| `active` | boolean |  | no | A deactivated constraint is kept but not applied. Default: true (written only when false). |
| `owner` | integer >= 0 |  | no | The product it belongs to: the `id` of a component of the product's own (one with `components`), the product that was active when the constraint was made. Its elements lie below that component, and it moves the components just below it. Absent: the product at the top. |
| `members` | array of [Member](#member) |  | no | For `FixTogether`: the components it holds together, two or more, each with its placement when the constraint was made. Absent for the other kinds. |
| `limits` | array of number |  | no | For an Offset, or an Angle with a value: the least and the greatest value it may have, in the unit of its kind and, for an angle, as shown in `sector`; the first below the second. Between them the value is free and the `distance` or `angle` of the kind is not used; Update brings a value past one back to it. Absent: the value is the one the kind gives. |
| `tangent` | [Tangent](#tangent) |  | no | For a `Contact` of round faces: they touch along a line or at a point. Absent: a cylinder in a bore of its size, on one axis; other pairs touch as their kind says. |

#### ConstraintKind

The kind of a constraint and its values.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Coincidence` | `{"Coincidence": {...}}`, members below | The elements coincide: axis / axis, plane / plane, point / point, point / line, point / plane, line / plane. A cylindrical or conical face stands for its axis, a circular edge for the axis of its circle, a sphere for its centre. |
| `Contact` | `"Contact"` | Two planar faces touch, facing each other; a cylinder or a sphere touches a planar face; two cylinders of equal radius share their axis; two cones of one angle share their tip, a ball rests in a cone. |
| `Offset` | `{"Offset": {...}}`, members below | Two planes, or a point and a plane, at a distance. |
| `Angle` | `{"Angle": {...}}`, members below | The angle between two planes or lines. `Planar` takes a third element, the axis (a line or a cylinder of the first or the second element's component), and turns the first element's direction from the second's about it, signed. |
| `Middle` | `{"Middle": {...}}`, members below | The first element lies on the plane halfway between two planar faces of one other component: `elements` are the first one, the two faces, and if the first component gives a middle plane too, the other face of that one. The plane halfway has the same signed distance from both faces along their outward normals. |
| `Frame` | `"Frame"` | Two axis systems lie on one another: origin on origin, axes along axes. |
| `Fix` | `{"Fix": {...}}`, members below | A component keeps its place: Update does not move it (and the components holding it); the others move to it. |
| `FixTogether` | `"FixTogether"` | Fix Together: the components of `members` keep the places they had relative to each other, as written in their `at`, and move as one body. Its `elements` are absent. |

Members of `Coincidence`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `orientation` | [Orientation](#orientation) |  | no | For two planes: how their normals point. Default: `Undefined`. |

Members of `Offset`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `distance` | number | mm | yes | The signed distance of the first element from the second plane, along that plane's normal. |
| `orientation` | [Orientation](#orientation) |  | no | For two planes: how their normals point. Default: `Undefined`. |

Members of `Angle`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `mode` | [AngleMode](#anglemode) |  | no | Default: `Angle`. |
| `angle` | number | rad | no | The angle between the normals of planes or the directions of lines (axes), for `mode` `Angle` and `Planar`, as shown in `sector`. Default 0. |
| `sector` | integer >= 0 |  | no | The angular sector, 0 to 3, `angle` is given in: the same placement reads as a, a + pi, pi - a and 2 pi - a. Default 0. |

Members of `Middle`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `orientation` | [Orientation](#orientation) |  | no | Between two middle planes: how their normals point. Default: `Undefined`. |

Members of `Fix`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `component` | integer >= 0 |  | yes | The id of the component that keeps its place. |
| `at` | [Placement](#placement) |  | no | Fix in space: where the component was when fixed, in the frame of the product at the top. A move may take it away; the next Update puts it back there. Absent: a relative fix, the component stays wherever it is. |

#### Tangent

Which side of each other two round faces in contact are on.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Outside` | `"Outside"` | Beside each other: their axes (or centres) lie the sum of the radii apart. |
| `Inside` | `"Inside"` | The smaller rolls inside the larger: the difference of the radii apart. |

#### Member

A component of a Fix Together.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `component` | integer >= 0 |  | yes | The id of the component. |
| `at` | [Placement](#placement) |  | yes | Its placement in the frame of the product at the top when the constraint was made: the members keep these places relative to each other. |

#### Mechanism

A mechanism: parts joined so that they can move against each other. A joint is held by assembly constraints of the product.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Unique among the ids of the product. |
| `name` | string |  | yes | `Mechanism.1`, ... |
| `owner` | integer >= 0 |  | no | The product whose components it moves, as a constraint's `owner`. Absent: the product at the top. |
| `fixed` | integer >= 0 |  | no | The component that stays where it is. Absent: none chosen yet. |
| `joints` | array of [Joint](#joint) |  | no | Its joints, in the order they were made. Default: none. |

#### Joint

A joint of a mechanism.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Unique among the ids of the product. |
| `name` | string |  | yes | `Revolute.1`, ..., unique in the mechanism. |
| `kind` | [JointKind](#jointkind) |  | yes | What it lets its parts do. |
| `constraints` | array of integer >= 0 |  | no | The ids of the constraints that hold it. Absent for a gear, a rack, a cable, a belt and a joint on curves. |
| `parts` | array of integer >= 0 |  | no | The ids of the two components it joins: its values are of the second one relative to the first. Absent for a gear, a rack, a cable and a belt. |
| `zero` | [Placement](#placement) |  | no | The placement of the second component in the frame of the first where the joint's angle and length are 0. Default: the identity. |
| `reversed` | boolean |  | no | The values count against the axis. Default: false. |
| `on` | array of [ElementRef](#elementref) |  | no | For `PointCurve` and `Rolling`: an element of the first part (a vertex, the middle of a ball or a round edge; an edge) and an edge of the second. An edge stands for all that go on from it smoothly. Absent for the other kinds. |
| `wheels` | array of [BeltWheel](#beltwheel) |  | no | The wheels of a belt after the first two, in the order it runs over them. Default: none. |
| `command` | [Drive](#drive) |  | no | The motion a simulation drives. Absent: none. |
| `stops` | array of [Drive](#drive) |  | no | How far the joint goes in motions no command drives: a simulation stops there. Default: none. |
| `law` | [LawExpr](#lawexpr) |  | no | The value of the command over time, a formula of `t` in seconds. Absent: none. |
| `table` | [TimeTable](#timetable) |  | no | The value of the command over time by rows, in place of `law`. Absent: none. |
| `turned` | number |  | no | Its angle at the last position kept, radians, whole turns counted (the placements give it only up to a turn). Default: 0. |

#### Drive

The command of a joint.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `motion` | [Motion](#motion) |  | yes | What it drives. |
| `lower` | number |  | yes | The least value, radians or mm. |
| `upper` | number |  | yes | The greatest value, greater than `lower`. |

#### LawExpr

A formula of the time `t`, as in a part file (docs/format/kpart.md).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `formula` | string |  | yes | The formula in its stored form, references by id, `{u:0}` for `t`. |
| `values` | array of [LawValue](#lawvalue) |  | no | The parameters it reads. Written only when not empty. |

#### LawValue

The value of a parameter a formula of `t` reads, as last seen.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `param` | [ParamRef](#paramref) |  | yes | The parameter. |
| `value` | number |  | yes | Its value (mm, radians, or the number). |
| `kind` | [ParamKind](#paramkind) |  | yes | What it holds. |

#### BeltWheel

A wheel of a belt after its first two.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `joint` | integer >= 0 |  | yes | The id of a revolute joint of the mechanism that has a component in common with the first one of the belt. |
| `radius` | number |  | yes | Its radius, mm, or its teeth, in the measure of the first two. |
| `outside` | boolean |  | no | It presses on the belt from outside and turns the other way. Default: false. |
| `phase` | number |  | no | The sum of the first angle of the belt and the ratio times that of this wheel, radians. Default: 0. |

#### TimeTable

The value of a command over time, or over the command of another joint, by rows. Before the first row and after the last it stands still there.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `points` | array of array of number |  | yes | The rows, two at least: the time in seconds or the value of the other command in radians or mm, rising, and the value in radians or mm. |
| `over` | [MotionLead](#motionlead) |  | no | What it goes over in place of the time. Absent: the time. |
| `between` | [MotionBetween](#motionbetween) |  | no | How it goes from one row to the next. Default: `Rest`. |
| `again` | boolean |  | no | It begins anew after the last row, which has the value of the first. Default: false. |

#### MotionLead

The command of another joint that a table goes over.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `joint` | integer >= 0 |  | yes | The id of a joint of the same mechanism with a command that is no such table itself. |
| `motion` | [Motion](#motion) |  | yes | What that command drives. |

#### MotionBetween

How a motion goes from one row of its table to the next.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Rest` | `"Rest"` | It rests at every row; between two the part done is `u^3 (10 - 15 u + 6 u^2)` of the part `u` of the time. |
| `Steady` | `"Steady"` | Cubic pieces through the rows that never go beyond them (Fritsch and Carlson 1980). |
| `Smooth` | `"Smooth"` | The cubic spline through the rows, straight at its ends, or closed when it begins anew. |

#### Motion

What the command of a joint drives.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Angle` | `"Angle"` | The angle about the joint's axis, radians. |
| `Length` | `"Length"` | The length along it, mm. |

#### JointKind

What a joint lets its two components do.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Revolute` | `"Revolute"` | They turn about an axis. |
| `Prismatic` | `"Prismatic"` | They slide along a direction. |
| `Cylindrical` | `"Cylindrical"` | They turn about an axis and slide along it. |
| `Rigid` | `"Rigid"` | They move as one. |
| `Spherical` | `"Spherical"` | They turn about a common point . |
| `Planar` | `"Planar"` | They slide and turn on a common plane. |
| `Universal` | `"Universal"` | They turn about two axes that cross at a right angle. |
| `Even` | `{"Even": {...}}`, members below | Two shafts that meet in a point and turn alike however they are bent (a constant-velocity joint), as they stood in `zero`. Its constraint brings the points together. |
| `Screw` | `{"Screw": {...}}`, members below | They turn about an axis and move along it by the pitch. |
| `Rack` | `{"Rack": {...}}`, members below | A turn of one joint moves the other along. |
| `Cable` | `{"Cable": {...}}`, members below | The lengths of two prismatic joints keep a ratio. |
| `Gear` | `{"Gear": {...}}`, members below | The angles of two revolute joints keep a ratio. |
| `Belt` | `{"Belt": {...}}`, members below | A belt or a chain runs over the wheels of two revolute joints, and of more of them in `wheels`. |
| `PointCurve` | `"PointCurve"` | A point of the first part stays on a curve of the second: `on` has both. |
| `Rolling` | `{"Rolling": {...}}`, members below | Curves of the two parts in parallel planes touch: `on` has both. |

Members of `Even`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `shafts` | array of array of number |  | yes | The directions of the two shafts, each in the frame of its own component: two times x, y, z. |

Members of `Screw`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `pitch` | number |  | yes | mm along the axis per turn, not 0; negative: a left-hand thread. |

Members of `Rack`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `turn` | integer >= 0 |  | yes | The id of a revolute joint of the mechanism: the pinion. |
| `slide` | integer >= 0 |  | yes | The id of a prismatic joint: the rack. |
| `travel` | number |  | yes | mm the rack moves per turn, not 0; negative: the other way. |
| `phase` | number |  | yes | The length less what the angle has moved it, mm. |

Members of `Cable`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | integer >= 0 |  | yes | The id of a prismatic joint of the mechanism. |
| `second` | integer >= 0 |  | yes | The id of another one. |
| `ratio` | number |  | yes | How many times as far the second moves, not 0; negative: the other way. |
| `phase` | number |  | yes | The second length less `ratio` times the first, mm. |

Members of `Gear`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | integer >= 0 |  | yes | The id of a revolute joint of the mechanism. |
| `second` | integer >= 0 |  | yes | The id of another one that has a component in common with it. |
| `sizes` | array of number |  | yes | The teeth or pitch radii of the wheel of each joint, two positive numbers: only their ratio counts. |
| `internal` | boolean |  | yes | One wheel is inside the other: seen from the common component they turn the same way; else opposite ways. |
| `phase` | number |  | yes | The sum of the first angle and the ratio times the second (signed as above) that the gear keeps, radians. |

Members of `Belt`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | integer >= 0 |  | yes | The id of a revolute joint of the mechanism. |
| `second` | integer >= 0 |  | yes | The id of another one that has a component in common with it. |
| `radii` | array of number |  | yes | The radius of the wheel of each joint, mm, or the teeth of two chain wheels: two positive numbers. |
| `crossed` | boolean |  | yes | The belt is crossed: seen from the common component the wheels turn opposite ways; else the same way. |
| `phase` | number |  | yes | The sum of the first angle and the ratio times the second (signed as above) that the belt keeps, radians. |

Members of `Rolling`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `slips` | boolean |  | yes | They may slip on each other; else they roll from where they stand. |

#### Orientation

How the normals of two planes of a constraint point.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Undefined` | `"Undefined"` | Whichever is nearer when Update solves. |
| `Same` | `"Same"` | The same way. |
| `Opposite` | `"Opposite"` | Opposite ways. |

#### AngleMode

The sub-modes of an Angle constraint.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Angle` | `"Angle"` | At `angle`. |
| `Parallel` | `"Parallel"` | Parallel (either way). |
| `Perpendicular` | `"Perpendicular"` | Perpendicular. |
| `Planar` | `"Planar"` | At `angle` about an axis, the third element (Planar angle). |

#### ElementRef

An element of a component: the component and the element's stable topological name in the part it shows, never an index. A name that no longer resolves makes the constraint broken (it is kept, not applied).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `component` | integer >= 0 |  | yes | The id of the component the element is shown under (for an element inside a sub-product, the sub-product's instance in this product). |
| `path` | array of integer >= 0 |  | no | For a component that is a product document: the component ids that lead from that document down to the part the element is in. It tells two instances of one part apart, whatever the order of the parts. Default: none (the component is a part). |
| `name` | any JSON value |  | yes | The element's `SubName`, as in the part format (docs/format/kpart.md): `{"Face": FaceName}`, `{"Edge": ...}` or `{"Vertex": ...}`. Or a plane, line, axis or point of the part: `{"Datum": {"feature": id}}` for reference element `id`, `{"Datum": {"feature": id, "part": p}}` for part `p` (`Origin`, `X`, `Y`, `Z`, `Xy`, `Yz`, `Zx`) of axis system `id`, `{"Datum": {"part": p}}` for the part's origin. |

#### Link

A document the product points to. Its identity is `id`; `path` only says where it was last found.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | string |  | yes | The permanent `id` of the part or product file. |
| `kind` | [LinkKind](#linkkind) |  | yes | What the document is. |
| `name` | string |  | yes | The document's name when the product was last saved (its file name without the extension). |
| `part_number` | string |  | no | The document's part number when the product was last saved, when it is not `name`. The tree shows it while the document is not open; instances are named after it. Absent: `name`. |
| `path` | string |  | no | Where the file was when the product was last saved: relative to the folder of the product file, with `/` between folders (`Bolt.kpart`, `../parts/Bolt.kpart`); absolute only when no relative path exists. Absent while the document was never saved. A reader looks there first, then for a file with this `id` among the part and product files next to the product. |
| `revision` | [LinkRevision](#linkrevision) |  | no | The revision of the document the product was saved against, written by a vault at check-in; a program without a vault keeps it as it is and writes none. The identity of the link stays `id`: a document whose content hash differs is the same document, changed since. |

#### Card

What a product knows of a document it does not open.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `bounds` | array of `[x, y, z]` |  | no | The box of what it shows, in its own frame: the lowest and the highest corner, mm. Absent: it shows nothing. |
| `mass` | number |  | no | kg. Absent: not known, a body has no material. |
| `description` | string |  | no | Its description, as lists show it. Default: none. |
| `nomenclature` | string |  | no | Its nomenclature. Default: none. |
| `revision` | string |  | no | Its revision label. Default: none. |
| `material` | string |  | no | What it is made of. Default: none. |
| `custom` | object: string to string |  | no | The other key / value properties of the document. Default: none. |

#### LoadRule

Which components are loaded: those that meet every condition given, and those nothing is known of.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | no | The name of the instance or of its document has this in it, upper and lower case alike. Default: any. |
| `size` | number |  | no | The longest side of the box in the document's own frame is as long, mm. Absent: any. |
| `near` | [LoadNear](#loadnear) |  | no | It stands near others. Absent: anywhere. |
| `most` | integer >= 0 |  | no | So many at the most, the largest first. Absent: all. |

#### LoadNear

Near some components, by the boxes.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `of` | array of integer >= 0 |  | yes | The ids of the components it is near to. |
| `distance` | number |  | yes | How far the boxes may be apart, mm. |

#### LinkRevision

The revision a link was saved against.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `label` | string |  | yes | The revision and iteration label of the document pointed to: `B.2`. |
| `content_hash` | string |  | no | The content hash of that document then, with its algorithm prefix (`sha256:` and hex; docs/format/kpart.md, Content hash). |

#### LinkKind

The kind of a pointed document.

| Alternative | JSON form | Meaning |
|---|---|---|
| `part` | `"part"` | A part file (`.kpart`). |
| `product` | `"product"` | A product file (`.kproduct`). |

#### Component

One instance in the product.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | The component's id, unique among all components of the file (nested ones included), never reused. |
| `instance` | string |  | yes | The instance name (`Bolt.1`), unique among the components of the same parent. |
| `placement` | [Placement](#placement) |  | no | Where the instance is, in the frame of the product or component that holds it. Default: where the document is (no rotation, no translation). |
| `source` | [Source](#source) |  | yes | What it is an instance of. |
| `number` | string |  | no | The number Generate Numbering gave it: `1`, `2`, ... or `A`, `B`, ...; every instance of one reference below one product has the same. Absent: none. |
| `color` | array of integer >= 0 |  | no | The colour this instance shows in the product, over its document's own: `[r, g, b]`, each 0 to 255. Absent: the document's colours. |
| `opacity` | integer >= 0 |  | no | How much of its faces is there in the product, 0 to 100 percent, times what its document says. Absent: 100. |
| `hidden` | boolean |  | no | Hide/Show in this product: true, the instance and what it holds are not drawn; its constraints hold. Default: false. |
| `off` | boolean |  | no | Switched off: the component and what it holds are not drawn, not checked, not solved, not written to files of other formats, not listed and not weighed; its constraints rest. Default: false. |
| `unloaded` | boolean |  | no | Its document is not opened: the view shows the box of its card, lists and masses go by the card, and constraints on its faces rest. Default: false. |
| `not_listed` | boolean |  | no | Lists, balloons and costs leave it out, though it is drawn: a jig, or a part of the customer. Default: false. |
| `weightless` | boolean |  | no | Masses leave it out. Default: false. |
| `lifted` | boolean |  | no | It is never put together as such: lists count its parts one level up, in its place. Default: false. |
| `mass` | number | kg | no | The mass typed for the instance, in place of what its solids weigh. Absent: none typed. |
| `which` | [Which](#which) |  | no | What the instance shows of its document in place of the document as it stands: a row of the part's design table, or a version of the product. Absent: the document as it stands. |
| `flexible` | boolean |  | no | For an instance of a product document: true, the components at the top of that document move apart from it in this product, held by the document's own constraints; the document does not change. Default: false, the instance is one rigid body. |
| `inner` | array of [Member](#member) |  | no | For a flexible instance: where it has each component at the top of its document, by the component's id there, in the frame of the instance (not of the product at the top, as in a Fix Together). A component not listed is where the document has it. Default: none. |

#### Which

One row of the design table of a part, or one version of a product.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Row` | `{"Row": {...}}`, members below | The part with the values of that row. |
| `Version` | `{"Version": {...}}`, members below | The product as that version, its components where they were when it was last in use. |

Members of `Row`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `table` | integer >= 0 |  | yes | The id of the design table in the part. |
| `row` | integer >= 0 |  | yes | The lasting number of the row (`row_ids` of the table), not its place. |
| `name` | string |  | yes | What the row was called when it was chosen, to say what is meant once it is gone. |

Members of `Version`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | The id of the version in the product. |
| `name` | string |  | yes | What the version was called when it was chosen. |

#### Versions

Versions of the product: which components are there, in which size, with which values and where.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `next` | integer >= 0 |  | yes | The id the next version gets; none is used twice. |
| `active` | integer >= 0 |  | yes | The version the file stands as. |
| `alone` | boolean |  | no | Whether a change of the product itself goes to the active version alone, and not to every version that says nothing else. Default: false. |
| `list` | array of [Version](#version) |  | yes | The versions. The first has a cell for everything any other one sets. |

#### Version

A version of the product: cells laid over those of the version it comes from.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id, unique among the versions. |
| `name` | string |  | yes | Its name, unique among the versions. |
| `parent` | integer >= 0 |  | no | The version it comes from. Absent for the first one alone. |
| `part_number` | string |  | no | Its part number. Absent: the product's, a dash and its name. |
| `description` | string |  | no | Its description. Absent: the product's. |
| `cells` | array of [Cell](#cell) |  | no | What it sets, each thing once. What it does not set is as in the version it comes from. Default: none. |
| `places` | array of [Member](#member) |  | no | Where the components were when it was left, each in the frame of what holds it. Absent for the active one, and for one never in use. Default: none. |

#### Cell

One thing a version sets.

| Alternative | JSON form | Meaning |
|---|---|---|
| `On` | `{"On": {...}}`, members below | A component that is there or not. |
| `Holds` | `{"Holds": {...}}`, members below | A constraint that holds or rests. |
| `Shows` | `{"Shows": {...}}`, members below | The size or version a component shows. |
| `Value` | `{"Value": {...}}`, members below | The value of a parameter of the product. |

Members of `On`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `component` | integer >= 0 |  | yes | The component. |
| `on` | boolean |  | yes | Whether it is there (the contrary of `off` of the component). |

Members of `Holds`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `constraint` | integer >= 0 |  | yes | The constraint. |
| `on` | boolean |  | yes | Whether it is active. |

Members of `Shows`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `component` | integer >= 0 |  | yes | The component. |
| `which` | [Which](#which) |  | no | What it shows of its document. Absent: the document as it stands. |

Members of `Value`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `parameter` | [ParamRef](#paramref) |  | yes | The parameter; of a constraint its id. |
| `value` | number |  | no | The value in mm, radians, 1 or 0, or the number. Default: 0. |
| `text` | string |  | no | The words of a text or a choice. Written only when not empty. |

#### SourceKind

Where a product comes from.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Unknown` | `"Unknown"` | Not said. |
| `Made` | `"Made"` | Made in the company. |
| `Bought` | `"Bought"` | Bought from a supplier. |

#### Parameters

The parameter table of the product, as in a part file (docs/format/kpart.md, Parameters): user parameters and relations (formulas).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `user` | array of [UserParam](#userparam) |  | no | The user parameters, in the order they were made. Written only when not empty. |
| `relations` | array of [Relation](#relation) |  | no | The relations; at most one drives a parameter. Written only when not empty. |
| `next_id` | integer >= 0 |  | no | The id the next user parameter or relation gets. Default 1. |
| `counters` | object: string to integer >= 0 |  | no | Per base name, how many were made. Written only when not empty. |

#### UserParam

A user parameter: a named value of the product.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id in the table. |
| `name` | string |  | yes | Its name, unique among the parameters and relations. |
| `kind` | [ParamKind](#paramkind) |  | yes | What it holds. |
| `value` | number | mm / rad | yes | Its value: mm for a length, radians for an angle, a whole number for an integer, 1 or 0 for yes or no, else the unit of its kind; 0 for a text or a choice. |
| `text` | string |  | no | The words of a `Text` or a `Choice`. Written only when not empty. |
| `options` | array of string |  | no | The words a `Choice` is out of, in their order. Written only when not empty. |
| `shown` | boolean |  | no | Important: a program lists it first. Written only when set. |
| `folder` | string |  | no | The folder it is listed in, by name. Written only when not empty. |
| `comment` | string |  | no | Free text. Written only when not empty. |
| `limits` | [ParamLimits](#paramlimits) |  | no | The values it may have. Written only when there are limits. |

#### ParamLimits

The values a user parameter may have, in its unit (mm, radians). A relation, table or rule that gives another value fails.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `min` | number |  | no | The smallest value. Absent: none. |
| `max` | number |  | no | The greatest value. Absent: none. |
| `values` | array of number |  | no | The only values it may have. Written only when not empty. |
| `locked` | boolean |  | no | It keeps the value it has until it is unlocked. Written only when set. |

#### ParamKind

The kind of a parameter.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Length` | `"Length"` | A length, mm. |
| `Angle` | `"Angle"` | An angle, radians. |
| `Real` | `"Real"` | A number without unit. |
| `Integer` | `"Integer"` | A whole number. |
| `Truth` | `"Truth"` | Yes or no; the value is 1 or 0. |
| `Text` | `"Text"` | A text, in `text`; the value is 0. |
| `Choice` | `"Choice"` | One of the words in `options`, in `text`; the value is 0. |
| `Area` | `"Area"` | An area, mm². |
| `Volume` | `"Volume"` | A volume, mm³. |
| `Mass` | `"Mass"` | A mass, kg. |
| `Force` | `"Force"` | A force, N. |

#### Relation

A relation: drives one parameter with a formula over others.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id in the table. |
| `name` | string |  | yes | Its name (`Formula.1`, ...). |
| `target` | [ParamRef](#paramref) |  | yes | The parameter it drives. |
| `formula` | string |  | yes | The formula in its stored form, as in a part file: references by id, `{u:3}` for user parameter 3, `{f:12:Offset}` for the value of constraint 12. |
| `deactivated` | boolean |  | no | A deactivated relation does not drive its target. Written only when set. |

#### ParamRef

A parameter of the product: a user parameter or the value of a constraint.

| Alternative | JSON form | Meaning |
|---|---|---|
| `User` | `{"User": ...}`, value: integer >= 0 | A user parameter, by id. |
| `Feature` | `{"Feature": {...}}`, members below | The value of a constraint. |

Members of `Feature`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `feature` | integer >= 0 |  | yes | The `id` of the constraint (a deleted one is a broken reference the evaluation reports). |
| `path` | string |  | yes | `Offset` for an Offset constraint's distance, `Angle` for an Angle constraint's angle. |

#### Placement

A rigid placement: a point `p` of the instance is at `rotation * p + translation` in the frame that holds it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `rotation` | array of `[x, y, z]` |  | yes | The rows of a 3 x 3 rotation matrix: orthonormal, determinant +1 (within 1e-9); a mirror is not a placement. |
| `translation` | `[x, y, z]` | mm | yes | The translation. |

#### Source

What a component is an instance of.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Document` | `{"Document": ...}`, value: string | A part or product document: the `id` of one of the product's `documents`. |
| `Component` | `{"Component": {...}}`, members below | A component of this product that has no file of its own, stored here with its components. |

Members of `Component`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name (part number): `Product2`. |
| `components` | array of [Component](#component) |  | yes | The components below it. |

<!-- END GENERATED FIELD REFERENCE -->

## 5. Versioning

| Version | Change |
|---|---|
| 1 | First version. |

A reader MUST refuse a file of another version, and say so. The sample is
`crates/kangal-core/tests/samples/product.kproduct`.
