# The `.kpart` file format

Specification of OpenKangal's native part file, **format version 1**.

This document is normative and written for someone who implements a reader or
writer without the OpenKangal source. The field reference (section 5) is generated
from the single description in `crates/kangal-model/src/format/` and checked by
tests; the rest is hand written. The same description generates the JSON Schema
[`kpart.schema.json`](kpart.schema.json) (draft 2020-12). Agents get both
through the MCP tool `get_format_spec`.

The key words MUST, SHOULD and MAY are used as in RFC 2119.

## 1. Identity of the format

| | |
|---|---|
| Name | OpenKangal part |
| File extension | `.kpart` |
| Media type | `application/vnd.openkangal.part+json` |
| Uniform type identifier (Apple) | `org.openkangal.part`, conforming to `public.json` |
| Encoding | UTF-8 text, one JSON document (RFC 8259); a reader MUST accept an optional byte order mark and any whitespace |
| Magic | `"format": "kpart"` as a member of the top-level object |

The constants are in `kangal_core::format` (`EXTENSION`, `MEDIA_TYPE`, `UTI`,
`FILE_TYPE_NAME`); the save dialogs and the web download use them. Registering
the type with the operating system is the job of the installers, which do not
exist yet. They will need: the extension and the name "OpenKangal part" for file
associations on Windows (registry `ProgID`, an icon) and Linux (a
`shared-mime-info` XML with the media type, `*.kpart` glob and the parent type
`application/json`); `CFBundleDocumentTypes` and an exported type declaration
with the UTI above on macOS; the media type as the `Content-Type` a web server
or vault sends. A file icon is not designed yet.

## 2. Conventions

- **Units.** Lengths and coordinates are millimetres; angles are radians. A
  writer MUST NOT write units into the file.
- **Numbers.** JSON numbers; floating point values are IEEE 754 doubles. `NaN`
  and infinities do not occur (JSON has no form for them). A writer SHOULD write
  enough digits to read the same double back.
- **Coordinates.** Points are arrays: `[x, y]` in a sketch (the frame of its
  support plane), `[x, y, z]` in space. The model's coordinate system is right
  handed, Z up.
- **Enumerations** are strings (`"Standard"`). Choices with data are *externally
  tagged* objects with one member: `{"Plane": 1}`, `{"Line": {"a": [0, 0], "b": [1, 0]}}`.
  A choice without data is the bare string: `"Body"`, `"Origin"`.
- **Ids.** Features, sketch elements and constraints have integer ids, unique
  within their scope (the document, the sketch), never reused, and never
  changed. Other data refers to an object by its id, never by its position.
  `next_id`, `next_element` and `next_constraint` hold the id the next new
  object gets; a writer MUST keep them greater than every id in use.
- **Member order** in an object has no meaning. OpenKangal writes members sorted
  by name, with two-space indentation.
- **Optional members.** A member that is not required may be absent; the reader
  uses the default in the reference. `null` is accepted where the type says
  "or `null`" and, for an optional member of that type, means the same as absent.

## 3. Structure

A file is an *envelope* holding a `document`:

```
Envelope
  format, version                  what this is
  id, origin, created, modified,   what this file is (identity)
  written_by, revision
  document                         the part
    name, next_id, counters, in_work, properties
    features[]                     planes, then each container (body or
                                   geometrical set) and its features
      id, name, hidden, deactivated,
      kind                         Plane | Body | Sketch | Pad | Pocket | Shaft | Groove
                                   | Chamfer | Hole | Translation | Rotation | Symmetry
                                   | EdgeFillet | Add | Remove | Intersect | Assemble
                                   | RectPattern | CircPattern | Mirror
                                   | GeometricalSet | RefPoint | RefLine | RefPlane
        Sketch: support, elements[], constraints[], next_element, next_constraint,
                links[] (elements that follow 3D geometry)
        Pad / Pocket: sketch, first, second (limits), reversed, mirrored
        Shaft / Groove: sketch, axis, first, second (angles), reversed, axis_line,
                axis_frame, axis_ref, thin
        Translation: mode, direction (reference), distance, vector
        Rotation: axis (reference), angle
        Symmetry: reference
        Add / Remove / Intersect / Assemble: body (the operated body)
        RectPattern: first, second (directions), objects, skipped
        CircPattern: mode, instances, angle, total, axis, reversed, objects, skipped
        Mirror: element, objects
        RefPoint / RefLine / RefPlane: a PointDef / LineDef / PlaneDef
```

**Bodies.** `features` starts with the origin planes, then holds each body
(`Body`) followed by its features, up to the next body: the body's *section*.
The first body is the main body. Every sketch and solid feature
lies in a body. Inside a section the list order is the body's history. A
body's solid is the result of the features of its section. A boolean feature
(`Add`, `Remove`, `Intersect`, `Assemble`) lies in its *target* body and
combines the final solid of the *operated* body (`body`) with the target's
solid at that point: union (Add, and for now Assemble), difference (Remove)
or intersection (Intersect). A body is operated by at most one boolean, never
the main body, and booleans make no cycle; an operated body is not shown on
its own. `in_work` names the body new features are added to (absent: the main
body); it does not change the geometry. It may also name a
feature in the middle of a body (see Tree state below), and
a geometrical set (see Geometrical sets below).

**Update order.** A reader evaluates the features in this order: a
topological order of "each feature of a section after the one before it",
"a feature after every feature it refers to" and "the last feature of an
operated body before the boolean that uses it", taking the earliest feature
in the list first whenever several are ready. For a part with one body this is
the list order. A feature refers to a sketch's support, a pad's or pocket's
sketch and limit targets, a shaft's or groove's sketch, the features of a
transformation's reference, a boolean's operated body, and a pattern's
objects and the features of its references. Features caught in
a cycle of references cannot be evaluated: the program reports them as failed.
The file stores *what the user made*; solids and
meshes are not stored and are rebuilt by evaluating the features (a compact
container with a B-rep cache is planned and will be a different format).

**Sketches.** A sketch lies on a plane feature (`{"Plane": id}`) or on a planar
face of an earlier feature's result (`{"Face": name}`, see topological names).
Elements are the geometry (`Line`, `Circle`, `Arc`, `Point`); their `role` says
whether they are part of the profile (`Standard`), helper geometry
(`Construction`) or the sketch axis (`Axis`, one line at most). A profile is
made of the `Standard` elements. Constraints refer to elements by id and to
parts of them (`Start`, `End`, `Center`, `Curve`), or to the sketch's own
`Origin`, `HAxis` and `VAxis`. The stored geometry already satisfies the
constraints (it is the solved state); a reader that only wants the shape does
not need to solve anything. A constraint's `side`, `reversed` and `ccw`
members record which of two geometric solutions it was created on and MUST be
kept as they are.

**Pads and pockets.** An extrusion has two limits. `first` goes along the
extrusion direction and `second` against it; the direction is the sketch normal
(plane `x` cross `y`) for a pad and its opposite for a pocket, flipped when
`reversed`. A limit of type `Dimension` is a distance from the sketch plane;
the up-to types stop at a face of the body, or at the plane or face in `target`,
plus `offset`. When `mirrored`, the first limit applies on both sides.

**Shafts and grooves.** A revolution turns the sketch's profile about the line
element `axis` of the same sketch, directed from its `a` to its `b`: from the
sketch plane by `first` right-handed about that direction and by `second` the
other way (both flipped when `reversed`), `first + second` in (0, 2 pi]. The
profile lies on one side of the axis and may touch it. A shaft adds the result
to the body, a groove subtracts it.

**Chamfers.** A chamfer cuts back convex edges and fills concave
ones of the body as it is before the chamfer. Its `objects` name the edges, or
faces standing for all their edges, by the topological names below, or ask
for all the edges between two features (`Between`); the
dimensions are `length1` with `angle` (`LengthAngle`) or with `length2`
(`TwoLengths`). With `Tangency` propagation, edges continuing a selected edge
tangentially are chamfered too. A chamfer that cannot be made leaves the body
as it was and is reported, never written as geometry.

**Edge fillets.** An edge fillet rounds convex edges and fills
concave ones of the body as it is before the fillet with a constant `radius`:
the surface a ball of that radius sweeps rolling along the edge while touching
both faces. Its `objects` are those of a chamfer (`ChamferObject`). Edges
continuing a selected edge tangentially are always filleted too. A fillet that
cannot be made leaves the body as it was and is reported, never written as
geometry. With `variable` the radius varies along each tangent
chain of filleted edges: it is given at vertices of the edges (`points`,
named like edge ends by the faces that meet there) and at the chain ends no
point names takes `radius`; between them it follows `variation` by arc
length.

**Transformations.** A `Translation`, `Rotation` or `Symmetry` moves the whole
solid of the body as it is at that point of the update order by a rigid
motion or a mirror; faces keep their topological names, so later sketches on
them and later references follow. The motion is built from a `Reference`,
resolved at the feature's place in the update order: a plane feature, a face,
edge or vertex of the body as it is just before the feature (by `SubName`), or
a line or point element of an earlier sketch in its plane. A plane or planar
face gives its normal (out of the material for a face) as a direction, a
mirror for a symmetry; a straight edge runs from its start vertex to its end
vertex, a sketch line from `a` to `b`; a cylindrical or conical face gives its
axis; a vertex or sketch point a centre of symmetry, a line a half turn.
Rotations are right-handed about the axis direction. A reference that no
longer resolves makes the feature fail; the body keeps the solid it had
before it.

**Patterns and Mirror.** A pattern lies in a body and changes
its solid in place. Its *object* is the current solid of the body (empty
`objects`) or features of the same body (`objects`: pads, pockets, shafts,
grooves, holes). It has *instances*, numbered from 1: instance 1 is the
original and stays where it is; instance `n` is a rigid motion of it (a
mirror for `Mirror`). A `RectPattern`'s instance `(i, j)` (from 0) is moved
by `i` spacings along the first direction and `j` along the second and is
numbered `1 + i + j N1`; a `CircPattern`'s instance `1 + k` is turned by `k`
angular spacings about its axis; a `Mirror` has instance 2, the image in its
plane. Instances in `skipped` are not made; an instance that lands on the
original or an earlier one is not made either. For the current solid, the
solid of the body as it is at the pattern is copied to every instance and
united with it. For features, each feature's tool (what the feature adds or
removes, as made at the feature's own place) is moved to every instance and
added or removed as the feature does, on the body as it is at the pattern.
The faces of instance `n` are named after the faces they copy, with
`feature` the pattern and `instance: {of, number: n}` (section 5, `FaceName`).

**Graphic properties.** The document's `graphics` member holds
the colour and opacity of bodies, features and faces and the line properties
of sketches (docs/design/graphic-properties.md). It is kept apart from
`features`: nothing a feature builds depends on it. A `FeatureGraphics`
entry belongs to a body, a solid feature or a sketch (by id), a
`FaceGraphics` entry to one face (by its `FaceName`). Every value is
optional and an absent value is *inherited*: a face is drawn with its own
override, else the feature that made it (the pattern for a pattern's copy:
the `feature` of its name), else its body, else the program's default; colour
and opacity are inherited independently. Opacity is a percentage (100 =
opaque, the default); a sketch's line colour, `line_width` (`Thin`,
`Medium`, `Thick`) and `line_type` (`Solid`, `Dashed`, `Dotted`) default to
the program's sketch style. An entry whose feature or face no longer exists
is kept in the file and ignored when drawing. A writer writes nothing when
no value is set.

**Tree state.** (docs/design/features.md §15.) A feature with
`deactivated: true` is skipped by the evaluation as if it were not in the
file: a feature that refers to it finds the reference missing and fails. When
`in_work` names a feature (not a body), the features after it in its body's
section, and every feature that refers to one of those, are *not applied*:
they are skipped like deactivated features, and the body's solid is the one
at the in-work feature. A program inserts new features right after the
in-work feature. Neither is a failure. A reference to an id below `next_id`
that no feature has is a *broken reference* (its feature was deleted while
the referring feature was kept): the referring feature fails at evaluation;
the file is valid. The id 0 is used the same way for a reference a pasted
copy could not keep.

**Geometrical sets and reference elements.** (docs/design/features.md §16.) A `GeometricalSet` is a second kind of
*container* beside the body: its section is the features after it up to the
next container (a body or a set). It holds sketches and reference elements,
never a solid feature (a file with one there is not valid; but
a `Hole`, `Pocket`, `Pad`, `Shaft`, `Groove`, pattern or `Mirror` may lie in
a set: it acts on the nearest Generative Texture result before it in the
set, an `Implicit`, `MeshConversion` or `Mesh` feature or another such
feature, and the update orders it after that result;
docs/design/implicit-core.md §13), makes no solid
and is not ordered by history: the "after the one before it" edge of the
update order holds within a body's section only, a member of a set follows
only what it refers to. A reference element (`RefPoint`, `RefLine`,
`RefPlane`) lies in a set or in a body; it stores its *definition* (a
`PointDef`, `LineDef` or `PlaneDef`: `Reference`s and values) and a reader
computes the point, the line's two ends or the plane's origin and axes at its
place in the update order, as section 5 states for each type; a face, edge or
vertex it names is looked up in the body that holds it, as that body is at
that point of the order. A `Reference` `{"Plane": id}` and a `Support`
`{"Plane": id}` may name a reference element (a plane where a plane is
needed): a sketch on a reference plane, a limit up to one, a rotation about a
reference line, a mirror on a reference plane. A Shaft or Groove with
`axis_line` turns about that reference line (in the sketch plane) instead of
its sketch line `axis`. A reference element that no longer resolves fails;
features that refer to it fail too. `in_work` may name a set: new sketches
and reference elements go into it.

**Axis systems and frame references.** (docs/design/features.md
§18.) An `AxisSystem` is a reference element whose result is an origin and
three right-handed unit axes, computed from its `AxisSystemDef` at its place in
the update order (the completion rule is in section 5). Its seven parts (the
origin, the X, Y, Z axes, the xy, yz, zx planes) are referred to by a
`FrameRef` (`system` and `part`): a `Reference` `{"Frame": ...}` stands for a
point, an unbounded axis or a plane wherever a point, a direction, an axis or a
plane is read, a `Support` `{"Frame": ...}` for a plane (a sketch on it, a
limit up to it), a Shaft's or Groove's `axis_frame` for its axis. A `FrameRef`
without `system` is the part origin: its point and its X, Y, Z axes (the
global axes through 0); its planes are the origin plane features and are not
named this way. A frame reference depends on its `system` like a `{"Plane":
id}` reference on its feature.

**Scaling, User Pattern, crowns, Keep specifications.** (docs/design/transform.md §8, features.md §13.) A `Scaling` is a
transformation of the body's solid like a Rotation: the faces keep their
names. A `UserPattern` places copies at the point elements of a sketch. A
circular pattern's `crown` repeats its instances on further circles. A pattern
with `keep_specs` builds each instance of a pad or pocket again at its place:
a reader MUST resolve the limits of each instance against the body as it is
before the pattern, with the sketch plane moved by the instance's motion, not
copy the original's shape.

**Kept measures.** (docs/design/measure.md "Keep measure".) A
`Measure` feature is a measure that is kept: a `MeasureDef` holds the mode
(`Item` or `Between`) and the references measured (one or two). A reader
computes the readings again from the final model of the
update (a face, edge or vertex on the final solid that shows it, a `Plane`
reference naming a body as its whole solid), and a measure whose reference
no longer resolves fails without affecting anything else. A formula, a rule or
a check can read what a measure gives (docs/design/values.md): then the bodies
are measured as they are just after the feature `after`, before what follows
is made, and the readings are stored in `values`, so a reader that measures
nothing still has them. No feature depends on a measure otherwise; it depends on the features its references name, so deleting one
of them deletes it with its children.

**Parameters and formulas.** (docs/design/parameters.md.) Every
length, angle and count a feature stores stays a plain number where it always
was. The optional `parameters` table of the document holds user parameters
(`UserParam`: a name, a kind and a value) and relations (`Relation`: a
`target` parameter and a `formula`). A target is a user parameter or a number
of a feature by path (`ParamRef`). The stored value of a driven number is
the formula's value at the last update (of a driven `Active` of a feature, its
`deactivated`), so a reader that cannot evaluate
formulas still gets the right part. A reader that evaluates them MUST do so
in the order of what the formulas read (not list order), write each value
into its target before the features are updated, and report a formula that
cannot be evaluated (a missing parameter, a domain error) as an error of the
feature it drives. Formulas name parameters by id, never by name, so a
rename changes nothing in them. Beside numbers with units, `+ - * / ^` and
functions, a formula can hold `if(condition, a, b)`, the comparisons
`< <= > >= = <>` with `and`, `or`, `not`, the words `yes` and `no`, texts in
double quotes (a quote inside is written twice) joined with `+`, and
`text(value, decimals)`.

**Topological names.** A face of a solid is named by how it was made: the
feature (`feature`: a pad, pocket, shaft, groove, chamfer, edge fillet or hole; a transformation makes none and keeps the names, and a boolean keeps the names faces had in both bodies), the role it plays
(`StartCap`, `EndCap`, `Side`, `Chamfer`, `Corner`, `Fillet`, `FilletCorner`) and the sketch element (or,
for a chamfer or fillet face, the object) it comes from (`element`); a face a
boolean split into several pieces also carries a `piece` number, and a face of a
pattern's copy its `instance`. A sketch on a
face stores that name, not a position, so that it follows the face when
upstream features change; when the face no longer exists, the sketch is in
error and the program says so, it does not move to another face. An edge is
named by the sorted names of the faces that meet there; a chamfer or an edge fillet stores its
edges that way (`ChamferObject`), a transformation its references (`SubName`, faces, edges and vertices). How names are made and resolved is in
`docs/design/naming.md`.

**Settings.** The file stores no application settings (view, units, grid,
language, ribbon): they belong to the user, not the part.

## 4. Identifiers and the identity of a document

- **Document id** (`id`, envelope): a UUID in its text form (version 4, random).
  It is given when the document is created. Save, Save As and every later write
  of the same document keep it. A *copy* of the document is a new document: it
  gets a new `id` and its `origin` is the `id` it was copied from. (OpenKangal has
  no Save a Copy command yet; a program that makes copies MUST follow this rule.)
  A reader that finds a file without an `id` (written by another program)
  MUST give the document one, once, when it opens it, and write it from then on.
  A reader MUST treat the value as an opaque non-empty string and MUST NOT
  require the UUID form.
- **Links by identity.** Documents that refer to other documents (products and
  drawings) refer to them by `id`, with a path only as a hint for finding the
  file. A link may also carry the
  `revision` (label and content hash) of the document it was saved against; the
  `id` stays the identity, a different hash only says "changed since saved".
- **Revision** (`revision`, envelope): written by a data management system
  (label, author, date, comment, content hash). A modeller keeps it exactly as
  it found it, member by member and including members it does not know, and
  never interprets it; OpenKangal writes none itself. A vault writes `label`
  (`B.2`: revision letter, a dot, iteration), `author`, `date` (RFC 3339 UTC),
  `comment` and `content_hash` of the state it stored. Saving a document
  opened from a vault does not change the member; a copy of a document (New
  From, Save As New Document) drops it, because a copy has no revision yet.
  Revision letters start at `A` and skip `I`, `O`, `Q`, `S`, `X` and `Z`;
  after `Y` comes `AA`.
- **Content hash.** `sha256:` followed by the 64 lower-case hex digits of the
  SHA-256 of the *canonical JSON text of the file's `document` member*:
  object keys sorted by their UTF-8 bytes, no white space outside strings,
  every other value as `serde_json` writes it (numbers in their shortest
  round-trip form, strings with the usual JSON escapes), UTF-8. The envelope
  (`modified`, `written_by`, `revision`, unknown members) and `format` /
  `version` are *not* part of the text, so stamping metadata does not change
  the hash and an unchanged model saved twice hashes the same. It identifies a state, not
  a document. Test vectors: the value `{"b":1,"a":[true,null,"x"]}` has the
  canonical text `{"a":[true,null,"x"],"b":1}` and the hash
  `sha256:54a65415ad370228851a1da4b31b6fd42dc58b19a50d35cae759325f7388ce64`; the
  document `{"name":"Part1","next_id":1,"features":[]}` hashes to
  `sha256:15ac5519c0490215cadd796358c32d74a5559d2d435c20b8899607643ccf334e`.
  `kangal_core::content_hash::content_hash` computes it. It does not replace the
  drawing view's FNV-1a fingerprint, which stays a cheap change signal.
- **Written by** (`written_by`): the application and version that last wrote the
  file; **created** and **modified**: RFC 3339 UTC times (`2026-11-17T08:00:00Z`)
  of creation and of the last write. A writer without a clock omits them (the
  web build has one, a library may not). Informational: nothing may depend on them.
- **Properties** (`document.properties`): part number, description, material,
  nomenclature, revision text, definition, source (Unknown, Made, Bought) and
  free key / value pairs, the same data a title block and a vault read. They are
  part of the document's content (editing them is an undoable change).
- **Feature, element and constraint ids** are allocated by counters
  (`next_id`, `next_element`, `next_constraint`) and never reused, even after
  the object is deleted.

## 5. Field reference

Generated from `crates/kangal-model/src/format/`; do not edit by hand. After a
change to the description run `UPDATE_FORMAT_DOC=1 cargo test -p kangal-model format::`.
"Required" means a reader MUST find the member; a member that is not required
may be absent.

<!-- BEGIN GENERATED FIELD REFERENCE -->

#### Envelope

The whole file: a JSON object. `format` and `version` tell a reader what it holds; the rest is about the file; `document` is the part.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `format` | string |  | yes | Always `"kpart"`. A file with another value is not an OpenKangal part. |
| `version` | integer >= 0 |  | yes | The format version the file was written in (see Versioning). This specification describes version 1. |
| `id` | string |  | no | The permanent id of the document: a UUID in text form. Given when the document is created and never changed by Save or Save As. A file without one (written before the field existed) gets one when it is opened. |
| `origin` | string |  | no | The `id` of the document this one was copied from. Absent for a document that is not a copy. |
| `written_by` | [WrittenBy](#writtenby) |  | no | The program that wrote the file. Informational. |
| `created` | string |  | no | When the document was created: RFC 3339 UTC, `YYYY-MM-DDTHH:MM:SSZ`. Absent when the creating platform had no clock. |
| `modified` | string |  | no | When the file was last written, in the same form. |
| `revision` | [Revision](#revision) |  | no | Reserved for a data management system. Readers keep it verbatim and never interpret it. |
| `document` | [Document](#document) |  | yes | The part. |

#### WrittenBy

The program that wrote the file.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `application` | string |  | yes | Program name, `OpenKangal` for this program. |
| `version` | string |  | yes | Program version, as the program names its releases (`0.1.0`). |

#### SourceKind

Where a document comes from.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Unknown` | `"Unknown"` | Not said (the default). |
| `Made` | `"Made"` | Made by the firm. |
| `Bought` | `"Bought"` | Bought in. |

#### Revision

Revision metadata, reserved for a data management system (plan track P). OpenKangal preserves it and does not read it; every member is optional text.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `label` | string |  | no | Revision label (`A`, `B.2`). |
| `author` | string |  | no | Who made the revision. |
| `date` | string |  | no | When, RFC 3339. |
| `comment` | string |  | no | Change comment. |
| `content_hash` | string |  | no | Hash of the document content, with the algorithm as a prefix: `sha256:` and the hex SHA-256 of the canonical JSON text of the `document` member (docs/format/kpart.md, Content hash). Written by a vault; OpenKangal keeps it as it is. |

#### Document

The part: its features, grouped by body, the counters that give new features their names and ids, and the In Work Object.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The part's name; the file name without extension when it was last saved. |
| `features` | array of [Feature](#feature) |  | yes | The origin planes, then each container (a body or a geometrical set) followed by its features, up to the next container (its section): a body's in history order. Every sketch, solid feature and reference element lies in a container; solid features lie in bodies only, except a Hole, Pocket, Pad, Shaft, Groove, pattern or Mirror in a geometrical set, which acts on the nearest Generative Texture result before it in the set. The update order is derived from it (see Structure): within a body the list order; an operated body before the boolean feature that uses it. |
| `next_id` | integer >= 0 |  | yes | The id the next feature gets. Greater than every feature id; ids are never reused. |
| `counters` | object: string to integer >= 0 |  | yes | Per feature base name (`Sketch`, `Pad`), how many features of that name were created; the next one is `Base.N+1`. A Surface Design result whose base a Part Design feature shares counts under its own key: `GSD Split`, `GSD Intersect`, `GSD Symmetry`, `GSD Scaling` (their features may then share a name with a Part Design one); a file without these keys numbers them on from 0, past the names already taken by their kind. `Constraint` counts the sketch constraints of the whole part, one sequence for every kind: the next constraint made is numbered N+1 (its `number`). |
| `in_work` | integer >= 0 |  | no | The In Work Object: the id of the body new features go into, or of a feature in the middle of a body: the features after it in that body, and those that depend on them, are not applied, and new features are inserted right after it. Version 16: a geometrical set, which new sketches and reference elements go into. Absent: the main body (the first body). An id no feature has reads as absent. |
| `properties` | [Properties](#properties) |  | no | The standard properties. Absent when none is set. |
| `units` | string |  | no | The units the document is shown and typed in: `mm`, `m`, `cm`, `in` or `ft-in` (feet with inches). The numbers of the file do not follow it: lengths are always mm. Absent: a program shows it in the units its user has chosen. |
| `remarks` | array of [Remark](#remark) |  | no | Remarks of the features: why something is as it is. Absent when there are none. |
| `notes` | [PartNotes](#partnotes) |  | no | Sizes, tolerances and texts on the faces of the part. They shape nothing. Absent when there are none. |
| `graphics` | [Graphics](#graphics) |  | no | The graphic properties: colours, opacity and line properties of bodies, features, faces and sketches. Absent when nothing is set. |
| `materials` | [Materials](#materials) |  | no | The materials applied to the part and to its bodies. Absent when none is applied. |
| `parameters` | [Parameters](#parameters) |  | no | User parameters and relations (formulas). Absent when none was ever made. |
| `origin_axes_hidden` | boolean |  | no | `true`: the three arrows of the part origin (its X, Y and Z axes) are hidden (Hide/Show on an arrow, View > Origin Axes); they are then in the no-show space. The origin planes are hidden by their own `hidden` flags. Absent: shown. |
| `views` | array of [NamedView](#namedview) |  | no | The views kept with the part under a name (View > Camera > Named Views), in the order they were made. They change nothing of the part. Absent when none. |
| `macros` | array of [DocumentMacro](#documentmacro) |  | no | The macros kept with the part (Tools > Macros). A reader never runs one by opening the file. Absent when none. |
| `plugin_results` | array of [PluginResult](#pluginresult) |  | no | What plugins made in the part, and from which values. The features are ordinary ones; a reader without the plugin leaves this as it is. Nothing runs by opening the file. Absent when none did. |
| `computations` | array of [Computation](#computation) |  | no | What plugins computed without a feature, kept with what came of it. A reader without the plugin leaves this as it is and can show it. Absent when none is kept. |
| `last_computation` | integer >= 0 |  | no | The last id given to a computation. Default: 0, none ever was. |
| `hole_rules` | [HoleRules](#holerules) |  | no | What all holes of the part share: the play of printed holes and the part's own threads. Absent when unset. |
| `offers` | [Offers](#offers) |  | no | The elements the part offers to others by a name. Absent when none. |
| `shop` | [ShopNotes](#shopnotes) |  | no | What the shop is told: the order of bends, the sheets as they were last ordered, the tool paths. Absent when nothing is. |
| `organisation` | [Organisation](#organisation) |  | no | Selection sets, groups of the tree and saved searches. Absent when there are none. |

#### ShopNotes

What the shop is told of the part. It changes nothing of it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `bends` | array of [BendOrder](#bendorder) |  | no | The order of bends of each sheet metal body somebody chose one for. Default: none. |
| `ordered` | array of [OrderedPiece](#orderedpiece) |  | no | The sheet metal pieces cut files were written of. Default: none. |
| `paths` | array of [KeptPath](#keptpath) |  | no | Tool paths for a milling machine or a lathe, in the order they are to be done. Default: none. |

#### KeptPath

A tool path as its window had it. The path itself is not written: it is made anew from the face and the rows.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name, one of its own in the part. |
| `command` | string |  | yes | The command that makes it: `make_drill_program`, `make_mill_program`, `make_form_program` or `make_turning_program`. A reader keeps others as they are. |
| `face` | [FaceName](#facename) |  | yes | The flat face it was made on: the one that lies up on the machine, or as the rows say the one the part lies on; on a lathe the front. |
| `print` | string |  | yes | A fingerprint of the part it was made for: another one, and the path is out of date. |
| `left_out` | array of integer >= 0 |  | no | Rows of the list of holes that were left out, from 0. Default: none. |
| `away` | array of [SubName](#subname) |  | no | The faces the cutter keeps away from. Default: none. |
| `most_turns` | number |  | no | The most turns a minute that chuck and part bear. A path for a lathe without it is not opened. |
| `rows` | object: string to [KeptValue](#keptvalue) |  | yes | The rows of the window by key. One that is missing keeps the value of the program. |

#### KeptValue

The value of a row of a window.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Length` | `{"Length": ...}`, value: number | mm. |
| `Angle` | `{"Angle": ...}`, value: number | Radians. |
| `Number` | `{"Number": ...}`, value: number | A number without a unit of the program, or with the one its row names. |
| `Integer` | `{"Integer": ...}`, value: integer | A whole number. |
| `Choice` | `{"Choice": ...}`, value: integer >= 0 | The place in the list of choices, from 0. |
| `Flag` | `{"Flag": ...}`, value: boolean | On or off. |
| `Text` | `{"Text": ...}`, value: string | A text. |

#### BendOrder

The bends of a body in the order they are made.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `body` | integer >= 0 |  | yes | The id of the body. |
| `steps` | array of [BendStep](#bendstep) |  | yes | Its bends, the first made first; bends in one line that are made together are one. |

#### BendStep

A bend as it was when the order was chosen: when it is another now the order is to be looked at again.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `bend` | integer >= 0 |  | yes | Its place among the bends of the body, from 0. |
| `up` | boolean |  | yes | Towards the upper side. |
| `turn` | number |  | yes | How far the sheet turns, radians. |
| `radius` | number |  | yes | Inside, mm. |
| `length` | number |  | yes | mm. |
| `reach` | `[x, y]` |  | yes | How far the flat piece reaches from it to either side, mm. |

#### OrderedPiece

A sheet metal piece as it was when its cut file was last written.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `part` | string |  | yes | The permanent id of its part. |
| `body` | integer >= 0 |  | yes | The id of its body in that part. |
| `print` | string |  | yes | A fingerprint of what is cut and bent: another one, and the piece changed since. |

#### DocumentMacro

A macro kept with the part.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The macro's name, one of its own in the part. |
| `text` | string |  | yes | Its text, in the language of docs/guide/macros.md; the first line gives the version. |

#### PluginResult

One use of a plugin's command.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `plugin` | string |  | yes | The id of the plugin. |
| `plugin_name` | string |  | yes | Its name, for people who do not have it. |
| `version` | string |  | yes | The version that made the features. |
| `command` | string |  | yes | The id of the command within the plugin. |
| `command_name` | string |  | yes | The name of the command. |
| `rows` | array of [PluginRow](#pluginrow) |  | no | What the rows of its dialog held. Absent when it has none. |
| `made` | array of [PluginFeature](#pluginfeature) |  | yes | The features it made, in the order it made them. An id no feature has: that one was deleted. |
| `parameters` | array of [PluginParameter](#pluginparameter) |  | no | The user parameters and relations it made. |

#### PluginRow

What a row of a plugin's dialog held.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `row` | string |  | yes | The key of the row. |
| `value` | any JSON value |  | no | A number (mm, degrees), a text (for a file its content), `true` or `false`. |
| `pick` | [PluginPick](#pluginpick) |  | no | What was picked. |
| `picks` | array of [PluginPick](#pluginpick) |  | no | What was picked in a row that takes several. |
| `file` | string |  | no | The name of the file `value` is the content of; for people, it is not read again. |

#### PluginPick

A pick by lasting names.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Feature` | `{"Feature": ...}`, value: integer >= 0 | A feature, by its id. |
| `Sub` | `{"Sub": {...}}`, members below | A face, edge or vertex of the solid a feature is in. |
| `Element` | `{"Element": {...}}`, members below | An element of a sketch. |
| `Frame` | `{"Frame": ...}`, value: [FrameRef](#frameref) | A part of an axis system or of the part origin. |

Members of `Sub`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `feature` | integer >= 0 |  | yes | The feature. |
| `name` | [SubName](#subname) |  | yes | The topological name. |

Members of `Element`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 |  | yes | The sketch. |
| `element` | integer >= 0 |  | yes | The id of the element in it. |

#### Computation

A computation of a plugin's command that made no feature.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | From 1; never given twice in a part. |
| `name` | string |  | yes | The name the user gave it. |
| `of` | [PluginResult](#pluginresult) |  | yes | The command and what its dialog held; its `made` is empty. |
| `as_parameters` | boolean |  | no | Its results are user parameters. Default: false. |
| `shown` | [ComputedValues](#computedvalues) |  | yes | What came of it. |

#### ComputedValues

Numbers, tables and charts, in the order the plugin gave them.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `results` | array of [ComputedNumber](#computednumber) |  | no | Single numbers. Absent when none. |
| `tables` | array of [ComputedTable](#computedtable) |  | no | Tables. Absent when none. |
| `charts` | array of [ComputedChart](#computedchart) |  | no | Charts. Absent when none. |

#### ComputedNumber

A number with its name.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name. |
| `quantity` | string |  | no | What it measures, such as `length`, `pressure` or `wave_frequency`. Absent: a plain number. |
| `value` | number |  | yes | The number, in the unit the quantity is held in (mm, rad, MPa, K, ...). |
| `parameter` | integer >= 0 |  | no | The id of the user parameter that holds it. |

#### ComputedHead

The head of a column.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name. |
| `quantity` | string |  | no | As `quantity` of `ComputedNumber`. |

#### ComputedTable

A table.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name. |
| `heads` | array of [ComputedHead](#computedhead) |  | yes | The heads of its columns. |
| `rows` | array of array of number, or string |  | yes | Its rows, each with a cell for every head: a number in the unit of its column, or a text. |

#### ComputedChart

A chart of lines.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name. |
| `x` | [ComputedAxis](#computedaxis) |  | yes | The axis to the right. |
| `y` | [ComputedAxis](#computedaxis) |  | yes | The axis upwards. |
| `lines` | array of [ComputedLine](#computedline) |  | yes | Its lines. |

#### ComputedAxis

An axis of a chart.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name. |
| `quantity` | string |  | no | As `quantity` of `ComputedNumber`. |
| `logarithmic` | boolean |  | no | Each step along it is a factor. Default: false. |

#### ComputedLine

A line of a chart.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name. |
| `points` | array of `[x, y]` |  | yes | Its points, in the units of the axes. |

#### PluginFeature

A feature a plugin made.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `feature` | integer >= 0 |  | yes | Its id. |
| `kind` | string |  | yes | Its kind, as in `Feature.kind`. |
| `name` | string |  | yes | The name it had when the plugin ended; another one now was given by the user. |
| `look` | [GraphicValues](#graphicvalues) |  | no | The graphic properties it had when the plugin ended. Absent when it had none. |
| `state` | string |  | no | A checksum of its definition when the plugin ended: another one now means that it was changed by hand. Absent: not known. |

#### PluginParameter

A user parameter or relation a plugin made.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `name` | string |  | yes | The name it had when the plugin ended. |
| `state` | string |  | no | As `state` of `PluginFeature`. |

#### Remark

The remark of a feature. It changes nothing of the geometry.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `feature` | integer >= 0 |  | yes | Id of the feature. |
| `text` | string |  | yes | What it says. |

#### NamedView

A view of the part under a name.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The view's name, one of its own in the part. |
| `target` | `[x, y, z]` | mm | yes | The point in the middle of the view. |
| `rotation` | array of number |  | yes | The rotation from the part's axes to the view's axes (x right, y up, z towards the viewer): a unit quaternion `[x, y, z, w]`. A reader ignores a view whose rotation is not one. |
| `height` | number | mm | yes | How much of the part the view takes in from top to bottom at the target; greater than 0. The width follows from the window. |
| `perspective` | boolean |  | no | A perspective view. Default `false`: parallel. |
| `cuts` | array of [ViewCut](#viewcut) |  | no | The planes of the section that was on, at most three. Absent: no section. |
| `brings` | [Brings](#brings) |  | no | What it brings back when it is taken. Absent: all it has. |
| `corner` | boolean |  | no | `true`: the planes take away only what all of them would take away (a corner is cut out). Default `false`: what is left is what all of them keep. |

#### Brings

What a named view brings back when it is taken.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Cut` | `"Cut"` | Only the section; the camera stays. |
| `Places` | `"Places"` | Only the places and looks of the components; the camera stays. |
| `View` | `"View"` | Only the camera. |

#### ViewCut

A cutting plane of a named view: the picture leaves out what lies on the side `normal` points to.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `origin` | `[x, y, z]` | mm | yes | A point of the plane. |
| `normal` | `[x, y, z]` |  | yes | Unit direction square to the plane. |

#### Graphics

The graphic properties of the document (docs/design/graphic-properties.md), kept apart from the features: what a feature builds does not depend on them. An entry whose feature or face no longer exists is kept and ignored when drawing.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `features` | array of [FeatureGraphics](#featuregraphics) |  | no | The graphics of bodies, solid features and sketches, ordered by feature id. Written only when not empty. |
| `faces` | array of [FaceGraphics](#facegraphics) |  | no | The overrides of single faces, ordered by face name. Written only when not empty. |

#### FeatureGraphics

The graphic properties of one body, feature or sketch.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `feature` | integer >= 0 |  | yes | Id of the body, solid feature or sketch. |
| `graphics` | [GraphicValues](#graphicvalues) |  | yes | Its values. |

#### FaceGraphics

The override of the graphic properties of one face.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `face` | [FaceName](#facename) |  | yes | The face, by its stable name. |
| `graphics` | [GraphicValues](#graphicvalues) |  | yes | Its values. |

#### GraphicValues

Graphic values of one owner. Every member is optional; an absent member is inherited: for a face, from its own override, else the feature that made it (for a pattern's copy the pattern), else the body, else the default colour of the program.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `fill` | array of integer >= 0 |  | no | Fill colour: three integers 0-255, red, green, blue. |
| `opacity` | integer >= 0 |  | no | Opacity in percent, 0 to 100; default 100 (opaque). |
| `line_color` | array of integer >= 0 |  | no | Line colour of a sketch: three integers 0-255. Default: the program's sketch colour. |
| `line_width` | [LineWidth](#linewidth) |  | no | Line thickness of a sketch. Default `Medium`. |
| `line_type` | [LineType](#linetype) |  | no | Line type of a sketch. Default `Solid`. |

#### LineWidth

The thickness of a sketch's lines.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Thin` | `"Thin"` | A thin line. |
| `Medium` | `"Medium"` | The default thickness. |
| `Thick` | `"Thick"` | A thick line. |

#### LineType

The type of a sketch's lines.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Solid` | `"Solid"` | A continuous line. |
| `Dashed` | `"Dashed"` | Dashes. |
| `Dotted` | `"Dotted"` | Dots. |

#### Properties

Standard document properties, read by the specification tree and by a data management system alike. Every member is optional.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `part_number` | string |  | no | The part number: what a product's tree shows for the part and what its instances are named after (`BRK-001.1`); unique among the documents of a product. Absent or empty: the document's name, which is the file name. |
| `description` | string |  | no | A description. |
| `material` | string |  | no | The name of the part's material. Apply Material writes it with the part's material (`materials.part`), which is what the modeller reads. |
| `nomenclature` | string |  | no | The nomenclature: the generic name of the part. |
| `revision` | string |  | no | The revision label a title block shows. |
| `definition` | string |  | no | What the document is, in a sentence. |
| `source` | [SourceKind](#sourcekind) |  | no | Where it comes from: `Unknown`, `Made` or `Bought`. Default: `Unknown`. |
| `custom` | object: string to string |  | no | Any other key / value pairs. Default: none. |

#### Materials

The materials of the document (docs/design/materials.md), kept apart from the features: no feature reads them, so applying a material changes no geometry. Each entry holds the whole material, copied from the library when it was applied, so the part keeps it whatever library opens it. A body's material overrides the part's.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `part` | [Material](#material) |  | no | The material of the part: of every body without its own. Absent: none. |
| `bodies` | array of [BodyMaterial](#bodymaterial) |  | no | The materials of single bodies, ordered by body id. An entry whose body no longer exists is kept and ignored. Written only when not empty. |

#### BodyMaterial

The material of one body.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `body` | integer >= 0 |  | yes | Id of the body. |
| `material` | [Material](#material) |  | yes | Its material. |

#### Material

A material: its name, family, the values mass properties and analysis read, and its rendering colour.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The name, as the library lists it (`Steel`, `Aluminium 6061-T6`). |
| `family` | [MaterialFamily](#materialfamily) |  | yes | The family the library lists it under. |
| `density` | number | kg/m³ | yes | The density; a mass is the volume times it. |
| `young_modulus` | number | MPa | yes | Young's modulus. |
| `poisson_ratio` | number |  | yes | Poisson's ratio. |
| `thermal_expansion` | number | 1/K | yes | The coefficient of linear thermal expansion. |
| `yield_strength` | number | MPa | yes | The yield strength. |
| `color` | array of integer >= 0 |  | yes | The rendering colour of Shading with Material: three integers 0-255, red, green, blue. |
| `data` | any JSON value |  | no | Everything known of the material: tables over temperature, curves, values along its axes, where each value comes from (docs/design/material-data.md). The numbers beside it are taken from it at 20 °C. A reader may leave it out. Default: only the numbers are known. |

#### MaterialFamily

The families of the material library.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Metal` | `"Metal"` | Metals. |
| `Plastic` | `"Plastic"` | Plastics. |
| `Wood` | `"Wood"` | Woods. |
| `Other` | `"Other"` | Anything else (glass, concrete, rubber, composites). |
| `Fluid` | `"Fluid"` | Gases and liquids: what a flow is made of. |

#### Feature

One entry of the specification tree.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Permanent id within the document. Features and links refer to a feature by it. |
| `name` | string |  | yes | The name shown in the tree (`Sketch.1`, `PartBody`). |
| `kind` | [FeatureKind](#featurekind) |  | yes | What the feature is and its data. |
| `hidden` | boolean |  | yes | Hidden in the 3D view (Hide / Show). |
| `deactivated` | boolean |  | no | Deactivated (Deactivate): the update skips the feature as if it were absent, and what refers to it reads it as missing. Default `false`; written only when `true`. |

#### FeatureKind

The kinds of feature, externally tagged.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Plane` | `{"Plane": ...}`, value: [Plane](#plane) | A reference plane. A new part has three: xy, yz and zx. |
| `Body` | `"Body"` | A body. The first is the main body; there may be more (`Body.2`, ...). The solid of a body is the result of the features of its section: pads, pockets, shafts, grooves, holes, chamfers, edge fillets, transformations and boolean features. |
| `Sketch` | `{"Sketch": ...}`, value: [Sketch](#sketch) | A 2D sketch on a plane or a planar face. |
| `Pad` | `{"Pad": ...}`, value: [Extrusion](#extrusion) | Adds the extruded profile of a sketch to the body. |
| `Pocket` | `{"Pocket": ...}`, value: [Extrusion](#extrusion) | Removes the extruded profile of a sketch from the body (same data as a pad). |
| `Shaft` | `{"Shaft": ...}`, value: [Revolution](#revolution) | Adds the profile of a sketch revolved about a line of the sketch to the body. |
| `Groove` | `{"Groove": ...}`, value: [Revolution](#revolution) | Removes the revolved profile of a sketch from the body (same data as a shaft). |
| `Chamfer` | `{"Chamfer": ...}`, value: [Chamfer](#chamfer) | Chamfers edges of the body: cuts back convex edges, fills concave ones. |
| `Hole` | `{"Hole": ...}`, value: [Hole](#hole) | Removes a hole from the body, placed by its own positioning sketch. |
| `Translation` | `{"Translation": ...}`, value: [Translation](#translation) | Moves the whole solid of the body along a vector. |
| `Rotation` | `{"Rotation": ...}`, value: [Rotation](#rotation) | Turns the whole solid of the body about an axis. |
| `Symmetry` | `{"Symmetry": ...}`, value: [Symmetry](#symmetry) | Replaces the solid of the body by its image in a plane, a point or a line. |
| `EdgeFillet` | `{"EdgeFillet": ...}`, value: [EdgeFillet](#edgefillet) | Rounds edges of the body with a constant radius: cuts back convex edges, fills concave ones. |
| `Add` | `{"Add": ...}`, value: [BodyOperation](#bodyoperation) | Unites the operated body with the body this feature is in. |
| `Remove` | `{"Remove": ...}`, value: [BodyOperation](#bodyoperation) | Removes the operated body from the body this feature is in. |
| `Intersect` | `{"Intersect": ...}`, value: [BodyOperation](#bodyoperation) | Keeps what the operated body and the body this feature is in have in common. |
| `Assemble` | `{"Assemble": ...}`, value: [BodyOperation](#bodyoperation) | Assembles the operated body into the body this feature is in; for now the same as Add (bodies hold positive material only). |
| `RectPattern` | `{"RectPattern": ...}`, value: [RectPattern](#rectpattern) | Copies the current solid of the body, or features of it, along one or two directions. |
| `CircPattern` | `{"CircPattern": ...}`, value: [CircPattern](#circpattern) | Copies the current solid of the body, or features of it, about an axis. |
| `Mirror` | `{"Mirror": ...}`, value: [Mirror](#mirror) | Adds the image of the current solid of the body, or of features of it, in a plane; the original stays. |
| `GeometricalSet` | `{"GeometricalSet": ...}`, value: [GeometricalSet](#geometricalset) | A geometrical set: a container beside the bodies whose section holds sketches and reference elements, never solid features. It makes no solid and is not ordered by history: its members follow only what they depend on. |
| `AxisSystems` | `"AxisSystems"` | The part's Axis Systems node: the axis systems after it, up to the first container, are shown under it, whatever is in work. At most one; it stands before the first container. |
| `RefPoint` | `{"RefPoint": ...}`, value: [PointDef](#pointdef) | A reference point, by its definition; its position is resolved at every update. |
| `RefLine` | `{"RefLine": ...}`, value: [LineDef](#linedef) | A finite reference line, by its definition; its two ends are resolved at every update. |
| `RefPlane` | `{"RefPlane": ...}`, value: [PlaneDef](#planedef) | A reference plane, by its definition; its origin and axes are resolved at every update. Usable wherever a plane feature is: a sketch support, an up-to limit, a mirroring element. |
| `AxisSystem` | `{"AxisSystem": ...}`, value: [AxisSystemDef](#axissystemdef) | An axis system, by its definition; its origin and axes are resolved at every update. Its origin, axes and planes are referred to as `Reference::Frame` and `Support::Frame`. |
| `Scaling` | `{"Scaling": ...}`, value: [Scaling](#scaling) | Scales the whole solid of the body about a point (uniformly) or a plane (along its normal). |
| `UserPattern` | `{"UserPattern": ...}`, value: [UserPattern](#userpattern) | Copies the current solid of the body, or features of it, at the points of a sketch. |
| `Measure` | `{"Measure": ...}`, value: [MeasureDef](#measuredef) | A kept measure: what it measures; its values are computed again at every update, from the final model, or where it stands while a formula reads it. It makes no geometry; it fails when a measured element is lost. |
| `Shell` | `{"Shell": ...}`, value: [Shell](#shell) | Hollows the solid of the body into walls; the removed faces are left open. |
| `Thickness` | `{"Thickness": ...}`, value: [Thickness](#thickness) | Moves chosen faces of the solid of the body along their normal, adding material (positive thickness) or removing it (negative). |
| `DraftAngle` | `{"DraftAngle": ...}`, value: [DraftAngle](#draftangle) | Draft Angle: faces of the body turned about their curve on the neutral element so that they make the draft angle with the pulling direction. |
| `Stiffener` | `{"Stiffener": ...}`, value: [Stiffener](#stiffener) | Adds a rib made from the profile of a sketch, thickened and extruded until it meets the material of the body. |
| `ThreadTap` | `{"ThreadTap": ...}`, value: [ThreadTap](#threadtap) | Thread/Tap: a thread or tap specified on a cylindrical face of the body; the solid does not change. |
| `Rib` | `{"Rib": ...}`, value: [Rib](#rib) | Adds the profile of a sketch swept along a center curve. |
| `Slot` | `{"Slot": ...}`, value: [Rib](#rib) | Removes the profile of a sketch swept along a center curve; the same fields as a rib. |
| `MultiSections` | `{"MultiSections": ...}`, value: [MultiSections](#multisections) | Multi-sections Solid: a solid through two or more closed planar sections, added to the body. |
| `RemovedMultiSections` | `{"RemovedMultiSections": ...}`, value: [MultiSections](#multisections) | Removed Multi-sections Solid: the same definition as `MultiSections`, the solid removed from the body. |
| `Extract` | `{"Extract": ...}`, value: [Extract](#extract) | Extract: faces, edges or vertices of a result copied into a sheet, a wire or a point body of its own. It lies in a geometrical set, never in a body. |
| `SurfaceExtrude` | `{"SurfaceExtrude": ...}`, value: [SurfaceExtrude](#surfaceextrude) | Surface Extrude: a sketch's open or closed profile swept along a direction into a sheet. It lies in a geometrical set, never in a body. |
| `SurfaceRevolve` | `{"SurfaceRevolve": ...}`, value: [SurfaceRevolve](#surfacerevolve) | Surface Revolve: a sketch's open or closed profile, or any curves, turned about an axis into a sheet. It lies in a geometrical set, never in a body. |
| `Circle` | `{"Circle": ...}`, value: [WireCircle](#wirecircle) | Circle: a circle or arc in space, a wire. It lies in a geometrical set. |
| `Polyline` | `{"Polyline": ...}`, value: [Polyline](#polyline) | Polyline: a wire through points with corner radii. It lies in a geometrical set. |
| `Intersection` | `{"Intersection": ...}`, value: [Intersection](#intersection) | Intersection: the curves or points where two elements meet. It lies in a geometrical set. |
| `Projection` | `{"Projection": ...}`, value: [Projection](#projection) | Projection: points or curves projected onto a support. It lies in a geometrical set. |
| `Boundary` | `{"Boundary": ...}`, value: [Boundary](#boundary) | Boundary: free edges of a sheet as a wire. It lies in a geometrical set. |
| `Join` | `{"Join": ...}`, value: [Join](#join) | Join: surfaces sewn along shared edges, or curves end to end, into one sheet or wire. It lies in a geometrical set. |
| `Healing` | `{"Healing": ...}`, value: [Healing](#healing) | Healing: surfaces moved onto each other across gaps up to the merging distance and sewn into one sheet. It lies in a geometrical set. |
| `Invert` | `{"Invert": ...}`, value: [Invert](#invert) | Invert Orientation: a sheet turned over. It lies in a geometrical set. |
| `Disassemble` | `{"Disassemble": ...}`, value: [Disassemble](#disassemble) | Disassemble: one domain or cell of a sheet or wire. It lies in a geometrical set. |
| `Moved` | `{"Moved": ...}`, value: [Moved](#moved) | Translate, Rotate, Symmetry or Scaling of a sheet or wire into a result of its own. It lies in a geometrical set. |
| `Split` | `{"Split": ...}`, value: [Split](#split) | Split of Part Design: the solid of the body cut by planes, planar faces or surfaces, one side kept, or every piece in a body of its own. |
| `ThickSurface` | `{"ThickSurface": ...}`, value: [ThickSurface](#thicksurface) | Thick Surface: a surface thickened into a solid added to the body. |
| `Layup` | `{"Layup": ...}`, value: [Layup](#layup) | Layup: plies of composite material laid on a surface, with the solid they make. |
| `CloseSurface` | `{"CloseSurface": ...}`, value: [CloseSurface](#closesurface) | Close Surface: the solid a surface bounds (planar openings capped), added to the body. |
| `SurfaceSplit` | `{"SurfaceSplit": ...}`, value: [SurfaceSplit](#surfacesplit) | Split of Surface Design: a surface or curve cut by a cutting element, one side kept. It lies in a geometrical set. |
| `Trim` | `{"Trim": ...}`, value: [Trim](#trim) | Trim: two surfaces cut by each other, each keeping one side, joined into one surface. It lies in a geometrical set. |
| `DatumSolid` | `{"DatumSolid": ...}`, value: [DatumSolid](#datumsolid) | An imported dead solid (STEP): its B-rep as stored, added to the body. Not parametric; later features model on it. |
| `Piece` | `{"Piece": ...}`, value: [Piece](#piece) | What the body of a piece begins with: one of the results of a feature that makes several bodies. |
| `MouldHalves` | `{"MouldHalves": ...}`, value: [MouldHalves](#mouldhalves) | Mould Halves: a block around a body scaled for the shrinkage, parted; the cavity begins its own body with this, the core is a `Piece` of it. |
| `DatumShape` | `{"DatumShape": ...}`, value: [DatumShape](#datumshape) | An imported surface, curves or points (STEP, IGES) as stored, not parametric. It lies in a geometrical set; later features take it like any surface or curve. |
| `Mesh` | `{"Mesh": ...}`, value: [MeshBody](#meshbody) | An imported triangle mesh (STL), in its own unit. It lies in a geometrical set; nothing is modelled on it. |
| `Sphere` | `{"Sphere": ...}`, value: [GsdSphere](#gsdsphere) | Sphere of Surface Design: a sphere or a patch of one between two parallels and two meridians, a sheet. It lies in a geometrical set. |
| `Cylinder` | `{"Cylinder": ...}`, value: [GsdCylinder](#gsdcylinder) | Cylinder of Surface Design: a tube about an axis through a point, a sheet. It lies in a geometrical set. |
| `Helix` | `{"Helix": ...}`, value: [GsdHelix](#gsdhelix) | Helix of Surface Design: a coil about an axis from a starting point, a wire of one B-spline curve. It lies in a geometrical set. |
| `Spline` | `{"Spline": ...}`, value: [GsdSpline](#gsdspline) | Spline of Surface Design: a 3D curve through points, a wire of one B-spline curve. It lies in a geometrical set. |
| `Parallel` | `{"Parallel": ...}`, value: [GsdParallel](#gsdparallel) | Parallel Curve of Surface Design: a curve offset on its planar support by a constant distance, a wire. It lies in a geometrical set. |
| `Sweep` | `{"Sweep": ...}`, value: [GsdSweep](#gsdsweep) | Sweep of Surface Design: a profile swept along guide curves (explicit, line, circle), a sheet. It lies in a geometrical set. |
| `MultiSectionsSurface` | `{"MultiSectionsSurface": ...}`, value: [GsdMultiSections](#gsdmultisections) | Multi-sections Surface of Surface Design: the skin through two or more section curves, a sheet. It lies in a geometrical set. |
| `Fill` | `{"Fill": ...}`, value: [GsdFill](#gsdfill) | Fill of Surface Design: the surface inside a closed boundary of curves, a sheet of one face. It lies in a geometrical set. |
| `Artisan` | `{"Artisan": ...}`, value: [Artisan](#artisan) | Artisan: a node graph evaluated at each update. Its published numbers are parameters of the feature (`Artisan.1\name`), its published points a point body. It lies in a geometrical set. |
| `SmWallOnEdge` | `{"SmWallOnEdge": ...}`, value: [SmWallOnEdge](#smwallonedge) | Wall On Edge of Sheet Metal: a wall bent up from a straight edge of the body's sheet, with its bend. |
| `SmCutout` | `{"SmCutout": ...}`, value: [SmCutout](#smcutout) | Cutout of Sheet Metal: a sketch's closed areas cut through the wall they face. |
| `SmFlange` | `{"SmFlange": ...}`, value: [SmFlange](#smflange) | Flange, Hem or Tear Drop of Sheet Metal: a bend and a straight part swept along edges of walls. |
| `SmBendFromFlat` | `{"SmBendFromFlat": ...}`, value: [SmBendFromFlat](#smbendfromflat) | Bend From Flat of Sheet Metal: the lines of a sketch on a wall become bends. |
| `SmCorners` | `{"SmCorners": ...}`, value: [SmCorners](#smcorners) | Sheet Corners: free corners of the body's sheet rounded or cut. |
| `SmClose` | `{"SmClose": ...}`, value: [SmClose](#smclose) | Close Corner: walls beside each other drawn on or cut back to their corner. |
| `SmRolled` | `{"SmRolled": ...}`, value: [SmRolled](#smrolled) | Rolled Wall: a tube, a part of one or a cone, the first sheet of its body. |
| `SmTransition` | `{"SmTransition": ...}`, value: [SmTransition](#smtransition) | Transition: the sheet between two closed outlines on parallel planes, the first of its body. |
| `SmFromSolid` | `{"SmFromSolid": ...}`, value: [SmFromSolid](#smfromsolid) | Sheet from Solid: the body before it read as a sheet, its sharp edges bent or cut open. |
| `SmStamp` | `{"SmStamp": ...}`, value: [SmStamp](#smstamp) | Stamp: dimples, beads, louvres and other shapes pressed out of a wall of the body's sheet. |
| `SmMark` | `{"SmMark": ...}`, value: [SmMark](#smmark) | Sheet Mark: lines, areas and letters engraved into a wall of the body's sheet or only drawn on it. |
| `SmOutline` | `{"SmOutline": ...}`, value: [SmOutline](#smoutline) | Wall Outline: a wall of the body's sheet takes the outline of a sketch. |
| `SmWall` | `{"SmWall": ...}`, value: [SmWall](#smwall) | Wall of Sheet Metal: the first wall of a sheet metal body, a plate of the part's thickness from a sketch profile. |
| `SheetMetalParameters` | `{"SheetMetalParameters": ...}`, value: [SheetMetalParameters](#sheetmetalparameters) | Sheet Metal Parameters: the part's thickness, bend radius and K factor. At most one per part, a top-level item before the first body. |
| `Rebuild` | `{"Rebuild": ...}`, value: [Rebuild](#rebuild) | Rebuild of FreeStyle: a curve, surface or face refit to a count and degree of control points per direction. A curve or a one-face surface in a geometrical set. |
| `ControlPoints` | `{"ControlPoints": ...}`, value: [ControlPoints](#controlpoints) | Control Points of FreeStyle: a list of control point edits on a curve or an untrimmed surface, applied again on every update. |
| `MatchCurve` | `{"MatchCurve": ...}`, value: [MatchCurve](#matchcurve) | Match Curve of FreeStyle: a curve whose end is changed to meet another curve in G0 to G3. |
| `MatchSurface` | `{"MatchSurface": ...}`, value: [MatchSurface](#matchsurface) | Match Surface of FreeStyle: a surface whose boundary is changed to meet another surface's boundary in G0 to G2. |
| `Implicit` | `{"Implicit": ...}`, value: [ImplicitBody](#implicitbody) | A Generative Texture implicit body: an implicit expression over part bodies (a TPMS fill, a shell field, a field boolean or any graph), shown by a mesh made on update; it has no B-rep. It lies in a geometrical set. |
| `MeshConversion` | `{"MeshConversion": ...}`, value: [MeshConversion](#meshconversion) | Convert to Mesh of Generative Texture: an implicit body meshed for export to a tolerance (dual contouring or Surface Nets), a mesh body made on update. It lies in a geometrical set. |
| `SolidConversion` | `{"SolidConversion": ...}`, value: [SolidConversion](#solidconversion) | Convert to Solid: a Generative Texture result rebuilt as a B-rep solid and added to the body. |
| `SurfaceOffset` | `{"SurfaceOffset": ...}`, value: [GsdOffset](#gsdoffset) | Offset of Surface Design: a surface moved along its normal, face by face with its topology kept. It lies in a geometrical set. |
| `Extrapolate` | `{"Extrapolate": ...}`, value: [GsdExtrapolate](#gsdextrapolate) | Extrapolate of Surface Design: a surface grown past boundary edges, or a curve past one end, by a length or up to a plane, tangent or curvature continuous. It lies in a geometrical set. |
| `Blend` | `{"Blend": ...}`, value: [GsdBlend](#gsdblend) | Blend of Surface Design: the surface between two curves, each side point, tangent or curvature continuous with a support. It lies in a geometrical set. |
| `SurfaceFillet` | `{"SurfaceFillet": ...}`, value: [GsdFillet](#gsdfillet) | Fillet between two surfaces of Surface Design: the round of a ball rolling between them, alone or as one sheet with what is left of them. It lies in a geometrical set. |
| `SkinFillet` | `{"SkinFillet": ...}`, value: [SkinFillet](#skinfillet) | Edges of a surface of Surface Design rounded by a rolling ball, the surface with its rounds as one sheet. It lies in a geometrical set. |
| `Develop` | `{"Develop": ...}`, value: [GsdDevelop](#gsddevelop) | Develop of Surface Design: flat curves wrapped onto a surface that bends in one direction, or curves of one unrolled into a plane; a wire. It lies in a geometrical set. |
| `CurveSmooth` | `{"CurveSmooth": ...}`, value: [GsdSmooth](#gsdsmooth) | Curve Smooth of Surface Design: a curve without its corners and jumps of curvature, a wire. It lies in a geometrical set. |
| `TableCurve` | `{"TableCurve": ...}`, value: [TableCurve](#tablecurve) | Curve from a Table: a curve through the points of a table kept in the part, a wire. It lies in a geometrical set. |
| `FormFinding` | `{"FormFinding": ...}`, value: [FormFinding](#formfinding) | Form Finding: the surface in balance between curves, a soap film, a membrane, a hanging net or a standing shell. It lies in a geometrical set. |
| `RemoveFace` | `{"RemoveFace": ...}`, value: [RemoveFace](#removeface) | Remove Face: faces of the body taken away and the gap healed by their neighbours. |
| `ReplaceFace` | `{"ReplaceFace": ...}`, value: [ReplaceFace](#replaceface) | Replace Face: faces of the body replaced by a surface. |
| `MoveFace` | `{"MoveFace": ...}`, value: [MoveFace](#moveface) | Move Face: faces of the body moved, turned or given another radius, their neighbours run on or cut back. |
| `RemoveLump` | `{"RemoveLump": ...}`, value: [RemoveLump](#removelump) | Remove Lump: separate pieces of the body taken away. |
| `UnionTrim` | `{"UnionTrim": ...}`, value: [UnionTrim](#uniontrim) | Union Trim: a body united with the body this feature is in, without chosen pieces of either that stand out of the other. |
| `SolidCombine` | `{"SolidCombine": ...}`, value: [SolidCombine](#solidcombine) | Solid Combine: the common part of two profiles' extrusions added to the body. |
| `CurveOffset3D` | `{"CurveOffset3D": ...}`, value: [CurveOffset3D](#curveoffset3d) | 3D Curve Offset of Surface Design: a curve moved square to a pulling direction, a wire. It lies in a geometrical set. |
| `Combine` | `{"Combine": ...}`, value: [Combine](#combine) | Combine of Surface Design: the curve where the extrusions of two curves cross, a wire. |
| `ReflectLine` | `{"ReflectLine": ...}`, value: [ReflectLine](#reflectline) | Reflect Line of Surface Design: the curves of a surface whose normal makes an angle with a direction, a wire. |
| `Spine` | `{"Spine": ...}`, value: [Spine](#spine) | Spine of Surface Design: a curve through planar sections square to them, a wire. |
| `IsoCurve` | `{"IsoCurve": ...}`, value: [IsoCurve](#isocurve) | Isoparametric Curve of Surface Design: a curve of constant surface parameter through a point, a wire. |
| `Spiral` | `{"Spiral": ...}`, value: [Spiral](#spiral) | Spiral of Surface Design: a planar Archimedean spiral, a wire. |
| `Extremum` | `{"Extremum": ...}`, value: [Extremum](#extremum) | Extremum of Surface Design: the point of an element furthest along directions, a point. |
| `SurfaceCheck` | `{"SurfaceCheck": ...}`, value: [SurfaceCheck](#surfacecheck) | A kept check of surfaces and curves. No geometry. |
| `Law` | `{"Law": ...}`, value: [Law](#law) | Knowledge Law: a formula of a parameter t that other features follow. No geometry. |
| `PointRepetition` | `{"PointRepetition": ...}`, value: [PointRepetition](#pointrepetition) | Points Repetition of Surface Design: points along a curve or from formulas of t, one point result. It lies in a geometrical set. |
| `ConnectCurve` | `{"ConnectCurve": ...}`, value: [ConnectCurve](#connectcurve) | Connect Curve of Surface Design: a curve joining two curves with point, tangent or curvature continuity, a wire. |
| `Network` | `{"Network": ...}`, value: [Network](#network) | The surface through two crossing families of curves. It lies in a geometrical set. |
| `Corner` | `{"Corner": ...}`, value: [Corner](#corner) | Corner of Surface Design: an arc that touches two curves of a plane, or one at every sharp corner of a curve, a wire. It lies in a geometrical set. |
| `Deform` | `{"Deform": ...}`, value: [Deform](#deform) | A surface, a curve or a skin bent, twisted, tapered, stretched, sheared or pulled. It lies in a geometrical set. |
| `Near` | `{"Near": ...}`, value: [Near](#near) | Near of Surface Design: the connected piece of a result nearest an element. It lies in a geometrical set. |
| `Untrim` | `{"Untrim": ...}`, value: [Untrim](#untrim) | Untrim of Surface Design: a face without its borders or without its holes. It lies in a geometrical set. |
| `SurfacePattern` | `{"SurfacePattern": ...}`, value: [RepeatedSurface](#repeatedsurface) | A surface or curve repeated in rows or round an axis, one sheet or wire of separate pieces. It lies in a geometrical set. |
| `ExtremumPolar` | `{"ExtremumPolar": ...}`, value: [ExtremumPolar](#extremumpolar) | Extremum Polar of Surface Design: the point of a planar contour with an extreme radius or angle, a point. |
| `SewSurface` | `{"SewSurface": ...}`, value: [SewSurface](#sewsurface) | Sew Surface of Part Design: a surface made part of the body's boundary, the material between them added or removed. |
| `TritangentFillet` | `{"TritangentFillet": ...}`, value: [TritangentFillet](#tritangentfillet) | Tritangent Fillet of Part Design: a face removed and replaced by a round tangent to it and to two faces to fillet. |
| `AxisToAxis` | `{"AxisToAxis": ...}`, value: [AxisToAxis](#axistoaxis) | Axis To Axis of Part Design: moves the whole solid of the body by the rigid motion that takes one axis system onto another. |
| `Affinity` | `{"Affinity": ...}`, value: [Affinity](#affinity) | Affinity of Part Design: stretches the whole solid of the body by a ratio along each axis of an axis system. |
| `FaceFillet` | `{"FaceFillet": ...}`, value: [FaceFillet](#facefillet) | Face-Face Fillet of Part Design: a round of a given radius between two faces that need not touch. |
| `BladedWheel` | `{"BladedWheel": ...}`, value: [BladedWheel](#bladedwheel) | Bladed Wheel of Part Design: a turned hub with a crown of blades and their root fillets, for compressors, turbines, fans and pumps, added to the body. |
| `Volute` | `{"Volute": ...}`, value: [Volute](#volute) | Volute of Part Design: the spiral room that collects the flow around a radial wheel, or the housing around it, added to the body. |
| `MouldHoles` | `{"MouldHoles": ...}`, value: [MouldHoles](#mouldholes) | Mould Holes: drilled lines a mould is cooled through or holes for its ejector pins, taken out of the body, or those pins, added to it. |
| `StandardPart` | `{"StandardPart": ...}`, value: [StandardPart](#standardpart) | Standard Part: a screw, nut, washer, pin, ring, key, bearing, seal, profile or spring of the standard library, made from its size and added to the body. |
| `CageSkin` | `{"CageSkin": ...}`, value: [CageSkin](#cageskin) | Cage Skin: a smooth surface shaped by pulling the faces, edges and points of a coarse cage, a sheet that is closed where the cage is. It lies in a geometrical set. |
| `Frame` | `{"Frame": ...}`, value: [BarFrame](#barframe) | Frame: bars of one profile along lines, cut where they meet, and its plates. The body of the feature keeps one bar, every other one and every plate has a body that begins with a `Piece`. |
| `Lens` | `{"Lens": ...}`, value: [Lens](#lens) | Lens Row: one piece of glass of a row of lenses, added to its body. |
| `CableBundle` | `{"CableBundle": ...}`, value: [CableBundle](#cablebundle) | Cable Bundle: runs of wires between points as round bars, added to its body. |
| `PipeRun` | `{"PipeRun": ...}`, value: [PipeRun](#piperun) | Pipe Run: pipes, elbows and flanges of one class through corner points, added to its body. |
| `Hose` | `{"Hose": ...}`, value: [Hose](#hose) | Hose: a tube of a fixed length between two couplings, added to its body. |

#### Organisation

How the user has put the document in order. Nothing in it changes the geometry.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sets` | array of [SelectionSet](#selectionset) |  | no | The selection sets, in the order they were made. Written only when not empty. |
| `groups` | array of [Group](#group) |  | no | The groups of the tree. Written only when not empty. |
| `last_group` | integer >= 0 |  | no | The id of the last group made; ids are never reused. Absent when no group was ever made. |
| `searches` | array of [SavedSearch](#savedsearch) |  | no | The saved searches. Written only when not empty. |
| `templates` | array of [Template](#template) |  | no | The templates. Written only when not empty. |

#### Template

Features kept to be made again elsewhere (docs/design/feature-templates.md). It changes no geometry.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The name, unique among the templates without regard to case. |
| `comment` | string |  | no | What it is for. Written only when not empty. |
| `id` | string |  | no | A UUID made at the first saving, the same for every later version. Absent in a template saved before there were ids. |
| `words` | string |  | no | Words it is found by. Written only when not empty. |
| `version` | integer >= 0 |  | no | Counted up at every saving with another mark; 1 the first time. |
| `mark` | string |  | no | The mark at the last saving: the hex SHA-256 of its features, inputs and values with the places of the features in place of their ids. |
| `features` | array of integer >= 0 |  | yes | The ids of the features, in the order of the update. |
| `inputs` | array of [TemplateInput](#templateinput) |  | no | The names of the elements the features refer to outside themselves. What they refer to is read from the features; an element without an entry gets a name of its own. Written only when not empty. |
| `values` | array of [TemplateValue](#templatevalue) |  | no | The values asked for while inserting. Written only when not empty. |

#### TemplateInput

The name of an element a template stands on. Elements of one name are picked once.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The name shown. |
| `element` | [Reference](#reference) |  | yes | The element. |

#### TemplateValue

A number of a template that may be changed while inserting.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The name shown. |
| `param` | [ParamRef](#paramref) |  | yes | The number of one of its features. |

#### SelectionSet

A selection kept by name. It may be empty: the objects it held were deleted.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The name, unique among the sets without regard to case. |
| `items` | array of [SetItem](#setitem) |  | yes | The objects, in the order they were selected. |

#### SetItem

One object of a selection set. An object the document no longer has is ignored.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `feature` | integer >= 0 |  | yes | The feature, or the one the face, edge or vertex belongs to. |
| `sub` | [SubName](#subname) |  | no | The face, edge or vertex, by topological name. Absent for the whole feature. |

#### Group

Features of one body or geometrical set shown under one row of the tree. A feature is in one group at most; the order of the update is not changed.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | The group's id, unique among the groups. |
| `name` | string |  | yes | The name shown in the tree. |
| `members` | array of integer >= 0 |  | yes | The ids of the features. An id no feature has is ignored. |
| `closed` | boolean |  | no | The tree shows one row for it, a block. Written only when true. |
| `origins` | array of [Origin](#origin) |  | no | The places a template was inserted at, when one made the group. Written only when not empty. |

#### Origin

What an inserted template remembers of the template, to tell a newer one and take it over. The features are ordinary ones and follow nothing by themselves.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `template` | string |  | yes | The id of the template; empty when it had none. |
| `name` | string |  | yes | Its name then. |
| `version` | integer >= 0 |  | yes | Its version then. |
| `mark` | string |  | yes | Its mark then. |
| `frame` | string |  | yes | Its mark with the usual values left out. |
| `inputs` | array of [OriginInput](#origininput) |  | no | What was picked for each input. Written only when not empty. |
| `values` | array of [OriginValue](#originvalue) |  | no | The numbers its values drive. Written only when not empty. |
| `features` | array of [OriginFeature](#originfeature) |  | yes | The features made, in the order of the template. |

#### OriginInput

What was picked for an input.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The name of the input. |
| `element` | [Reference](#reference) |  | yes | The element picked. |

#### OriginValue

A value of an inserted template.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name in the template. |
| `param` | [ParamRef](#paramref) |  | yes | The number here. |

#### OriginFeature

A feature made from one of a template.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id here. |
| `was` | integer >= 0 |  | yes | The id in the document of the template. |
| `as_inserted` | [FeatureKind](#featurekind) |  | yes | Its settings when it was made. |

#### SavedSearch

A search kept by name.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The name, unique among the searches without regard to case. |
| `text` | string |  | yes | The condition as written in the Search box (docs/design/selection.md). |

#### Artisan

A node graph (docs/design/artisan-core.md): the semantic layer `graph`, all that evaluation needs, and the layout layer `layout`, where nodes are drawn. What it evaluates to is not stored.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `graph` | [ArtisanGraph](#artisangraph) |  | yes | The nodes, wires and published outputs. |
| `layout` | [ArtisanLayout](#artisanlayout) |  | no | Where the nodes are drawn, their groups and colours. Absent: nothing placed (a reader lays the nodes out). |

#### ArtisanGraph

The semantic layer of an Artisan graph. Wires go from an output port to an input port and make no cycle; an input takes at most one wire.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `nodes` | array of [ArtisanNode](#artisannode) |  | yes | The nodes, in the order they were added. |
| `wires` | array of [ArtisanWire](#artisanwire) |  | yes | The wires. |
| `outputs` | array of [ArtisanOutput](#artisanoutput) |  | yes | The published outputs. |
| `next_id` | integer >= 0 |  | yes | The id the next node or output gets; ids are never reused. |

#### ArtisanNode

A node: an instance of a node type. A type this program does not know is kept as it is, with its data, and reported as missing; only what depends on it fails.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id in the graph. |
| `type` | string |  | yes | The node type and its version, `namespace.name@version` (`math.add@1`). |
| `constants` | object: string to array of any JSON value |  | no | Values typed into inputs, by input name: a list of values such as `{"Number": 2.0}`, `{"Integer": 6}`, `{"Bool": true}`, `{"Text": "a"}`, `{"Point": [x, y, z]}`. A wired input does not use its constant. Default: none. |
| `options` | object: string to any JSON value |  | no | The node's settings, by name, each one value as in `constants`. A part parameter node's `parameter` is the stored reference of the parameter it reads (`{u:1}`, `{f:5:FirstLimit\Length}`). Default: none. |
| `flags` | object: string to [ArtisanFlags](#artisanflags) |  | no | The data modifiers of inputs, by input name. Default: none. |
| `matching` | string |  | no | How the items of paired lists pair up: `longest` (the default; shorter lists repeat their last item), `shortest` or `cross` (every combination). |
| `by_order` | boolean |  | no | Branches pair up by their order rather than by their path. Default false. |

#### ArtisanFlags

What an input does to its data before the node runs, in this order: simplify, flatten, graft, reverse. Each is written only when true.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `graft` | boolean |  | no | Every item into a branch of its own. |
| `flatten` | boolean |  | no | All branches into one. |
| `simplify` | boolean |  | no | The path indices every branch shares removed. |
| `reverse` | boolean |  | no | Every branch reversed. |

#### ArtisanPort

A port of a node: the node's id and the port's name.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `node` | integer >= 0 |  | yes | The node's id. |
| `port` | string |  | yes | The input or output name. |

#### ArtisanWire

A wire: data from an output to an input.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `from` | [ArtisanPort](#artisanport) |  | yes | The output. |
| `to` | [ArtisanPort](#artisanport) |  | yes | The input. |

#### ArtisanOutput

A published output: values that leave the graph.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id, never reused: the names of the points it gives are made from it, so renaming it keeps their references. |
| `name` | string |  | yes | Its name: a number output is the parameter `Artisan.N\name` (`name.1`, `name.2`, ... for several values). |
| `kind` | string |  | yes | `number` or `point`. |
| `from` | [ArtisanPort](#artisanport) |  | yes | The output port whose values it publishes. |

#### ArtisanLayout

The layout layer of an Artisan graph: nothing in it changes what the graph gives. Each member is written only when not empty.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `positions` | object: string to `[x, y]` |  | no | Where each node is drawn, by node id. |
| `groups` | array of [ArtisanGroup](#artisangroup) |  | no | Groups of nodes. |
| `colours` | object: string to array of integer >= 0 |  | no | A node's colour, `[r, g, b]`, by node id. |
| `names` | object: string to string |  | no | The names given to nodes, by node id, shown instead of their types' titles. |
| `notes` | array of [ArtisanNote](#artisannote) |  | no | Texts on the canvas. |
| `hidden` | array of integer >= 0 |  | no | The ids of the nodes whose geometry is not shown in the 3D view. |

#### ArtisanNote

A text on the canvas of an Artisan graph.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `text` | string |  | yes | The text. |
| `at` | `[x, y]` |  | yes | Where it is, in the units of `positions`. |

#### ArtisanGroup

A group of nodes on the canvas.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its title. |
| `nodes` | array of integer >= 0 |  | yes | The ids of its nodes. |
| `colour` | array of integer >= 0 |  | no | Its colour, `[r, g, b]`. Absent: the default. |

#### MeasureDef

A kept measure.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `mode` | [MeasureMode](#measuremode) |  | yes | Which measure. |
| `references` | array of [Reference](#reference) |  | yes | What is measured: one reference for `Item`, two for `Between`. A `Plane` reference names any feature: an origin plane, a reference element, or a body (its whole solid). Faces, edges and vertices are read on the final solid that shows them. |
| `selection` | array of [MeasureSelection](#measureselection) |  | no | `Between`: how each of the two elements is taken. Written only when one is not `Any`. |
| `reach` | [MeasureReach](#measurereach) |  | no | `Between`: which distance is given. Default `Least`, then not written. |
| `axes` | [Reference](#reference) |  | no | The axis system the coordinates, directions and components are given in: a `Plane` reference naming its feature, or a `Frame` reference to a part of it. Absent: the part's axes. |
| `after` | integer >= 0 |  | no | The last feature above it, by id: a formula, a rule or a check reads the measure as the bodies are just after this feature. Absent: the last shape feature with a smaller id than its own. |
| `values` | object: string to number |  | no | What it read at the last update, by path (`Distance`, `Volume`, `Mass`, ...): mm, radians, mm², mm³, kg. Written only while a formula, a rule or a check reads it. |

#### MeasureSelection

How Measure Between takes an element.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Any` | `"Any"` | As it is bounded. |
| `Infinite` | `"Infinite"` | The unbounded geometry it lies on: an axis, a plane, a line; the centre of a circle or sphere. |
| `Center` | `"Center"` | Its centre: of a circle, ellipse, sphere or torus, on the axis of a cylinder or cone, the middle of another curve, else of area or gravity. |
| `Middle` | `"Middle"` | The middle of an edge or curve along its length; other elements as they are bounded. |

#### MeasureReach

Which distance Measure Between gives.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Least` | `"Least"` | Between the closest points. |
| `Greatest` | `"Greatest"` | Between the points farthest from each other. |

#### MeasureMode

The mode of a kept measure.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Item` | `"Item"` | Measure Item: the readings of one element (length, radius, area, volume, ...). |
| `Between` | `"Between"` | Measure Between: the minimum distance, its components, the closest points and the angle where defined. |

#### Parameters

The parameter table (docs/design/parameters.md): user parameters and relations (formulas). A feature keeps its own numbers where they always were; a relation drives one parameter, a user parameter or a feature's number by path, and the stored value of a driven parameter is the formula's value at the last update.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `user` | array of [UserParam](#userparam) |  | no | The user parameters, in the order they were made. Written only when not empty. |
| `relations` | array of [Relation](#relation) |  | no | The relations. At most one drives a parameter. They are evaluated in the order of what they read, not in list order. Written only when not empty. |
| `tables` | array of [DesignTable](#designtable) |  | no | The design tables (docs/design/design-table.md). Written only when not empty. |
| `rules` | array of [Rule](#rule) |  | no | The rules. Written only when not empty. |
| `checks` | array of [Check](#check) |  | no | The checks. Written only when not empty. |
| `costs` | array of [Costing](#costing) |  | no | What bodies of the part cost (docs/design/cost.md). Written only when not empty. |
| `next_id` | integer >= 0 |  | no | The id the next user parameter, relation, table, rule, check or costing gets; greater than every id in the table; ids are never reused. Default 1. |
| `counters` | object: string to integer >= 0 |  | no | Per base name (`Length`, `Angle`, `Real`, `Integer`, `Formula`, `DesignTable`, `Rule`, `Check`, `Costing`, `Cost`), how many were made; the next default name is `Base.N+1`. Written only when not empty. |

#### UserParam

A user parameter: a named value of the document.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id in the table (the id space of user parameters and relations). |
| `name` | string |  | yes | Its name: unique among the parameters and relations, not empty, without `\`, backquote or braces, not a function name or `pi`. |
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

#### Costing

How a body is made, the prices that rests on, and what it comes to for one piece: a rough estimate, worked out by the writer and kept in user parameters.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id in the table. |
| `name` | string |  | yes | Its name (`Costing.1`, ...), unique as a parameter's. |
| `body` | integer >= 0 |  | yes | The body, by feature id. |
| `way` | string |  | yes | The way of making it: `mill`, `tilt`, `lathe`, `filament`, `resin`, `powder`, `sheet`, `plastic`, `casting`, or `bought` for a part that is not made here. A reader keeps one it does not know, and its results as they are. |
| `coated` | boolean |  | no | All of its skin gets a coat. Written only when set. |
| `alternative` | boolean |  | no | Another costing is the one a part list counts for this body. Written only when set. |
| `shop` | any JSON value |  | yes | The values and prices it rests on: the object of a file `.kshop` (docs/design/manufacturability.md, "The values of a shop"). |
| `links` | object: string to [ParamRef](#paramref) |  | no | Values of the shop a parameter gives, by the key they have there. Written only when not empty. |
| `results` | object: string to integer >= 0 |  | yes | The user parameters (kind `Real`) the results are kept in: `total`, and of its parts `material`, `work`, `setup`, `tool` and `finishing` those asked for. No relation, table or rule drives them, and nothing the shape of the part follows from reads them. |
| `currency` | string |  | no | The money of the results. Written only when not empty. |
| `unknown` | array of string |  | no | The results that are not known; their parameters hold what is known of them, which is no cost. Written only when not empty. |
| `missing` | array of string |  | no | What is missing for these, as text keys of the program. Written only when not empty. |
| `stamp` | string |  | no | What the results were worked out from; absent: not worked out yet. |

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
| `name` | string |  | yes | Its name (`Formula.1`, ...), unique as a parameter's. |
| `target` | [ParamRef](#paramref) |  | yes | The parameter it drives. |
| `formula` | string |  | yes | The formula in its stored form (docs/design/parameters.md §3): numbers with optional units (`mm`, `cm`, `m`, `in`, `deg`, `rad`), `+ - * / ^`, parentheses, the functions `sin cos tan asin acos atan sqrt abs min max round floor ceil`, `pi`, and references by id: `{u:3}` for user parameter 3, `{f:12:FirstLimit\Length}` for the number of feature 12 at a path. A number without unit is mm in a length and degrees in an angle. A reader that cannot evaluate formulas uses the stored values. |
| `deactivated` | boolean |  | no | A deactivated relation does not drive its target. Written only when set. |

#### ParamRef

A parameter: a user parameter or a number of a feature.

| Alternative | JSON form | Meaning |
|---|---|---|
| `User` | `{"User": ...}`, value: integer >= 0 | A user parameter, by id. |
| `Feature` | `{"Feature": {...}}`, members below | A number of a feature, by path. |

Members of `Feature`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `feature` | integer >= 0 |  | yes | The feature (a deleted one, below `next_id`, is a broken reference the evaluation reports). |
| `path` | string |  | yes | The number's path in the feature (docs/design/parameters.md §2): `FirstLimit\Length` of a pad, `Radius` of an edge fillet, `Dimension.N` for the dimension constraint `N` of a sketch. |

#### DesignTable

A design table: configurations as rows, columns of them driving parameters. The active row is the value of the Integer user parameter `row` (1 is the first).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id in the table. |
| `name` | string |  | yes | Its name (`DesignTable.1`, ...). |
| `comment` | string |  | no | Free text. Written only when not empty. |
| `columns` | array of string |  | yes | The column headers as written, a unit in parentheses included (`Bore (mm)`). |
| `rows` | array of array of string |  | yes | The cells as written, one array per configuration, each as long as `columns`. A number without unit is in the header's unit, else mm or degrees. |
| `links` | array of [TableLink](#tablelink) |  | no | Which column drives which parameter. Written only when not empty. |
| `row` | integer >= 0 |  | yes | The user parameter holding the active configuration. |
| `row_ids` | array of integer >= 0 |  | no | The lasting number of each row, as many as `rows`, each once: what points to a row from outside points to this. Absent: the rows are 1, 2, 3, ... in order. |
| `rows_made` | integer >= 0 |  | no | The highest number a row of the table ever had; the next new row gets one more. Written with `row_ids`. |
| `file` | string |  | no | The file the table was read from, to read it again and write it back. The cells here are what the part uses. |

#### TableLink

One column driving one parameter.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `column` | integer >= 0 |  | yes | Index of the column, from 0. |
| `target` | [ParamRef](#paramref) |  | yes | The parameter it drives. No relation or rule drives it too. |

#### Rule

A rule: statements `name = formula` and `if condition { } else if condition { } else { }` blocks, with references by id as in a relation.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id in the table. |
| `name` | string |  | yes | Its name (`Rule.1`, ...). |
| `body` | string |  | yes | The statements in their stored form. Conditions compare two formulas with `< <= > >= == <>` and join with `and`, `or`, `not`. |
| `deactivated` | boolean |  | no | A deactivated rule sets nothing. Written only when set. |

#### Check

A check: a condition that should hold. It changes nothing.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id in the table. |
| `name` | string |  | yes | Its name (`Check.1`, ...). |
| `kind` | [CheckKind](#checkkind) |  | no | How a violation is said. Default `Warning`. |
| `condition` | string |  | yes | The condition in its stored form. |
| `message` | string |  | no | What is said when it is violated. |
| `deactivated` | boolean |  | no | A deactivated check is not evaluated. Written only when set. |

#### CheckKind

How a violated check speaks up.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Silent` | `"Silent"` | Only the tree shows it. |
| `Information` | `"Information"` | A note. |
| `Warning` | `"Warning"` | A warning. |

#### AxisSystemDef

How an axis system is defined.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Standard` | `{"Standard": {...}}`, members below | An origin and up to three axis directions; without any, the part's origin and axes. |
| `Euler` | `{"Euler": {...}}`, members below | An origin and axes by numbers. |

Members of `Standard`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `origin` | [Reference](#reference) |  | no | The origin: a point, a vertex, a sketch point. Absent: the part origin. |
| `x` | [Reference](#reference) |  | no | The X direction: a line, a straight edge, a sketch line, a plane or planar face (its normal), a face's axis, a `Frame` axis. Absent: completed from the others. |
| `y` | [Reference](#reference) |  | no | The Y direction, as `x`. |
| `z` | [Reference](#reference) |  | no | The Z direction, as `x`. |
| `reversed` | array of boolean |  | no | Reverse of X, Y and Z: three booleans. Default all `false`. The first given axis (X, Y, Z order) is kept, the next given one (else the part axis least parallel to it) is made perpendicular to it in their common plane, the third follows right-handed; a given third axis must agree. A left-handed result is refused. |

Members of `Euler`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `origin` | [Reference](#reference) |  | no | The point `at` is measured from. Absent: the part origin. |
| `at` | array of number |  | yes | The origin from that point along the part's X, Y and Z axes (mm). |
| `angles` | array of number |  | yes | The turns of the part's axes (radians): about Z, then about the X so made, then about the Z so made. |

#### FrameRef

A part of an axis system, or of the part origin.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `system` | integer >= 0 |  | no | Id of an `AxisSystem` feature. Absent: the part origin (its point and its X, Y, Z axes; its planes are the origin plane features). |
| `part` | [FramePart](#framepart) |  | yes | Which part. |

#### FramePart

A part of an axis system.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Origin` | `"Origin"` | The origin point. |
| `X` | `"X"` | The X axis: a line through the origin along X (unbounded). |
| `Y` | `"Y"` | The Y axis. |
| `Z` | `"Z"` | The Z axis. |
| `Xy` | `"Xy"` | The plane of X and Y: origin, `x` = X, `y` = Y (normal Z). |
| `Yz` | `"Yz"` | The plane of Y and Z: `x` = Y, `y` = Z (normal X). |
| `Zx` | `"Zx"` | The plane of Z and X: `x` = Z, `y` = X (normal Y). |

#### Scaling

A scaling of the body's solid. Every face keeps its topological name.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `reference` | [Reference](#reference) |  | yes | A point, vertex, sketch point or `Frame` origin (uniform scaling about it), or a plane, planar face or `Frame` plane (scaling along its normal, the plane fixed). Along a normal, a body with a cylinder or cone whose axis is not along the normal, or with a sphere or torus, fails (the result would not be an analytic surface). |
| `ratio` | number |  | yes | The factor, greater than 0. |

#### UserPattern

A user pattern: copy `1 + k` is the object moved from the anchor to the `k`-th point element of the positions' sketch (in element order, construction points too); no turn. A copy that lands on the original or an earlier copy is not made.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `positions` | integer >= 0 or `null` |  | no | Id of the sketch of points. `null`: none yet (the pattern then fails). |
| `anchor` | [Reference](#reference) |  | no | The point of the object put on each position: a point, a vertex, a sketch point. Absent: the object's centre of gravity (the volume of its solid, or of the tools of the features it lists), projected onto the positions' sketch plane. |
| `objects` | array of integer >= 0 |  | yes | As for a rectangular pattern. |
| `skipped` | array of integer >= 0 |  | yes | As for a rectangular pattern (instance numbers 2 or more). |
| `keep_specs` | boolean |  | no | As for a rectangular pattern. Default `false`. |
| `places` | [Places](#places) |  | no | A filled face or a table instead of `positions`. Absent: `positions`. |
| `rules` | [CopyRules](#copyrules) |  | no | Sizes that change from copy to copy, and what a copy that misses the part does. Default: all copies equal, misses counted. |

#### Crown

The crown definition of a circular pattern: the angular instances repeated on further circles, outward along the direction from the axis to the centre of the object's box. The cell `k + c n` is angular instance `k` on circle `c` (`n` angular instances, both 0-based); the original's cell is instance 1, the others are numbered 2, 3, .. in cell order (with both rows 1: instance `1 + k + c n`).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `circles` | integer >= 0 |  | yes | The number of circles, the original's included, 1 or more (1: no crowns). At most 1000 instances in all. |
| `mode` | [CrownMode](#crownmode) |  | yes | Which value gives the radial step. |
| `spacing` | number | mm | yes | Between two circles (`CircleSpacing`, `SpacingThickness`); not 0, negative goes inward. |
| `thickness` | number | mm | yes | From the first circle to the last (`CrownThickness`: the step is `thickness / (circles - 1)`; `SpacingThickness`: as many circles as fit, `floor(thickness / spacing) + 1`, the same sign as `spacing`). |
| `radial_alignment` | boolean |  | yes | Each instance turns with its place; `false`: every instance keeps the original's orientation and is only moved. |
| `row` | integer >= 0 |  | no | Position of Object in Pattern, Row in radial direction: the circle the original lies on, 1 to `circles`; circle `c` is `c - (row - 1)` radial steps from it. Default 1; written only when not 1. |

#### CrownMode

How the crown definition gives its radial step.

| Alternative | JSON form | Meaning |
|---|---|---|
| `CircleSpacing` | `"CircleSpacing"` | `circles` and `spacing`. |
| `CrownThickness` | `"CrownThickness"` | `circles` and `thickness`. |
| `SpacingThickness` | `"SpacingThickness"` | `spacing` and `thickness`; `circles` is not used. |

#### GeometricalSet

A geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `father` | integer >= 0 |  | no | Id of the geometrical set this one is nested in; shown under it in the tree, hidden with it and deleted with it. It must be a set, not this one, and the fathers must not make a loop. Absent: the set is directly under the part. |

#### PointDef

How a reference point is defined.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Coordinates` | `{"Coordinates": {...}}`, members below | X, Y, Z from the origin or from a reference point. |
| `OnCurve` | `{"OnCurve": {...}}`, members below | On a curve. |
| `OnPlane` | `{"OnPlane": {...}}`, members below | On a plane. |
| `Center` | `{"Center": {...}}`, members below | The centre of a circle or a sphere. |
| `Middle` | `{"Middle": {...}}`, members below | The middle of a face or of its body. |
| `Nearest` | `{"Nearest": {...}}`, members below | The point of one element nearest to another; two parallel lines give the middle of what they lie side by side on. |
| `Between` | `{"Between": {...}}`, members below | Between two points. |
| `TangentOnCurve` | `{"TangentOnCurve": {...}}`, members below | Where the curve's tangent is parallel to a direction. |
| `OnSurface` | `{"OnSurface": {...}}`, members below | On a surface, at a distance from a point along a direction. |
| `Explicit` | `{"Explicit": {...}}`, members below | An external reference (design in context): a vertex or the centre of a sphere of another component of a product, copied in the part's frame and kept where its source is. |

Members of `Coordinates`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `x` | number | mm | yes | Along the model's x axis. |
| `y` | number | mm | yes | Along the model's y axis. |
| `z` | number | mm | yes | Along the model's z axis. |
| `reference` | [Reference](#reference) or `null` |  | yes | The point the coordinates start from: a reference point, a vertex or a sketch point; `null`: the origin. |

Members of `OnCurve`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curve` | [Reference](#reference) |  | yes | A straight or circular edge, a reference line, or a sketch line, circle or arc. |
| `measure` | [CurveMeasure](#curvemeasure) |  | yes | Whether `distance` or `ratio` places the point. |
| `distance` | number | mm | yes | Along the curve from its start (its end when `reversed`), 0 to the curve's length. |
| `ratio` | number |  | yes | Of the curve's length, 0 (the start) to 1 (the end). |
| `reversed` | boolean |  | yes | Measured from the curve's end. |

Members of `OnPlane`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `plane` | [Reference](#reference) |  | yes | A plane feature or a planar face. |
| `h` | number | mm | yes | Along the plane's x axis. |
| `v` | number | mm | yes | Along the plane's y axis. |
| `reference` | [Reference](#reference) or `null` |  | yes | The point whose projection onto the plane H and V start from; `null`: the origin's projection. |

Members of `Center`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | [Reference](#reference) |  | yes | A circular edge, a sketch circle or arc (its centre), a cylindrical face (the origin of its frame, on the axis) or a spherical face (its centre). |

Members of `Middle`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `face` | [Reference](#reference) |  | yes | A face of a body. |
| `whole` | boolean |  | no | The centre of mass of the body of the face, as it is at this point of the part. Default `false`: the centre of area of the face. |

Members of `Nearest`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [Reference](#reference) |  | yes | The point lies on this: a face, a plane, a curve or a point. |
| `second` | [Reference](#reference) |  | yes | It is the nearest one to this. |

Members of `Between`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [Reference](#reference) |  | yes | A point. |
| `second` | [Reference](#reference) |  | yes | A point. |
| `ratio` | number |  | yes | The point is `first + ratio (second - first)`; 0.5 is the middle. |
| `reversed` | boolean |  | yes | The ratio is measured from `second`. |

Members of `TangentOnCurve`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curve` | [Reference](#reference) |  | yes | A circular edge or a sketch circle or arc. |
| `direction` | [Reference](#reference) |  | yes | A line, a straight edge, a plane (its normal) or an axis; projected onto the circle's plane, not normal to it. |
| `other` | boolean |  | yes | The second solution: of the two points of the circle (within the arc) where the tangent is along the direction, the other one. |

Members of `OnSurface`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `surface` | [Reference](#reference) |  | yes | A plane, a planar face, or a cylindrical, conical, spherical or toroidal face. |
| `direction` | [Reference](#reference) or `null` |  | yes | A line, a straight edge, a plane (its normal) or an axis, projected onto the tangent plane at the start; `null`: the x axis of the plane or of the tangent plane. |
| `distance` | number | mm | yes | From the start along the direction (parameter `Length`); on a curved face the moved point is projected back onto the surface. |
| `reference` | [Reference](#reference) or `null` |  | yes | The point whose projection onto the surface is the start; `null`: the origin's projection. |
| `across` | number or `null` | mm | no | Walked straight over the surface: `distance` along the direction, then this square to it, to the left seen from the outward normal (parameter `Across`); absent: moved in the tangent plane and projected back. |

Members of `Explicit`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | `[x, y, z]` | mm | yes | Where the point is, as last taken from its source. |
| `link` | [ExternalLink](#externallink) or `null` |  | yes | Where the source is; `null`: isolated (it keeps where it is). |

#### CurveMeasure

How a point is placed on a curve.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Distance` | `"Distance"` | `distance`. |
| `Ratio` | `"Ratio"` | `ratio`. |

#### LineDef

How a reference line is defined. A line is finite; its two ends follow from the definition. A side may be infinite (`length`): it then reaches 100000 mm.

| Alternative | JSON form | Meaning |
|---|---|---|
| `PointPoint` | `{"PointPoint": {...}}`, members below | Through two points. |
| `PointDirection` | `{"PointDirection": {...}}`, members below | Through a point along a direction `d`. |
| `Normal` | `{"Normal": {...}}`, members below | Through a point along the normal of a plane. |
| `AngleToCurve` | `{"AngleToCurve": {...}}`, members below | At an angle to a curve. |
| `TangentToCurve` | `{"TangentToCurve": {...}}`, members below | Tangent to a curve at a point. |
| `Bitangent` | `{"Bitangent": {...}}`, members below | Tangent to two circles, or to a circle through a point. |
| `Bisecting` | `{"Bisecting": {...}}`, members below | Along the bisector of two lines. |
| `Explicit` | `{"Explicit": {...}}`, members below | An external reference (design in context): a straight edge, or the axis of a cylindrical or conical face (one unit long), of another component of a product, copied in the part's frame and kept where its source is. |

Members of `PointPoint`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [Reference](#reference) |  | yes | A point. |
| `second` | [Reference](#reference) |  | yes | Another point, not coincident. |
| `start` | number | mm | yes | How far the line goes on before `first`. |
| `end` | number | mm | yes | How far the line goes on after `second`. |
| `length` | [LineLength](#linelength) |  | no | Which ends are limited; absent: both (`Length`). |
| `mirrored` | boolean |  | no | Limited both ways by `end`: Point-Point lines go `end` on past both points, the others from `-end` to `end`; `start` is not used. Absent: false. |

Members of `PointDirection`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `point` | [Reference](#reference) |  | yes | A point. |
| `direction` | [Reference](#reference) |  | yes | A line, a straight edge, a sketch line, a plane or planar face (its normal) or a cylindrical face (its axis). |
| `start` | number | mm | yes | The start: `point + start d`. |
| `end` | number | mm | yes | The end: `point + end d`; not equal to `start`. |
| `length` | [LineLength](#linelength) |  | no | Which ends are limited; absent: both (`Length`). |
| `mirrored` | boolean |  | no | Limited both ways by `end`: Point-Point lines go `end` on past both points, the others from `-end` to `end`; `start` is not used. Absent: false. |
| `reversed` | boolean |  | yes | `d` is the direction turned round. |

Members of `Normal`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `point` | [Reference](#reference) |  | yes | A point. |
| `surface` | [Reference](#reference) |  | yes | A plane feature or a planar face. |
| `start` | number | mm | yes | The start along the normal from the point. |
| `end` | number | mm | yes | The end along the normal; not equal to `start`. |
| `length` | [LineLength](#linelength) |  | no | Which ends are limited; absent: both (`Length`). |
| `mirrored` | boolean |  | no | Limited both ways by `end`: Point-Point lines go `end` on past both points, the others from `-end` to `end`; `start` is not used. Absent: false. |
| `reversed` | boolean |  | yes | Against the normal. |

Members of `AngleToCurve`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curve` | [Reference](#reference) |  | yes | A straight or circular edge, a reference line, or a sketch line, circle or arc. |
| `support` | [Reference](#reference) or `null` |  | yes | A plane or planar face whose normal the angle turns about; `null`: the plane of a circle or arc (a straight curve needs one). The curve's tangent is projected onto it. |
| `point` | [Reference](#reference) |  | yes | A point; the line goes through its projection onto the curve (within it). |
| `angle` | number | rad | yes | From the curve's tangent, right-handed about the support's normal; pi/2: normal to the curve (parameter `Angle`). |
| `start` | number | mm | yes | The start along the line from the projected point. |
| `end` | number | mm | yes | The end; not equal to `start`. |
| `length` | [LineLength](#linelength) |  | no | Which ends are limited; absent: both (`Length`). |
| `mirrored` | boolean |  | no | Limited both ways by `end`: Point-Point lines go `end` on past both points, the others from `-end` to `end`; `start` is not used. Absent: false. |
| `reversed` | boolean |  | yes | The line's direction turned round. |

Members of `TangentToCurve`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curve` | [Reference](#reference) |  | yes | A straight or circular edge, a reference line, or a sketch line, circle or arc. |
| `point` | [Reference](#reference) |  | yes | A point; the line touches the curve at its projection onto it (within it). |
| `start` | number | mm | yes | The start along the tangent. |
| `end` | number | mm | yes | The end; not equal to `start`. |
| `length` | [LineLength](#linelength) |  | no | Which ends are limited; absent: both (`Length`). |
| `mirrored` | boolean |  | no | Limited both ways by `end`: Point-Point lines go `end` on past both points, the others from `-end` to `end`; `start` is not used. Absent: false. |
| `reversed` | boolean |  | yes | Against the curve's direction. |

Members of `Bitangent`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [Reference](#reference) |  | yes | A circular edge, a sketch circle or arc, or a point. |
| `second` | [Reference](#reference) |  | yes | Another one in the same plane; at most one of the two is a point. |
| `solution` | integer >= 0 |  | yes | Which of the up to four lines, from 1: with both circles on one side of the line first, then those between them. |
| `start` | number | mm | yes | How far the line goes on before its place on the first. |
| `end` | number | mm | yes | How far it goes on after its place on the second. |
| `length` | [LineLength](#linelength) |  | no | Which ends are limited; absent: both (`Length`). |
| `mirrored` | boolean |  | no | It goes `end` on past both places; `start` is not used. Absent: false. |

Members of `Bisecting`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [Reference](#reference) |  | yes | A line. |
| `second` | [Reference](#reference) |  | yes | Another line, not the same. |
| `point` | [Reference](#reference) or `null` |  | yes | The point the line goes through; `null`: where the lines meet (they must), or midway between parallel lines. |
| `other` | boolean |  | yes | Solution 2: along the difference of the two unit directions instead of their sum. |
| `start` | number | mm | yes | The start along the bisector. |
| `end` | number | mm | yes | The end; not equal to `start`. |
| `length` | [LineLength](#linelength) |  | no | Which ends are limited; absent: both (`Length`). |
| `mirrored` | boolean |  | no | Limited both ways by `end`: Point-Point lines go `end` on past both points, the others from `-end` to `end`; `start` is not used. Absent: false. |
| `reversed` | boolean |  | yes | The bisector turned round. |

Members of `Explicit`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `start` | `[x, y, z]` | mm | yes | The line's start, as last taken from its source. |
| `end` | `[x, y, z]` | mm | yes | Its end. |
| `link` | [ExternalLink](#externallink) or `null` |  | yes | Where the source is; `null`: isolated (it keeps where it is). |

#### LineLength

Which ends of a reference line are limited. An infinite side reaches 100000 mm from the line's base point.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Length` | `"Length"` | Both ends limited by `start` and `end`. |
| `Infinite` | `"Infinite"` | Infinite both ways; `start` and `end` are not used. |
| `InfiniteStart` | `"InfiniteStart"` | Infinite before the start; `end` limits the other side. |
| `InfiniteEnd` | `"InfiniteEnd"` | Infinite past the end; `start` limits the other side. |

#### PlaneDef

How a reference plane is defined. The plane's frame follows from the definition, so a sketch on it has a stable frame.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Offset` | `{"Offset": {...}}`, members below | Offset from a plane. |
| `ParallelThroughPoint` | `{"ParallelThroughPoint": {...}}`, members below | Parallel to a plane through a point. |
| `Angle` | `{"Angle": {...}}`, members below | Through an axis at an angle to a plane. |
| `ThreePoints` | `{"ThreePoints": {...}}`, members below | Through three points. |
| `TwoLines` | `{"TwoLines": {...}}`, members below | Through a line, parallel to another. |
| `PointLine` | `{"PointLine": {...}}`, members below | Through a point and a line. |
| `Tangent` | `{"Tangent": {...}}`, members below | Tangent to a surface at the point's projection onto it: the normal points out of the material; the x axis follows the surface's axis (cylinder, cone, torus), else the world z, y or x axis, the first not normal to the plane. On a plane: that plane through the projected point. |
| `NormalToCurve` | `{"NormalToCurve": {...}}`, members below | Normal to a curve: the normal is the curve's tangent at the origin; the x axis is the world z, y or x axis, the first not along the normal, made normal to it. |
| `Equation` | `{"Equation": {...}}`, members below | The plane `a x + b y + c z = d`; the normal is `(a, b, c)` made unit; the x axis as for `NormalToCurve`. |
| `ThroughCurve` | `{"ThroughCurve": {...}}`, members below | The plane of a planar curve. A circle's plane has its origin at the centre. |
| `Between` | `{"Between": {...}}`, members below | The plane between two planes. Parallel planes give the plane parallel to the first at `ratio` of the distance, with the first plane's axes; planes at an angle give the plane through their common line at `ratio` of the angle between them (the normals turned to agree first: the smaller angle), its x axis along the line. The origin is the point of the plane nearest the first plane's origin. |
| `MeanThroughPoints` | `{"MeanThroughPoints": {...}}`, members below | The least-squares plane through the points: its origin is their centroid, its normal the direction of least spread, turned to follow the points' order round the centroid (right-handed); the x axis points to the first point not on the normal. |
| `Explicit` | `{"Explicit": {...}}`, members below | An external reference (design in context): a planar face of another component of a product, copied in the part's frame (its normal out of the source's material) and kept where its source is. |

Members of `Offset`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `plane` | [Reference](#reference) |  | yes | A plane feature or a planar face; the new plane keeps its axes. |
| `offset` | number | mm | yes | Along the plane's normal. |
| `reversed` | boolean |  | yes | Against the normal. |

Members of `ParallelThroughPoint`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `plane` | [Reference](#reference) |  | yes | A plane feature or a planar face; the new plane keeps its axes. |
| `point` | [Reference](#reference) |  | yes | The point it goes through. |

Members of `Angle`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `axis` | [Reference](#reference) |  | yes | The rotation axis: a line, a straight edge, a sketch line or a cylindrical face's axis; not normal to `plane`. The new plane's origin is its start and its x axis its direction (projected onto `plane`). |
| `plane` | [Reference](#reference) |  | yes | The reference plane. |
| `angle` | number | rad | yes | From the reference plane, right-handed about the axis; 0: parallel to it. |

Members of `ThreePoints`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [Reference](#reference) |  | yes | The origin. |
| `second` | [Reference](#reference) |  | yes | The x axis points to it. |
| `third` | [Reference](#reference) |  | yes | On the side of positive y; the three points do not lie on one line. |

Members of `TwoLines`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [Reference](#reference) |  | yes | A line; its start is the origin, its direction the x axis. |
| `second` | [Reference](#reference) |  | yes | Another line; the plane is parallel to it (through it when the lines are coplanar). |

Members of `PointLine`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `point` | [Reference](#reference) |  | yes | A point not on the line. |
| `line` | [Reference](#reference) |  | yes | A line; its start is the origin, its direction the x axis. |

Members of `Tangent`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `surface` | [Reference](#reference) |  | yes | A face of a solid (planar, cylindrical, conical, spherical or toroidal), a plane feature or a planar face. |
| `point` | [Reference](#reference) |  | yes | A point; its projection onto the surface is the plane's origin. Not on the surface's axis or centre, nor projecting onto a cone's apex. |

Members of `NormalToCurve`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curve` | [Reference](#reference) |  | yes | A straight or circular edge, a reference line, or a sketch line, circle or arc. |
| `point` | [Reference](#reference) or `null` |  | yes | A point; its projection onto the curve (within it) is the plane's origin. `null`: the curve's middle. |

Members of `Equation`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | number |  | yes | A of `a x + b y + c z = d` (parameter `A`); `a`, `b`, `c` are not all 0. |
| `b` | number |  | yes | B (parameter `B`). |
| `c` | number |  | yes | C (parameter `C`). |
| `d` | number | mm | yes | D (parameter `D`). |
| `point` | [Reference](#reference) or `null` |  | yes | The point whose projection is the plane's origin; `null`: the model origin. |

Members of `ThroughCurve`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curve` | [Reference](#reference) |  | yes | A planar curve: a sketch (whole), a circle or arc, or an edge or chain of edges that lie in one plane and are not straight. |

Members of `Between`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [Reference](#reference) |  | yes | The first plane (a plane or a planar face). |
| `second` | [Reference](#reference) |  | yes | The second plane. |
| `ratio` | number |  | yes | Where the plane lies: 0 the first plane, 1 the second (parameter `Ratio`). |

Members of `MeanThroughPoints`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `points` | array of [Reference](#reference) |  | yes | Three or more points, not all on one line. |

Members of `Explicit`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `origin` | `[x, y, z]` | mm | yes | The plane's origin, as last taken from its source. |
| `x` | `[x, y, z]` |  | yes | Unit vector, the plane's x direction. |
| `y` | `[x, y, z]` |  | yes | Unit vector, the plane's y direction; the normal is `x` cross `y`. |
| `link` | [ExternalLink](#externallink) or `null` |  | yes | Where the source is; `null`: isolated (it keeps where it is). |

#### Plane

A plane in space: an origin and two orthonormal directions. The normal is `x` cross `y`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `origin` | `[x, y, z]` | mm | yes | A point of the plane, the origin of sketch coordinates on it. |
| `x` | `[x, y, z]` |  | yes | Unit vector, the sketch's x direction. |
| `y` | `[x, y, z]` |  | yes | Unit vector, the sketch's y direction, perpendicular to `x`. |

#### Sketch

A 2D sketch: elements and constraints in the frame of its support. Coordinates are millimetres in that frame.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `support` | [Support](#support) |  | yes | What the sketch lies on. It gives the frame: its normal, the origin (the part origin (0, 0, 0) projected onto it) and H and V. On an origin plane or a reference plane H and V are the plane's own axes (`x`, `y`) as its definition builds them: an offset or parallel copy keeps its base plane's axes, an Angle/Normal plane has H along the rotation axis, a plane through points or lines H along the first direction, a plane tangent to a curved face H along the surface's axis. On an axis system plane the frame is the plane's. On a planar face V is always the face normal (out of the material) cross H: a cap of a pad or pocket (`StartCap`, `EndCap`) takes its profile sketch's H, and that sketch's origin projected onto the face as origin; a side swept by a sketch line (`Side`) has H along that line from its start, which is the origin; any other face (and a reference plane copied from a face) has the projected part origin, and H the x axis projected onto it when its normal is within 45 degrees of z, else z cross normal (so V is up). |
| `positioning` | [Positioning](#positioning) |  | no | A positioned sketch: its origin and axes chosen instead of the implicit ones. Absent: sliding. |
| `elements` | array of [Element](#element) |  | yes | The geometry, in creation order. |
| `next_element` | integer >= 0 |  | yes | The id the next element gets; ids are never reused within the sketch. |
| `constraints` | array of [Constraint](#constraint) |  | yes | Geometric and dimensional constraints. |
| `next_constraint` | integer >= 0 |  | yes | The id the next constraint gets; never reused. |
| `links` | array of [Link](#link) |  | no | The elements that follow 3D geometry (Project / Intersect 3D Elements, and the projections a snap to the solid makes), at most one link per element. Absent when there is none. |

#### Positioning

What a positioned sketch says about its frame, applied to the frame its support gives.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `origin` | [Reference](#reference) |  | no | A point (its foot on the support), a line (where it pierces the support) or a circular edge or sphere (its centre) giving the origin. |
| `along` | [Reference](#reference) |  | no | A line, edge or axis, a plane (its normal) or a point H points to from the origin; projected onto the support. |
| `along_v` | boolean |  | no | `along` gives V instead of H. Default false. |
| `origin_middle` | boolean |  | no | The origin is the middle of `origin`, an edge, line or arc. Default false. |
| `origin_cross` | [Reference](#reference) |  | no | A line: the origin is where it crosses the line `origin`, both seen square to the support. |
| `along_trace` | boolean |  | no | `along` is a plane and gives the line it cuts the support in, not its normal. Default false. |
| `origin_centre` | boolean |  | no | The origin is the centre of area of the face `origin`. Default false. |
| `along_normal` | boolean |  | no | `along` is a face and gives its normal at its point nearest the origin, not its axis. Default false. |
| `fixed` | array of `[x, y, z]` |  | no | An isolated sketch: its origin, H and V in the part (three vectors). The sketch then follows nothing, and the other members have no effect. |
| `swap` | boolean |  | no | H and V are exchanged. Default false. |
| `reverse_h` | boolean |  | no | H is reversed. Default false. |
| `reverse_v` | boolean |  | no | V is reversed. Default false. |

#### Link

A sketch element made from 3D geometry and kept associative to it: the update recomputes its curve from `source` at the sketch's place in the update order and writes it into the element; the element is fixed for the solver. When the source cannot be found, the element keeps its stored curve and the sketch reports the failure. Isolate removes the link (the element stays as ordinary geometry).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | integer >= 0 |  | yes | Id of the element of this sketch the link drives; it exists in `elements` and no other link names it. |
| `kind` | [LinkKind](#linkkind) |  | yes | How the element follows the source. |
| `source` | [Reference](#reference) |  | yes | The 3D element: an edge or vertex (Projection), a face or edge (Intersection), a face (Silhouette) of the bodies before the sketch, by topological name; or a reference point, line or plane, or an origin plane, by id. |

#### LinkKind

How a linked sketch element follows its source.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Projection` | `"Projection"` | The source projected along the sketch plane's normal: a straight edge or reference line gives a line (a point when it is normal to the plane), a vertex or reference point a point, a circular edge parallel to the plane a circle or arc. |
| `Intersection` | `"Intersection"` | Where the source meets the sketch plane: a planar face gives the line across it, a plane a line 200 mm long centred on its point nearest the sketch origin, a cylindrical face whose axis is normal to the plane its circle or arc, a straight edge or reference line a point. |
| `Silhouette` | `"Silhouette"` | The outlines of a curved face seen along the sketch plane's normal, hidden or not: lines of a cylinder or cone, circles of a sphere or torus, else a spline within 0.001 mm. A face with several outlines has one link for each. |

#### Support

What a sketch lies on, or a limit goes up to.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Plane` | `{"Plane": ...}`, value: integer >= 0 | A plane feature, by feature id: an origin plane, or a reference plane. |
| `Face` | `{"Face": ...}`, value: [FaceName](#facename) | A planar face of a feature's result, by topological name. The sketch follows the face when upstream edits move it. |
| `Frame` | `{"Frame": {...}}`, members below | A plane of an axis system. |
| `TangentAt` | `{"TangentAt": {...}}`, members below | The plane tangent to a face at a point: its normal is the face's normal out of the material there, and a sketch on it has its origin at that point (H and V as on any other planar face). A hole clicked on a curved face puts its positioning sketch on it. |

Members of `Frame`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `system` | integer >= 0 |  | yes | Id of an `AxisSystem` feature. |
| `part` | [FramePart](#framepart) |  | yes | `Xy`, `Yz` or `Zx`. |

Members of `TangentAt`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `face` | [FaceName](#facename) |  | yes | The face, curved or planar, by topological name. |
| `at` | `[x, y, z]` | mm | yes | Where the face was picked. The plane touches the face at the point of it nearest `at`, recomputed at every update, so it follows the face when upstream edits move or bend it. |

#### FaceName

The topological name of a face (docs/design/naming.md): the feature that made it, the role it plays, and the sketch element it comes from.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `feature` | integer >= 0 |  | yes | Id of the pad, pocket, shaft, groove, hole, chamfer or edge fillet that made the face; for a face of a copy, the pattern or mirror that made the copy (see `instance`). |
| `role` | [Role](#role) |  | yes | Which face of the feature. |
| `element` | integer >= 0 |  | yes | For a `Side`, the id of the sketch element that swept it; for a cap, the smallest element id of the outer boundary of its region (1 for a hole's and a Multi-sections Solid's caps); for a `Chamfer` or `Fillet` face, 1 + the index in `objects` of the object its edge was selected through (0 for an edge added by propagation); 0 for a `Corner` or `FilletCorner`. |
| `piece` | integer >= 0 |  | no | Which piece of the face this is when a boolean split it into several, numbered 0, 1, ... in a geometric order. Default 0 (whole); written only when not 0. |
| `instance` | [Instance](#instance) |  | no | A face of a copy made by a pattern or a mirror: `feature` is then the pattern, `role` and `element` those of the original face. Absent for every other face. |
| `seen` | [Seen](#seen) |  | no | Of a face that was picked: what it was then. `piece` (and the number of a `Facet` and of a face a graph gave) tells apart faces of the same name. The number is given anew when the faces change, so a reader finds the face by this first, and by the number only while the faces are as many as they were. Absent: the name alone says which it is. |

#### Seen

What a face, an edge or a vertex was when it was picked, in the coordinates of the part (docs/design/naming.md, Picks that rest on a number).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `kind` | [SeenKind](#seenkind) |  | yes | Its kind. |
| `at` | `[x, y, z]` | mm | yes | The middle of a face's outline or of an edge; a vertex's place. |
| `dir` | `[x, y, z]` |  | no | The outward normal of a plane, the axis of a round face or a circle, the direction of a line, of length 1. Absent: none. |
| `radius` | number | mm | no | Of a round face (a torus: the small one) or a circle; negative for a hollow face. Absent: none. |
| `size` | number | mm | yes | The length of a face's outline, measured over four chords an edge, or of an edge; from a vertex to the nearest other of its name. |
| `of` | integer >= 0 |  | yes | How many elements had the same name but for the number. 1: a whole face; a feature that works on faces takes all pieces of one that was cut since. |
| `alike` | integer >= 0 |  | yes | How many of them had its kind, direction and radius. |
| `made` | integer >= 0 |  | no | Of a face: how many faces its feature had made with its role. Where that has changed, a face with the same name but for `element` that is just as this one was is the one meant. Absent: not known. |

#### SeenKind

The kind of a picked element.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Plane` | `"Plane"` | A flat face. |
| `Cylinder` | `"Cylinder"` | A cylindrical face. |
| `Cone` | `"Cone"` | A conical face. |
| `Sphere` | `"Sphere"` | A spherical face. |
| `Torus` | `"Torus"` | A toroidal face. |
| `Free` | `"Free"` | Any other face. |
| `Line` | `"Line"` | A straight edge. |
| `Circle` | `"Circle"` | A circle or an arc. |
| `Curve` | `"Curve"` | Any other edge. |
| `Corner` | `"Corner"` | A vertex. |

#### Instance

What a face of a pattern's copy was copied from.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `of` | integer >= 0 |  | yes | Id of the feature that made the original face. |
| `number` | integer >= 0 |  | yes | The instance number, 2 or more (1 is the original, whose faces keep their names). Rectangular: `1 + i + j N1`, along the first direction first (`i`, `j` from 0, `N1` the first direction's count); circular: `1 + k` for the copy turned `k` angular spacings; a mirror's copy: 2. |

#### Role

The role of a face for the feature that made it.

| Alternative | JSON form | Meaning |
|---|---|---|
| `StartCap` | `"StartCap"` | The cap at the second limit (on the sketch, for a one-sided extrusion); for a partial revolution, the cap at the second angle. |
| `EndCap` | `"EndCap"` | The cap at the first limit: a pad's top, a pocket's floor; for a partial revolution, the cap at the first angle. |
| `Side` | `"Side"` | A face swept by one sketch element (extruded or revolved). |
| `Chamfer` | `"Chamfer"` | The chamfer face of an edge (planar or conical). Collinear pieces of one chain of edges give one face. |
| `Corner` | `"Corner"` | The triangle of a chamfer where three chamfered edges meet, or the step where a chamfer with `Minimal` propagation stops. |
| `Fillet` | `"Fillet"` | The fillet face of an edge (cylindrical for a straight edge, toroidal for a circle or arc). Collinear pieces of one chain of edges give one face. |
| `FilletCorner` | `"FilletCorner"` | The sphere patch of an edge fillet where three filleted edges meet. |
| `OtherSide` | `"OtherSide"` | A face swept by the second thickness side of one sketch element (a stiffener `FromTop`; the first side is `Side`). |
| `Extracted` | `"Extracted"` | A face of an `Extract`'s sheet (and the name of a curve of its wire or one of its points): `element` is 1 + the index of the extract's element it copies. |
| `Imported` | `"Imported"` | A face of an imported dead solid (`DatumSolid`): `element` is 1 + the index of the face in the stored solid, which never changes. |
| `Bend` | `"Bend"` | A face of the bend of a sheet metal Wall On Edge: `element` 1 the inner (concave) face, 2 the outer face, 3 and 4 the flat ends. |
| `Facet` | `"Facet"` | A planar face of a Convert to Solid made of mesh triangles: `element` is 1 + its index among the solid's facets, in the order of their first triangle. |

#### Element

One piece of sketch geometry.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Id within the sketch, never reused; constraints and topological names refer to it. |
| `curve` | [Curve2](#curve2) |  | yes | The geometry. |
| `role` | [ElementRole](#elementrole) |  | no | What the element is for. Default `"Standard"`. |
| `infinite` | boolean |  | no | An infinite line: `curve` is a `Line` whose two points lie 100 m either side of where it was made; it has no end points, its constraints refer to its curve only, and it is never part of a profile. Default `false`. |

#### ElementRole

What a sketch element is for.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Standard` | `"Standard"` | Part of the profile that features use. |
| `Construction` | `"Construction"` | Helper geometry, not part of the profile. |
| `Axis` | `"Axis"` | The sketch's axis (a line, at most one per sketch); revolutions use it. |

#### Curve2

A 2D curve. Points are `[x, y]` in millimetres in the sketch frame.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Line` | `{"Line": {...}}`, members below | A line segment. |
| `Circle` | `{"Circle": {...}}`, members below | A full circle. |
| `Arc` | `{"Arc": {...}}`, members below | A circular arc. |
| `Point` | `{"Point": {...}}`, members below | An isolated point; never part of a profile. |
| `Spline` | `{"Spline": {...}}`, members below | An interpolating spline. Its points are the `Start`, `Through` and `End` parts of a `Ref`. |
| `Ellipse` | `{"Ellipse": {...}}`, members below | An ellipse or elliptic arc. Its centre is the `Center` part of a `Ref`, an arc's ends its `Start` and `End`. |

Members of `Line`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | `[x, y]` |  | yes | Start point. |
| `b` | `[x, y]` |  | yes | End point. |

Members of `Circle`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | `[x, y]` |  | yes | Centre. |
| `radius` | number | mm | yes | Radius, greater than 0. |

Members of `Arc`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | `[x, y]` |  | yes | Centre. |
| `start` | `[x, y]` |  | yes | Start point; its distance from the centre is the radius. |
| `end` | `[x, y]` |  | yes | End point, at the same distance from the centre. The arc runs counter-clockwise from `start` to `end`; its sweep is greater than 0 and less than 2 pi. |

Members of `Point`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `p` | `[x, y]` |  | yes | The point. |

Members of `Spline`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `points` | array of `[x, y]` |  | yes | The interpolation points, at least 2 (3 when closed), in order. The curve is the cubic B-spline through them with chord-length parameters; two consecutive points never coincide. |
| `closed` | boolean |  | no | The curve runs on from the last point back to the first, smoothly. Default `false`. |
| `start_tangent` | `[x, y]` |  | no | An open spline's direction at its first point (a unit vector), set by a Tangency on that end. Absent: free (natural end). |
| `end_tangent` | `[x, y]` |  | no | An open spline's direction at its last point, as `start_tangent`. |
| `shape` | [SplineShape](#splineshape) |  | no | What the points mean and the handles on them. Absent: the curve runs through them. |

Members of `Ellipse`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | `[x, y]` |  | yes | Centre. |
| `major` | `[x, y]` |  | yes | From the centre to the end of the first semi-axis; its length is that semi-axis (the semimajor axis), greater than 0. |
| `minor` | number | mm | yes | The other semi-axis (the semiminor axis), a quarter turn counter-clockwise from `major`, greater than 0. Neither semi-axis has to be the longer. |
| `arc` | array of `[x, y]` |  | no | An elliptic arc: its two ends, on the ellipse; it runs counter-clockwise from the first to the second. Absent: the whole ellipse. |

#### Constraint

A geometric or dimensional constraint of a sketch.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Id within the sketch, never reused. |
| `kind` | [ConstraintKind](#constraintkind) |  | yes | What the constraint says. |
| `label` | [Label](#label) or `null` |  | no | Where the user put a dimension's value, relative to the geometry it measures, so it moves with it (before, a point in sketch coordinates); `null` or absent lets the viewer choose. |
| `mode` | [ConstraintMode](#constraintmode) |  | no | Driving (absent) or a reference dimension whose value follows the geometry. |
| `deactivated` | boolean |  | no | Kept in the sketch but not solved. Default `false`. |
| `number` | integer >= 0 |  | no | The number of the constraint's name (`Radius.13`), from the part-wide `Constraint` counter. Absent or 0: not numbered yet; a reader numbers it after the highest. |
| `tolerance` | [Tolerance](#tolerance) |  | no | How far a dimension may be off its value when the part is made; the geometry is at the value. Absent: none given. |

#### Tolerance

The limits of a dimension as deviations from its value: mm, or radians for an angle.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `upper` | number | mm or rad | yes | The largest deviation. |
| `lower` | number | mm or rad | yes | The smallest deviation, negative when below the value. |

#### ConstraintMode

Whether a constraint drives the geometry.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Driving` | `"Driving"` | Solved: the geometry follows the constraint. |
| `Reference` | `"Reference"` | A driven dimension: not solved; its value is measured on the solved geometry and shown in brackets. |

#### Label

Where a dimension's value sits, relative to what it measures.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Linear` | `{"Linear": {...}}`, members below | A length, distance, directed distance or offset. |
| `Radial` | `{"Radial": {...}}`, members below | A radius or diameter. |
| `Angular` | `{"Angular": {...}}`, members below | An angle. |

Members of `Linear`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `along` | number | mm | yes | Along the measured direction, from the middle of the two measured points (a length: the line's ends; a distance: its two points, or a point and its foot on the line, or the middle of a line and its foot on the other; a directed distance: along H or V; an offset: across the first copy). |
| `across` | number | mm | yes | Across it, positive to the left of the measured direction. |

Members of `Radial`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `angle` | number | rad | yes | From the circle's reference direction (an arc's middle; +X for a circle), counter-clockwise. |
| `beyond` | number | mm | yes | Beyond the rim (negative inside the circle). |

Members of `Angular`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `radius` | number | mm | yes | From the apex (where the lines meet). |
| `at` | number |  | yes | Where between the lines, as a fraction of the angle swept from line `a` to line `b` (0 on `a`, 1 on `b`). |

#### SplineShape

How a spline is made of its points.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `form` | [SplineForm](#splineform) |  | no | What the points are. Default `"Through"`. |
| `handles` | array of [SplineHandle](#splinehandle) |  | no | Directions and curvatures given at points, by rising point; `Through` only. |
| `weights` | array of number |  | no | How strongly each control point pulls the curve, by the index in `points`; above 0; `Control` only. Absent: 1 for every one. |

#### SplineForm

What the points of a spline are.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Through` | `"Through"` | The curve runs through them. |
| `Control` | `{"Control": {...}}`, members below | They are the control points of a uniform B-spline; an open one starts at the first and ends at the last. |
| `Conic` | `{"Conic": {...}}`, members below | Three points, the ends and between them the point where the tangents at the ends meet: a piece of a conic. |

Members of `Control`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `degree` | integer >= 0 |  | yes | The degree, 2 to 5; lower where there are too few points. |

Members of `Conic`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `rho` | number |  | yes | Above 0 and below 1: under 0.5 a piece of an ellipse, 0.5 a parabola, over it a hyperbola. |

#### SplineHandle

The direction of a spline at one of its points.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `point` | integer >= 0 |  | yes | The point, by its index in `points`. |
| `tip` | `[x, y]` |  | yes | The curve leaves the point towards this one; three times the distance is its speed there. |
| `curvature` | number |  | no | The curvature at the point, 1/mm, positive to the left. Absent: free. |

#### PatternCopy

One copy of a pattern of sketch elements.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `elements` | array of [Ref](#ref) |  | yes | The copies of the pattern's elements, in their order. |
| `step` | array of integer |  | yes | Two numbers: how many steps it stands from the original along each direction (around the centre: the first). |

#### PatternLayout

How the copies of a pattern of sketch elements are laid out.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Rows` | `{"Rows": {...}}`, members below | Rows and columns with one step each. The steps have no value here: dimensions between the original and its neighbours hold them. |
| `Circle` | `{"Circle": {...}}`, members below | Around a point. The constraint is a dimension: the angle. |
| `Curve` | `{"Curve": {...}}`, members below | At even steps along a curve, measured on it, from its point nearest to the original's first point. |

Members of `Rows`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `directions` | array of [PatternAlong](#patternalong) |  | yes | The two directions. |

Members of `Circle`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | [Ref](#ref) |  | yes | The centre, a point. |
| `value` | number | rad | yes | The angle from one copy to the next, counter-clockwise. |
| `turned` | boolean |  | yes | The copies turn with their place; otherwise they stay upright. |

Members of `Curve`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curve` | [Ref](#ref) |  | yes | The curve: a line, circle, arc, ellipse or spline of the sketch. |
| `step` | [CurveStep](#curvestep) |  | yes | How far it is from one copy to the next. |
| `reversed` | boolean |  | no | Against the curve's direction. Default `false`. |
| `turned` | boolean |  | yes | The copies turn with the curve; otherwise they stay upright. |
| `inset` | boolean |  | no | The original is held as well: one step from the curve's start, reversed from its end. Default `false`. |

#### CurveStep

How far it is from one copy to the next along a curve.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Share` | `{"Share": ...}`, value: integer | This many equal steps fill what the curve has from the original on, or the whole of a closed or `inset` one. |
| `Length` | `{"Length": ...}`, value: number | This length of the curve; mm. |

#### PatternAlong

One direction of a pattern in rows.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `line` | [Ref](#ref) |  | no | The line or axis it runs along. Absent: free to turn. |
| `reversed` | boolean |  | no | Against the line's direction. Default `false`. |

#### Ref

A point or curve of the sketch, as a constraint sees it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `geom` | [Geom](#geom) |  | yes | Which geometry. |
| `part` | [Part](#part) |  | yes | Which part of it. |

#### Geom

Sketch geometry a constraint can refer to.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Element` | `{"Element": ...}`, value: integer >= 0 | A sketch element, by id. |
| `Origin` | `"Origin"` | The sketch origin (fixed). |
| `HAxis` | `"HAxis"` | The sketch's horizontal axis (fixed). |
| `VAxis` | `"VAxis"` | The sketch's vertical axis (fixed). |

#### Part

Which part of the geometry a `Ref` means.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Start` | `"Start"` | A line's or an arc's start point; a spline's first point; the origin itself for `Origin`; the point itself for a point element. |
| `End` | `"End"` | A line's or an arc's end point; an open spline's last point. |
| `Center` | `"Center"` | A circle's or an arc's centre. |
| `Curve` | `"Curve"` | The curve itself: a line, an axis, a circle, an arc or a spline. |
| `Through` | `{"Through": ...}`, value: integer >= 0 | A spline's interpolation point by its index in `points`, from 1: every point except the first (`Start`) and an open spline's last (`End`). |
| `Handle` | `{"Handle": ...}`, value: integer >= 0 | The tip of a spline's handle at the point with this index. |
| `FarSide` | `"FarSide"` | The side of a circle or an arc away from what a `Distance` is measured to; `Curve` is then the side towards it. On a line of an `Angle`: the line run backwards, for the sector beside. |

#### ConstraintKind

The kinds of constraint. Members named `side`, `reversed` or `ccw` record which of two solutions the constraint was created on, so a solver keeps to it and the sketch never flips to the other. Lengths are mm, angles radians.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Coincident` | `{"Coincident": {...}}`, members below | Two points coincide, or a point lies on a line or circle. |
| `Horizontal` | `{"Horizontal": {...}}`, members below | The line is horizontal. |
| `Vertical` | `{"Vertical": {...}}`, members below | The line is vertical. |
| `Parallel` | `{"Parallel": {...}}`, members below | Two lines are parallel. |
| `Perpendicular` | `{"Perpendicular": {...}}`, members below | Two lines are perpendicular. |
| `Tangent` | `{"Tangent": {...}}`, members below | A line or circle touches a circle or arc. |
| `Concentric` | `{"Concentric": {...}}`, members below | Same centre. |
| `Equal` | `{"Equal": {...}}`, members below | Equal lengths (lines) or radii (circles, arcs). |
| `Midpoint` | `{"Midpoint": {...}}`, members below | The point is at the middle of the line. |
| `Symmetric` | `{"Symmetric": {...}}`, members below | Two points, or two curves of a kind, are mirror images across a line. |
| `Equidistant` | `{"Equidistant": {...}}`, members below | The point is as far from `a` as from `b`. |
| `Focus` | `{"Focus": {...}}`, members below | The point is at a focus of the ellipse. |
| `SameCurvature` | `{"SameCurvature": {...}}`, members below | The spline runs on from the other curve where the two ends meet: in its direction and with its curvature. |
| `Fix` | `{"Fix": {...}}`, members below | The geometry stays where it was. |
| `Distance` | `{"Distance": {...}}`, members below | A dimension. |
| `DirectedDistance` | `{"DirectedDistance": {...}}`, members below | A dimension: the distance between two points measured along the sketch H or V direction. |
| `Length` | `{"Length": {...}}`, members below | A dimension. |
| `Angle` | `{"Angle": {...}}`, members below | A dimension. |
| `Radius` | `{"Radius": {...}}`, members below | A dimension. |
| `Diameter` | `{"Diameter": {...}}`, members below | A dimension. |
| `SemiMajor` | `{"SemiMajor": {...}}`, members below | A dimension. |
| `SemiMinor` | `{"SemiMinor": {...}}`, members below | A dimension. |
| `Offset` | `{"Offset": {...}}`, members below | A dimension: every copy of an offset stays at `value` from its source. A line copy is parallel at that distance, an arc or circle copy concentric with its radius `value` larger or smaller; the copies' ends are where the offset puts them (see `OffsetJoint`). |
| `FixTogether` | `{"FixTogether": {...}}`, members below | Fix Together: the elements form one rigid set that keeps its shape and may move and turn as a whole (three freedoms). Constraints between elements of the set that do not say where it lies or how it is turned (all but Horizontal, Vertical, Fix and the directed distances) are held by the set and not solved on their own. |
| `Pattern` | `{"Pattern": {...}}`, members below | The copies follow the original: each is the original moved (or turned) by its steps. |
| `ArcAngle` | `{"ArcAngle": {...}}`, members below | A dimension: Angle on one arc. |
| `ChainLength` | `{"ChainLength": {...}}`, members below | A dimension: the length of a chain (a belt, a wire). |

Members of `Coincident`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | [Ref](#ref) |  | yes | A point. |
| `b` | [Ref](#ref) |  | yes | A point, or a line or circle the point `a` lies on. |

Members of `Horizontal`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `line` | [Ref](#ref) |  | yes | A line. |

Members of `Vertical`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `line` | [Ref](#ref) |  | yes | A line. |

Members of `Parallel`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | [Ref](#ref) |  | yes | A line. |
| `b` | [Ref](#ref) |  | yes | A line. |
| `reversed` | boolean |  | yes | Opposite directions instead of the same. |

Members of `Perpendicular`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | [Ref](#ref) |  | yes | A line. |
| `b` | [Ref](#ref) |  | yes | A line. |
| `ccw` | boolean |  | yes | `b` is `a` turned +90 degrees when true, -90 when false. |

Members of `Tangent`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | [Ref](#ref) |  | yes | A line or circle. |
| `b` | [Ref](#ref) |  | yes | A circle or arc. |
| `side` | integer |  | yes | Line and circle: +1 the circle is left of the line, -1 right. Two circles: +1 outside each other, -1 `b` inside `a`, -2 `a` inside `b`. |

Members of `Concentric`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | [Ref](#ref) |  | yes | A circle or arc. |
| `b` | [Ref](#ref) |  | yes | A circle or arc. |

Members of `Equal`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | [Ref](#ref) |  | yes | A line, circle or arc. |
| `b` | [Ref](#ref) |  | yes | Same kind as `a`. |

Members of `Midpoint`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `point` | [Ref](#ref) |  | yes | A point. |
| `line` | [Ref](#ref) |  | yes | A line. |

Members of `Symmetric`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | [Ref](#ref) |  | yes | A point, or a whole curve. |
| `b` | [Ref](#ref) |  | yes | A point, or a whole curve of the kind of `a`. |
| `axis` | [Ref](#ref) |  | yes | A line, or an axis. |
| `ccw` | boolean |  | yes | Which way the segment from `a` to `b` turns from the axis. |

Members of `Equidistant`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `point` | [Ref](#ref) |  | yes | A point. |
| `a` | [Ref](#ref) |  | yes | A point or a line. |
| `b` | [Ref](#ref) |  | yes | Same kind as `a`. |
| `side` | integer |  | yes | Two lines: +1 the signed distances from them agree, -1 they are opposite. |

Members of `Focus`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `point` | [Ref](#ref) |  | yes | A point. |
| `ellipse` | [Ref](#ref) |  | yes | An ellipse or elliptic arc (its curve). |
| `second` | boolean |  | no | The focus away from the end of the longer semi-axis. Default `false`: the one towards it. |

Members of `SameCurvature`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `end` | [Ref](#ref) |  | yes | The end of a spline through points. |
| `other` | [Ref](#ref) |  | yes | The curve it meets there with an end of its own (its curve, or that end of a spline). |

Members of `Fix`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `geom` | [Ref](#ref) |  | yes | The geometry that stays. |
| `values` | array of number |  | yes | The values of its unknowns in solver order: a point 2 numbers (x, y), a line 4 (ax, ay, bx, by), a circle 3 (cx, cy, r), an arc 7 (cx, cy, r, sx, sy, ex, ey); mm. |

Members of `Distance`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | [Ref](#ref) |  | yes | A point. |
| `b` | [Ref](#ref) |  | yes | A point, or a line (point to line) or a parallel line. Either may be the side of a circle or an arc (`Curve` near, `FarSide` far). |
| `value` | number | mm | yes | The distance. |
| `side` | integer |  | yes | For point to line: +1 the point is left of the line, -1 right; otherwise 0. From the side of a circle: 2 instead of 1 where the circle reaches over what it is measured to. |

Members of `DirectedDistance`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | [Ref](#ref) |  | yes | A point. |
| `b` | [Ref](#ref) |  | yes | A point. |
| `value` | number | mm | yes | The distance along `dir`, as a magnitude (0 means the points are aligned across `dir`). |
| `side` | integer |  | yes | +1 when `a` is on the positive side of `b` along `dir` (right for Horizontal, above for Vertical) when the dimension was made, -1 otherwise, so the points keep their order. |
| `dir` | [Measure](#measure) |  | yes | The measure direction. |

Members of `Length`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `line` | [Ref](#ref) |  | yes | A line, or a circular arc. |
| `value` | number | mm | yes | The length; of an arc, its length along the curve. |

Members of `Angle`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `a` | [Ref](#ref) |  | yes | A line; its `FarSide` is the line run backwards. |
| `b` | [Ref](#ref) |  | yes | A line, or its `FarSide` as for `a`. |
| `value` | number | rad | yes | The angle from `a` to `b`, counter-clockwise, 0 or more (the sense is the order of `a` and `b`, never the sign; 2 pi minus the angle is the same pair of lines turned the other way). |

Members of `Radius`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `circle` | [Ref](#ref) |  | yes | A circle or arc. |
| `value` | number | mm | yes | The radius. |

Members of `Diameter`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `circle` | [Ref](#ref) |  | yes | A circle or arc. |
| `value` | number | mm | yes | The diameter. |

Members of `SemiMajor`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `ellipse` | [Ref](#ref) |  | yes | An ellipse or elliptic arc. |
| `value` | number | mm | yes | The length of its first semi-axis (`major`). |

Members of `SemiMinor`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `ellipse` | [Ref](#ref) |  | yes | An ellipse or elliptic arc. |
| `value` | number | mm | yes | Its second semi-axis (`minor`). |

Members of `Offset`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `links` | array of [OffsetLink](#offsetlink) |  | yes | The sources and their copies, in the order the chain is travelled (one link for a single element). |
| `value` | number | mm | yes | The offset distance, one value for every copy (positive). |

Members of `FixTogether`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `elements` | array of [Ref](#ref) |  | yes | The elements of the set, each by its curve (`Curve` part). |
| `values` | array of array of number |  | yes | For each element, in the same order, its unknowns when the set was made, as `Fix.values` holds them: the shape the set keeps. |

Members of `Pattern`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `source` | array of [Ref](#ref) |  | yes | The elements of the original, each by its curve (`Curve` part). |
| `copies` | array of [PatternCopy](#patterncopy) |  | yes | The copies. |
| `layout` | [PatternLayout](#patternlayout) |  | yes | How they are laid out. |

Members of `ArcAngle`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `arc` | [Ref](#ref) |  | yes | A circular arc (its curve). |
| `value` | number | rad | yes | The angle the arc spans from its start counter-clockwise to its end, above 0 and at most 2 pi. |

Members of `ChainLength`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `elements` | array of [Ref](#ref) |  | yes | The elements of the chain, each by its curve (`Curve` part): lines, arcs and open splines that run from end to end. |
| `value` | number | mm | yes | Their length together. |

#### OffsetLink

One element of an `Offset` constraint.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `source` | [Ref](#ref) |  | yes | The source curve: a line, circle or arc. |
| `copy` | [Ref](#ref) |  | yes | The copy: the same kind of curve. |
| `reversed` | boolean |  | yes | The chain travels the source and its copy from their end to their start. |
| `side` | integer |  | yes | Line: +1 the copy is left of the source's direction, -1 right. Circle or arc: +1 outside (larger radius), -1 inside. |
| `next` | [OffsetJoint](#offsetjoint) |  | yes | How the copy meets the copy of the next link (the first after the last when the chain is closed). |

#### OffsetJoint

How the copy of one link of an `Offset` meets the copy of the next.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Open` | `"Open"` | It does not: the copy ends square to its source's end (the last link of an open chain). |
| `Smooth` | `"Smooth"` | The sources meet without a kink: the copies meet on the common normal. |
| `Corner` | `"Corner"` | The sources meet in a corner: the copies meet where their carriers cross. |

#### Measure

The direction a `DirectedDistance` is measured along.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Horizontal` | `"Horizontal"` | Along the sketch H axis (the x difference of the two points). |
| `Vertical` | `"Vertical"` | Along the sketch V axis (the y difference of the two points). |

#### Extrusion

A pad or a pocket: the profile of a sketch extruded between two limits. A pad extrudes along the sketch normal, a pocket against it, unless `reversed`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 |  | yes | Id of the sketch whose profile is extruded. |
| `first` | [Limit](#limit) |  | yes | The limit along the extrusion direction. |
| `second` | [Limit](#limit) |  | yes | The limit against the extrusion direction. |
| `reversed` | boolean |  | yes | Reverse Direction: flips a pad to go against the normal, a pocket along it. |
| `mirrored` | boolean |  | yes | Mirrored extent: the first limit applies on both sides (type `Dimension` only; `ends.whole` says whether its length is that of each side or of both together); `second` is then ignored. |
| `reverse_side` | boolean |  | no | Reverse Side of an open profile: the material is taken on the other side of it. A closed profile ignores it. Default `false`. |
| `direction` | [Reference](#reference) |  | no | Direction with Normal to profile cleared: a line, a straight edge, a plane or planar face (its normal) the profile is extruded along, not in the sketch plane; the lengths are measured along it (an oblique prism). Absent: along the sketch normal. |
| `domains` | array of [Domain](#domain) |  | no | Multi-Pad / Multi-Pocket: the lengths of regions of the profile, each region extruded by its own. A region not listed takes `first` and `second`. Both limits must be `Dimension`, along the sketch normal, not mirrored. Absent or empty: one length for the whole profile. |
| `profile` | [ProfileSource](#profilesource) |  | no | What of `sketch` is the profile, or a face or curve in its place. Absent: the whole sketch. |
| `thin` | [ThinProfile](#thinprofile) |  | no | Thick Profile: the profile's curves are thickened and extruded, so an open profile gives a wall. Absent: the profile is filled. |
| `draft` | number | rad | no | The draft of the side faces about the sketch plane (parameter `DraftAngle`): positive, the extrusion narrows away from the sketch, on both sides of it. Not with `direction`. Absent: none. |
| `ends` | [ExtrudeEnds](#extrudeends) |  | no | Where it begins, the points it ends at and what else is chosen about its ends. Absent: it begins at the sketch and ends as `first` and `second` say. |

#### ExtrudeEnds

The choices about the ends and the outline of a pad or pocket that most leave alone (docs/design/extrude-ends.md).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `whole` | boolean |  | no | With `mirrored`: the length of `first` is that of both sides together, half on each. Default `false`: the length of each side. |
| `begin` | number | mm | no | How far from the sketch plane, along the extrusion direction, the extrusion begins; both limits are measured from there (parameter `Begin`). Negative: behind the sketch. Absent: at the sketch. |
| `point` | [Reference](#reference) |  | no | The point of a first limit of the type `UpToPoint`: a vertex, a point, a sketch point or an origin. |
| `point2` | [Reference](#reference) |  | no | The same of the second limit. |
| `outside` | boolean |  | no | Pockets: what lies outside the closed outline goes between the two ends, what lies inside it stays. Not with `thin`, `draft` or `domains`. Default `false`. |
| `faces` | array of [Reference](#reference) |  | no | With a face as `profile`: more planar faces extruded in the same way, each along its own normal (along `direction` when there is one). The faces the n-th makes have the instance number n. Absent: none. |

#### Domain

One region of a Multi-Pad / Multi-Pocket profile and its lengths.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `region` | integer >= 0 |  | yes | The element that names the region's caps: the smallest element id of its outer loop. |
| `first` | number | mm | yes | The length along the extrusion direction. |
| `second` | number | mm | no | The length behind the sketch; default 0. |

#### Limit

How far an extrusion goes on one side of its sketch.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `kind` | [LimitType](#limittype) |  | yes | The type of limit. |
| `length` | number | mm | yes | `Dimension`: the distance from the sketch plane; may be negative for the second limit, or for the first when the second is longer. Other types ignore it. |
| `target` | [Support](#support) or `null` |  | no | `UpToPlane` and `UpToSurface`: the plane feature or the face. Default `null`. |
| `offset` | number | mm | yes | Up-to types: how far beyond the limit face the extrusion ends, along the extrusion direction. |

#### LimitType

The type of a limit.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Dimension` | `"Dimension"` | A length from the sketch plane. |
| `UpToNext` | `"UpToNext"` | Up to the next face of the body the extrusion meets: planar, or cylindrical, conical, spherical or toroidal. |
| `UpToLast` | `"UpToLast"` | Up to the last face of the body the extrusion meets (through all); the same faces as `UpToNext`. |
| `UpToPlane` | `"UpToPlane"` | Up to a plane or planar face, extended without bounds. |
| `UpToSurface` | `"UpToSurface"` | Up to a face, extended without bounds: a planar face, or a cylindrical, conical, spherical or toroidal face, which must cover the whole profile. |
| `UpToPoint` | `"UpToPoint"` | Pads and pockets: to the height of the point in `ends`, parallel to the sketch. |

#### Revolution

A shaft or a groove: the profile of a sketch revolved about a line of the same sketch. The profile lies on one side of the axis (it may touch it).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 |  | yes | Id of the sketch whose profile is revolved. |
| `axis` | integer >= 0 |  | yes | Id of a `Line` element of that sketch (usually its `Axis` element, of any role). The axis direction runs from the line's `a` to its `b`. |
| `first` | number | rad | yes | First angle: the turn right-handed about the axis direction from the sketch plane (left-handed when `reversed`). |
| `second` | number | rad | yes | Second angle: the turn to the other side of the sketch plane. `first + second` is greater than 0 and at most 2 pi; either may be negative as long as the sum is in that range. |
| `reversed` | boolean |  | yes | Reverse Direction: both angles turn the other way. |
| `axis_line` | integer >= 0 |  | no | Id of a reference line used as the axis instead of `axis`; it lies in the sketch plane. Absent: the sketch line `axis`. |
| `axis_frame` | [FrameRef](#frameref) |  | no | An axis (`X`, `Y` or `Z`) of an axis system or of the part origin used as the axis instead of `axis`, directed along it; it lies in the sketch plane. Absent: as without it. |
| `axis_ref` | [Reference](#reference) |  | no | A straight edge of the body or a cylindrical or conical face (its axis) used as the axis instead of `axis`, read on the body as it is before the feature; it lies in the sketch plane. The axis direction is the edge's direction or the face's axis. Absent: as without it. |
| `thin` | [ThinProfile](#thinprofile) |  | no | Thick Profile: the profile's curves (not the axis line) are thickened and revolved, so an open profile gives a revolved wall and a closed one a wall along its outline. Faces: `Side` of each element on the first side, `OtherSide` on the second, `Side` of the end elements at an open profile's ends, `StartCap` and `EndCap`; pieces are numbered. Absent: the closed regions are revolved. |
| `profile` | [ProfileSource](#profilesource) |  | no | As for an extrusion; with `Geometry` the axis is one of `axis_line`, `axis_frame` and `axis_ref`. |
| `first_stop` | [TurnStop](#turnstop) |  | no | What the first side turns up to; `first` then has no effect. Absent: the angle `first`. |
| `second_stop` | [TurnStop](#turnstop) |  | no | The same for the second side and `second`. |
| `reverse_side` | boolean |  | no | Reverse Side of a groove whose profile is one open chain: the material away from the axis goes, not that toward it. A closed profile and a shaft ignore it. Default `false`. |

#### TurnStop

Where a side of a shaft or groove stops when it does not turn by an angle.

| Alternative | JSON form | Meaning |
|---|---|---|
| `UpToNext` | `"UpToNext"` | Each point of the profile turns up to the next face of the body it meets: into the material (a shaft), out of it (a groove). |
| `UpToFace` | `{"UpToFace": ...}`, value: [Support](#support) | A plane, or a planar, cylindrical, conical, spherical or toroidal face, carried on beyond its edges. |

#### ProfileSource

The profile of a pad, pocket, shaft or groove when it is not the whole sketch.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Elements` | `{"Elements": ...}`, value: array of integer >= 0 | The outlines of the feature's sketch these elements lie on: each id stands for every profile curve joined to it end to end. Ids that are gone are passed over; when all are, the feature fails. |
| `Geometry` | `{"Geometry": ...}`, value: [Reference](#reference) | A planar face (its whole boundary), or a planar curve or one-faced planar surface of a surface workbench. The feature's `sketch` is then the id of the feature that made it, which is no sketch. |

#### ThinProfile

The thickness of a thin shaft or groove, or of a thin pad or pocket.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `thickness1` | number | mm | yes | The thickness to the left of each profile curve's travel, greater than 0; with `neutral`, the whole thickness, half on each side (parameter `Thickness1`). |
| `thickness2` | number | mm | yes | The thickness to the right; 0 or more, unused with `neutral` (parameter `Thickness2`). |
| `neutral` | boolean |  | yes | Neutral Fiber: the thickness is symmetric about the profile. |
| `merge_ends` | boolean |  | yes | Merge ends: an open profile's ends are carried on straight along their tangents, revolved like the profile, up to the material (a shaft) or out of it (a groove). |

#### Chamfer

A chamfer of edges of the body as it is before the chamfer.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `objects` | array of [ChamferObject](#chamferobject) |  | yes | The edges and faces to chamfer, in selection order. The first edge decides which face carries length 1 (see `reversed`). |
| `mode` | [ChamferMode](#chamfermode) |  | yes | How the chamfer is dimensioned. |
| `length1` | number | mm | yes | Length 1, greater than 0: how far the chamfer reaches on the face that carries it; with `ChordAngle` the width of the chamfer face, with `HeightAngle` the distance from the edge to it. |
| `angle` | number | rad | yes | All modes but `TwoLengths`: the angle between the chamfer face and the face carrying length 1, in (0, pi). Kept, not used, in the other mode. |
| `length2` | number | mm | yes | `TwoLengths`: how far the chamfer reaches on the other face, greater than 0. Kept, not used, in the other mode. |
| `reversed` | boolean |  | yes | Length 1 goes on the other face: without it, on the face that uses the first edge in the edge's own direction. |
| `propagation` | [Propagation](#propagation) |  | yes | Which edges are chamfered besides the objects. |
| `flipped` | array of [ChamferObject](#chamferobject) |  | no | Edges (`Edge` objects) whose chain of tangent edges has length 1 on the other face on its own, on top of `reversed`, in the order they were picked. Absent: none. |
| `limits` | array of [FilletLimit](#filletlimit) |  | no | Limiting elements, as an edge fillet's: the chamfer is made on the side of all of them. Absent: whole edges. |
| `hold` | [ChamferHold](#chamferhold) |  | no | On a face narrower than the chamfer it ends at the far edge, with this kept. Absent: it does not fit. |

#### ChamferHold

What stays of a chamfer that ends at the far edge of a narrow face.

| Alternative | JSON form | Meaning |
|---|---|---|
| `OtherLength` | `"OtherLength"` | The length on the other face; the angle changes. |
| `Angle` | `"Angle"` | The angle; the length on the other face changes. |

#### EdgeFillet

An edge fillet of constant radius, on edges of the body as it is before the fillet.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `objects` | array of [ChamferObject](#chamferobject) |  | yes | The edges and faces to fillet, in selection order (the same objects as a chamfer's). |
| `radius` | number | mm | yes | The radius of the rolling ball, greater than 0. |
| `propagation` | [Propagation](#propagation) |  | no | `Tangency` (absent): edges that continue an object's edge tangentially are filleted too. `Minimal`: only the objects' edges; where one goes on tangentially into an edge left sharp, its fillet stops on the plane perpendicular to the edge at the vertex, with a step face. |
| `variable` | [VariableRadii](#variableradii) |  | no | A variable radius: the radius at vertices of the filleted edges and how it varies between them along each tangent chain; `radius` is then that of the chain ends no point is given for. Absent: a constant radius. |
| `options` | [FilletOptions](#filletoptions) |  | no | The shape of the section and what the size measures. Absent: a circular section of `radius`. Unused with `variable`. |

#### FilletOptions

The options of an edge fillet.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `section` | [FilletSection](#filletsection) |  | no | The shape of the section. Absent: `Circular`. |
| `conic` | number |  | no | The parameter of a `Conic` section, 0.05 to 0.95: how far the curve goes from the middle of its chord towards the corner its tangents meet in; 0.5 is a parabola, larger is sharper (parameter `ConicParameter`). Absent: 0.5. |
| `tension` | number |  | no | The tension of a `Curvature` section, 0.05 to 0.95: how long the curve stays by the two faces before it turns; larger is sharper (parameter `Tension`). Absent: 0.5. |
| `size` | [FilletSize](#filletsize) |  | no | What the size of the fillet measures. Absent: `Radius`. |
| `width` | number | mm | no | With `size` `Width`: the straight distance between the lines the fillet touches the two faces along, greater than 0; the ball changes along the edge to keep it (parameter `Width`). Absent: 5. |
| `keep` | array of array of [FaceName](#facename), or [NumberedMeet](#numberedmeet) |  | no | Edges to keep, by the faces that meet there in the body before the fillet: where the fillet would run over one, it ends on the edge instead of on the face beyond it. Absent: none. |
| `limits` | array of [FilletLimit](#filletlimit) |  | no | Limiting elements: the fillet is made on the side of all of them. On a closed edge two points bound the stretch from the first to the second. Absent: whole edges. |
| `own` | array of [OwnSize](#ownsize) |  | no | Edges with a radius (or width) of their own. Absent: none. |
| `hollow` | number | mm | no | The radius of the hollow edges, the feet of what stands on a face, where the size is a radius; it holds along an edge's whole tangent chain, and an edge in `own` keeps its own (parameter `HollowRadius`). Absent or 0: the same radius. |
| `ridge` | boolean |  | no | Whether fillets wider than the face between them may meet in an edge there; only with one radius for all edges, a circular section and no limits. Absent: `false`, they are refused. |
| `corners` | [FilletCorners](#filletcorners) |  | no | The corners where the filleted edges meet. Absent: `Automatic`. |

#### OwnSize

An edge of a fillet with a size of its own; it holds along the edge's whole tangent chain.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `edge` | array of [FaceName](#facename), or [NumberedMeet](#numberedmeet) |  | yes | The edge, by the faces that meet there in the body before the fillet. |
| `size` | number | mm | yes | Its radius, or its width where the fillet's `size` is `Width`; greater than 0 (parameters `EdgeSize.1`, ...). |

#### FilletCorners

How the corners where filleted edges meet are closed.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `kind` | [CornerKind](#cornerkind) |  | no | What closes a corner. Absent: `Automatic`. |
| `setback` | number | mm | no | How far from the corner, along each edge, the fillets end and the patch begins (parameter `Setback`). 0 or absent: a proposal for each edge. |
| `own` | array of [EdgeSetback](#edgesetback) |  | no | Edges with a setback of their own at one corner. Absent: none. |

#### CornerKind

What closes the corner of several fillets.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Automatic` | `"Automatic"` | The rolling ball where it closes the corner by itself, else a patch tangent to its neighbours. |
| `Tangent` | `"Tangent"` | A patch tangent to the fillets and the faces, at every corner. |
| `Curvature` | `"Curvature"` | A patch that meets the fillets and the faces with their curvature. |

#### EdgeSetback

The setback of one edge at one of its corners.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `edge` | array of [FaceName](#facename), or [NumberedMeet](#numberedmeet) |  | yes | The edge, by the faces that meet there in the body before the fillet. |
| `at` | `[x, y, z]` |  | yes | A point on the edge, in mm in model axes: the corner at the nearer end is meant. |
| `length` | number | mm | yes | The distance from the corner along the edge, greater than 0 (parameters `EdgeSetback.1`, ...). |

#### FilletLimit

An element an edge fillet ends on, with a face of its own.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | [Reference](#reference) |  | yes | A plane, a face of the body (its surface, carried on past its bounds), a vertex or a point on a filleted edge, or with `at` the edge the point lies on. The fillet stays on the side the normal points to; at a point, on the side where the greatest coordinate of the edge's direction grows. |
| `at` | `[x, y, z]` |  | no | A point on the edge `element` names, in mm in model axes; every update projects it onto the edge. |
| `other_side` | boolean |  | no | The fillet stays on the other side. Absent: `false`. |

#### FilletSection

The shape of a fillet's section. The contacts with the faces are those of the ball.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Circular` | `"Circular"` | The arc of the ball. |
| `Conic` | `"Conic"` | A conic tangent to both faces. |
| `Curvature` | `"Curvature"` | A curve of degree five that leaves each face with the face's own curvature (curvature continuous). |

#### FilletSize

What the size of an edge fillet measures.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Radius` | `"Radius"` | The radius of the ball (`radius` of the fillet). |
| `Width` | `"Width"` | The straight distance between the two contacts (`width`). |
| `KeptEdges` | `"KeptEdges"` | Nothing: the ball grows and shrinks along the edge so that it touches the face beside it along the edges in `keep`. |

#### VariableRadii

The radii of a variable radius fillet. Along each chain of filleted edges the radius goes through the radii of its points and of its ends, by arc length.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `points` | array of [RadiusAt](#radiusat) |  | no | Vertices of the filleted edges with their radius, in the order they were picked. Absent: none (the chain ends take `radius`). |
| `variation` | [Variation](#variation) |  | no | How the radius varies between the points. Absent: `Cubic`. |

#### RadiusAt

A radius imposed at a vertex of a variable radius fillet, or at a point on one of its edges.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `vertex` | array of [FaceName](#facename), or [NumberedMeet](#numberedmeet) |  | yes | The vertex, by the faces that meet there in the body before the fillet; with `at`, the edge the point lies on. |
| `radius` | number | mm | yes | The radius there, greater than 0. |
| `at` | `[x, y, z]` |  | no | A point on the edge `vertex` names, in mm in model axes, where it was picked; every update projects it onto the edge (onto the nearest piece when a cut split it). Absent: the radius is at the vertex. A closed edge takes no such point. |

#### Variation

How a variable fillet's radius varies between its points.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Cubic` | `"Cubic"` | Smoothly: a quintic blend in each span with no slope at the ends of the chain. |
| `Linear` | `"Linear"` | Linearly between two points; with points between, the slope there is the harmonic mean of the neighbouring spans' slopes. |

#### Shell

A shell: every kept face of the body as it is before the shell moves into the material by its inside thickness and out of it by the outside thickness; the walls meet at sharp edges. Faces are named as in the body before the shell; the inner wall made from a face is named as that face with the shell as `feature` and `instance` `{ of: <the face's feature>, number: 1 }`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `inside` | number | mm | yes | Default inside thickness, 0 or more (parameter `InsideThickness`). |
| `outside` | number | mm | yes | Default outside thickness, 0 or more (parameter `OutsideThickness`). Inside plus outside is greater than 0. |
| `removed` | array of [FaceName](#facename) |  | yes | The faces to remove, in selection order; empty: a closed hollow body. |
| `others` | array of [OtherThickness](#otherthickness) |  | yes | Faces with an inside thickness of their own, in selection order (parameters `OtherThickness.1`, `.2`, ...). |
| `ignored` | array of [FaceName](#facename) |  | no | Faces to ignore, in selection order: left out of the walls, their neighbours extended over them (a round thinner than the wall); the outer side keeps them while there is no outside thickness. Absent: none. |

#### OtherThickness

A face of a shell or of a thickness with a thickness of its own.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `face` | [FaceName](#facename) |  | yes | The face, by its stable name in the body before the shell or thickness. |
| `thickness` | number | mm | yes | Its thickness: for a shell its inside thickness, 0 or more; for a thickness a non-zero value, negative to remove material. |
| `outside` | number |  | no | Shell only: its outside thickness in mm, 0 or more; absent, the shell's default `outside`. A thickness ignores it. |

#### Thickness

A thickness: faces of the body as it is before the thickness move along their outward normal by their thickness; the neighbouring faces are extended or trimmed to meet them. Every face of the result keeps its name, the moved ones too.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `thickness` | number | mm | yes | Default thickness, not 0; negative removes material (parameter `Thickness`). |
| `faces` | array of [FaceName](#facename) |  | yes | The faces that take the default thickness, in selection order. |
| `others` | array of [OtherThickness](#otherthickness) |  | yes | Faces with a thickness of their own, in selection order (parameters `OtherThickness.1`, `.2`, ...). |
| `ignored` | array of [FaceName](#facename) |  | no | Faces to ignore, in selection order: left out before the others move, their neighbours extended over them. Absent: none. |

#### DraftAngle

Draft Angle: faces of the body as it is before the draft turn about their curve on the neutral element so that they make the draft angle with the pulling direction; a cylinder or cone about the pulling direction becomes a cone. The neighbouring faces are extended or trimmed and every face keeps its name. With a parting element only the side the pulling direction points to is drafted (or both sides, away from the neutral); a face cut by it becomes numbered pieces, and what is left of the cut is the face `Side` of the draft feature (element 0).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `angle` | number | rad | yes | The draft angle, not 0, between -90 and 90 degrees; positive makes the part thinner along the pulling direction (parameter `Angle`). |
| `faces` | array of [FaceName](#facename) |  | yes | The faces to draft, by name in the body before the feature, in selection order; propagated along tangent edges at update. Empty with `by_neutral`. |
| `by_neutral` | boolean |  | no | Selection by neutral face: the faces to draft are the faces around the neutral face (a planar face), with tangent faces. Default `false`; written only when `true`. |
| `neutral` | [Reference](#reference) or `null` |  | no | The neutral element: a plane or a planar face. Default `null` (the feature then fails). |
| `all_walls` | boolean |  | no | The faces to draft are all flat, cylindrical and conical walls that lean less than `angle` to the pulling direction and are free along it or against it, found anew at every update; those free only against it are drafted for the opposite direction. `faces` is empty. Default `false`. |
| `propagation` | boolean |  | no | Neutral propagation Smooth: faces tangent to the neutral face are neutral faces too for `by_neutral`. Default `false` (None). |
| `pulling` | [Reference](#reference) or `null` |  | no | The pulling direction: a plane or planar face (its normal), a straight edge, a line. Default `null`: the neutral element's normal. |
| `reverse` | boolean |  | no | The pulling direction reversed. Default `false`. |
| `parting_is_neutral` | boolean |  | no | Parting = Neutral: the neutral element also parts the part; only the side the pulling direction points to is drafted. Default `false`. |
| `both_sides` | boolean |  | no | Draft both sides (with `parting_is_neutral`): the other side is drafted with the opposite pulling direction. Default `false`. |
| `parting` | [Reference](#reference) or `null` |  | no | A parting element of its own (a plane or planar face), not used with `parting_is_neutral`. Default `null`: no parting element. |
| `limit` | [Reference](#reference) or `null` |  | no | A limiting element (a plane or planar face): the faces are drafted only on the side its normal points to and keep their shape beyond it, with a step face at the element. Absent: none. |
| `limit_reversed` | boolean |  | no | The limiting element's other side is drafted. Default `false`. |
| `second_limit` | [Reference](#reference) or `null` |  | no | A second limiting element: the faces are drafted on the side of both, between them. Absent: none. |
| `second_limit_reversed` | boolean |  | no | The second limiting element's other side is drafted. Default `false`. |
| `other_angle` | number | rad | no | With `both_sides`: the angle of the side the pulling direction points away from (parameter `OtherAngle`). Absent: `angle`. |
| `from_round` | boolean |  | no | Draft from a reflect line: `faces` are rounds, and the walls that run into them smoothly turn about them until they make `angle` with the pulling direction, which is then required; `neutral` is not used. Default `false`; written only when `true`. |
| `points` | array of [AngleAt](#angleat) |  | no | Angles at places of the neutral line, in the order they were picked: a flat wall leans by them, changing smoothly between them, and by `angle` at an end without one. Absent: none. |

#### AngleAt

A draft angle at a vertex or at a point of an edge on the neutral line.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `vertex` | array of [FaceName](#facename), or [NumberedMeet](#numberedmeet) |  | yes | The vertex, by the faces that meet there in the body before the draft; with `at`, the edge the point lies on. |
| `angle` | number | rad | yes | The angle there, between -90 and 90 degrees (parameter `PointAngle.<n>`). |
| `at` | `[x, y, z]` |  | no | A point on the edge `vertex` names, in mm in model axes, where it was picked; every update projects it onto the edge. Absent: the angle is at the vertex. |

#### Stiffener

A stiffener: the profile of a sketch (lines and arcs joined end to end, in one or more chains, open or closed) thickened and extruded until it meets the material of the body, added to it. The open ends of a chain are prolonged along their end tangents to the material. `FromSide`: thickened along the sketch normal, extruded in the sketch plane square to the profile; its faces are `Side` (per element, the face on the profile), `StartCap` and `EndCap` (the two flat faces, against and along the sketch normal; element: the smallest element id of the chain). `FromTop`: thickened in the sketch plane, extruded along the sketch normal; its faces are `Side` and `OtherSide` (per element, on the first and second thickness side) and `StartCap` (the top on the sketch plane). Where the stiffener meets the body it has no faces of its own.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 |  | yes | Id of the sketch whose profile is used. |
| `mode` | [StiffenerMode](#stiffenermode) |  | yes | How the profile is thickened and extruded. |
| `thickness1` | number | mm | yes | The thickness on the first side, greater than 0; with `neutral`, the whole thickness, half on each side (parameter `Thickness1`). |
| `thickness2` | number | mm | yes | The thickness on the second side, 0 or more; unused with `neutral` (parameter `Thickness2`). |
| `neutral` | boolean |  | yes | Neutral Fiber: the thickness is symmetric about the profile. |
| `reverse_thickness` | boolean |  | yes | Reverse Direction of the thickness: Thickness1 goes to the second side (From Side: against the sketch normal; From Top: to the right of the profile). |
| `reverse_depth` | boolean |  | yes | Reverse Direction of the depth: the extrusion goes away from the side the material is on (From Side: the side of the profile the centre of gravity of the body is on; From Top: the side of the sketch plane it is on). |
| `mould` | [RibMould](#ribmould) |  | no | Leaning sides and rounds, for a moulded part. Absent: upright sides, sharp edges. |

#### RibMould

What a stiffener of a moulded part has beside its thickness.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `lean` | number |  | no | How far each side leans, in radians, 0 to below 45 degrees: the stiffener is thinner at its top (parameter `Lean`). `FromTop` only. Default 0. |
| `held` | [HeldAt](#heldat) |  | no | Where it has its thickness when it leans. Default `Top`. |
| `foot` | number |  | no | The radius of the rounds where its sides meet what it stands on, mm (parameter `FootRadius`). Their faces are `Fillet`, element 1. Default 0: sharp. |
| `around` | boolean |  | no | `true`: the same rounds where its sides meet walls and other stiffeners of the sketch. Default `false`; `FromSide` always rounds all. |
| `top` | number |  | no | The radius of the edges between its top and its sides, mm (parameter `TopRadius`). Their faces are `Fillet`, element 2. Default 0: sharp. |

#### HeldAt

Where a leaning stiffener has the thickness given.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Top` | `"Top"` | On the sketch plane. |
| `Foot` | `"Foot"` | At the highest place it stands on, below the middle of its profile. |

#### StiffenerMode

How a stiffener is made from its profile.

| Alternative | JSON form | Meaning |
|---|---|---|
| `FromSide` | `"FromSide"` | Thickened along the sketch normal, extruded in the sketch plane square to the profile. |
| `FromTop` | `"FromTop"` | Thickened in the sketch plane square to the profile, extruded along the sketch normal. |

#### ThreadTap

Thread/Tap: a thread on a shaft or a tap in a hole, specified on a cylindrical face of the body and stored as data only. The solid does not change and the feature has no faces; readers that do not know threads can ignore it. Whether it is a thread or a tap follows from the face: an outer cylinder carries a thread, a hole a tap.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `diameter` | number | mm | yes | The Thread Diameter: for a thread, its minor diameter (less than the face's diameter); for a tap, its nominal diameter (more than the hole's diameter) (parameter `Diameter`). |
| `depth` | number | mm | yes | The Thread Depth from the limit face, greater than 0 and at most the face's height; used with the `Dimension` bottom (parameter `Depth`). |
| `pitch` | number | mm | yes | The pitch, greater than 0 (parameter `Pitch`). |
| `lateral` | [Reference](#reference) or `null` |  | no | The Lateral Face: a cylindrical face of the body before the feature. Default `null` (not yet picked). |
| `more` | array of [Reference](#reference) |  | no | More cylindrical faces with the same thread: holes or shafts like the first, within 0.01 mm of its radius; each starts at a flat end of its own. One the thread does not fit is left out with a note. Absent: none. |
| `limit` | [Reference](#reference) or `null` |  | no | The Limit Face: a planar face (or a plane) square to the lateral face's axis at one of its ends, where the thread starts. Default `null`. |
| `bottom_limit` | [Reference](#reference) or `null` |  | no | The plane or planar face where the thread ends, for the `UpToPlane` bottom; `null` otherwise. Default `null`. |
| `reversed` | boolean |  | no | Reverse Direction: the thread runs along the limit face's outward normal instead of against it (into the material). Default `false`. |
| `left_handed` | boolean |  | no | Left-Threaded instead of Right-Threaded. Default `false`. |
| `standard` | [ThreadStandard](#threadstandard) |  | no | The table `diameter` and `pitch` were picked from. Default `"Custom"`. |
| `bottom` | [ThreadBottom](#threadbottom) |  | no | Where the thread ends. Default `"Dimension"`. |

#### ThreadBottom

Where a `ThreadTap` ends.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Dimension` | `"Dimension"` | At `depth` from the limit face. |
| `SupportDepth` | `"SupportDepth"` | Over the whole height of the lateral face. |
| `UpToPlane` | `"UpToPlane"` | At `bottom_limit`, which must be square to the axis and cross the face beyond the limit. |

#### Rib

A rib or a slot: the profile of a sketch swept along a center curve, added to the body (`Rib`) or removed from it (`Slot`). The profile is the sketch's closed regions or, with `thick`, its lines, arcs and circles thickened. The center curve is joined end to end and tangent-continuous, open or closed. Exact faces along lines (planes, cylinders, extrusions) and along arcs with Keep angle (surfaces of revolution), B-spline faces elsewhere, planar caps at the ends of an open curve. Its faces are `Side` (per profile element; with `thick`, `OtherSide` for the second thickness side and `Side` of the end elements for the faces swept by an open profile's ends), `StartCap` and `EndCap` (the caps at the start and the end of the center curve, travelled from the end nearer the profile; element: the smallest element id of the region's outer boundary). Faces split into pieces (several curves of the center curve, booleans) are numbered as pieces.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 |  | yes | Id of the sketch whose profile is swept. |
| `center` | [Reference](#reference) or `null` |  | no | The center curve: a sketch (`Plane` with the sketch's id; all its curves joined end to end), a sketch element (its chain), or an edge of the body (the edges that carry it on with the same tangent). Default `null` (not picked). |
| `control` | [ProfileControl](#profilecontrol) |  | yes | How the profile turns along the center curve. |
| `reference` | [Reference](#reference) or `null` |  | no | The pulling direction (a plane, a planar face, a straight edge or line) or the reference surface (a face or a plane); `null` with `KeepAngle`. |
| `move_profile` | boolean |  | yes | Move profile to path: the profile is carried to the start of the center curve, its plane square to the tangent there. Otherwise the profile plane must cross the center curve. |
| `merge_ends` | boolean |  | yes | Merge ends: the open ends are carried on along their tangents up to the material (a rib) or out of it (a slot). |
| `thick` | boolean |  | yes | Thick Profile: the profile's curves are thickened, so an open profile can be used. |
| `thickness1` | number | mm | yes | With `thick`, the thickness to the left of the profile's travel; with `neutral`, the whole thickness, half on each side (parameter `Thickness1`). |
| `thickness2` | number | mm | yes | With `thick`, the thickness to the right of the profile's travel; unused with `neutral` (parameter `Thickness2`). |
| `neutral` | boolean |  | yes | Neutral Fiber: the thickness is symmetric about the profile. |
| `profile` | [ProfileSource](#profilesource) |  | no | What of `sketch` is the profile, or a face or curve in its place (`sketch` is then the feature that made it). Absent for the whole sketch. |
| `twist` | number | rad | no | The turn of the profile about the center curve over its whole length, right-handed along the travel (parameter `Twist`). Default 0. |
| `more` | [RibMore](#ribmore) |  | no | Corners, a path of points, a section without a sketch and what else is chosen. Absent: a sweep of a drawn profile along a curve without corners. |

#### RibMore

What a rib or slot has beside its everyday values (docs/design/tubes.md).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `corner` | [PathCorner](#pathcorner) |  | no | What becomes of corners between two lines of the path. Absent: a path with corners is refused. |
| `points` | array of `[x, y, z]` |  | no | The path as points (mm), joined by lines; used while `center` is `null`. Points nearer than 0.001 mm to the one before and points on a straight line are left out. Absent: none. |
| `closed` | boolean |  | no | The path of `points` goes back to the first one. Default `false`. |
| `section` | [BarSection](#barsection) |  | no | The section in place of a drawn profile; `sketch` (0) and `profile` are then unused. It stands square to the path at its start. Its faces are `Side` 1, 2, ... for the outer outline and `Side` 101, 102, ... for the inner one, counted from the lower side against the clock; those of `Stock` are counted through. Absent: the profile is drawn. |
| `turn` | number | rad | no | The turn of `section` about the path (parameter `StartAngle`): at 0 its height points up (z), on a vertical path along y. Default 0. |
| `end_size` | number |  | no | The size of the profile at the end of an open path against that at its start, greater than 0; it changes evenly with the length, about the path (parameter `EndSize`). Not with mitred corners. Absent: 1. |
| `guide` | [Reference](#reference) |  | no | A curve, as `center`, that leads the size and the turn: in every section the profile is as large, against the start, as the curve is far from the path, and keeps its angle to it. In place of `end_size` and `control`. |
| `longer` | array of number |  | no | How much longer the path is at its start and at its end, along the tangents there (mm, two numbers; parameters `LongerAtStart`, `LongerAtEnd`); negative: shorter, on a line or an arc. Default `[0, 0]`. |
| `hollow` | [Hollow](#hollow) |  | no | Whether the hollow of the profile opens the body a rib meets. Default `Closed`. |

#### PathCorner

What becomes of a corner between two lines of a path.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Mitre` | `"Mitre"` | Both legs are cut by the plane at half the angle and meet in one outline. |
| `Round` | `{"Round": {...}}`, members below | An arc that touches both legs. |
| `Segments` | `{"Segments": {...}}`, members below | Several mitres round an arc. |

Members of `Round`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `radius` | number | mm | yes | The radius of the path, greater than 0 (parameter `BendRadius`). |

Members of `Segments`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `radius` | number | mm | yes | The radius of the arc the pieces touch, greater than 0 (parameter `BendRadius`). |
| `cuts` | integer >= 0 |  | yes | How many equal corners it has, 1 or more (parameter `Cuts`). |

#### BarSection

The section of a tube or bar, its middle on the path.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Round` | `{"Round": {...}}`, members below | A circle, or two. |
| `Rectangle` | `{"Rectangle": {...}}`, members below | A rectangle, or two. |
| `Stock` | `{"Stock": {...}}`, members below | A size of the standard library. |

Members of `Round`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `outer` | number | mm | yes | The outer diameter, greater than 0 (parameter `OuterDiameter`). |
| `inner` | number | mm | yes | The inner diameter, less than the outer one; 0: a full bar (parameter `InnerDiameter`). |

Members of `Rectangle`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `width` | number | mm | yes | The width, greater than 0 (parameter `Width`). |
| `height` | number | mm | yes | The height, greater than 0 (parameter `Height`). |
| `wall` | number | mm | yes | The wall, less than half the smaller side; 0: a full bar (parameter `Wall`). |
| `radius` | number | mm | yes | The radius of the outer corners, at most half the smaller side; the inner ones have it less the wall (parameter `CornerRadius`). |

Members of `Stock`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `family` | string |  | yes | The family of steel profiles in the standard library, such as `tube_round`. |
| `size` | string |  | yes | Its size, such as `48.3x3.2`. |

#### Hollow

Whether the hollow of a tube goes on through the body it meets.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Closed` | `"Closed"` | It ends where the body begins. |
| `FirstWall` | `"FirstWall"` | It goes through the first wall at each end: the one the end touches, or with `merge_ends` the one it was carried on to. |
| `Through` | `"Through"` | It goes through everything ahead of each end. |

#### ProfileControl

How the profile of a rib or slot turns along its center curve.

| Alternative | JSON form | Meaning |
|---|---|---|
| `KeepAngle` | `"KeepAngle"` | The profile keeps its angle to the tangent of the center curve (a rotation-minimizing frame). |
| `PullingDirection` | `"PullingDirection"` | The profile keeps its angle to the pulling direction `reference`. |
| `ReferenceSurface` | `"ReferenceSurface"` | The profile keeps its angle to the normal of the surface `reference`. |

#### MultiSections

A multi-sections solid or a removed multi-sections solid: a solid through two or more closed planar sections, in order, bounded by the skin through them and the planar caps of the first and the last section, added to the body (`MultiSections`) or removed from it (`RemovedMultiSections`). The sections are lined up: each runs the same way round about the direction from the first section to the last, and the closing points are matched (the explicit ones kept, the others chosen at the corner or point lined up with the neighbour's). A solid whose skin would twist through itself is refused. Its faces are `Side` (element: the segment, 1, 2, ... from the closing point; a segment runs between two rows through corners of the sections), `StartCap` and `EndCap` (element 0, the caps of the first and the last section). Faces a boolean splits are numbered as pieces.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sections` | array of [MultiSection](#multisection) |  | yes | The sections, in order; two or more make a solid. |
| `coupling` | [SectionCoupling](#sectioncoupling) |  | yes | How the sections are coupled. |
| `guides` | array of [Reference](#reference) |  | yes | Guide curves (sketches, sketch elements or edges). Each crosses every section. |
| `spine` | [Reference](#reference) or `null` |  | no | The spine (a sketch, a sketch element or an edge); `null`: computed. Default `null`. |
| `relimit_start` | boolean |  | yes | Relimited on the start section; matters only with guides or a spine. |
| `relimit_end` | boolean |  | yes | Relimited on the end section. |
| `smooth_angular` | boolean |  | yes | Smooth parameters: angular correction on: corners of the guides and the spine that turn less than `angular_correction` are smoothed, sharper ones stay. |
| `angular_correction` | number | rad | yes | The angular correction of the smoothing (parameter `AngularCorrection`). |
| `smooth_deviation` | boolean |  | yes | Smooth parameters: deviation on: the guides and the spine are smoothed within `deviation`; by the angular correction alone within 0.01 mm. |
| `deviation` | number | mm | yes | The deviation of the smoothing (parameter `Deviation`). |

#### MultiSection

One section of a `MultiSections`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `profile` | [Reference](#reference) |  | yes | A sketch (`Plane` with the sketch's id: its one closed profile, no holes) or a planar face of the body before the feature (`Sub`: its outer boundary). |
| `closing` | integer >= 0 or `null` |  | no | The closing point: the start of curve `closing` (from 0) of the section, counted along its boundary in the order it is lined up; `null`: chosen automatically. Default `null`. |
| `reversed` | boolean |  | yes | The section runs the other way round than the automatic direction. All the sections reversed give the same solid; only some of them is refused. |
| `tangent` | [Reference](#reference) or `null` |  | no | A face of the body (a plane, a cylinder or an extruded surface) the solid leaves tangent to at this section; the first and the last section only. Default `null`. |

#### SectionCoupling

How the sections of a `MultiSections` are coupled.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Ratio` | `"Ratio"` | Spread over each other by curve length; the sections may have different vertex counts. |
| `Tangency` | `"Tangency"` | The points where the tangent of a section breaks are coupled; every section needs as many. |
| `TangencyCurvature` | `"TangencyCurvature"` | Corners and places where only the curvature jumps are paired by where they are and how far they turn; one without a partner in every section is not coupled. |
| `Vertices` | `"Vertices"` | Every vertex is coupled; every section needs as many curves. |

#### Extract

An extract: the faces, edges or vertices it names, copied at every update from the result that holds them (a body's solid, or another extract's result) into a body of its own: faces make a sheet (the faces in the order given, with the edges they share), edges a wire, vertices a point body. All elements are of one kind and lie in one result. Its faces are `Extracted` (element: 1 + the index of the element the face copies); a wire's edges and a point body's vertices carry the same name, and edges and vertices are named by the faces, curves or points around them as usual. The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `elements` | array of [Reference](#reference) |  | yes | The elements: `Sub` references (faces, edges or vertices by topological name), all of one kind and of one result. |
| `propagation` | [WireframePropagation](#wireframepropagation) |  | no | What else is copied at every update: `Point` (edges or faces connected to the elements), `Tangent` (those continuing them tangentially, within `angle`). Absent: `None`, the elements only. |
| `complement` | boolean |  | no | Everything of the result but those elements, of their kind. Default `false`. |
| `angle` | number | rad | no | `Tangent`: edges or faces turning by at most this continue each other; at most a quarter turn (parameter `TangencyAngle`). Absent: 0.5 degree. |

#### WireframePropagation

How far a Boundary or an Extract goes from what was picked.

| Alternative | JSON form | Meaning |
|---|---|---|
| `None` | `"None"` | Only what was picked. |
| `Point` | `"Point"` | On through connected elements (point continuity). |
| `Tangent` | `"Tangent"` | On while they continue tangentially (within 0.5 degree). |
| `Complete` | `"Complete"` | The whole free boundary (Boundary only). |

#### CircleMode

How a Circle is defined.

| Alternative | JSON form | Meaning |
|---|---|---|
| `CenterRadius` | `"CenterRadius"` | `center`, `support` and `radius`. |
| `CenterPoint` | `"CenterPoint"` | `center`, `support` and the point in `points` the circle passes through. |
| `ThreePoints` | `"ThreePoints"` | The three `points`; an arc runs from the first through the second to the third. |
| `TwoElements` | `"TwoElements"` | Touching the two `elements`, with `radius`. |
| `ThreeElements` | `"ThreeElements"` | Touching the three `elements`. |
| `CenterElement` | `"CenterElement"` | About `center`, touching the one in `elements`. |

#### WireCircle

A circle or arc in space. Its result is a wire of one curve, element 1 (`Extracted`). The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `mode` | [CircleMode](#circlemode) |  | yes | The circle type. |
| `center` | [Reference](#reference) |  | no | The centre: a point (centre types). |
| `support` | [Reference](#reference) |  | no | The support: a plane or planar face; the circle lies parallel to it through the centre (centre types). |
| `points` | array of [Reference](#reference) |  | no | The point it passes through (`CenterPoint`) or its three points (`ThreePoints`). Absent: none. |
| `radius` | number | mm | yes | The radius (`CenterRadius`; parameter `Radius`). |
| `whole` | boolean |  | yes | A whole circle; otherwise an arc. |
| `start` | number | rad | yes | The arc's start angle in the support plane from its first axis (`CenterPoint`: from the point); parameter `StartAngle`. |
| `end` | number | rad | yes | The arc's end angle; parameter `EndAngle`. |
| `elements` | array of [Reference](#reference) |  | no | The curves the circle is tangent to and the points it goes through (the types with elements); an arc runs from the first to the last. Absent: none. |
| `solution` | integer |  | no | Which of the circles that touch the elements, from 0; counted round when there are fewer. Default 0. |
| `other_part` | boolean |  | no | An arc between two touching points: the rest of the circle instead. Default false. |

#### Polyline

A polyline through points in order, with an arc of `radius` tangent to both runs at every corner. Its result is a wire whose edges are elements 1, 2, ... in order. The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `points` | array of [Reference](#reference) |  | yes | The points, two or more. |
| `radius` | number | mm | yes | The corner radius; 0: sharp corners (parameter `Radius`). |
| `closed` | boolean |  | yes | A run from the last point back to the first. |
| `corners` | array of [CornerRadius](#cornerradius) |  | no | Corners with a radius of their own; the others take `radius`. Absent: none. |

#### CornerRadius

The radius at one corner of a polyline.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `point` | integer |  | yes | The corner's point: its index in `points`, from 0. A first or last point of an open polyline has no corner; an index past the points is ignored. |
| `radius` | number | mm | yes | The radius there; 0: a sharp corner. |

#### Intersection

The intersection of two elements: surfaces (a geometry feature's sheet or a body's skin, by `Plane` reference to the feature; a face; a plane) give curves trimmed to the faces, or points where they only touch; a curve (a wire, an edge, a line, a sketch) and a surface give points. Its result is a wire or a point body. The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [Reference](#reference) |  | yes | The first element. |
| `second` | [Reference](#reference) |  | yes | The second element. |
| `extend_first` | boolean |  | no | The first element is taken as endless: one straight line, or a surface carried on past its borders. Default false. |
| `extend_second` | boolean |  | no | The same for the second element. Default false. |
| `passing` | boolean |  | no | Two straight lines that pass each other without meeting give the middle of the shortest way between them. Default false. |
| `area` | boolean |  | no | Of a body (a `Plane` reference to it) and a surface, plane or planar face: the part of that one inside the body, a sheet, in place of its outline. Default false. |

#### Projection

Points or curves projected onto a support, normal to it or along a direction; onto a plane the image is exact, onto other faces a B-spline within 0.0001 mm. Its result is a wire or a point body. The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `projected` | array of [Reference](#reference) |  | yes | The points or curves (not both). |
| `support` | [Reference](#reference) |  | yes | The support: a surface, a face or a plane. |
| `direction` | [Reference](#reference) |  | no | Along this direction (a line, an edge, a plane's normal, an axis). Absent: normal to the support. |
| `nearest` | boolean |  | no | Of several runs a curve gives only the one nearest it. Default false. |
| `smooth` | number | mm | no | Corners of the projected curves are taken out within this; 0: they stay (parameter `Deviation`). Default 0. |
| `smooth_curvature` | boolean |  | no | With `smooth`: jumps of curvature are taken out too. Default false. |

#### Boundary

The free boundary of a sheet as a wire. The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `from` | [Reference](#reference) |  | yes | The sheet (a `Plane` reference to the feature, or one of its faces: the complete boundary), or a free edge to start from. |
| `propagation` | [WireframePropagation](#wireframepropagation) |  | yes | From an edge: `None` (the edge), `Point` (the connected boundary), `Tangent` (while tangent), `Complete` (all of it). |
| `limits` | array of [Reference](#reference) |  | no | Up to two points: only the part of the boundary between their feet on it (one point: up to it, on an open boundary). Absent: all of it. |
| `other_part` | boolean |  | no | The other part of the boundary. Default `false`. |

#### Join

A Join: sheets sewn along the boundary edges they share (edges meeting over part of their length are split first), or wires joined end to end, into one sheet or wire oriented like the first element. Its faces (a wire's edges) are those of the elements, copied by the Join with the element's place as copy number. The feature lies in a geometrical set and its elements are hidden when it is made.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `elements` | array of [Reference](#reference) |  | yes | The sheets or wires, `Plane` references to geometry features, in order. |
| `connexity` | boolean |  | yes | Refuse a result in several pieces (Check connexity). |
| `tangency` | boolean |  | yes | Refuse sharp edges where the elements meet, beyond 0.5 degree (Check tangency). |
| `distance` | number | mm | yes | The merging distance: elements closer than this are joined; above 0, at most 0.1 (parameter `MergingDistance`). |
| `simplify` | boolean |  | no | Simplify the result: faces on one plane facing the same side that meet along an edge become one face, and straight edges end to end on one line become one edge; the merged face keeps the name of the first of its faces. Absent: false. Curves are not simplified. |
| `simplify_curved` | boolean |  | no | With `simplify`: curved faces on one surface become one too; closed round it, the last edge between them is its seam. Absent: true. |
| `left_out` | array of [Reference](#reference) |  | no | Faces of the surfaces (edges of the curves) among the elements that are left out of the result. Absent: none. |
| `angle` | number | rad | no | What Check tangency still takes as tangent. Absent: 0.5 degree. |

#### Healing

A Healing: sheets whose free edges come within the merging distance of each other but not within the kernel tolerance are moved onto each other and sewn into one sheet oriented like the first element. Vertices closer than the distance meet at their mean, edges along each other become their mean curve, and a face that no longer holds its edges gets a new surface through them (a plane, or the surface of a Fill of its outline, with the edges of its holes laid onto it); an edge others run along only in part is cut at their corners; no face moves by more than the distance. Its faces are those of the elements, copied with the element's place as copy number, as a Join's are. The elements are hidden when it is made.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `elements` | array of [Reference](#reference) |  | yes | The sheets, `Plane` references to geometry features, in order. |
| `distance` | number | mm | yes | The merging distance: gaps up to this are closed; above 0, at most 0.1 (parameter `MergingDistance`). |
| `distance_objective` | number | mm | no | Gaps up to this are closed but not named in the report; the result is exact whatever it is (parameter `DistanceObjective`). Default 0. |
| `partial` | boolean |  | no | Gaps along part of an edge are closed wherever they are; false: only where the elements cannot be healed otherwise. Default true. |
| `continuity` | [HealContinuity](#healcontinuity) |  | no | How far it goes. Default `Point`. |
| `tangency_angle` | number | rad | no | `Tangent`: edges up to this angle are made tangent, sharper ones stay (parameter `TangencyAngle`). Default 0.5 degree. |
| `tangency_objective` | number | rad | no | `Tangent`: edges under this angle count as tangent (parameter `TangencyObjective`). Default 0.05 degree. |
| `sharp` | array of [Reference](#reference) |  | no | Edges of the elements that stay sharp. Default empty. |
| `frozen` | array of [Reference](#reference) |  | no | Those of `elements` that keep shape and place; the others come to them. Default empty. |
| `clean` | boolean |  | no | Faces that lie on another one and slivers no wider than the merging distance are left out first. Default false. |

#### HealContinuity

How far a Healing goes.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Point` | `"Point"` | The gaps are closed. |
| `Tangent` | `"Tangent"` | Edges under the tangency angle are made tangent too: the untrimmed free-form faces beside them bend by up to 0.1 mm; planes, other exact faces, trimmed and frozen faces keep their shape. |

#### Invert

Invert Orientation: a sheet turned over, its faces copied by the feature, or a wire run the other way (its edges in the other order, each reversed, keeping its name). The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | [Reference](#reference) |  | yes | The sheet or wire, a `Plane` reference to a geometry feature, a sketch, a reference line. |

#### Disassemble

One piece of a sheet or wire. The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | [Reference](#reference) |  | yes | The sheet or wire, a `Plane` reference to a geometry feature. |
| `cells` | boolean |  | yes | Every face or edge apart (All Cells); false: connected pieces (Domains Only). |
| `index` | integer >= 0 |  | yes | Which piece, from 0, in the order of their first face or edge. |

#### Moved

A sheet or wire moved into a result of its own, its faces copied by the feature. The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | [Reference](#reference) |  | yes | The sheet or wire, a `Plane` reference to a geometry feature. |
| `motion` | [Motion](#motion) |  | yes | How it moves. |

#### Motion

How a `Moved` feature moves its element: the data of a Part Design transformation.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Translation` | `{"Translation": ...}`, value: [Translation](#translation) | Translate. |
| `Rotation` | `{"Rotation": ...}`, value: [Rotation](#rotation) | Rotate. |
| `Symmetry` | `{"Symmetry": ...}`, value: [Symmetry](#symmetry) | Symmetry. |
| `Scaling` | `{"Scaling": ...}`, value: [Scaling](#scaling) | Scaling. |

#### SurfaceExtrude

A surface extrusion: the standard curves of a sketch, cut into chains open or closed (a point where three curves end is refused), each swept along the direction between two lengths into faces of one sheet; a closed chain gives a tube without caps. Faces are `Side` of the sketch element that swept them (pieces numbered when a whole circle swept obliquely gives two). The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 |  | no | Id of the sketch whose curves are swept. Absent with `curves`. |
| `curves` | array of [Reference](#reference) |  | no | Curves swept in place of a sketch's: edges, sketch elements, whole sketches, curves and boundaries; faces are then `Side` of the number of the curve (1, 2, ...). Without a direction they are swept square to the plane they lie in. Default empty. |
| `first` | number | mm | yes | Limit 1: the length along the direction (parameter `FirstLimit\Length`). |
| `second` | number | mm | yes | Limit 2: the length against the direction (parameter `SecondLimit\Length`); `first + second` is greater than 0, either may be negative. |
| `reversed` | boolean |  | yes | Reverse Direction: the direction is turned round. |
| `mirrored` | boolean |  | no | Mirrored Extent: `first` on both sides, `second` unused. Default `false`. |
| `direction` | [Reference](#reference) |  | no | The direction: a reference line, a sketch line, a straight edge, a plane or planar face (its normal), or an axis; not in the sketch plane. Absent: the sketch normal. |
| `up_to` | [Reference](#reference) |  | no | Limit 1 ends at this plane, planar face or surface in place of its length. Absent: the length. |
| `up_to_second` | [Reference](#reference) |  | no | Limit 2 likewise. |

#### Split

Split of Part Design: the solid of the body cut by `cutter`, the side its normal points to kept unless `other_side`. The faces that close the solid are the cutter's.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `cutter` | [Reference](#reference) or `null` |  | no | The cutting element: a plane (an origin plane or a reference plane, `Plane`), a planar face (`Sub`) or a whole surface (`Plane` of a geometry feature). `null` until one is picked. |
| `other_side` | boolean |  | yes | `true`: keep the side the cutter's normal points away from. |
| `more` | array of [SplitTool](#splittool) |  | no | More cutting elements, each cutting what the others leave. Absent: none. |
| `all` | boolean |  | no | `true`: every piece is kept, each in a body of its own that begins with a `Piece`; the body of the split keeps the piece on the kept side of every cutting element. Absent: only that one is kept. |
| `gap` | number | mm | no | With `all`: the width the cut takes away, half on each side of the cutting elements, which are then planes; 0 or more (parameter `Gap`). Absent: 0. |
| `bodies` | array of array of integer >= 0 |  | no | The keys (see `Piece`, `behind`) of the pieces that were given a body, also of those whose body was deleted since. Absent: none. |

#### SplitTool

A cutting element of a split beside the first one.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its number in this split, greater than 0 (the first cutting element, `cutter`, is 0); it stays while others come and go. |
| `cutter` | [Reference](#reference) |  | yes | The cutting element, as `cutter` of the split. |
| `other_side` | boolean |  | yes | `true`: the body of the split keeps the side its normal points away from. |

#### Piece

What the body of a piece begins with: one of the results of a feature that makes several bodies.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `of` | integer >= 0 |  | yes | The id of the feature that made it: a split, the mould halves or a `Frame`. |
| `behind` | array of integer >= 0 |  | yes | Of a frame: the key of the bar or plate (see `BarFrame`). Of a split: the numbers of the cutting elements the piece lies behind (on the side their normals point away from), ascending; empty: in front of all. The core of a mould: `[0]`. |

#### MouldHalves

Mould Halves: a block around a body that is scaled for the shrinkage, parted and emptied. The cavity, which goes off along the pull, begins its body with this; the core is the `Piece` of it behind `0`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `body` | integer >= 0 or `null` |  | yes | The id of the body to be moulded; it stays as it is. `null`: the feature fails. |
| `pull` | [Reference](#reference) |  | no | The way the cavity goes off: a line, an edge, an axis or a plane (its normal). Absent: z. |
| `reversed` | boolean |  | no | The other way. Absent: `false`. |
| `shrinkage` | array of number | % | yes | Three values: the shrinkage along x, y and z of the part, in percent (parameters `Shrinkage X`, `Shrinkage Y`, `Shrinkage Z`). |
| `times` | boolean |  | no | `true`: the mould is the part times one more than the shrinkage. Absent: the part divided by one less. |
| `walls` | [MouldWalls](#mouldwalls) |  | no | Which half makes the walls along the pull. Absent: `Core`. |
| `height` | number | mm | no | With `Height`: of the parting line along the pull from the zero of the part, in the scaled part (parameter `Height`). Absent: 0. |
| `surface` | [Reference](#reference) |  | no | A surface or plane through the whole block that parts it; it is scaled with the part. Absent: a flat face. |
| `round` | boolean |  | no | A round block. Absent: a box. |
| `side` | number | mm | yes | The block beyond the part at the sides, more than 0 (parameter `Side`). |
| `above` | number | mm | yes | Likewise along the pull (parameter `Above`). |
| `below` | number | mm | yes | Likewise against the pull (parameter `Below`). |

#### MouldWalls

Which half of a mould makes the walls along the pull.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Core` | `"Core"` | The core: the line runs along their upper end. |
| `Cavity` | `"Cavity"` | The cavity: along their lower end. |
| `Height` | `"Height"` | Both, parted at `height`. |

#### ThickSurface

Thick Surface: a surface thickened by `first` along its normal and `second` against it (swapped by `flip`), the solid added to the body. Planar faces and cylindrical faces of an extrusion only.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | number | mm | yes | First offset, along the surface's normal (parameter `First`). Default 1. |
| `second` | number | mm | yes | Second offset, against the normal (parameter `Second`). Default 0. |
| `surface` | [Reference](#reference) or `null` |  | no | The whole surface (`Plane` of a geometry feature). `null` until one is picked. |
| `flip` | boolean |  | yes | `true`: the first offset goes against the normal. |
| `others` | array of [FaceOffsets](#faceoffsets) |  | no | Faces of the surface with offsets of their own, in the order they were picked. Default empty. |
| `corners` | [WallCorners](#wallcorners) |  | no | How the outer side of an edge between two faces is closed. Absent: `Open`. |

#### WallCorners

The outer corners of a thickened surface.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Open` | `"Open"` | A notch between the slabs of the two faces. |
| `Mitred` | `"Mitred"` | The moved faces run on until they meet; a corner sharper than 60 degrees is rounded. |
| `Round` | `"Round"` | A round about the edge, as large as the thickness; mitred where two thicknesses meet. |

#### FaceOffsets

A face of a Thick Surface with offsets of its own, directed as the feature's.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `face` | [FaceName](#facename) |  | yes | The face, by its name in the surface. |
| `first` | number | mm | yes | Its first offset (parameter `Face.<n>\First`). |
| `second` | number | mm | yes | Its second offset (parameter `Face.<n>\Second`). |

#### CloseSurface

Close Surface: the solid a surface bounds, added to the body. A surface whose free boundaries are planar is capped there first.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `surface` | [Reference](#reference) or `null` |  | no | The whole surface (`Plane` of a geometry feature). `null` until one is picked. |

#### SurfaceSplit

Split of Surface Design: `element` cut by `cutter`. A surface keeps the side the cutter's normal points to unless `other_side`; a curve cut by a plane keeps the side opposite its normal, by a surface the piece that holds its start, unless `other_side`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | [Reference](#reference) or `null` |  | no | The whole surface or curve cut (`Plane` of a geometry feature, or a sketch). `null` until one is picked. |
| `cutter` | [Reference](#reference) or `null` |  | no | The cutting element: a plane, a planar face or a whole surface; for a surface also curves on it, for a curve also curves and points. `null` until one is picked. |
| `other_side` | boolean |  | yes | `true`: keep the other side. |
| `more` | array of [SplitCut](#splitcut) |  | no | More cutting elements after `cutter`: what the cuts before kept is cut by each in turn, each keeping its own side. Absent: none. |
| `as_it_is` | boolean |  | no | The cutting surfaces cut as they are. Default `false`: one that parts nothing off is carried on past its border, tangent, until it does; a curve that ends inside the surface runs on straight over it to the border. |
| `pieces` | array of [SplitPiece](#splitpiece) |  | no | The pieces kept, chosen one by one; the sides then have no say. A result of several pieces is sewn where they meet. Absent: none, the sides decide. |

#### SplitCut

A cutting element of a Split after the first, with its side.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `cutter` | [Reference](#reference) |  | yes | A plane, a planar face, a whole surface, or (cutting a curve) a point or a curve. |
| `other_side` | boolean |  | yes | `true`: keep the other side of this cutting element. |

#### SplitPiece

A piece a Split keeps: a part of the element that hangs together over edges no cut made.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sides` | array of boolean |  | yes | For `cutter` and each of `more` whether the piece lies on its other side. For a curve cut by curves or points: `false` for the piece at its start. |
| `at` | `[x, y, z]` | mm | yes | A point of the piece: of several pieces on the same sides the nearest one is meant. |

#### Trim

Trim: `first` cut by `second` and `second` by `first`, each keeping the side the other's normal points to unless its `other_*` flag, the kept pieces joined into one surface.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [Reference](#reference) or `null` |  | no | The first whole surface. `null` until one is picked. |
| `second` | [Reference](#reference) or `null` |  | no | The second whole surface. `null` until one is picked. |
| `other_first` | boolean |  | yes | `true`: the first keeps the other side of the second. |
| `other_second` | boolean |  | yes | `true`: the second keeps the other side of the first. |
| `more` | array of [TrimNext](#trimnext) |  | no | The elements after the second, in order. Absent: none. |
| `pieces` | array of [TrimPiece](#trimpiece) |  | no | Of curves: the pieces between their crossings that are kept, chosen one by one; the sides then have no say. Absent: none. |

#### TrimNext

An element after the second one of a Trim: it and what the elements before it have made are cut by each other.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | [Reference](#reference) |  | yes | The whole surface or curve. |
| `other_side` | boolean |  | no | It keeps its other side. Default false. |
| `other_before` | boolean |  | no | What the elements before it made keeps its other side. Default false. |

#### TrimPiece

A piece of a curve of a Trim between two crossings. Curves are numbered from 0: `first`, `second`, then `more`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | integer >= 0 |  | yes | The curve it is a piece of. |
| `from` | integer >= 0 |  | no | The curve that crosses at its start. Absent: it begins where its curve does. |
| `to` | integer >= 0 |  | no | The curve that crosses at its end. Absent: it ends where its curve does. |
| `nth` | integer >= 0 |  | no | Which of the pieces between the same two, from 0 along the curve. Absent: 0. |

#### DatumSolid

An imported dead solid: a B-rep that is not parametric, added to the body as a tool. Its faces are `Imported` (element: 1 + the face's index in `solid`).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `source` | string |  | no | The name of the file it came from (no folders). Absent when unknown. |
| `solid` | [StoredSolid](#storedsolid) |  | yes | The solid. |
| `link` | [ResultLink](#resultlink) |  | no | Paste Special As Result With Link: the body of another part whose result this solid is; while both documents are open the solid follows it. Absent: no link (an import, As Result, or an isolated copy). |

#### DatumShape

An imported surface, curves or points, not parametric, in a geometrical set. Its faces (of curves the edges, of points the vertices) are `Imported` (element: 1 + the index in `shape`).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `source` | string |  | no | The name of the file it came from (no folders). Absent when unknown. |
| `shape` | [StoredSolid](#storedsolid) |  | yes | The shape, with no `lumps`: faces in `shells` are a surface, whose edges at its border are used once; edges without faces are curves; vertices alone are points. |
| `link` | [ExternalLink](#externallink) |  | no | The edge or face of another component it is a copy of (design in context); it follows its source. Absent: an import, or an isolated copy. |

#### ResultLink

Where a linked result (Paste Special As Result With Link) comes from: a body of another part document.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `document` | string |  | yes | The permanent id of the source part document. |
| `feature` | integer >= 0 |  | yes | The source body. |

#### StoredSolid

A B-rep solid as the kernel holds it: vertices, edges on curves, faces on surfaces bounded by loops of co-edges, shells and lumps. Every edge is used twice, in opposite senses; the material is on the left of each co-edge seen from outside; a periodic face that wraps has a seam edge. Lengths in mm. A reader checks it when it builds the solid and refuses a damaged one (`err_datum_solid_invalid`).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `vertices` | array of `[x, y, z]` |  | yes | The vertices (mm). |
| `edges` | array of [StoredEdge](#storededge) |  | yes | The edges. |
| `faces` | array of [StoredFace](#storedface) |  | yes | The faces. |
| `shells` | array of array of integer >= 0 |  | yes | Each shell: the indices of its faces. |
| `lumps` | array of array of integer >= 0 |  | yes | Each lump: the indices of its shells, the outer shell first, then its voids. |

#### StoredEdge

An edge of a stored solid.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curve` | [StoredCurve](#storedcurve) |  | yes | The curve it lies on. |
| `range` | `[x, y]` |  | yes | `[t0, t1]`: the parameters of its start and end on the curve (a line's parameter is the distance from its origin in mm; a circle's and an ellipse's the angle in radians from `x`). |
| `vertices` | array of integer >= 0 |  | yes | `[start, end]`: vertex indices. |
| `seam` | boolean |  | no | `true`: the seam of a periodic face (used twice by that face). Default `false`. |
| `gap` | number |  | no | How far the edge may lie off its faces and its vertices (mm), where the file it came from has them apart. Default 0: they meet within the modelling tolerance. |

#### StoredCurve

The curve of a stored edge.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Line` | `{"Line": {...}}`, members below | A straight line through `origin`. |
| `Circle` | `{"Circle": {...}}`, members below | A circle. |
| `Ellipse` | `{"Ellipse": {...}}`, members below | An ellipse. |
| `Bspline` | `{"Bspline": {...}}`, members below | A (rational) B-spline curve. |

Members of `Line`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `origin` | `[x, y, z]` |  | yes | A point of the line (mm). |
| `dir` | `[x, y, z]` |  | yes | Unit direction. |

Members of `Circle`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | `[x, y, z]` |  | yes | The centre (mm). |
| `x` | `[x, y, z]` |  | yes | Unit vector to the point of angle 0. |
| `y` | `[x, y, z]` |  | yes | Unit vector to the point of angle pi/2; the axis is `x` cross `y`. |
| `radius` | number | mm | yes | The radius. |

Members of `Ellipse`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | `[x, y, z]` |  | yes | The centre (mm). |
| `x` | `[x, y, z]` |  | yes | Unit vector along the major axis. |
| `y` | `[x, y, z]` |  | yes | Unit vector along the minor axis. |
| `a` | number | mm | yes | The semi-axis along `x`. |
| `b` | number | mm | yes | The semi-axis along `y`. |

Members of `Bspline`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `degree` | integer >= 0 |  | yes | The degree, 1 or more. |
| `knots` | array of number |  | yes | The knot vector, non-decreasing, `points` + `degree` + 1 values. Clamped: the end knots `degree` + 1 times; periodic: the period's pattern repeated. |
| `points` | array of `[x, y, z]` |  | yes | The control points (mm). Periodic: the last `degree` repeat the first `degree`. |
| `weights` | array of number |  | no | One positive weight per control point: a rational curve. Absent: all 1. |
| `periodic` | boolean |  | no | `true`: the curve is closed and smooth through its seam, in the full periodic form. Default `false` (clamped). |

#### StoredFace

A face of a stored solid.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `surface` | [StoredSurface](#storedsurface) |  | yes | The surface it lies on. |
| `reversed` | boolean |  | no | `true`: the outward normal is opposite the surface's normal. Default `false`. |
| `loops` | array of array of array of any JSON value |  | yes | Its boundary loops, the outer first; each loop is a list of co-edges `[edge, reversed]` (an edge index and `true` when the loop runs the edge from end to start). |

#### StoredSurface

The surface of a stored face. The normal of a cylinder, cone, sphere or torus points away from its axis or centre.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Plane` | `{"Plane": ...}`, value: [Plane](#plane) | A plane; its normal is `x` cross `y`. |
| `Cylinder` | `{"Cylinder": {...}}`, members below | A cylinder. |
| `Cone` | `{"Cone": {...}}`, members below | A cone. |
| `Sphere` | `{"Sphere": {...}}`, members below | A sphere. |
| `Torus` | `{"Torus": {...}}`, members below | A torus. |
| `Bspline` | `{"Bspline": {...}}`, members below | A (rational) tensor-product B-spline surface; its normal is `S_u` cross `S_v`. |

Members of `Cylinder`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `frame` | [Frame](#frame) |  | yes | The axis is the frame's z through its origin. |
| `radius` | number | mm | yes | The radius. |

Members of `Cone`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `frame` | [Frame](#frame) |  | yes | The axis is the frame's z through its origin. |
| `radius` | number | mm | yes | The radius in the plane of the origin. |
| `half_angle` | number | rad | yes | The angle between the axis and the cone's lines; the radius grows along +z. |

Members of `Sphere`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `frame` | [Frame](#frame) |  | yes | The centre is the frame's origin. |
| `radius` | number | mm | yes | The radius. |

Members of `Torus`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `frame` | [Frame](#frame) |  | yes | The axis is the frame's z through its origin. |
| `major` | number | mm | yes | The distance from the axis to the centre of the tube. |
| `minor` | number | mm | yes | The radius of the tube. |

Members of `Bspline`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `degree` | array of integer >= 0 |  | yes | `[u, v]`: the degree in each direction. |
| `knots` | array of array of number |  | yes | `[u, v]`: the knot vector of each direction, as for a curve. |
| `count` | array of integer >= 0 |  | yes | `[n_u, n_v]`: the number of control points along u and along v. |
| `points` | array of `[x, y, z]` |  | yes | The `n_u` x `n_v` control points row by row: point `i * n_v + j` is the i-th along u, the j-th along v (mm). |
| `weights` | array of number |  | no | One positive weight per control point, in the order of `points`: a rational surface. Absent: all 1. |
| `periodic` | array of boolean |  | no | `[u, v]`: which directions are periodic (closed with a smooth seam, full periodic form). Default `[false, false]`. |

#### Frame

A right-handed orthonormal frame: an origin and three unit axes, `z` = `x` cross `y`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `origin` | `[x, y, z]` | mm | yes | The origin. |
| `x` | `[x, y, z]` |  | yes | Unit x axis. |
| `y` | `[x, y, z]` |  | yes | Unit y axis. |
| `z` | `[x, y, z]` |  | yes | Unit z axis, `x` cross `y`. |

#### MeshBody

An imported triangle mesh: shown, picked as a whole, measured (volume and centre of gravity only when it is closed), part of a clash and of an export.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `unit` | [LengthUnit](#lengthunit) |  | no | The unit of the stored coordinates. Default `"mm"`. |
| `source` | string |  | no | The name of the file it came from (no folders). Absent when unknown. |
| `mesh` | [MeshData](#meshdata) |  | yes | The triangles. |

#### LengthUnit

The unit an imported mesh's numbers are in.

| Alternative | JSON form | Meaning |
|---|---|---|
| `mm` | `"mm"` | Millimetre. |
| `cm` | `"cm"` | Centimetre (10 mm). |
| `m` | `"m"` | Metre (1000 mm). |
| `inch` | `"inch"` | Inch (25.4 mm). |

#### MeshData

Triangles over shared vertices, counter-clockwise seen from outside.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `vertices` | array of `[x, y, z]` |  | yes | The vertices, in the mesh's unit. |
| `triangles` | array of array of integer >= 0 |  | yes | Each triangle: three vertex indices. |

#### GsdSphere

A sphere about the z axis of its axis system (the part's unless `axis_system` is given). Its result is a sheet of one face, `Side` of element 1. The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `center` | [Reference](#reference) |  | no | The centre: a point. |
| `radius` | number | mm | yes | The radius (parameter `Radius`). |
| `whole` | boolean |  | yes | The whole sphere; the angle limits are not used. |
| `parallel_start` | number | rad | yes | The lower parallel (latitude), in [-π/2, π/2]; parameter `ParallelStartAngle`. |
| `parallel_end` | number | rad | yes | The upper parallel, above the start; parameter `ParallelEndAngle`. |
| `meridian_start` | number | rad | yes | The first meridian (longitude about the axis from the x axis); parameter `MeridianStartAngle`. |
| `meridian_end` | number | rad | yes | The last meridian, above the start and at most a turn from it; parameter `MeridianEndAngle`. |
| `axis_system` | [Reference](#reference) |  | no | The axis system: an Axis System feature, or a part of one (or of the part origin) standing for it. Its z axis is the sphere's axis, its x axis meridian 0. Absent: the absolute axis system. |

#### GsdCylinder

A cylinder. Its result is a sheet of one face, `Side` of element 1, bounded by two circles. The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `point` | [Reference](#reference) |  | no | A point on the axis. |
| `direction` | [Reference](#reference) |  | no | The axis direction: a line, an edge, a plane (its normal), an axis. |
| `radius` | number | mm | yes | The radius (parameter `Radius`). |
| `first` | number | mm | yes | Length along the direction (parameter `Length1`). |
| `second` | number | mm | yes | Length against it (parameter `Length2`); not used when `mirrored`. |
| `mirrored` | boolean |  | yes | Mirrored extent: the second length is the first. |

#### GsdHelix

A helix, interpolated as a cubic B-spline through 48 points a turn. Its result is a wire of one edge, element 1 (`Extracted`). The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `start` | [Reference](#reference) |  | no | The starting point, off the axis; its distance from the axis is the radius. |
| `axis` | [Reference](#reference) |  | no | The axis: a line, a straight edge or an axis. |
| `pitch` | number | mm | yes | The rise per turn (parameter `Pitch`). |
| `height` | number | mm | yes | The rise in all, along the axis direction (parameter `Height`). |
| `clockwise` | boolean |  | yes | Clockwise about the axis direction; otherwise counterclockwise. |
| `start_angle` | number | rad | yes | The start turned about the axis (parameter `StartingAngle`). |
| `taper` | number | rad | yes | The taper angle, in [0, π/2) (parameter `TaperAngle`). |
| `inward` | boolean |  | yes | The taper shrinks the radius; otherwise it grows. |
| `kind` | [HelixType](#helixtype) |  | no | Which two of pitch, height and revolutions define the helix. Absent: `HeightPitch`. |
| `revolutions` | number |  | no | The turns, for `PitchRevolutions` and `HeightRevolutions` (parameter `Revolutions`). Absent: 10. |
| `end_pitch` | number |  | no | mm. The S type pitch law (`HeightPitch` only): the pitch runs from `pitch` at the start to this at the end along p(x) = pitch + (end_pitch - pitch)(3x² - 2x³), x the height fraction. Absent: a constant pitch. Parameter `EndPitch` when present. |
| `coils` | array of [HelixPart](#helixpart) |  | no | `Parts`: what the coil is made of, from the start on. Absent: none. |
| `profile` | [Reference](#reference) |  | no | `Parts`: a curve; its distance from the axis is the radius of the coil at every height, and the taper is not used. Absent: the radius is that of the starting point. |

#### HelixType

The two values a Helix is given by.

| Alternative | JSON form | Meaning |
|---|---|---|
| `HeightPitch` | `"HeightPitch"` | `height` and `pitch`; the revolutions follow. |
| `PitchRevolutions` | `"PitchRevolutions"` | `pitch` and `revolutions`; the height is their product. |
| `HeightRevolutions` | `"HeightRevolutions"` | `height` and `revolutions`; the pitch is their quotient. |
| `Parts` | `"Parts"` | `coils`; pitch, height, revolutions and `end_pitch` are not used. |

#### HelixPart

Some turns of a Helix. The pitch goes over from `pitch` to `pitch_end` along p(x) = pitch + (pitch_end - pitch)(3x² - 2x³), x the share of these turns.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `turns` | number |  | yes | How many (parameter `Part.<n>\Turns`, n from 1). |
| `pitch` | number | mm | yes | The rise per turn at their start (parameter `Part.<n>\Pitch`). |
| `pitch_end` | number | mm | yes | And at their end (parameter `Part.<n>\EndPitch`). |

#### GsdSpline

A 3D spline: a cubic B-spline through the points in order, chord-length parameters. Its result is a wire of one edge, element 1 (`Extracted`). The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `points` | array of [Reference](#reference) |  | yes | The points, two or more (three when `closed`). |
| `start_tangent` | [Reference](#reference) |  | no | The tangent direction at the first point: a line, an edge, a plane (its normal), an axis. |
| `end_tangent` | [Reference](#reference) |  | no | The tangent direction at the last point. |
| `closed` | boolean |  | yes | A closed (periodic) curve back to the first point; the tangents are not used. |
| `tangents` | array of [PointTangent](#pointtangent) |  | no | Tangent directions at inner points, by increasing point: the curve is made of cubic pieces between them, joined tangent through them. Absent: none. |
| `support` | [Reference](#reference) |  | no | The surface or plane the curve lies on: the spline through the points laid onto it, square to it. |
| `shapes` | array of [PointShape](#pointshape) |  | no | Tension and radius of curvature at points, by increasing point; not used when `closed`. The stretches between the points are then of degree 5. |
| `way` | [SplineWay](#splineway) |  | no | What the points are to the curve. Default `Through`. With another way the curve is open, and `tangents` and `shapes` are not used. |
| `degree` | integer >= 0 |  | no | `Control`: the degree, 1 to 7, at most one less than the points. Absent: 3. |
| `parameter` | number |  | no | `Conic` of three points: above 0 and below 1; 0.5 a parabola, below it an ellipse, above it a hyperbola (parameter `Parameter`). Absent: 0.5. |
| `start_as` | [SplineEnd](#splineend) |  | no | What `start_tangent` is. Default `Direction`. |
| `end_as` | [SplineEnd](#splineend) |  | no | What `end_tangent` is. Default `Direction`. |

#### SplineWay

What the points of a Spline are to its curve.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Through` | `"Through"` | The curve runs through them. |
| `Control` | `"Control"` | They are the control points of a B-spline curve with even knots; only the first and the last lie on it. |
| `Shortest` | `"Shortest"` | The curve joins them, one edge from each to the next, by the shortest way over the one face or plane `support`. |
| `Conic` | `"Conic"` | Three points: a conic arc from the first to the last whose end tangents meet in the second. Five points: the conic through them. |

#### SplineEnd

What the reference at an end of a Spline is.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Direction` | `"Direction"` | It gives a direction. |
| `Tangent` | `"Tangent"` | It is a curve that ends where the spline does; the spline goes on in its direction. |
| `Bend` | `"Bend"` | The same, and the spline has its curvature there. |

#### PointShape

What a Spline does at one of its points.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `point` | integer >= 0 |  | yes | The point, by its index in `points` (from 0). |
| `tension` | number |  | yes | Above 0; multiplies the length of the tangent there: 1 leaves the spline as it runs, more holds the direction longer. |
| `radius` | number |  | no | The radius of curvature there (mm), on the side the spline bends to. |

#### PointTangent

A tangent direction at an inner point of a Spline.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `point` | integer >= 0 |  | yes | The point, by its index in `points` (from 0; neither the first nor the last). |
| `direction` | [Reference](#reference) |  | yes | The direction: a line, an edge, a plane (its normal), an axis. |

#### GsdParallel

A Parallel Curve on a planar support: the curve's pieces moved sideways in the plane, lines staying lines and arcs arcs, others cubic B-splines through offset points; outside corners rounded by an arc of the distance or gone on until they meet (`sharp`), inside corners trimmed; or over curved faces, square to the curve. Its result is a wire. The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curve` | [Reference](#reference) |  | no | The curve: a wire result, an edge, a sketch or a sketch element, one chain on the support. |
| `support` | [Reference](#reference) |  | no | The support: a plane, a face or a surface; on curved faces the curve's points are moved across the faces square to it, geodesic or Euclidean. One face counts without its borders; over several what runs off them is left out. |
| `distance` | number | mm | yes | The offset, to the left of the curve seen from the support's normal (parameter `Offset`). |
| `reversed` | boolean |  | yes | The other side. |
| `geodesic` | boolean |  | yes | Geodesic parallel mode: the distance along the support (else Euclidean: the straight distance); the same on a plane. |
| `law` | [Reference](#reference) |  | no | A Law feature giving the offset over the curve's length; `distance` is then unused (planar supports). |
| `both_sides` | boolean |  | no | The curve on the other side too, in the same wire. Default false. |
| `sharp` | boolean |  | no | Corners outside a turn stay sharp instead of round. Default false. |
| `through` | [Reference](#reference) |  | no | A point the curve passes; `distance` and `reversed` are then unused. |

#### FormalKind

What the parameter `t` of a law is.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Angle` | `"Angle"` | An angle (radians); a law called by a curve runs a full turn. |
| `Real` | `"Real"` | A number; a law called by a curve runs from 0 to 1. |

#### LawValue

The value a formula of `t` reads of one document parameter, as last seen.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `param` | [ParamRef](#paramref) |  | yes | The parameter. |
| `value` | number |  | yes | Its value (mm, radians, or the number). |
| `kind` | [ParamKind](#paramkind) |  | yes | What it holds. |

#### LawExpr

A formula of the parameter `t`, stored like a relation's formula with `{u:0}` for `t`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `formula` | string |  | yes | The formula, references by id. |
| `values` | array of [LawValue](#lawvalue) |  | no | The values of the document parameters it reads. |

#### Law

A Knowledge Law.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `formal` | [FormalKind](#formalkind) |  | yes | What `t` is. |
| `output` | [ParamKind](#paramkind) |  | yes | What the law gives. |
| `body` | [LawExpr](#lawexpr) |  | yes | The formula. |
| `curves` | [LawCurves](#lawcurves) |  | no | The law is read from two curves, not from `body`: over 0 to 1 it runs along the first. |

#### LawCurves

The two curves of a Law: the value at a place of the line is the distance of the curve in the plane square to the line there, times `scale`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `reference` | [Reference](#reference) |  | no | The straight line, run from its start to its end. |
| `definition` | [Reference](#reference) |  | no | The curve. |
| `scale` | number |  | yes | The value per mm of distance: mm, degrees or a number, as `output` says (parameter `Scaling`). |

#### RepetitionMode

How a Points Repetition places its points.

| Alternative | JSON form | Meaning |
|---|---|---|
| `OnCurve` | `"OnCurve"` | Evenly along a curve. |
| `Formula` | `"Formula"` | From formulas of `t`. |

#### PointRepetition

Points Repetition: the result is its points, which a Spline takes all at once.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `mode` | [RepetitionMode](#repetitionmode) |  | yes | How the points are placed. |
| `curve` | [Reference](#reference) |  | no | `OnCurve`: the curve. |
| `reversed` | boolean |  | yes | `OnCurve`: from the curve's end. |
| `with_ends` | boolean |  | yes | `OnCurve`: points at both ends of an open curve too. |
| `count` | integer >= 0 |  | yes | Points between the ends (`OnCurve`) or in all (`Formula`); parameter `Instances`. |
| `spacing` | number | mm | no | `OnCurve`: a point every so many mm from the first end on, as many as fit, in place of `count`; parameter `Spacing`. Absent: `count`. |
| `formal` | [FormalKind](#formalkind) |  | yes | What `t` is. |
| `first` | number | rad | yes | The first `t` (a plain number for a Real `t`); parameter `First`. |
| `last` | number | rad | yes | The last `t`; parameter `Last`. |
| `include_last` | boolean |  | yes | A point at `last` too. |
| `x` | [LawExpr](#lawexpr) |  | yes | X, a length (`Formula`). |
| `y` | [LawExpr](#lawexpr) |  | yes | Y. |
| `z` | [LawExpr](#lawexpr) |  | yes | Z. |

#### Continuity

The continuity of a Connect Curve at an end.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Point` | `"Point"` | The ends meet. |
| `Tangency` | `"Tangency"` | The same tangent. |
| `Curvature` | `"Curvature"` | The same curvature. |
| `CurvatureRate` | `"CurvatureRate"` | The curvature also changes at the same rate. |

#### ConnectEnd

One end of a Connect Curve.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curve` | [Reference](#reference) |  | no | The curve. |
| `point` | [Reference](#reference) |  | no | A point on it; absent: the nearest ends. |
| `continuity` | [Continuity](#continuity) |  | yes | The continuity. |
| `tension` | number |  | yes | How far the curve keeps the direction, in gaps; parameter `FirstTension` or `SecondTension`. |
| `reversed` | boolean |  | yes | The direction turned. |

#### ConnectCurve

A Connect Curve: one Bezier curve from one curve to another.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [ConnectEnd](#connectend) |  | yes | Where it starts. |
| `second` | [ConnectEnd](#connectend) |  | yes | Where it ends. |
| `trim` | boolean |  | no | Both curves cut at the connect and joined to it into one wire (Trim elements). Default `false`. |
| `base` | [Reference](#reference) |  | no | A smooth curve whose shape the connect takes: the part of it between the places nearest the two ends, moved onto them. It is then a B-spline, not a Bezier curve. |

#### GsdSweep

A Sweep. An explicit profile is carried along the guide by the guide's rotation-minimizing frame, keeping its place relative to the guide's start; a line joins two guides at the same length ratio; a circle passes through three guides at the same ratio, or has `radius` about a centre curve. Guides and centre curves of explicit and centre sweeps must be tangent continuous. Curves are wire results, edges, sketches or sketch elements, several pieces in one chain. Its result is a sheet; its faces are `Side` with their number. The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `kind` | [SweepType](#sweeptype) |  | yes | The profile type and subtype. |
| `profile` | [Reference](#reference) |  | no | The profile of an explicit sweep. |
| `guide` | [Reference](#reference) |  | no | Guide curve 1; the centre curve of a circle about one. |
| `guide2` | [Reference](#reference) |  | no | Guide curve 2 (line and three-guide circle sweeps). |
| `guide3` | [Reference](#reference) |  | no | Guide curve 3 (three-guide circle sweep). |
| `radius` | number | mm | yes | The circle about a centre curve (parameter `Radius`). |
| `spine` | [Reference](#reference) |  | no | An explicit sweep's spine: the profile planes are square to it at the point nearest each guide station, rather than to the guide. |
| `direction` | [Reference](#reference) |  | no | The draft direction of a `LineDraft` sweep (a line, an edge, a plane's normal). |
| `angle` | number | rad | no | An explicit sweep's profile turned about the guide, at the start (parameter `Angle`). Default 0. |
| `angle_end` | number | rad | no | The angle at the end of the guide for a `Linear` or `SType` law (parameter `EndAngle`). Default 0. |
| `law` | [SweepLaw](#sweeplaw) |  | no | How the angle runs along the guide. Default `Constant`. |
| `length1` | number | mm | no | A `Line` sweep's rulings run on past `guide` by this much; a `LineDraft` sweep's rulings reach this far to one side of the guide (parameter `Length1`). Default 0. |
| `length2` | number | mm | no | Past `guide2`; a `LineDraft` sweep's reach to the other side (parameter `Length2`). Default 0. |
| `draft` | number | rad | no | A `LineDraft` sweep's rulings at this angle to the draft direction, turned about the guide (parameter `DraftAngle`). Default 0. |
| `guide4` | [Reference](#reference) |  | no | Guide curve 4 (conics). |
| `guide5` | [Reference](#reference) |  | no | Guide curve 5 (conics). |
| `support` | [Reference](#reference) |  | no | The reference or tangency surface; a conic's at its first guide. |
| `support2` | [Reference](#reference) |  | no | A conic's tangency surface at its last guide. |
| `parameter` | number |  | no | `ConicTwoGuides`: between 0 and 1, 0.5 a parabola, less an ellipse, more a hyperbola (parameter `Parameter`). Default 0.5. |
| `solution` | integer >= 0 |  | no | Which of the possible sheets, from 0: bit 0 the other side, bit 1 the rest of the circle. Default 0. |
| `angle_by` | [Reference](#reference) |  | no | A Law that gives the angle along the sweep in place of `angle`, `angle_end` and `law`. |
| `radius_by` | [Reference](#reference) |  | no | A Law for the radius. |
| `length1_by` | [Reference](#reference) |  | no | A Law for `length1`. |
| `length2_by` | [Reference](#reference) |  | no | A Law for `length2`. |
| `carry` | [ProfileCarry](#profilecarry) |  | no | How an explicit profile is held and sized on its way; absent: held by the guide, in its own size. |
| `limit1` | [Reference](#reference) |  | no | A point or a plane the sweep starts at on its spine, or on `guide` without one; an explicit profile is carried there from the start of the whole path. |
| `limit2` | [Reference](#reference) |  | no | The same for the end. |
| `smooth` | number | mm | no | How far the guides and the spine may be left to smooth their corners and jumps of curvature (parameter `Deviation`). Default 0: not smoothed. |
| `draft_end` | number | rad | no | The draft at the end for a `draft_law` other than `Constant` (parameter `EndDraftAngle`). Default 0. |
| `draft_law` | [SweepLaw](#sweeplaw) |  | no | How the draft runs along the guide. Default `Constant`. |
| `draft_by` | [Reference](#reference) |  | no | A Law for the draft in place of these. |
| `wall` | boolean |  | no | The draft is the lean of the wall against `direction` however the guide climbs, not the angle of its rulings in the plane square to the guide. Default `false`. |
| `parameter_by` | [Reference](#reference) |  | no | A Law (a plain number) for `parameter`. |
| `places` | array of [SweepPlace](#sweepplace) |  | no | The angle, the draft or the radius at places of the path, in place of its one value and law. Default empty. |
| `lighter` | number | mm | no | How far the finished sheet may be left to have fewer control points (parameter `Lighter`). Default 0: as it is made. |
| `by_curve` | boolean |  | no | An `Explicit` sweep of a closed profile with corners has a face for each curve of the profile; every new sweep has it set. Default `false`: the sheet is cut in two wherever the corners are, as sweeps were before this was kept. |

#### SweepPlace

The angle or the radius of a Sweep at one place of its path. Between two places the value runs smoothly and never leaves what they give; before the first and after the last it stays.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | [Reference](#reference) |  | yes | A point; the place is where the path passes nearest it. |
| `angle` | number | rad | no | The angle, or the draft of a `LineDraft` sweep (parameter `Place.<n>\Angle`). Default 0. |
| `radius` | number | mm | no | The radius of a circle sweep with one (parameter `Place.<n>\Radius`). Default 0. |

#### SweepLaw

How the angle of an explicit sweep runs along the guide.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Constant` | `"Constant"` | `angle` throughout. |
| `Linear` | `"Linear"` | From `angle` to `angle_end` in proportion to the length along the guide. |
| `SType` | `"SType"` | From `angle` to `angle_end` by a smooth step, flat at both ends. |

#### SweepType

The profile type of a Sweep.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Explicit` | `"Explicit"` | `profile` along `guide`. |
| `Line` | `"Line"` | The ruled surface between `guide` and `guide2` (subtype Two limits). |
| `CircleThreeGuides` | `"CircleThreeGuides"` | The arc through `guide`, `guide2` and `guide3`. |
| `CircleCenterRadius` | `"CircleCenterRadius"` | The circle of `radius` about `guide`. |
| `LineDraft` | `"LineDraft"` | Rulings from `guide` at `draft` to `direction`, `length1` to one side and `length2` to the other (subtype With draft direction); the guide must be tangent continuous. |
| `LineMiddle` | `"LineMiddle"` | From `guide` to `guide2` and as far beyond it (Limit and middle). |
| `LineSurface` | `"LineSurface"` | From `guide` at `angle` to `support`, the surface it lies on, by the lengths (With reference surface). |
| `LineCurve` | `"LineCurve"` | From `guide` at `angle` to the direction of `guide2`, by the lengths (With reference curve). |
| `LineTangent` | `"LineTangent"` | From `guide` to where the line touches `support` (With tangency surface). |
| `CircleGuidesRadius` | `"CircleGuidesRadius"` | An arc of `radius` from `guide` to `guide2`. |
| `CircleAngles` | `"CircleAngles"` | An arc about `guide` from `angle` to `angle_end`, its radius and angle 0 given by `guide2`. |
| `CircleTangent` | `"CircleTangent"` | An arc that leaves `guide` tangent to `support`, on which it lies, and ends on `guide2`. |
| `CircleToSurface` | `"CircleToSurface"` | An arc of `radius` from `guide` to where it touches `support`. |
| `ConicTwoGuides` | `"ConicTwoGuides"` | A conic from `guide` to `guide2`, at `angle` to `support` and `angle_end` to `support2`, with `parameter`. |
| `ConicThreeGuides` | `"ConicThreeGuides"` | The same through `guide2`, ending at `guide3`, without the parameter. |
| `ConicFourGuides` | `"ConicFourGuides"` | Through four guides, at `angle` to `support` at the first. |
| `ConicFiveGuides` | `"ConicFiveGuides"` | Through five guides. |

#### GsdMultiSections

A Multi-sections Surface: the skin through the sections in order, passing exactly through each. Open sections run so each starts near the start of the one before; closed ones start at their closing point and turn the way the one before turns. Its result is a sheet (a closed one cut in two at least along its coupling rows); its faces are `Side` with their number. The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sections` | array of [GsdSection](#gsdsection) |  | yes | The sections, two or more, all open or all closed. |
| `coupling` | [SectionCoupling](#sectioncoupling) |  | yes | How the sections are coupled. |
| `guides` | array of [Reference](#reference) |  | no | Guide curves, each crossing every section: the skin is moved between the sections so it passes through them. Default empty. |
| `spine` | [Reference](#reference) |  | no | The planes between the sections are square to this curve. |
| `past_start` | boolean |  | no | Not relimited at the first section: the surface runs back to the start of the spine, or of the shortest guide. Default `false`. |
| `past_end` | boolean |  | no | The same at the last section. Default `false`. |
| `couplings` | array of array of [Reference](#reference) |  | no | Couplings by hand: each a point on every section, in the order of the sections, that the surface joins. Default empty. |
| `guide_supports` | array of [Reference](#reference) |  | no | Faces, sheets or planes the guides lie on: beside such a guide the surface is tangent to them. Default empty. |
| `guides_curved` | boolean |  | no | It has the curvature of `guide_supports` there too. Default `false`. |
| `smooth` | number | mm | no | How far the guides and the spine may be left to smooth their corners and jumps of curvature (parameter `Deviation`). Default 0: not smoothed. |
| `lighter` | number | mm | no | How far the finished sheet may be left to have fewer control points (parameter `Lighter`). Default 0: as it is made. |
| `unrolls` | [Unrolls](#unrolls) or `null` |  | no | Between two sections the sheet that can be laid flat without stretching; `coupling`, `guides`, `spine` and what the ends ask for are not read then. |

#### Unrolls

A sheet between two sections that can be laid flat.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `pieces` | integer >= 0 or `null` |  | no | Flat pieces with straight folds: about so many, 1 to 500, share out what bends; absent: bent smoothly, of cones, flat and bent parts. |

#### GsdSection

One section of a Multi-sections Surface.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curve` | [Reference](#reference) |  | yes | The curve: a wire result, an edge, a sketch or a sketch element. |
| `closing` | integer >= 0 |  | no | A closed section starts at the start of its curve `closing` (from 0, in chain order). Absent: the curve start nearest the previous section's closing point. |
| `reversed` | boolean |  | no | Run the other way than the automatic direction. Default `false`. |
| `tangent` | [Reference](#reference) |  | no | A surface (a face, a sheet or a plane) the surface is tangent to at this section; used at the first and the last section. |
| `curvature` | boolean |  | no | It has the curvature of `tangent` there too. Default `false`. |
| `closing_at` | [Reference](#reference) |  | no | A point: a closed section starts at its place nearest to it, in place of `closing`. |
| `tension` | number |  | no | How long the surface keeps to `tangent`, 0.1 to 2.5 (parameter `Section.<n>\Tension`). Default 1: as by itself. |

#### GsdFill

A Fill: the surface inside a closed boundary. A planar boundary gives a planar face; any other is cut into four sides at its sharpest corners (the longest side halved while there are fewer) and filled by their Coons patch, matching the boundary in position only. Its result is a sheet of one face, `Side` 1. The feature lies in a geometrical set.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `boundary` | array of [Reference](#reference) |  | yes | The boundary curves, in any order, end to end into one closed loop. |
| `supports` | array of [Reference](#reference) |  | no | Surfaces the boundary lies on (faces, sheets, planes): with `Tangent` continuity each side is left along the support it lies on (fading out near the corners). Default empty. |
| `continuity` | [FillContinuity](#fillcontinuity) |  | no | How the fill meets its supports. Default `Tangent`. |
| `passing` | [Reference](#reference) |  | no | A point the fill passes through, or a curve it meets at nine places along it. |
| `more_passing` | array of [Reference](#reference) |  | no | Further points and curves it passes through. Absent: none. |
| `sides` | array of [FillSide](#fillside) |  | no | Boundary curves with a support or a continuity of their own. Default empty. |
| `one_face` | boolean |  | no | One patch whatever the boundary, its tangency fading out near the corners. Default `false`: with supports, a face per corner (one for four corners, five for a smooth boundary) that follows them up to the corners. |
| `tension` | number |  | no | How long the fill keeps to its supports, 0.1 to 2.5 (parameter `Tension`). Default 1: as by itself. |
| `light` | [FillNet](#fillnet) |  | no | One patch with a control net of this size between two, three or four boundary curves (missing sides straight) or four points, taken round; supports, continuity, passing points and tension are not read. Absent: no. |
| `even` | [EvenFill](#evenfill) |  | no | One sheet that bends as little as it can, whatever the number of sides, cut out along the boundary; the tension is not read. Its supports lean less than 60 degrees over the plane of the boundary. Absent: no. |
| `joint` | boolean |  | no | The joint of three or more ducts: `boundary` holds their rims, each closed, `supports` the ducts, `tension` that of the blends between them. Absent: an ordinary fill. |

#### FillNet

The control net of a light patch.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `count` | array of integer >= 0 |  | yes | `[u, v]`: control points along the first side and across, each more than its degree (parameters `Count\U`, `Count\V`). |
| `degree` | array of integer >= 0 |  | yes | `[u, v]`: the degrees (parameters `Degree\U`, `Degree\V`). |

#### EvenFill

What a Fill of least bend has beside its boundary.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `free` | array of [Reference](#reference) |  | no | Curves the sheet only ends at: part of the outline seen square to it, their height is not met. An outline that is still open is closed by a straight free side. Default empty. |
| `holes` | array of [Reference](#reference) |  | no | Openings inside, each a closed curve met like the boundary. Default empty. |

#### FillSide

What one boundary curve of a Fill has of its own.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curve` | [Reference](#reference) |  | yes | The curve, one of `boundary`. |
| `support` | [Reference](#reference) |  | no | The surface it lies on. Absent: whichever of `supports`. |
| `continuity` | [FillContinuity](#fillcontinuity) |  | no | Its continuity. Absent: the fill's. |
| `tension` | number |  | no | Its tension. Absent: the fill's. |

#### FillContinuity

How a Fill meets the supports of its boundary.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Point` | `"Point"` | Through the boundary only; `supports` are not used. |
| `Tangent` | `"Tangent"` | Tangent to the supports. |
| `Curvature` | `"Curvature"` | The supports' curvature too. |

#### SheetMetalParameters

The part's sheet metal values: every wall and bend of the part takes its thickness, bend radius and K factor from here.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `thickness` | number | mm | yes | The sheet thickness T, > 0 (parameter `Thickness`). |
| `bend_radius` | number | mm | yes | The default inner bend radius R, > 0 (parameter `BendRadius`). |
| `min_bend_radius` | number | mm | yes | The least bend radius allowed (parameter `MinimumBendRadius`). |
| `k_factor` | [SmKFactor](#smkfactor) |  | yes | Where the neutral fibre lies in the thickness. |
| `relief_l1` | number | mm | yes | The radial relief length L1 (parameter `ReliefRadialLength`): how deep a bend relief reaches into the wall past the bend. |
| `relief_l2` | number | mm | yes | The axial relief length L2 (parameter `ReliefAxialLength`): how wide a bend relief is. |
| `extremity` | [SmExtremity](#smextremity) |  | no | How a bend ends where it meets the wall's edge. Default `"Minimum"`. |
| `corner_relief` | [SmCornerRelief](#smcornerrelief) |  | no | How the support is relieved where two bends meet at a corner. Default `"None"`. |
| `corner_radius` | number |  | no | The corner relief's size, mm (parameter `CornerReliefRadius`). Absent: thickness + bend radius. |
| `bends` | [SmBendTable](#smbendtable) |  | no | The bends a shop measured, copied into the part: they decide the K factor of every bend that has none of its own. Absent: `k_formula` or `k_factor` does. |
| `k_formula` | string |  | no | A formula for the K factor of `R` and `T` (lengths) and `a` (the angle the sheet turns), such as `0.3 + 0.01 * R / T`; it goes before `k_factor`. Absent: none. |

#### SmBendTable

The rows of a shop's bend table that the part took over.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `shop` | string |  | no | The name of the shop. Default empty. |
| `material` | string |  | no | The material the rows are of, as the shop calls it. Default empty. |
| `rows` | array of [BendRow](#bendrow) |  | yes | The measured bends. |
| `between` | [BendsBetween](#bendsbetween) |  | no | What counts between two rows. Default `"Evenly"`. |
| `outside` | [SmOutside](#smoutside) |  | no | What counts for a bend the rows say nothing of. Default `"Refuse"`. |

#### BendRow

One measured bend. With S = (R + T) tan(a/2) the length of the bend laid flat is a (R + K T), and the deduction is 2 S less that length.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | string |  | yes | Its name in the table. |
| `material` | string |  | no | Default empty. |
| `thickness` | number | mm | yes | T. |
| `radius` | number | mm | yes | R, inside, as measured; 0: pressed shut. |
| `angle` | number | degrees | yes | How far the sheet turned. |
| `way` | [BendWay](#bendway) |  | yes | What `value` is. |
| `value` | number |  | yes | mm, or the K factor. |
| `legs` | [BendLegs](#bendlegs) |  | no | Where the legs of a deduction were measured to. Default `"Sharp"`. |
| `die` | number |  | no | The opening of the die, mm. Absent: not said. |
| `source` | string |  | no | Who measured it. Default empty. |
| `date` | string |  | no | Default empty. |

#### BendWay

What the value of a measured bend is.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Length` | `"Length"` | The length of the bend laid flat, mm. |
| `Deduction` | `"Deduction"` | What is taken off the sum of the two legs, mm. |
| `Factor` | `"Factor"` | The K factor, 0..0.6. |

#### BendLegs

Where the legs of a deduction end.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Sharp` | `"Sharp"` | At the sharp corner of the two outer faces. |
| `Outermost` | `"Outermost"` | At the outermost point of the bend (S = R + T). |

#### BendsBetween

What counts between the rows of a bend table.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Evenly` | `"Evenly"` | The K factor runs evenly from row to row over R/T and the angle. |
| `Nearest` | `"Nearest"` | The nearest row. |
| `Refuse` | `"Refuse"` | Nothing: the bend is refused. |

#### SmOutside

What counts for a bend the rows of a shop say nothing of.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Refuse` | `"Refuse"` | The feature fails and names the bend. |
| `Part` | `"Part"` | The K factor of the part. |

#### SmGoodSide

The side of a sheet that is to be seen, on its first wall.

| Alternative | JSON form | Meaning |
|---|---|---|
| `None` | `"None"` | Both are alike. |
| `Bottom` | `"Bottom"` | The face `StartCap`. |
| `Top` | `"Top"` | The face `EndCap`. |

#### SmKFactor

The K factor of the sheet metal parameters: the neutral fibre's place in the thickness, from the inner side of a bend.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Din` | `"Din"` | The DIN 6935 rule: k = log10(20 R / T) / 4, with 20 R / T limited to 1..100 (parameter `KFactor` reads the value for the default radius). |
| `Value` | `{"Value": ...}`, value: number | A typed factor in 0..0.6 (parameter `KFactor`). |

#### SmExtremity

How a bend ends.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Minimum` | `"Minimum"` | Minimum with no relief: the bend is as long as the shorter of the two edges it joins. |
| `Square` | `"Square"` | A square relief beside a wall that stands on a part of its edge: `relief_l1` deep, `relief_l2` wide. |
| `Round` | `"Round"` | The same relief with a round bottom. |

#### SmCornerRelief

The corner relief of the sheet metal parameters: where two walls on edge meet at a corner of their support, both bends stop at the corner and the support is notched (docs/design/sheetmetal-corners.md).

| Alternative | JSON form | Meaning |
|---|---|---|
| `None` | `"None"` | No notch: the bends stop at the corner. |
| `Square` | `"Square"` | A square notch of side `corner_radius` at the corner. |
| `Round` | `"Round"` | A circular notch of radius `corner_radius` centred on the corner. |
| `TearDrop` | `"TearDrop"` | A circular notch of radius `corner_radius` tangent to both edges of the corner. |

#### SmHeightType

Where a Wall On Edge's height is measured from.

| Alternative | JSON form | Meaning |
|---|---|---|
| `OuterMould` | `"OuterMould"` | From the outer mould line (where the outer faces of the two walls meet), along the outer face. |
| `InnerMould` | `"InnerMould"` | From the inner mould line, along the inner face. |
| `Straight` | `"Straight"` | The straight part only, from the bend's tangent line. |

#### SmSketchPosition

Where a Wall's sketch lies in its thickness.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Extreme` | `"Extreme"` | On one face of the plate: the thickness to one side of the sketch. |
| `Middle` | `"Middle"` | In the middle of the thickness. |

#### SmWall

Wall: a plate of the part's thickness from a sketch with one closed area (holes allowed). The first one is the first solid feature of its body and starts its sheet. An open line of lines and arcs makes a wall of every line and a bend of every corner and arc; their faces are those of a Wall On Edge with 10 times the element's number as base. A further Wall in the plane of a wall grows that wall (`Side` by the sketch element); in another plane it is joined to the nearest straight edge by a bend. Faces: `StartCap` (on the sketch side, at the bottom of the thickness), `EndCap` (the top), each by the smallest element of the outer loop; `Side` by the sketch element of its edge.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 or `null` |  | no | Id of the sketch whose profile makes the wall. Default `null` (the wall fails). |
| `invert` | boolean |  | no | The thickness goes to the negative side of the sketch's normal (`Extreme` only). Default `false`. |
| `position` | [SmSketchPosition](#smsketchposition) |  | no | Default `"Extreme"`. |
| `line` | [SmWallLine](#smwallline) |  | no | The walls of an open line. Absent: 50 mm along the normal for an open line; a closed profile has none. |
| `radius` | number |  | no | The inner radius of the bends the wall makes itself, mm: in the sharp corners of a line, or where a further wall joins the sheet (parameter `BendRadius`). Absent: the part's. |
| `good` | [SmGoodSide](#smgoodside) |  | no | The good side of the sheet: Flat Pattern as DXF lays it up or down. Default `"None"`. |

#### SmWallLine

How far the walls of an open line go.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `length` | number | mm | yes | Along the sketch normal (parameter `Length`). |
| `back` | number |  | no | Against it, mm (parameter `SecondLength`). Default 0. |
| `stays` | integer >= 0 |  | no | The wall of the line that stays where it is when the sheet is laid flat, from 1 on. Default 1. |

#### SmCutout

Cutout: the closed areas of its sketch cut through the wall they face, normal to it. Faces: `Side` by the sketch element of the edge.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 or `null` |  | no | Id of the sketch of the profile. Default `null` (the cutout fails). |
| `over_bends` | boolean |  | no | The profile is laid out in the flat sheet from the wall it lies on and goes on over the bends into the walls behind them. Default `false`: it cuts that wall alone, and one that reaches a bend fails. |
| `flat` | [SmFlatHome](#smflathome) |  | no | The sketch is drawn on the flat sheet, on the plane of the first wall; this is where it belongs. Absent: it is drawn on the folded sheet. |

#### SmFlatHome

Where a cutout drawn in the flat sheet belongs. It is worked out once; from then on the opening goes with its wall or bend.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `face` | [FaceName](#facename) |  | yes | A face of the wall, or the inner face of the bend, by name in the body before. |
| `share` | number |  | no | In a bend: how far across it the middle of the first area lies, 0 at the side of the support, 1 at the other wall. |
| `origin` | `[x, y]` |  | yes | Where the origin of the flat sheet goes in the coordinates of the wall (of the support, for a bend), mm. |
| `axis` | `[x, y]` |  | yes | The direction of the flat x axis there, of length 1. |

#### SmCornerShape

What Sheet Corners makes of a corner.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Round` | `"Round"` | An arc tangent to both edges. |
| `Cut` | `"Cut"` | A straight cut. |

#### SmCorners

Sheet Corners: free corners of the sheet, rounded or cut. A free corner lies between two straight edges and ends at no bend and no relief. Its new face is `Side`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `shape` | [SmCornerShape](#smcornershape) |  | no | Default `"Round"`. |
| `size` | number | mm | yes | The radius, or what a cut takes off both edges (parameter `Size`). |
| `second` | number |  | no | What a cut takes off the edge after the corner, mm (parameter `SecondSize`). Absent: `size`. |
| `all` | boolean |  | no | All free corners there are at each update except `corners`. Default `false`: the `corners` alone. |
| `openings` | boolean |  | no | With `all`: the corners of openings too. Default `false`. |
| `hollow` | boolean |  | no | With `all`: also the corners where the outline goes inwards. Default `false`. |
| `skip_below` | number |  | no | With `all`: a corner beside an edge shorter than this, mm, is left alone (parameter `SkipBelow`). Default 0. |
| `corners` | array of array of [FaceName](#facename), or [NumberedMeet](#numberedmeet) |  | no | Corners as edges through the thickness, by name in the body before the feature. Default empty. |
| `fit` | boolean |  | no | A corner too large for its edges becomes as large as they allow. Default `false`: it is refused. |

#### SmOutline

Wall Outline: the wall that the sketch faces takes its closed line as its outline. The line has to run straight along every bend of the wall. Faces: `Side` by the sketch element of the edge.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 or `null` |  | no | Id of the sketch of the outline. Default `null` (the feature fails). |

#### SmFlangeShape

What an SmFlange is.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Flange` | `"Flange"` | A bend of the given angle and a straight part. |
| `Hem` | `"Hem"` | Folded back by 180 degrees. |
| `TearDrop` | `"TearDrop"` | Folded past 180 degrees until the end comes down to 0.1 mm (at most half the radius) above the sheet. |

#### SmFlange

Flange, Hem or Tear Drop: a bend and a straight part on each edge; the wall the edge belongs to keeps its length (unlike Wall On Edge). Its faces are named as a Wall On Edge's.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `shape` | [SmFlangeShape](#smflangeshape) |  | yes | Flange, hem or tear drop. |
| `edges` | array of array of [FaceName](#facename), or [NumberedMeet](#numberedmeet) |  | yes | The edges, by name in the body before the feature, in list order. |
| `length` | number | mm | yes | The length (parameter `Length`): measured as `length_type` says for a flange, the straight part for a hem and a tear drop. |
| `length_type` | [SmHeightType](#smheighttype) |  | no | Where a flange's length is measured from. A new flange uses `Straight`; default `"OuterMould"`. |
| `angle` | number | rad | no | A flange's angle between its two walls (parameter `Angle`); a hem and a tear drop have none (one in a file is ignored). |
| `reverse` | boolean |  | no | The bend turns to the other side. Default `false`. |
| `radius` | number |  | no | The inner bend radius instead of the part's (parameter `BendRadius`). |
| `k_factor` | [SmKFactor](#smkfactor) |  | no | The K factor instead of the part's. |
| `limits` | [SmLimits](#smlimits) |  | no | The part of each edge it stands on. Absent: the whole edge. |
| `ends` | [SmEnds](#smends) |  | no | How far the ends of the wall lean. Absent: square to the edge. |
| `up_to` | [SmUpTo](#smupto) |  | no | A flange goes up to this face and `length` does not count. Absent: `length`. |
| `hem` | [SmHemForm](#smhemform) |  | no | How a hem is folded. Default `"Radius"`. |
| `gap` | number |  | no | The gap of an open hem, or the diameter of the wire in a rolled one, mm (parameter `Gap`). |
| `roll` | number |  | no | How far a rolled hem turns the sheet, radians (parameter `Roll`). Absent: 3 pi / 2. |
| `flat_length` | number |  | no | What the bend of a hem adds to the flat sheet, measured in the shop, mm (parameter `FlatLength`). Absent: by the K factor. |

#### SmHemForm

How a hem is folded.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Radius` | `"Radius"` | By its bend radius. |
| `Open` | `"Open"` | Open by `gap`: the bend radius is half of it. |
| `Closed` | `"Closed"` | Pressed shut; drawn with a radius of 0.01 times the thickness. |
| `Rolled` | `"Rolled"` | Rolled round a wire of diameter `gap`, by `roll`. |

#### SmEnds

How far the two ends of a wall lean from square to its edge; more than 0 and the wall gets wider upwards.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `start` | number | rad | yes | At the start of the edge (parameter `StartLean`). |
| `end` | number | rad | yes | At its end (parameter `EndLean`). |

#### SmUpTo

The plane or flat face a wall goes up to; the lower of its two faces ends there.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `face` | [Reference](#reference) or `null` |  | no | The plane or flat face. Default `null` (the feature fails). |
| `offset` | number |  | no | How far before it the wall stops, mm; below 0 it goes past (parameter `UpToOffset`). Default 0. |

#### SmAngleBy

The face a Wall On Edge takes its angle from.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `face` | [Reference](#reference) or `null` |  | no | The plane or flat face; the edge has to run along it. Default `null` (the feature fails). |
| `square` | boolean |  | no | The wall stands square to it. Default `false`: parallel. |

#### SmBendPlace

What lies at the edge a Wall On Edge is made on; the clearance and an inverted material side are added to it.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Mould` | `"Mould"` | The outer mould line: the material lies inside the edge. |
| `Bend` | `"Bend"` | The start of the bend: the wall it stands on keeps its length. |
| `Outermost` | `"Outermost"` | The outermost point of the bend and the wall. |

#### SmClose

Close Corner: walls on neighbouring edges of one wall, bent to the same side, drawn on or cut back until they meet at their corner, walls that lean included. Their faces keep their names.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `ends` | array of array of [FaceName](#facename), or [NumberedMeet](#numberedmeet) |  | no | Edges at the ends of walls, by name in the body before the feature, one for each corner. Default empty. |
| `all` | boolean |  | no | All corners there are at each update except those of `ends`. Default `false`: those of `ends` alone. |
| `form` | [SmCloseForm](#smcloseform) |  | no | Default `"Edges"`. |
| `cover` | number |  | no | With `Over`: how much of the end of the other wall is covered, 0 to 1 (parameter `Cover`). Default 1. |
| `swap` | boolean |  | no | With `Over`: the other wall of each corner goes over. Default `false`. |
| `gap` | number | mm | yes | The gap that stays open between the walls, > 0 (parameter `Gap`). |

#### SmCloseForm

How Close Corner makes two walls meet.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Edges` | `"Edges"` | Both end where their inner faces meet. |
| `Over` | `"Over"` | One goes over the end of the other: the one with the picked edge, or the first round the outline. |

#### SmRolled

Rolled Wall: a round sheet about the normal of its sketch, on the one circle or arc of it. A tube is one bend whose walls have no width where nothing straight follows; the flat of a cone is a ring sector.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 or `null` |  | no | Id of the sketch. Default `null` (the feature fails). |
| `size` | [SmRollSize](#smrollsize) |  | no | Which face the drawn size and `other` are those of. Default `"Outer"`. |
| `length` | number | mm | yes | Along the normal of the sketch; the height of a cone (parameter `Length`). |
| `back` | number |  | no | Of a tube, the other way, mm (parameter `SecondLength`). Default 0. |
| `reverse` | boolean |  | no | Against the normal of the sketch. Default `false`. |
| `other` | number |  | no | The diameter at the other end, mm (parameter `OtherDiameter`): the sheet is a cone. Absent: a tube. |
| `level` | boolean |  | no | The ends of a cone are cut across its axis; else square to the sheet. Default `false`. |
| `slit` | number |  | no | The width of the slit a whole turn leaves, on the neutral layer, at the sketch, mm (parameter `Slit`). Default 0: closed. |
| `seam` | number |  | no | Where the seam of a whole turn is, radians from the first axis of the sketch (parameter `Seam`). Default 0. |
| `straight` | array of number |  | no | Two lengths, mm: straight pieces of a tube before and after the round (parameters `StartStraight`, `EndStraight`). Default `[0, 0]`. |

#### SmRollSize

The face of a round sheet that a size is measured on.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Inner` | `"Inner"` | The inner face. |
| `Middle` | `"Middle"` | Half the thickness in. |
| `Outer` | `"Outer"` | The outer face. |

#### SmTransition

Transition: the sheet that lies flat between two convex outlines of lines and arcs on parallel planes, both of its middle layer. Faces: role `Side`, element 1 the inner ones, 2 the outer ones, 3 and 4 the rims.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `ends` | array of integer >= 0 or `null` |  | yes | Ids of the two sketches; `null` where none is picked (the feature fails). |
| `folds` | integer >= 0 or `null` |  | no | Into how many flat pieces a quarter of an arc is folded. Absent: rolled smoothly, no fold lines in the flat pattern. |
| `radius` | number |  | no | The inner radius of the folds, mm (parameter `BendRadius`). Absent: the part's bend radius. |
| `seam` | number |  | no | Which way the piece looks that the seam goes through, radians from the first axis of the first sketch (parameter `Seam`). Default 0. |

#### SmFromSolid

Sheet from Solid: the solid the body has before the feature, read as walls and bends. Round bends are taken as they are; sharp edges between walls are bent, outer sizes kept, or cut open. Of the sharp edges the longest are bent first, so many that all walls hang together without a ring.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `base` | [FaceName](#facename) |  | no | The face that stays where it is in the flat pattern. Absent: the largest. |
| `open` | array of array of [FaceName](#facename), or [NumberedMeet](#numberedmeet) |  | no | Sharp edges to cut open, by name in the body before the feature. Default empty. |
| `radius` | number |  | no | The inner radius of the bends at sharp edges, mm (parameter `BendRadius`). Absent: the part's bend radius. |
| `gap` | number |  | no | Between the inner corners of two walls at an opened edge, mm (parameter `Gap`). Absent: a tenth of the thickness. |

#### SmStamp

Stamp: a shape pressed out of a wall at every point of its sketch, along its open line (a bead) or over its closed areas (a field). The flat pattern keeps the outline of the sheet and is cut only where the form is cut open. Faces: role `Side`, element `10000 e + n` for face `n` of the stamp of sketch element `e`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 or `null` |  | no | Id of the sketch. Default `null` (the feature fails). |
| `form` | [StampForm](#stampform) |  | yes | What is pressed. |
| `width` | number | mm | yes | Across it: the diameter of a dimple at the rim, the inner one of a collar, the strip of a bridge (parameter `Width`). |
| `length` | number | mm | yes | Along it: the cut of a louvre, the span of a bridge, the straight part of a tab (parameter `Length`). Without meaning for a dimple, a collar and a part-way press. |
| `depth` | number | mm | yes | How far it stands out; the height of a collar from the far face of the sheet (parameter `Depth`). Without meaning for a tab. |
| `angle` | number | rad | yes | Between the sheet and the side, at most a right angle, or how far a tab is bent (parameter `Angle`). Without meaning for a collar and a part-way press. |
| `foot` | number |  | no | The inner radius at the foot, mm (parameter `FootRadius`). Absent: the thickness; half of it for a collar; the part's bend radius for a tab. |
| `top` | number |  | no | The inner radius at the top, mm (parameter `TopRadius`). Absent: the thickness. |
| `corner` | number |  | no | The round of the corners of a louvre or a field, mm (parameter `CornerRadius`). Absent: the tightest there can be; a drawn outline stays as it is. |
| `gap` | number |  | no | What stays open beside a cut in the folded solid, mm (parameter `Gap`). Absent: a tenth of the thickness. |
| `turn` | number |  | no | Turned about its own axis against the first axis of the sketch, radians (parameter `Turn`). Default 0. |
| `reverse` | boolean |  | no | Pressed against the sketch normal. Default `false`. |
| `punch` | string |  | no | The number of the shop's punch whose sizes these are. |

#### StampForm

What a stamp is.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Dimple` | `"Dimple"` | Round and flat on top. |
| `Field` | `"Field"` | An area raised as a whole. |
| `Bead` | `"Bead"` | Along a line, round at its ends. |
| `Louvre` | `"Louvre"` | Cut along one long side and raised behind the cut. |
| `Bridge` | `"Bridge"` | A strip cut on both sides and raised. |
| `Tab` | `"Tab"` | Cut on three sides and bent out. |
| `Collar` | `"Collar"` | The rim of a hole drawn out. |
| `PartWay` | `"PartWay"` | Pressed on by less than the thickness of the sheet, so that it stays joined: round at a point, or along the open line of the sketch. As much stands out on one face as is sunk into the other; `depth` is less than the thickness, and only `width` counts beside it. |

#### SmMark

Sheet Mark: the lines or the closed areas of its sketch, and a text at each of its points, on one face of a wall. The flat pattern has them on a layer of their own; the cutter does not go along them. Faces: role `Side`, element 1 the floors, 2 the sides.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 or `null` |  | no | Id of the sketch. Default `null` (the feature fails). |
| `depth` | number | mm | yes | How deep, less than the thickness (parameter `Depth`); 0: the solid stays as it is. |
| `width` | number | mm | yes | Of the groove along a line (parameter `Width`). |
| `areas` | boolean |  | no | The closed areas of the sketch are taken out, not its lines. Default `false`. |
| `text` | [SmMarkText](#smmarktext) |  | no | Letters at every point of the sketch, in the flat pattern only. |
| `reverse` | boolean |  | no | On the other face of the wall. Default `false`. |

#### SmMarkText

The letters of a Sheet Mark, their middle at the point.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `text` | string |  | yes | The text. |
| `height` | number | mm | yes | Of the letters (parameter `Height`). |
| `turn` | number |  | no | Against the first axis of the sketch, radians (parameter `Turn`). Default 0. |

#### SmLineAngle

The angle of one line of a Bend From Flat.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `line` | integer >= 0 |  | yes | The line's id in the sketch. |
| `angle` | number | rad | yes | The angle between the two walls after the bend. |

#### SmBendFromFlat

Bend From Flat: each line of its sketch, drawn on a wall, becomes the middle of a bend; the flat pattern keeps the outline it had. Faces of the bends: role `Bend`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 or `null` |  | no | Id of the sketch of bend lines. Default `null` (the feature fails). |
| `angle` | number | rad | yes | The angle between the two walls after the bend (parameter `Angle`). |
| `reverse` | boolean |  | no | Bend to the other side of the wall. Default `false`. |
| `flip_fixed` | boolean |  | no | Keep the other side of the lines in place (a wall standing on a bend keeps the side on its bend). Default `false`. |
| `radius` | number |  | no | The inner bend radius instead of the part's (parameter `BendRadius`). |
| `k_factor` | [SmKFactor](#smkfactor) |  | no | The K factor instead of the part's. |
| `line` | [SmBendLine](#smbendline) |  | no | Where the drawn line lies in its bend. Default `"Middle"`. |
| `angles` | array of [SmLineAngle](#smlineangle) |  | no | Lines with an angle of their own. Default empty. |
| `step` | number |  | no | A joggle: every line becomes two bends, the second one back by the angle of the first, and the sheet goes on this much higher, mm (parameter `StepHeight`). Absent: one bend. |

#### SmWallOnEdge

Wall On Edge: a wall of the part's thickness bent from a straight edge of a wall of the body's sheet, joined by a bend of the bend radius. Its wall's faces: `StartCap.1`, `EndCap.1`, `Side.1` to `Side.3` (from the bend's start round to its end); its bend's faces: role `Bend`. The update replays the body's sheet from its Wall.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `edges` | array of array of [FaceName](#facename), or [NumberedMeet](#numberedmeet) |  | yes | The edges the walls stand on, by name in the body before the feature: a wall and its bend on each, made in list order. The faces of the wall and bend on the n-th edge (n from 0) take `element` 10n + their number; the notches of the corner reliefs a bend cut are its faces 5 to 8 (several edges and reliefs). |
| `height` | number | mm | yes | The wall's height, measured as `height_type` says (parameter `Height`). |
| `height_type` | [SmHeightType](#smheighttype) |  | no | Where the height is measured from. Default `"OuterMould"`. |
| `angle` | number | rad | yes | The angle between the new wall and the wall it stands on: pi/2 makes an L. The bend turns by pi minus it (parameter `Angle`). |
| `clearance` | number | mm | yes | The gap between the wall's mould line and the edge, >= 0: the wall moves back from the edge by it, measured square to the new wall (parameter `Clearance`; applied). |
| `reverse` | boolean |  | no | The wall turns to the other side of the wall it stands on. Default `false`. |
| `invert` | boolean |  | no | Inverted material side: the wall's thickness lies on the other side of its mould line, so the wall moves back by the thickness (applied). Default `false`. |
| `radius` | number |  | no | The inner bend radius of this bend, mm, instead of the part's (parameter `BendRadius`). Absent: the part's. |
| `k_factor` | [SmKFactor](#smkfactor) |  | no | The K factor of this bend instead of the part's. Absent: the part's. |
| `limits` | [SmLimits](#smlimits) |  | no | The part of each edge it stands on. Absent: the whole edge. |
| `place` | [SmBendPlace](#smbendplace) |  | no | What lies at the edge. Default `"Mould"`. |
| `ends` | [SmEnds](#smends) |  | no | How far the ends of the wall lean. Absent: square to the edge. |
| `up_to` | [SmUpTo](#smupto) |  | no | It goes up to this face and `height` does not count. Absent: `height`. |
| `angle_by` | [SmAngleBy](#smangleby) |  | no | It takes its angle from this face and `angle` does not count. Absent: `angle`. |

#### SmLimits

The part of its edge a Wall On Edge or a Flange stands on; the support keeps its edge beside it, with a relief at each limited end.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `start` | number | mm | yes | The distance from the start of the edge, >= 0 (parameter `StartOffset`); 0 goes up to it. |
| `end` | number | mm | yes | The distance from the end of the edge, >= 0 (parameter `EndOffset`). |
| `relief` | [SmBendRelief](#smbendrelief) |  | no | Default `"Part"`. |
| `way` | [SmLimitWay](#smlimitway) |  | no | Which of the lengths count. Default `"Distances"`: `start` and `end`. |
| `width` | number |  | no | How much of the edge the wall takes, mm (parameter `Width`); not with `Distances`. Default 0. |
| `centre` | number |  | no | With `Centred`: where the middle of the wall lies, as a share of the edge from its start (parameter `Centre`). Default 0.5. |
| `relief_depth` | number |  | no | The depth of the relief here, mm (parameter `ReliefDepth`). Absent: the part's `relief_l1`. |
| `relief_width` | number |  | no | Its width here, mm (parameter `ReliefWidth`). Absent: the part's `relief_l2`. |

#### SmLimitWay

How the part of an edge is told.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Distances` | `"Distances"` | By the distances from both ends of the edge. |
| `Centred` | `"Centred"` | By its width and the place of its middle. |
| `FromStart` | `"FromStart"` | By the distance from the start and the width. |
| `FromEnd` | `"FromEnd"` | By the distance from the end and the width. |

#### SmBendRelief

The relief beside a bend that stops short of its edge.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Part` | `"Part"` | As the sheet metal parameters' `extremity` says. |
| `None` | `"None"` | None: the sheet is slit along the end of the bend. |
| `Square` | `"Square"` | A square slot, `relief_l1` deep and `relief_l2` wide. |
| `Round` | `"Round"` | The same slot with a round bottom. |

#### SmBendLine

Where the drawn line of a Bend From Flat lies in its bend.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Middle` | `"Middle"` | In the middle of the bend. |
| `Start` | `"Start"` | Where the bend starts, at the side that stays. |
| `End` | `"End"` | Where the bend ends, at the side that turns. |
| `Outer` | `"Outer"` | Where the outer faces of both walls meet. |

#### Rebuild

Rebuild (docs/design/freeform-core.md): its element refit as a B-spline of `count` control points and `degree` per direction. The result is a curve (one edge) or a surface (one face, `Side.1`); the reached deviation is computed on update, not stored. A trimmed face is refit whole.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | [Reference](#reference) |  | no | The curve, surface or face: a geometry feature with one edge or one face, or a face. Absent: the feature fails (the dialog waits). |
| `count` | array of integer >= 0 |  | yes | `[u, v]`: control points per direction, each at least its degree + 1; a curve uses `u` (parameters `Count\U`, `Count\V`). |
| `degree` | array of integer >= 0 |  | yes | `[u, v]`: the degree per direction, 1 to 15; a curve uses `u` (parameters `Degree\U`, `Degree\V`). |
| `pins` | array of [FfPin](#ffpin) |  | no | `[start, end]`: what a curve's ends keep. Default `["Position", "Position"]`. |
| `pin_boundary` | boolean |  | no | A surface's boundary curves are fitted first and kept. Default `true`. |
| `within` | number | mm | no | The control points grow from `count` until the result lies within this distance of the element, at most 60 per direction; parameter `Deviation`. Absent: `count` as given. |
| `used_part` | boolean |  | no | A trimmed face is refit inside its outline only, which needs four corners; an untrimmed one is taken whole as ever. Default `false`: its whole surface. |

#### FfPin

What a rebuilt curve's end keeps of the input's.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Free` | `"Free"` | Nothing. |
| `Position` | `"Position"` | Its point. |
| `Tangent` | `"Tangent"` | Its point and tangent. |
| `Curvature` | `"Curvature"` | Its point, tangent and curvature. |

#### ControlPoints

Control Points: its element with control point edits applied in list order, on every update. When the element's control net is no longer `net`, the edits are not applied: the result is the element as it is, with a warning (stale). The result is a curve or a one-face surface (`Side.1`).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | [Reference](#reference) |  | no | The curve or untrimmed surface. Absent: the feature fails (the dialog waits). |
| `net` | array of integer >= 0 |  | no | `[n, m]`: the element's control point counts the edits were made on (`m` = 1 for a curve). Default `[0, 0]`. |
| `edits` | array of [CpEdit](#cpedit) |  | no | The edits, in order. Written only when not empty (parameters `Edit.<n>\Distance`, `Edit.<n>\X`, ..., `Edit.<n>\Radius`, n from 1). |
| `symmetry` | [Reference](#reference) |  | no | A plane or planar face every edit is mirrored in; the net must be symmetric about it. Absent: none. |
| `half` | [CpHalf](#cphalf) |  | no | The net is one half of a shape alike on both sides of a plane: after the edits its border nearest the plane is laid onto it. Absent: no. |
| `stages` | array of [CpStage](#cpstage) |  | no | Edits made before on coarser nets, in order, each with what made the next net; `net` and `edits` belong to the last net. Default empty. |

#### CpStage

Edits on one net and what makes the next net of it, which has the same shape.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `net` | array of integer >= 0 |  | yes | `[n, m]`: the counts the edits were made on. |
| `edits` | array of [CpEdit](#cpedit) |  | no | The edits, in order. Default empty. |
| `raise` | array of integer >= 0 |  | no | `[u, v]`: how much the degree is raised, before the rows are put in. Default `[0, 0]`. |
| `knots` | array of array of number |  | no | `[u, v]`: new knots as shares of the direction, between 0 and 1; each puts in a row of points. Default none. |

#### CpEdit

One control point edit: a point moved, its neighbours nearer than `radius` moved by the law.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `index` | array of integer >= 0 |  | yes | `[i, j]`: the point, from 0 (`j` = 0 on a curve). |
| `mode` | [CpMode](#cpmode) |  | no | How the move is read. Default `"Normal"`. |
| `law` | [CpLaw](#cplaw) |  | no | How the move falls off over the reach. Default `"Constant"`. |
| `radius` | integer >= 0 |  | no | The reach in points (index distance `d`, the larger of the two directions): a point with `0 < d < radius` moves by the law at `d / radius`, the ring at the reach and beyond stay; 0 and 1 move the point alone. Default 0. |
| `distance` | number |  | no | `Normal` mode: mm along each point's normal. Default 0. |
| `vector` | `[x, y, z]` |  | no | `Plane` mode: the move in mm in model axes; `MeshLines`: along the u mesh line, the v mesh line and the normal. Default `[0, 0, 0]`. |
| `also` | array of [CpBox](#cpbox) |  | no | More picked points: all move in full; a point the law reaches from several goes by the largest share. Written only when not empty. |
| `apart` | boolean |  | no | The two directions fade out each by its own law and the shares are multiplied. Default `false`: one law of the larger of the two index distances. |
| `across` | [CpReach](#cpreach) |  | no | With `apart`: the reach in the second direction. Absent: as in the first. |
| `held` | array of integer >= 0 |  | no | `[u0, u1, v0, v1]`: rows that stay as they are, from the first and the last row of the first direction and then of the second (1 a border's place, 2 its tangent plane too, 3 its bend). Default `[0, 0, 0, 0]`. |
| `angle` | number | rad | no | `Turn` mode. Default 0. |
| `about` | [CpAxis](#cpaxis) |  | no | `Turn` mode: the axis through the middle of the picked points. Default `"Normal"`. |
| `factors` | `[x, y, z]` |  | no | `Scale` mode: along the model axes. Default `[1, 1, 1]`. |
| `rounds` | integer >= 0 |  | no | `Smooth` mode: how often. Default 10. |

#### CpMode

How a control point move is read.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Normal` | `"Normal"` | Along the surface normal at each point's Greville parameter (a curve: its principal normal). |
| `Plane` | `"Plane"` | By `vector` in model axes (the compass plane). |
| `MeshLines` | `"MeshLines"` | Along the control net's own lines and the normal. |
| `StraightU` | `"StraightU"` | The row of points `(*, j)` laid square onto the line between its ends; `radius` counts rows, `distance` and `vector` are not read. |
| `StraightV` | `"StraightV"` | The same for the points `(i, *)`. |
| `Turn` | `"Turn"` | Turned by `angle` about `about`. |
| `Scale` | `"Scale"` | Drawn apart or together from the middle of the picked points by `factors`. |
| `Flatten` | `"Flatten"` | Laid along its normal onto the mean plane of the picked points (at least three, not on one line). |
| `Smooth` | `"Smooth"` | The picked points smoothed `rounds` times by two half steps, 0.6307 and -0.6732, the neighbours weighed by one over their distance; `radius` is not read. |
| `Between` | `"Between"` | The box round the picked points laid as the patch between the rows around it; it must lie inside the net. `radius` is not read. |

#### CpLaw

How a control point move falls off with s = index distance / radius; every law is 0 at s >= 1.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Constant` | `"Constant"` | 1. |
| `Linear` | `"Linear"` | 1 - s. |
| `Concave` | `"Concave"` | (1 - s)^2. |
| `Convex` | `"Convex"` | 1 - s^2. |
| `Bell` | `"Bell"` | (1 + cos(pi s)) / 2. |

#### CpAxis

The axis points are turned about.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Normal` | `"Normal"` | The normal at the middle of the picked points. |
| `X` | `"X"` | The x axis of the model. |
| `Y` | `"Y"` | The y axis. |
| `Z` | `"Z"` | The z axis. |

#### CpBox

A box of control points; one point, a row or a column are boxes too.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `from` | array of integer >= 0 |  | yes | `[i, j]`, the corner with the smaller numbers. |
| `to` | array of integer >= 0 |  | yes | `[i, j]`, the other corner, in the box too. |

#### CpReach

The reach of an edit in the second direction.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `radius` | integer >= 0 |  | no | In points, as `radius` of the edit (parameter `Edit.<n>\RadiusV`). Default 0. |
| `law` | [CpLaw](#cplaw) |  | no | Default `"Constant"`. |

#### CpHalf

What a half ends on.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `plane` | [Reference](#reference) |  | yes | A plane or planar face. |
| `smooth` | boolean |  | no | The row beside the border is laid square over it, so that the half and its image meet without a kink. Default `false`. |

#### MatchCurve

Match Curve: `curve` with its `end` changed to meet `target` at the target's end nearer it. The result is a curve; the reached continuity is computed on update.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curve` | [Reference](#reference) |  | no | The curve that changes. Absent: the feature fails. |
| `end` | [FfEnd](#ffend) |  | no | Which end moves. Default `"End"`. |
| `target` | [Reference](#reference) |  | no | The curve met. Absent: the feature fails. |
| `order` | [FfOrder](#fforder) |  | no | The continuity made. Default `"G2"`. |
| `keep_other` | boolean |  | no | The other end keeps its point, tangent and curvature. Default `true`. |
| `at` | [Reference](#reference) |  | no | A point: the target is met at its place nearest it instead of at an end. |
| `other_way` | boolean |  | no | With `at`: run on the other way along the target. Default `false`: the way the curve runs already. |

#### FfEnd

An end of a curve.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Start` | `"Start"` | Its start. |
| `End` | `"End"` | Its end. |

#### FfOrder

A continuity order.

| Alternative | JSON form | Meaning |
|---|---|---|
| `G0` | `"G0"` | Point. |
| `G1` | `"G1"` | Tangent. |
| `G2` | `"G2"` | Curvature. |
| `G3` | `"G3"` | The rate at which the curvature changes. |

#### MatchSurface

Match Surface: the surface `edge` bounds, changed so that boundary meets `target`. `edge` is a whole iso boundary of an untrimmed face, or a whole side of the outline of a trimmed face with four corners (its used part is refit first); `target` an iso boundary of a face's surface, whole or a part of it (a face trimmed elsewhere: the edge's own stretch is met), any other edge of a face, or a face (met where the boundary falls on it). Further sides, orders per side, a depth, a tension and such edges are solved for all sides together, up to `G2`. The result is a one-face surface (`Side.1`); the measured continuity is computed on update.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `edge` | [Reference](#reference) |  | no | The boundary edge of the surface that changes. Absent: the feature fails. |
| `target` | [Reference](#reference) |  | no | The boundary edge met. Absent: the feature fails. |
| `order` | [FfOrder](#fforder) |  | no | The continuity made. Default `"G2"`. |
| `keep_opposite` | boolean |  | no | The opposite boundary keeps its rows of points. Default `true`. |
| `project_ends` | boolean |  | no | The edge's corners are projected onto the target's boundary and only the stretch between them is met. Default `false`. |
| `edge2` | [Reference](#reference) |  | no | Another boundary of the same surface that meets `target2`; both or neither. Opposite boundaries keep each other's rows. |
| `target2` | [Reference](#reference) |  | no | The boundary `edge2` meets. |
| `order2` | [FfOrder](#fforder) |  | no | The order of the second side, `G3` not. Absent: `order`. |
| `more` | array of [MatchSide](#matchside) |  | no | The third and fourth side. Default empty. |
| `depth` | integer >= 0 |  | no | Rows of control points that may move at a side, its own included (parameter `Depth`). Absent: all. |
| `tension` | number |  | no | How far the surface runs on the way of its target, times as by itself, 0.3 to 3 (parameter `Tension`). Default 1. |
| `both` | boolean |  | no | The surface of `target` changes too and both meet half the way; one side only. The result has two faces, `Side.1` and `Side.2`. Default `false`. |

#### MatchSide

A further side of a Match Surface.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `edge` | [Reference](#reference) |  | no | Another boundary of the same surface. |
| `target` | [Reference](#reference) |  | no | What it meets, as the first side's. |
| `order` | [FfOrder](#fforder) |  | no | Its order, `G3` not. Absent: that of the first side. |

#### ImplicitBody

A Generative Texture implicit body (docs/design/implicit-core.md §11): an `kangal-implicit` expression whose leaves `in0`, `in1`, ... are the inputs (a part body is its exact B-rep distance, an implicit feature its own expression) and whose numbers may be named parameters. The update makes the expression and a preview mesh, neither stored.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `generator` | [ImplicitGenerator](#implicitgenerator) |  | yes | What wrote the expression; the dialog that edits it. |
| `inputs` | array of integer >= 0 |  | no | Ids of the features bound to the leaves `in0`, `in1`, ...: bodies or implicit features. Default empty. |
| `params` | array of [ImplicitParam](#implicitparam) |  | no | The named numbers of the expression, parameters of the feature (`TPMS Fill.1\Cell`). A fill may have rules among them, each absent or 0 when not used: `Share` (percent of the room that is solid; the wall follows), `OneSide`, `Round` and `RoundEven` (cells in a turn round an axis; growing outwards), `Ends` (1 loose struts left out, 2 joined by a net), `Flat` and `Bridge` (struts flatter than an angle left out unless shorter); a texture `Turn`, `Once`, `MiddleU`, `MiddleV`, `Inverted`. Default empty. |
| `graph` | string |  | yes | The expression: an `kangal-implicit` JSON document, where a number may be `{"param": name}` naming one of `params`. |
| `cell` | number |  | no | The cell size of the preview mesh, mm; 0 chooses half the thinnest wall parameter. Default 0. Parameter `PreviewCell`. |
| `grading` | [ImplicitGrading](#implicitgrading) |  | no | How a fill's wall or strut radius and its cell change over the part (docs/design/implicit-core.md §12). Absent: constant. |
| `keep_out` | [KeepOut](#keepout) |  | no | Where a TPMS or lattice fill stays solid (docs/design/implicit-core.md §13): within parameter `Sleeve` mm of the faces and of the bodies. Absent: nowhere. |
| `surface` | [SurfaceMap](#surfacemap) |  | no | A surface texture's mapping and image (docs/design/surface-texture.md); its faces are `grading.faces`, its mapping direction `grading.direction`. Absent: Face UV, no image. |
| `grids` | array of [StoredGrid](#storedgrid) |  | no | Voxel grids kept in the part, read by the expression as the leaves `grid0`, `grid1`, ... (docs/design/voxel-grid.md). Default empty. |
| `origin` | [GridOrigin](#gridorigin) |  | no | Where the grids were worked out. Absent: not known, or sampled in the part. |
| `support` | [SupportRecipe](#supportrecipe) |  | no | How the grid was made when it is supports for the printer (docs/design/additive.md); they are made anew only when asked. Absent: it is none, or was made before this was kept. |

#### SupportRecipe

How supports for the printer were made (docs/design/additive.md). Lengths in mm, angles in rad.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `body` | integer >= 0 |  | yes | Id of the body they hold up. |
| `up` | `[x, y, z]` |  | yes | The way up in the part, unit length. |
| `form` | [SupportForm](#supportform) |  | yes | What they are made of. |
| `angle` | number |  | yes | What is flatter than this from the horizontal is held. |
| `pitch` | number |  | yes | From one wall, branch or strut to the next. |
| `thick` | number |  | yes | The thickness of a wall, a strut or a branch before it joins others. |
| `neck` | number |  | yes | Across a neck where it touches the part. |
| `neck_height` | number |  | yes | Along a neck. |
| `gap` | number |  | yes | Between the supports and the part beside them. |
| `above` | number |  | no | Free between a support and the part above it, as asked; whole layers are left. Default 0: necks touch it. |
| `below` | number |  | no | Free between the part and a support that stands on it. Default 0. |
| `layer` | number |  | no | The height of a layer. Default 0: the gaps are left as asked. |
| `plate_only` | boolean |  | no | Supports stand on the plate only. Default false: on the part too. |
| `keep_free` | array of [FaceName](#facename) |  | no | Faces no support holds or stands on. Default empty. |
| `marks` | array of [SupportMark](#supportmark) |  | no | Supports put on faces or taken from them by hand; the last one on a place decides. Default empty. |
| `made_for` | array of number |  | yes | What the body was like when they were made: the numbers of its faces and corners, the sums of the corners and of their squares, the box round it, the sum of the squares of the middles of its edges. |

#### SupportForm

What supports are made of.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Walls` | `"Walls"` | Thin walls that cross. |
| `Trees` | `"Trees"` | Branches that join on their way down. |
| `Lattice` | `"Lattice"` | Struts that lean by 45 degrees. |

#### SupportMark

Supports put on a face, or taken from it, by hand.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `add` | boolean |  | yes | Put there (true) or taken away (false). |
| `face` | [FaceName](#facename) |  | yes | The face. |
| `spot` | [SupportSpot](#supportspot) |  | no | Only round a place on it. Absent: the whole face. |

#### SupportSpot

A place on a face with a radius.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | `[x, y]` |  | yes | The two parameters of the surface of the face there. |
| `radius` | number |  | yes | mm. |

#### StoredGrid

A voxel grid kept in the part, in the part's coordinates (docs/design/voxel-grid.md).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `kind` | [GridKind](#gridkind) |  | yes | What its numbers are. |
| `data` | string |  | yes | Its bytes, base64 (RFC 4648, padded): distances in the form `OXVG`, a field in the form `OXVF`; at most 48 MB before base64. |

#### GridKind

What the numbers of a kept voxel grid are.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Distance` | `"Distance"` | Signed distances from a surface in mm, below zero inside. |
| `Field` | `"Field"` | A number at every place, such as a wall thickness in mm. |

#### GridOrigin

The analysis a kept grid is a result of; shown, and compared where that analysis is open.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `document` | string |  | yes | The document it came from. |
| `study` | string |  | yes | The study in it. |
| `stamp` | string |  | yes | What the result depended on, as the analysis writes it. |

#### SurfaceMap

How a surface texture lays its pattern on the faces.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `map` | [TextureMap](#texturemap) |  | no | The mapping. Default `"FaceUv"`. |
| `image` | [StoredImage](#storedimage) |  | no | The picture of an Image Texture, kept in the part. Absent: none (an Image Texture then fails with a hint). |

#### TextureMap

The texture coordinates of a surface texture.

| Alternative | JSON form | Meaning |
|---|---|---|
| `FaceUv` | `"FaceUv"` | From the first chosen face's surface: across a plane's normal; round a cylinder's or cone's axis, with a whole number of cells around. |
| `Planar` | `"Planar"` | Projected along `grading.direction` (absent: the part's Z). |
| `Cylindrical` | `"Cylindrical"` | Round `grading.direction` through the faces' centre (absent: the part's Z), with a whole number of cells around. |

#### StoredImage

A picture kept in the part: a PNG file read as its brightness.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The file's name as it was loaded. |
| `png` | string |  | yes | The PNG file's bytes, base64 (RFC 4648, padded). |

#### SurfacePattern

The pattern of a surface texture.

| Alternative | JSON form | Meaning |
|---|---|---|
| `KnurlDiamond` | `"KnurlDiamond"` | Diamond knurl: two crossed sets of V grooves at 45 degrees, cut in. |
| `KnurlStraight` | `"KnurlStraight"` | Straight knurl: V grooves along the second texture direction, cut in. |
| `Dimples` | `"Dimples"` | Spherical dimples on a hexagonal packing, cut in; `Size` is their diameter over the cell. |
| `Bumps` | `"Bumps"` | Spherical bumps on a hexagonal packing, standing out. |
| `Grooves` | `"Grooves"` | Parallel round-bottomed grooves, cut in; `Size` is their width over the cell. |
| `Ribs` | `"Ribs"` | Parallel rounded ribs, standing out. |
| `Voronoi` | `"Voronoi"` | Grooves along the walls of seeded Voronoi cells (`Seed`), cut in. |
| `Image` | `"Image"` | The stored image: white stands out by `Depth`, black stays; `Cell` is the image's width. |

#### KeepOut

The keep-out zones of a fill: the expression unites, inside the input, the band within `Sleeve` of the faces (leaf `keepf`) and of each body (leaves `keep0`, `keep1`, ...).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `faces` | array of [FaceName](#facename) |  | no | Faces of the input body kept solid around (bolt bores, mating faces). Default empty. |
| `bodies` | array of integer >= 0 |  | no | Ids of other bodies of the part kept solid around, each grown by the sleeve. Default empty. |
| `open` | array of [FaceName](#facename) |  | no | Faces of the input body without a skin: the fill shows there (leaf `skinf`, the distance from the other faces). Default empty. |

#### ImplicitGrading

The grading of a TPMS or lattice fill. The update works out the grading direction and the input's extent along it, and gives them to the expression as the parameters `@dx`, `@dy`, `@dz` (the direction), `@ox`, `@oy`, `@oz` (the input's lowest point along it) and `@length`; with cells turned or moved (the parameters `TurnX`, `TurnY`, `TurnZ` in rad and `ShiftX`, `ShiftY`, `ShiftZ` in mm) also the rotation `@qx` to `@qw`, its inverse `@bx` to `@bw`, the shift back `@mx` to `@mz` and the grading line in the cells' axes `@cdx` to `@cdz`, `@cox` to `@coz`; the distance from the faces is the leaf `faces0`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `thickness` | [ImplicitGrade](#implicitgrade) |  | no | How the wall (`Wall`) or strut radius (`Radius`) changes: `Linear` goes to `WallEnd` / `RadiusEnd` at the input's far end along the direction; `Faces` goes from the value on the faces to `WallFar` / `RadiusFar` at `Range` mm from them. Default `"Constant"`. |
| `cell` | [ImplicitGrade](#implicitgrade) |  | no | How a TPMS's cell changes: `Constant` or `Linear` (to `CellEnd`); a lattice's cell stays. Default `"Constant"`. |
| `direction` | [Reference](#reference) or `null` |  | no | The grading direction: a plane (its normal), a line, a straight edge or an axis. `null` or absent: the part's Z. |
| `faces` | array of [FaceName](#facename) |  | no | The faces of the input body a `Faces` grade measures from. Default empty: the far value everywhere. |

#### ImplicitGrade

How a value of a fill changes over the part.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Constant` | `"Constant"` | The same everywhere. |
| `Linear` | `"Linear"` | Linear along the grading direction over the input's extent, constant beyond. |
| `Faces` | `"Faces"` | Linear in the distance from the chosen faces over `Range`, constant beyond. |
| `Stored` | `"Stored"` | The field kept as the first of `grids` (mm), held between the value and `WallMost` / `RadiusMost`; walls and struts only. |

#### ImplicitGenerator

What wrote an implicit body's expression. A built-in generator writes it again when its dialog changes it.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Shell` | `"Shell"` | A wall of parameter `Thickness` inside the boundary of `in0` moved out by `Offset`. |
| `Offset` | `"Offset"` | `in0` grown by `Offset` (shrunk when negative). |
| `TpmsFill` | `{"TpmsFill": ...}`, value: [Tpms](#tpms) | The surface of `Cell` and `Wall` inside `in0`, with a skin of `Skin` when that is more than 0. |
| `LatticeFill` | `{"LatticeFill": ...}`, value: [Lattice](#lattice) | A beam lattice of `Cell` and strut `Radius` inside `in0`, its nodes blended by `Blend` and with a skin of `Skin` when those are more than 0. |
| `Boolean` | `{"Boolean": ...}`, value: [FieldOp](#fieldop) | `in0` and `in1` combined, blended by `Blend` when that is more than 0. |
| `Graph` | `"Graph"` | An expression written by hand or by a graph, kept as it is. A member `infill` of its document names the pattern of an Infill. |
| `SurfaceTexture` | `{"SurfaceTexture": ...}`, value: [SurfacePattern](#surfacepattern) | The pattern of `Depth`, `Cell`, `Size` and `Seed` on the chosen faces of `in0` (leaf `tex0`), fading in over `Falloff` from their borders. |
| `VoronoiFill` | `"VoronoiFill"` | Walls of `Wall` between the Voronoi cells of seeded points (`Cell`, `Seed`; leaf `vor0`) inside `in0`, with a skin of `Skin` when that is more than 0. |
| `VoxelGrid` | `"VoxelGrid"` | `in0` sampled into voxels of side `Voxel` that hold its distances up to `Band` from the surface (0: four voxels), evened out over `Smooth` mm when that is there; of a mesh, holes up to `Holes` are closed (0: all) and pieces with less than `Pieces` percent of the area of the largest left out. Or the first of `grids` when there is one (leaf `grid0`). |

#### Tpms

A triply periodic minimal surface.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Gyroid` | `"Gyroid"` | The gyroid. |
| `SchwarzP` | `"SchwarzP"` | Schwarz P. |
| `Diamond` | `"Diamond"` | Schwarz D (diamond). |
| `Iwp` | `"Iwp"` | Schoen I-WP. |
| `Neovius` | `"Neovius"` | Neovius. |
| `Frd` | `"Frd"` | Schoen F-RD. |

#### Lattice

The unit cell of a beam lattice, periodic in its cell size on the three axes.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Cubic` | `"Cubic"` | Struts along the cell's edges. |
| `Bcc` | `"Bcc"` | Body-centred cubic: struts from the corners to the centre. |
| `Fcc` | `"Fcc"` | Face-centred cubic: struts along the face diagonals. |
| `Octet` | `"Octet"` | Octet truss: the face diagonals and the links between face centres. |
| `Kelvin` | `"Kelvin"` | Kelvin cell: the edges of the truncated octahedron. |

#### FieldOp

A boolean of two implicit fields.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Union` | `"Union"` | Both. |
| `Subtract` | `"Subtract"` | The first minus the second. |
| `Intersect` | `"Intersect"` | What both hold. |

#### ImplicitParam

A named number of an implicit expression.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The name the expression refers to (`Cell`). |
| `value` | number |  | yes | Its value; a length in mm for the built-in names. |

#### MeshConversion

Convert to Mesh: an implicit feature meshed for export. The mesh is made on update, not stored; it is checked for a closed 2-manifold and its distance from the surface is measured.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `source` | integer >= 0 or `null` |  | yes | Id of the implicit feature meshed; `null`: the feature fails. |
| `tolerance` | number |  | yes | The largest distance of the triangles from the surface asked for, mm, more than 0; the cell size is twice it. Parameter `Tolerance`. |
| `method` | [MeshMethod](#meshmethod) |  | no | How vertices are placed. Default `"DualContouring"`. |

#### MeshMethod

How a Convert to Mesh places its vertices.

| Alternative | JSON form | Meaning |
|---|---|---|
| `DualContouring` | `"DualContouring"` | On the tangent planes of the surface: sharp edges and corners kept. |
| `SurfaceNets` | `"SurfaceNets"` | At the mean of the edge crossings: smooth, edges rounded by about a cell. |

#### SolidConversion

Convert to Solid: a Generative Texture result (an implicit feature, a Convert to Mesh or a classic feature made on a texture) rebuilt as a B-rep solid and added to the body like a Close Surface. The solid is made on update, not stored: the result is meshed at the tolerance; every triangle is traced to the input face, plane or sphere that makes the surface there, and the triangles of one such face at one level become one exact face (the input face moved by the level: a skin's inner face, a sleeve's bore). The rest become planar facets, merged until the face budget is met as long as they stay within the tolerance of the mesh. Face names: an exact face is its input face copied by this feature (copy number 1 for a skin's inner wall, as Shell names it; 2, 3, ... for its other levels nearest the face first, 2 the face itself), a facet `Facet.<n>`, a plane or sphere of the expression itself `Side.<n>`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `source` | integer >= 0 or `null` |  | yes | Id of the Generative Texture result converted; `null`: the feature fails. |
| `tolerance` | number | mm | yes | The largest distance of the solid from the texture's surface asked for, more than 0; the mesh cell is twice it (parameter `Tolerance`). |
| `face_budget` | integer >= 0 |  | yes | The most faces wanted, at least 1 (parameter `FaceBudget`). A budget the tolerance cannot hold leaves more faces and warns. |
| `exact` | boolean |  | no | Rebuild exact faces from the input faces, planes and spheres; `false`: facets only. Default `true`. |

#### GsdOffset

An Offset: every face of the surface moved along its outward normal, the faces, edges and vertices kept. A constant face takes the exact offset of its surface (planes, cylinders, cones, spheres and tori stay analytic, free-form faces are fitted within a tenth of the modelling tolerance); a variable face is refitted through its points moved by a distance that runs, by inverse square distance weighting, between the constant distances of the neighbours it shares edges with, so it meets them tangent continuous. The surface must be tangent continuous across its inner edges, and two tangent faces need the same distance unless one is variable. Its faces are the input faces copied (copy 1, copy 2 for the second side of `both_sides`).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `mode` | [OffsetMode](#offsetmode) |  | no | Which offset. Default `Offset`. |
| `surface` | [Reference](#reference) or `null` |  | yes | The surface (`Plane` of a geometry feature whose result is a sheet) or one face of any body. `null` until one is picked. |
| `distance` | number | mm | yes | The distance along the surface's normal (parameter `Offset`); negative goes the other way. The distance of every face that `parts` does not list. |
| `reversed` | boolean |  | no | Offset to the other side of the surface. Default `false`. |
| `both_sides` | boolean |  | no | Both sides at once, one sheet of the two offsets (`Offset` and `Rough` modes). Default `false`. |
| `removed` | array of [Reference](#reference) |  | no | Faces of the surface left out of the offset (`Offset` mode). Default empty. |
| `parts` | array of [OffsetPart](#offsetpart) |  | no | Faces with their own distance (`Variable` mode). Default empty. |
| `deviation` | number | mm | no | How far a Rough offset may lie from the exact one (parameter `Deviation`). Default 1. |
| `along` | [OffsetLaw](#offsetlaw) |  | no | `Variable` mode: the distance runs along a curve, over every face; `parts` has no say then. Absent: it does not. |
| `over` | [Reference](#reference) |  | no | `Variable` mode: a Layup on this surface (`Plane` of the feature); the distance is the height of its plies, made smooth over their ends, and `distance` more; `along` and `parts` have no say then. Absent: none. |

#### OffsetLaw

Along what, and how, the distance of a Variable Offset runs: a place of the surface takes the distance at the place of the curve nearest to it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `along` | [Reference](#reference) |  | yes | The curve: a sketch, a curve or an edge. |
| `law` | [SweepLaw](#sweeplaw) |  | no | How it runs from the offset's `distance` at the start of the curve to `end` at its end, over the length. Default `Constant`. |
| `end` | number | mm | no | The distance at the end of the curve (parameter `EndOffset`). Default 0. |
| `by` | [Reference](#reference) |  | no | A Knowledge Law giving a length, over the length of the curve: it replaces both distances. Absent: none. |

#### OffsetMode

Which offset of a `GsdOffset`.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Offset` | `"Offset"` | One distance for the whole surface, with sub-elements to remove. |
| `Variable` | `"Variable"` | A distance per face: constant, or running between the neighbours'. |
| `Rough` | `"Rough"` | Every free-form face fitted within `deviation`, the faces healed together. |

#### OffsetPart

One face of a Variable Offset.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `face` | [Reference](#reference) |  | yes | A face of the offset surface. |
| `variable` | boolean |  | no | The distance runs between the constant distances of the neighbours; `distance` is unused. Default `false`. |
| `distance` | number | mm | no | The face's constant distance. Default 0. |

#### GsdExtrapolate

An Extrapolate: a surface grown past boundary edges, or a curve past one end. From every point of a boundary edge the extension runs in the face's tangent plane out of the face, square to the edge or, towards its ends, turning to follow the boundary edges that meet it there (`normal_extremities` false); tangent continuity runs straight on, curvature continuity on the circle of the surface's normal curvature that way. A curve runs on along its tangent, or on its osculating circle. Assembled, the result holds the input faces copied (copy 1) and the extensions, `Side` 1, 2, ...

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `boundary` | array of [Reference](#reference) |  | no | Free edges of the surface, or one point or vertex naming the end of the curve. Default empty. |
| `extrapolated` | [Reference](#reference) or `null` |  | yes | The surface or curve (`Plane` of a geometry feature). `null` until one is picked. |
| `limit` | [ExtrapolateLimit](#extrapolatelimit) |  | no | Where it stops. Default `Length`. |
| `length` | number | mm | yes | The length (parameter `Length`). |
| `up_to` | [Reference](#reference) |  | no | The plane, planar face or surface of an `UpTo` limit. |
| `continuity` | [SurfaceContinuity](#surfacecontinuity) |  | no | `Tangent` or `Curvature`. Default `Tangent`. |
| `bend` | [ExtrapolateBend](#extrapolatebend) |  | no | How it bends on with `Curvature`. Default `Even`. |
| `normal_extremities` | boolean |  | no | Square to the boundary at its ends too. Default `false` (Tangent). |
| `assemble` | boolean |  | no | The result holds the input with the extension (Assemble result). Default `true`. |

#### ExtrapolateBend

How a curvature continuous Extrapolate bends on.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Even` | `"Even"` | On the circle of the bend at the boundary. |
| `Fading` | `"Fading"` | Ever less, straight at the end of the length. |
| `Own` | `"Own"` | By its own equation: a free-form one by at most 0.3 of its last span. |

#### ExtrapolateLimit

Where an Extrapolate stops.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Length` | `"Length"` | At `length` from the boundary. |
| `UpTo` | `"UpTo"` | At the plane of `up_to`. |

#### SurfaceContinuity

How an extension or a blend meets its surface.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Point` | `"Point"` | Through the curve only. |
| `Tangent` | `"Tangent"` | Tangent to the surface. |
| `Curvature` | `"Curvature"` | Tangent, with the surface's normal curvature across the curve. |

#### GsdBlend

A Blend: the surface between two curves. Both curves run from 0 to 1, every curve of a chain over its share of the chain's length (Ratio coupling); a closed curve starts at its closing point. Across, the blend runs on the quintic Hermite curve with each end's velocity and acceleration: the chord for point continuity, `tension` times the chord length along the support square to the curve for tangent continuity, and the support's normal curvature for curvature continuity. Its faces are `Side` 1, 2, ... (one between every two corners of either curve).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [BlendEnd](#blendend) |  | yes | The first curve and how the blend leaves its support. |
| `second` | [BlendEnd](#blendend) |  | yes | The second curve. |

#### BlendEnd

One side of a Blend.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curve` | [Reference](#reference) or `null` |  | yes | The curve: a wire result, an edge, a sketch or a sketch element. `null` until one is picked. |
| `support` | [Reference](#reference) |  | no | The surface or face the curve lies on. Without one the side is point continuous. |
| `continuity` | [SurfaceContinuity](#surfacecontinuity) |  | no | Default `Tangent`. |
| `tension` | number |  | yes | The tangent's length as a share of the distance between the curves, more than 0 (parameters `FirstTension`, `SecondTension`); default 1. |
| `flip` | boolean |  | no | Leave the support away from the other curve. Default `false`. |
| `closing` | [Reference](#reference) |  | no | The closing point of a closed curve: where the blend starts on it. |
| `trim` | boolean |  | no | The support loses its part on the blend's side of the curve and is joined to the blend. Default `false`. |
| `coupled` | array of [Reference](#reference) |  | no | Points of the curve, each joined across the blend to the point with the same place in the other side's list, as many there. |
| `tension_law` | [SweepLaw](#sweeplaw) |  | no | How the tension runs along the curve, from `tension` to `tension_end`; on a closed curve there and back. Default `Constant`. |
| `tension_end` | number |  | no | The tension at the end of the curve (parameters `FirstEndTension`, `SecondEndTension`). Default 1. |
| `rate` | boolean |  | no | With `Curvature`: the rate at which the support's bend changes along its section is met too. Default `false`. |
| `bulge` | number |  | no | How much longer the blend runs on along the support before it turns (parameters `FirstBulge`, `SecondBulge`), -20 to 20. Default 0: as the tension gives it. |
| `led` | array of boolean |  | no | Two values, for the start and the end of an open curve: the blend's border goes on along the border the support has there, not square to the curve. Default both `false`. |

#### GsdFillet

A Fillet between two surfaces: the round's faces are `Fillet`, those of the trimmed surfaces copies of their own.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [FilletSupport](#filletsupport) |  | yes | The first surface. |
| `second` | [FilletSupport](#filletsupport) |  | yes | The second surface. |
| `radius` | number | mm | yes | The ball's radius (parameter `Radius`). |
| `section` | [FilletSection](#filletsection) |  | no | The shape of the section. Default `Circular`. |
| `conic` | number |  | no | `Conic`: 0.05 (flat) to 0.95 (nearly the sharp edge). Default 0.5. |
| `tension` | number |  | no | `Curvature`: 0.05 to 0.95, how long the section stays by the surfaces. Default 0.5. |
| `untrimmed` | boolean |  | no | The surfaces stay whole and the result is the round alone. Default `false`. |
| `size` | [RoundSize](#roundsize) |  | no | What gives the size of the ball. Default `Radius`. |
| `end_radius` | number | mm | no | `TwoRadii`: the radius at the other end (parameter `EndRadius`); `radius` is that at the end from which the first surface lies on the left, seen from the ball. Default 5. |
| `variation` | [Variation](#variation) |  | no | `TwoRadii`: how the one radius goes over into the other. Default `Cubic`. |
| `width` | number | mm | no | `Width`: the straight distance of the lines of contact (parameter `Width`). Default 5. |
| `hold` | array of [Reference](#reference) |  | no | `HoldCurve`: edges of one of the two faces the round reaches up to. Default: none. |
| `long` | boolean |  | no | The round goes on past the end of the shorter surface to that of the longer one. Default `false`: it ends with the shorter one. |
| `stops` | array of [Reference](#reference) |  | no | Up to two points or planes the round begins and ends at. Default: none. |
| `other_part` | boolean |  | no | With one stop the shorter part of the round stays, not the longer one. Default `false`. |
| `whole_first` | boolean |  | no | The first surface stays whole while the second is trimmed. Default `false`. |
| `whole_second` | boolean |  | no | The second surface stays whole while the first is trimmed. Default `false`. |
| `middle` | [FilletSupport](#filletsupport) |  | no | A third surface between the two that the round takes the place of; the size then follows from the three. Default: none. |

#### RoundSize

What gives the size of the ball of a Fillet between surfaces.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Radius` | `"Radius"` | One radius. |
| `TwoRadii` | `"TwoRadii"` | A radius at each end. |
| `Width` | `"Width"` | The straight distance of the lines of contact. |
| `HoldCurve` | `"HoldCurve"` | The edges in `hold`. |

#### FilletSupport

A surface a Fillet between surfaces rolls on.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `surface` | [Reference](#reference) or `null` |  | yes | A face (of a surface: the whole surface is trimmed; or of a solid), or a surface of one face. `null` until one is picked. |
| `reversed` | boolean |  | no | The ball lies on the other side. Default `false`. |

#### SkinFillet

Edges of one surface rounded. The rounds are its `Fillet` and `FilletCorner` faces, the others copies of the surface's.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `surface` | [Reference](#reference) or `null` |  | yes | The surface as a whole. `null` until an edge is picked. |
| `fillet` | [EdgeFillet](#edgefillet) |  | yes | The edges, by name in that surface, and the options of a round. |

#### GsdSmooth

A Curve Smooth. `Corners`: near each corner and each jump of curvature a curve of degree 5 takes the place of the old one, as long as the deviation allows; the rest stays. `Even`: the whole curve becomes one cubic B-spline whose bend changes evenly, nowhere farther off than the deviation.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `way` | [SmoothWay](#smoothway) |  | no | What it does. Default `Corners`. |
| `curve` | [Reference](#reference) or `null` |  | yes | The curve, one chain. `null` until one is picked. |
| `deviation` | number | mm | yes | How far the new curve may leave the old one (parameter `Deviation`). |
| `corners_only` | boolean |  | no | `Corners`: only corners are taken out, not places where the curvature jumps. Default `false`. |
| `ends` | [SmoothEnds](#smoothends) |  | no | `Even`: what the ends of an open curve keep. Default `Direction`. |

#### SmoothWay

What a Curve Smooth does.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Corners` | `"Corners"` | Takes out corners and jumps of curvature. |
| `Even` | `"Even"` | Evens out the whole curve. |
| `One` | `"One"` | The run becomes one curve: the line or the circle it lies on, else one cubic B-spline with few control points. Its corners stay. |

#### SmoothEnds

What the ends of an open curve keep when it is evened out.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Point` | `"Point"` | The point. |
| `Direction` | `"Direction"` | The point and the direction. |
| `Bend` | `"Bend"` | The point, the direction and the curvature. |

#### TableCurve

A Curve from a Table (docs/design/table-curve.md): a spline through the points of a table, a smoother one near them, or lines.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `text` | string |  | yes | The table as it was typed, pasted or read: comma, semicolon or tab separated, or with blanks between the numbers; lines end with a line break. |
| `file` | string |  | no | Where it was read from; Update reads it again. Absent: no file. |
| `columns` | array of integer >= 0 |  | yes | The columns (from 1) of the three coordinates; 0: that coordinate is zero. |
| `unit` | [TableUnit](#tableunit) |  | no | The unit of the numbers. Default `Millimetre`. |
| `skip` | integer >= 0 |  | no | Lines left out at the top. Absent: all before the first that has numbers in the chosen columns. |
| `way` | [TableWay](#tableway) |  | no | How the curve follows the points. Default `Through`. |
| `tolerance` | number | mm | yes | How far a point may lie off a smoothed curve (parameter `Tolerance`). |
| `closed` | boolean |  | no | The curve comes back to its first point. Default `false`. |
| `corners` | array of integer >= 0 |  | no | The points (from 1) where the curve has a corner. Default none. |
| `corner_angle` | number | rad | no | A corner wherever the points turn by more (parameter `CornerAngle`). Absent: only the corners given. |
| `start` | [Reference](#reference) |  | no | A direction the curve leaves its first point along, taken the way the points run. |
| `end` | [Reference](#reference) |  | no | A direction the curve reaches its last point along. |
| `plane` | [Reference](#reference) |  | no | The plane whose axes and normal the coordinates are along. Absent: the axes of the part. |
| `at` | `[x, y, z]` | mm | no | Where the table's origin lies in those axes (parameters `X`, `Y`, `Z`). Default zero. |
| `scale` | number |  | yes | Parameter `Scale`. |
| `angle` | number | rad | no | The turn about the table's origin in the plane (parameter `Angle`). Default 0. |
| `mirrored` | boolean |  | no | The second coordinate counts the other way. Default `false`. |
| `cam` | [CamLift](#camlift) |  | no | The curve is the outline of a cam: its points come from this lift and not from `text`. Absent: no cam. |
| `sheet` | [TableSheet](#tablesheet) or `null` |  | no | One surface over the rows of the table instead of a curve; `way`, `tolerance` and `closed` (along the rows) hold for it, corners and end directions do not. |

#### CamLift

A cam told by the lift of its follower, which stands along the second axis over the origin.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `rows` | array of array of number |  | yes | Two rows at least: an angle of the cam in radians, rising within one turn, and the lift there in mm. The end of the turn may be left out. |
| `between` | [CamBetween](#cambetween) |  | no | How the lift goes from one row to the next. Default `Rest`. |
| `base` | number | mm | yes | The radius of the cam where the lift is 0 (parameter `BaseRadius`). |
| `roller` | number | mm | no | The radius of the roller on the cam (parameter `RollerRadius`). Absent: a flat plate. |
| `beside` | number | mm | no | How far beside the axis of the cam the roller goes up and down (parameter `Beside`). Default 0. |
| `clockwise` | boolean |  | no | The cam turns clockwise. Default `false`. |

#### CamBetween

How the lift of a cam goes between two rows.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Rest` | `"Rest"` | It rests at every row. |
| `Steady` | `"Steady"` | Cubic pieces that never go beyond the rows. |
| `Smooth` | `"Smooth"` | A cubic spline closed over the turn. |

#### TableSheet

A surface over the rows of a table.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `per_row` | integer >= 0 |  | yes | Points of a row; 0: an empty line parts two rows. |
| `closed` | boolean |  | no | From the last row back to the first. Default false. |
| `degree` | array of integer >= 0 |  | yes | Across the rows and along them, 1 to 15 each. |

#### TableUnit

The unit of the numbers in a table of points.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Micrometre` | `"Micrometre"` | 0.001 mm. |
| `Millimetre` | `"Millimetre"` | 1 mm. |
| `Centimetre` | `"Centimetre"` | 10 mm. |
| `Metre` | `"Metre"` | 1000 mm. |
| `Inch` | `"Inch"` | 25.4 mm. |
| `Foot` | `"Foot"` | 304.8 mm. |

#### TableWay

How a curve follows the points of a table.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Through` | `"Through"` | A spline through every point. |
| `Smoothed` | `"Smoothed"` | A smoother spline within the tolerance of every point. |
| `Lines` | `"Lines"` | Straight from point to point. |

#### GsdDevelop

A Develop: the flat side lies against the surface with the plane's origin on `point` and its first axis along `direction`; lengths and angles stay.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `way` | [DevelopWay](#developway) |  | no | Default `Wrap`. |
| `curve` | [Reference](#reference) or `null` |  | yes | The curves. `null` until one is picked. |
| `surface` | [Reference](#reference) or `null` |  | yes | A face or a surface of one face that bends in one direction only. `null` until one is picked. |
| `plane` | [Reference](#reference) |  | no | The flat side. Absent: the plane of the curve's sketch, else the plane it lies in; `Unroll`: the tangent plane at `point`. |
| `point` | [Reference](#reference) |  | no | The place on the surface that stays with the plane's origin. Absent: the one nearest to that origin; `Unroll`: where the curve starts. |
| `direction` | [Reference](#reference) |  | no | The direction that stays with the plane's first axis. Absent: that axis; `Unroll` without a plane: across the rulings. |
| `mirrored` | boolean |  | no | The flat side seen from its other face. Default `false`. |
| `stretch` | [LeastStretch](#leaststretch) or `null` |  | no | The surface bends two ways and is laid flat with the least stretch; unrolling, `curve` may then be `null` for the outline of the surface. Absent: lengths stay, and a surface that bends two ways is refused. |

#### LeastStretch

How a surface that bends two ways is laid flat.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `keep` | [Reference](#reference) or `null` |  | no | A curve on the surface along which lengths stay. |

#### DevelopWay

Which way a Develop takes its curves.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Wrap` | `"Wrap"` | From a plane onto the surface. |
| `Unroll` | `"Unroll"` | From the surface into a plane. |

#### RemoveFace

Remove Face: faces of the body taken away and the gap closed by extending their neighbours, as if the boss, rib or round they made had never been modelled.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `faces` | array of [FaceName](#facename) |  | yes | The faces to remove, by name in the body before the feature, in selection order. |
| `keep` | array of [FaceName](#facename) |  | no | Faces that must stay: the feature fails, naming them, when healing would take one away. Default empty. |

#### ReplaceFace

Replace Face: faces of the body replaced by a surface, their neighbours extended or trimmed to meet it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `faces` | array of [FaceName](#facename) |  | yes | The faces to replace, by name in the body before the feature, in selection order. |
| `surface` | [Reference](#reference) or `null` |  | no | The replacing surface: a plane, a face or a surface result. Default `null`: the feature fails. |
| `reverse` | boolean |  | no | Keep the material on the other side of the surface. Default `false`. |

#### MoveFace

Move Face: faces of the body moved, turned or given another radius, whatever made them; their neighbours are run on or cut back, and rounds beside them keep their radius.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `faces` | array of [FaceName](#facename) |  | yes | The faces, by name in the body before the feature, in selection order. |
| `way` | [MoveWay](#moveway) |  | yes | How they move. |
| `smooth` | boolean |  | no | Faces that run smoothly on from them move with them; `false`: such faces refuse the feature. Default `true`. |

#### MoveWay

How the faces of a Move Face move.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Shift` | `{"Shift": {...}}`, members below | By a distance along a direction. |
| `Turn` | `{"Turn": {...}}`, members below | About an axis. |
| `Size` | `{"Size": {...}}`, members below | Another radius in the same place. |

Members of `Shift`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `distance` | number | mm | yes | How far, negative the other way (parameter `Distance`). |
| `direction` | [Reference](#reference) |  | no | A line, an edge, an axis or the normal of a plane. Absent: square to the first face, out of the material. |

Members of `Turn`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `angle` | number | rad | yes | Right-handed about the axis, below 180 degrees (parameter `Angle`). |
| `axis` | [Reference](#reference) |  | no | A line, an edge or an axis. Absent: the line through the middle of the first face along its longest edge. |

Members of `Size`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `radius` | number | mm | yes | The new radius of the bores, pins or rounds, greater than 0 (parameter `Radius`). |

#### RemoveLump

Remove Lump: the separate pieces of a body holding a face to remove are taken away; with faces to keep, every piece holding none of them goes too.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `faces` | array of [FaceName](#facename) |  | yes | Faces of the lumps to remove, by name in the body before the feature. |
| `keep` | array of [FaceName](#facename) |  | no | Faces of the lumps to keep; the other lumps are removed. Default empty. |

#### UnionTrim

Union Trim: the operated body united with the body this feature is in, without the pieces of either that stand out of the other and are to go. The operated body is shown under the feature like that of an Add.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `body` | integer >= 0 |  | yes | Id of the operated body, as in `BodyOperation`. |
| `remove` | array of [FaceName](#facename) |  | no | Faces of either body; the pieces they bound go. Default empty. |
| `keep` | array of [FaceName](#facename) |  | no | Faces of either body; of a body with one, only the pieces these faces bound stay. Default empty. |
| `without_middle` | boolean |  | no | The piece both bodies share goes too. Default `false`. |

#### SolidCombine

Solid Combine: the material common to the extrusions of two profiles, each along its own direction through everything, added like a Pad. Faces swept by the first profile are `Side`, by the second `OtherSide`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | integer >= 0 or `null` |  | no | Id of the first profile's sketch, or of the feature that made the face or curve in `first_profile`. Default `null`: the feature fails. |
| `second` | integer >= 0 or `null` |  | no | The same for the second profile; the directions of the two are not parallel. Default `null`. |
| `first_profile` | [ProfileSource](#profilesource) |  | no | What of `first` is the profile, or a face or curve in its place. Absent: the whole sketch. |
| `second_profile` | [ProfileSource](#profilesource) |  | no | The same for `second`. |
| `first_direction` | [Reference](#reference) |  | no | The direction the first profile is extruded along: a line, a straight edge, a plane (its normal) or an axis, not in the plane of the profile. Absent: normal to the profile. |
| `second_direction` | [Reference](#reference) |  | no | The same for the second profile. |

#### CurveOffset3D

A 3D Curve Offset: every point of the curve moved by `distance` along the pulling direction crossed with the curve's tangent, so it keeps its height along the direction. Lines stay lines, others are cubic B-splines through offset points; outer corners get an arc of the distance about the pulling direction, inner corners are trimmed where the offsets meet. A wire.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curve` | [Reference](#reference) or `null` |  | yes | The curve: a wire result, an edge or a sketch, in one piece. `null` until one is picked. |
| `direction` | [Reference](#reference) or `null` |  | yes | The pulling direction: a line, an edge, a plane (its normal) or an axis. `null` until one is picked. |
| `distance` | number | mm | yes | The offset, more than 0 (parameter `Offset`). |
| `reversed` | boolean |  | no | Offset to the other side. Default `false`. |

#### Combine

A Combine: the curve where the extrusion of `first` along its direction crosses the extrusion of `second` along its own. Without directions (Normal) each curve is extruded along the normal of its plane. A wire.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [Reference](#reference) or `null` |  | yes | The first curve. `null` until one is picked. |
| `second` | [Reference](#reference) or `null` |  | yes | The second curve. `null` until one is picked. |
| `first_direction` | [Reference](#reference) |  | no | The first curve's direction (Along directions). Absent: Normal. |
| `second_direction` | [Reference](#reference) |  | no | The second curve's direction. |

#### ReflectLine

A Reflect Line: the curves of the support where the angle between the direction and the surface's normal (or its tangent plane, `tangent`) is `angle`. Traced on the faces' parameters and fitted. A wire.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `support` | [Reference](#reference) or `null` |  | yes | A surface, a solid's skin or a face. `null` until one is picked. |
| `direction` | [Reference](#reference) or `null` |  | yes | A line, an edge, a plane or an axis. `null` until one is picked. |
| `source` | [Reference](#reference) |  | no | In place of the direction: the way from each place of the surface to this point. |
| `angle` | number | rad | yes | From 0 to pi (parameter `Angle`); pi/2 from the normal gives the silhouette. |
| `tangent` | boolean |  | no | The angle is from the tangent plane. Default `false` (from the normal). |

#### Spine

A Spine: a curve through the middle of every planar section, in order, leaving each along its plane's normal; through a plane it passes at the point nearest the previous section. A wire.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sections` | array of [Reference](#reference) |  | yes | Planar curves or planes, in order; two at least. |

#### IsoCurve

An Isoparametric Curve: the curve of a face along which one surface parameter keeps its value at the point (the face's nearest point). A wire, cut to the face.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `support` | [Reference](#reference) or `null` |  | yes | The face or one-face surface. `null` until one is picked. |
| `point` | [Reference](#reference) or `null` |  | yes | The point it runs through. `null` until one is picked. |
| `swapped` | boolean |  | no | Along the other parameter. Default `false`. |
| `more` | array of [Reference](#reference) |  | no | Further points, a curve through each in the same wire. |

#### SpiralMode

How a Spiral's extent is given.

| Alternative | JSON form | Meaning |
|---|---|---|
| `AngleRadius` | `"AngleRadius"` | Revolutions and end angle, end radius. |
| `AnglePitch` | `"AnglePitch"` | Revolutions and end angle, pitch. |
| `RadiusPitch` | `"RadiusPitch"` | End radius and pitch. |

#### Spiral

A Spiral: a planar curve about the centre whose radius changes evenly with the angle turned (Archimedean), from `start_radius` at the reference direction. A wire.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `support` | [Reference](#reference) or `null` |  | yes | The plane or planar face. `null` until one is picked. |
| `center` | [Reference](#reference) or `null` |  | yes | The centre point, projected onto the plane. `null` until one is picked. |
| `reference` | [Reference](#reference) |  | no | Where angle 0 points. Absent: the plane's first axis. |
| `mode` | [SpiralMode](#spiralmode) |  | no | Default `AngleRadius`. |
| `start_radius` | number | mm | yes | Parameter `StartRadius`. |
| `end_radius` | number | mm | yes | Parameter `EndRadius` (`AngleRadius`, `RadiusPitch`). |
| `revolutions` | number |  | yes | Whole turns, parameter `Revolutions` (`AngleRadius`, `AnglePitch`). |
| `end_angle` | number | rad | yes | Past the turns, parameter `EndAngle`. |
| `pitch` | number | mm | yes | Radius gained per turn, parameter `Pitch` (`AnglePitch`, `RadiusPitch`). |
| `clockwise` | boolean |  | no | Turn clockwise about the plane's normal. Default `false`. |

#### ExtremumDirection

One direction of an Extremum.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `direction` | [Reference](#reference) or `null` |  | yes | A line, an edge, a plane or an axis. `null` until one is picked. |
| `max` | boolean |  | yes | Furthest along it (else least far). |

#### Extremum

An Extremum: the point of the element furthest (or least far) along `first`; `second` and `third` choose among points extreme alike. A point.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | [Reference](#reference) or `null` |  | yes | A curve, a surface, a face, a body or points. `null` until one is picked. |
| `first` | [ExtremumDirection](#extremumdirection) |  | yes | The first direction. |
| `second` | [ExtremumDirection](#extremumdirection) |  | no | The second direction. Absent: none. |
| `third` | [ExtremumDirection](#extremumdirection) |  | no | The third direction. Absent: none. |

#### PolarKind

What an Extremum Polar looks for.

| Alternative | JSON form | Meaning |
|---|---|---|
| `MaxRadius` | `"MaxRadius"` | The point furthest from the origin. |
| `MinRadius` | `"MinRadius"` | The point nearest the origin. |
| `MaxAngle` | `"MaxAngle"` | The point at the largest angle from the reference direction (0 to 2 pi, counter-clockwise about the support's normal). |
| `MinAngle` | `"MinAngle"` | The point at the smallest angle. |

#### ExtremumPolar

An Extremum Polar: the point of a planar contour with the largest or smallest radius or angle about an origin in the support plane. A point.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `kind` | [PolarKind](#polarkind) |  | yes | What it looks for. |
| `contour` | [Reference](#reference) or `null` |  | yes | A planar curve. `null` until one is picked. |
| `support` | [Reference](#reference) or `null` |  | yes | The contour's plane. `null` until one is picked. |
| `origin` | [Reference](#reference) |  | no | The origin, projected onto the plane. Absent: the plane's origin. |
| `reference` | [Reference](#reference) |  | no | Angle 0. Absent: the plane's first axis. |

#### SewSurface

Sew Surface: the surface becomes part of the body's boundary. When its boundary lies on the body's faces the material it closes off is added (the surface outside the body) or removed (inside it); when it cuts the body through, the side away from its normal is kept, as Split does. Faces from the surface are copied by the feature (copy 1).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `surface` | [Reference](#reference) or `null` |  | yes | The surface: a surface result, a face or a sheet. `null` until one is picked. |
| `other_side` | boolean |  | no | For a surface cutting through: keep the other side. Default `false`. |

#### TritangentFillet

Tritangent Fillet: the face to remove replaced by a round that touches it and the two faces to fillet; the radius follows from the faces (half the width of a rib).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `faces` | array of [FaceName](#facename) |  | yes | The two faces to fillet (the sides of a rib), by name in the body before the feature. |
| `removed` | array of [FaceName](#facename) |  | yes | The face to remove (the top of the rib): one name. |

#### FaceFillet

Face-Face Fillet: a ball rolls between two faces of the body, across steps, gaps and edges between them; the round takes the place of whatever lies between the lines it touches them along.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `faces` | array of [FaceName](#facename) |  | yes | The two faces, by name in the body before the feature. |
| `radius` | number |  | yes | The ball's radius in mm (parameter `Radius`); greater than 0. With the size `TwoRadii` the one at the end from which the first face lies on the left, seen from outside; not used with `HoldCurve`. |
| `size` | [FaceFilletSize](#facefilletsize) |  | no | What gives the size. Absent: `Radius`. |
| `end_radius` | number |  | no | With `TwoRadii`, the radius in mm at the other end (parameter `EndRadius`); greater than 0. Absent: 5. |
| `variation` | [Variation](#variation) |  | no | With `TwoRadii`, how the radius goes over from one end to the other. Absent: `Cubic`. |
| `hold` | array of array of [FaceName](#facename), or [NumberedMeet](#numberedmeet) |  | no | With `HoldCurve`, edges of one of the two faces that follow each other smoothly, by the faces that meet there in the body before the feature: the round touches that face along them. Absent: none. |
| `section` | [FilletSection](#filletsection) |  | no | The shape of the section. Absent: `Circular`. |
| `conic` | number |  | no | The conic parameter, 0.05 to 0.95 (parameter `ConicParameter`). Absent: 0.5. |
| `tension` | number |  | no | The tension of a curvature continuous section, 0.05 to 0.95 (parameter `Tension`). Absent: 0.5. |

#### FaceFilletSize

What gives the size of a face-face fillet.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Radius` | `"Radius"` | One radius (`radius`). |
| `TwoRadii` | `"TwoRadii"` | A radius at each end (`radius` and `end_radius`). |
| `HoldCurve` | `"HoldCurve"` | The edges in `hold`: the ball is as large everywhere as it takes to touch their face along them. |

#### AxisToAxis

Axis To Axis: the body's solid moved by the rigid motion that takes the reference axis system onto the target one (origin onto origin, X onto X, Y onto Y). Every face keeps its topological name.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `reference` | [Reference](#reference) |  | yes | The axis system the body is placed by: `Plane` with the id of an axis system feature, or a `Frame` of one (any part stands for its system); a `Frame` without `system` is the part's own axes. |
| `target` | [Reference](#reference) |  | yes | The axis system the body goes to, given as `reference`. |

#### Affinity

Affinity: the body's solid stretched about an axis system by a ratio along each of its axes. It is done as a uniform scaling by the ratio two axes share, then a scaling along each axis whose ratio differs; a curved face that would leave its analytic class (a cylinder across its axis, a sphere unless all ratios are equal) fails with the face named. Every face keeps its topological name.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `origin` | [Reference](#reference) |  | no | The origin: a point, vertex, sketch point or `Frame` origin. Absent: the part origin. |
| `plane` | [Reference](#reference) |  | no | The XY plane: a plane, a planar face or a `Frame` plane; its normal is Z. Absent: the part's XY plane. |
| `axis` | [Reference](#reference) |  | no | The X axis, seen in the XY plane: a line, a straight edge, an axis. Absent: the part's X axis seen in the plane (the plane's own first axis when X is normal to it). |
| `ratios` | array of number |  | yes | The ratios along X, Y and Z, each greater than 0; 1 leaves that direction as it is. |

#### BladedWheel

A hub with a crown of blades and their root fillets, the passage of the fluid in one sector, or the housing, added to the body. Its faces are `Side` (hub 1 and up, ring 101 and up, passage 201 and up, blades 1000 and up, 40 numbers a blade) and `Fillet` (the fillets at the feet of the blades).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `spec` | [WheelSpec](#wheelspec) |  | yes | The dimensions of the wheel. |
| `duty` | [WheelDuty](#wheelduty) |  | no | What the wheel was sized for. The dimensions are what counts; this fills the dialog again. |
| `running` | [WheelRunning](#wheelrunning) |  | no | The running state the tip clearance was found from; the clearance is what counts, this fills the dialog again. Absent: typed. |
| `result` | [WheelResult](#wheelresult) |  | no | What is made of the dimensions. Absent: `Wheel`. |
| `wall` | number |  | no | Thickness of the housing in mm (parameter `Wall`). Absent: 2. |
| `of` | integer >= 0 |  | no | Id of another Bladed Wheel whose dimensions are used instead of `spec`. |
| `plane` | [Reference](#reference) |  | no | The plane the back of the wheel stands on; the axis is its normal. Absent: the XY plane. |
| `center` | [Reference](#reference) |  | no | A point on the axis. Absent: the point of the plane closest to the origin. |
| `reversed` | boolean |  | no | The front looks against the normal of the plane. Absent: `false`. |

#### WheelSpec

The dimensions of a bladed wheel. Front and back are the two ends along the axis; a radial wheel has its eye in front and its rim at the back. Angles are measured from the direction of the flow path (hub, mid-span, tip), positive the way the kind of wheel turns the flow.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `kind` | [WheelKind](#wheelkind) |  | yes | The kind of wheel. |
| `clockwise` | boolean |  | yes | It turns clockwise seen from the front. |
| `front_hub` | number | mm | yes | Hub diameter at the front (parameter `FrontHub`). |
| `front_tip` | number | mm | yes | Casing diameter at the front (parameter `FrontTip`). |
| `back_hub` | number | mm | yes | Hub diameter at the back of an axial wheel (parameter `BackHub`). |
| `back_tip` | number | mm | yes | Casing diameter at the back; the diameter of a radial wheel (parameter `BackTip`). |
| `width` | number | mm | yes | Width of the flow path at the rim of a radial wheel (parameter `Width`). |
| `length` | number | mm | yes | Length along the axis of the blades of a radial wheel, of the hub of an axial one (parameter `Length`). |
| `chords` | array of number |  | yes | Length of an axial blade along the axis at the hub and at the tip, mm (parameters `Chord\Hub`, `Chord\Tip`). |
| `blades` | integer >= 0 |  | yes | Number of full blades (parameter `Blades`). |
| `splitters` | number |  | yes | Part of the blade length at which a splitter between two full blades starts; 0: none (parameter `SplitterStart`). |
| `front_angles` | array of number |  | yes | Blade angles at the front edge, rad (parameters `FrontAngle\Hub`, `\Mean`, `\Tip`). |
| `back_angles` | array of number |  | yes | Blade angles at the back edge, rad (parameters `BackAngle\Hub`, `\Mean`, `\Tip`). |
| `thickness` | array of number |  | yes | Largest thickness at the hub and at the tip, mm (parameters `Thickness\Hub`, `Thickness\Tip`). |
| `edges` | array of number |  | yes | Thickness at the leading and the trailing edge over the largest (parameters `LeadingThickness`, `TrailingThickness`). |
| `thickest_at` | number |  | yes | Where along the blade it is thickest, 0.1 to 0.9 (parameter `ThickestAt`). |
| `nose` | number |  | yes | Length of the elliptic leading edge in half thicknesses; 1 is round (parameter `Nose`). |
| `fibres` | [WheelFibres](#wheelfibres) |  | yes | How the lines from hub to tip run. |
| `stacking` | number |  | yes | Where along the blade its sections are lined up, 0 front to 1 back (parameter `Stacking`). |
| `lean` | number | rad | yes | Lean of that line in the direction of rotation (parameter `Lean`). |
| `loading` | number |  | yes | Turning towards the front (1) or the back (-1) (parameter `Loading`). |
| `fillet` | number | mm | yes | Radius of the root fillets; 0: none (parameter `Fillet`). |
| `clearance` | number | mm | yes | Gap between free tips and the casing (parameter `Clearance`). |
| `ring` | number | mm | yes | Thickness of the ring around the blades; 0: free tips (parameter `Ring`). |
| `bore` | number | mm | yes | Diameter of the bore; 0: none (parameter `Bore`). |
| `disc` | number | mm | yes | Thickness of a radial wheel's disc at its rim (parameter `Disc`). |
| `boss` | number | mm | yes | How far a radial wheel's hub stands out before the blades (parameter `Boss`). |
| `section` | [WheelSection](#wheelsection) |  | no | The thickness of a known section instead of the typed one. Absent: `Typed`. |
| `middle` | [WheelMiddle](#wheelmiddle) |  | no | How the blade angles run from the front to the back edge. Absent: `Angles`. |
| `hand` | [WheelShaping](#wheelshaping) |  | no | Changes of its curves by hand. Absent: as sized. |

#### WheelSection

How the thickness runs along a blade.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Typed` | `"Typed"` | By `edges`, `thickest_at` and `nose`. |
| `FourDigit` | `"FourDigit"` | The four-digit family of NACA report 460; `edges` gives the back edge alone. |
| `Series65` | `"Series65"` | The thickness of 65-010 of NACA report 824, scaled; `edges` gives the back edge alone. |

#### WheelMiddle

How the blade angles run from the front to the back edge.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Angles` | `"Angles"` | From one to the other, early or late by `loading`. |
| `EvenLoad` | `"EvenLoad"` | As the middle line of a section with an even load. |
| `Loaded` | `{"Loaded": {...}}`, members below | So that the blade takes its load where it is told to. |

Members of `Loaded`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `hub` | [WheelLoad](#wheelload) |  | yes | At the hub. |
| `tip` | [WheelLoad](#wheelload) |  | yes | At the tip. |

#### WheelLoad

The load of a blade along its way, 0 to 1: it grows evenly from the front edge, stays, and falls evenly to the back edge.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `full_from` | number |  | yes | Where it has grown to its full size, 0.02 at least (parameters `FullLoadFrom\Hub`, `FullLoadFrom\Tip`). |
| `full_to` | number |  | yes | Where it begins to fall, 0.98 at most (parameters `FullLoadTo\Hub`, `FullLoadTo\Tip`). |

#### WheelShaping

Points that move the curves of the blades away from the sized ones. Each is `[way, change]`: the way along the blade, 0.05 to 0.95 and rising, at most five. Between them the change runs smoothly, and is 0 at both ends.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `hub` | array of array of number |  | no | The hub line: the change away from the axis (at a rim: to the front) over the length of the line. |
| `casing` | array of array of number |  | no | The same for the casing line. |
| `angles` | array of array of array of number |  | no | Three lists: the blade angle at the hub, half way and at the tip, rad, positive as `back_angles`. |
| `thickness` | array of array of array of number |  | no | Two lists: the thickness at the hub and at the tip, the change over the sized one. |

#### WheelDuty

What a wheel has to do, in the units of the dialog.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `flow` | number |  | yes | Mass flow in kg/s; m³/h for a fan and a pump. |
| `rise` | number |  | yes | Pressure ratio of a compressor, power of a turbine in kW, pressure of a fan in Pa, head of a pump in m. |
| `speed` | number |  | yes | Revolutions per minute; 0: left to the sizing. |
| `diameter` | number |  | yes | Outer diameter in mm; 0: left to the sizing. |
| `temperature` | number |  | yes | Total temperature at the inlet in K. |
| `pressure` | number |  | yes | Total pressure at the inlet in bar. |
| `density` | number |  | yes | Density of the fluid of a fan or a pump in kg/m³. |
| `suction` | number |  | yes | Head above vapour pressure at the inlet of a pump in m; 0: not known. |

#### WheelRunning

The running state of a wheel and the gap over its tips wanted there.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `gap` | number | mm | yes | The gap wanted. |
| `speed` | number |  | yes | Revolutions per minute. |
| `wheel_temperature` | number |  | yes | Mean temperature of the wheel in K. |
| `housing_temperature` | number |  | yes | Mean temperature of the housing in K. |
| `wheel` | [WheelMetal](#wheelmetal) |  | yes | The material of the wheel. |
| `housing_expansion` | number |  | yes | Thermal expansion of the housing in 1e-6/K. |
| `whole` | boolean |  | no | All dimensions are those of the running wheel; wheel and housing are made with the cold ones. Absent: `false`. |

#### WheelMetal

What a wheel's material does when it is heated and spun.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `expansion` | number |  | yes | Thermal expansion in 1e-6/K. |
| `modulus` | number |  | yes | Young's modulus when hot in GPa. |
| `density` | number |  | yes | Density in kg/m³. |

#### WheelKind

The kind of a bladed wheel.

| Alternative | JSON form | Meaning |
|---|---|---|
| `RadialCompressor` | `"RadialCompressor"` | Flow from the eye in front to the rim. |
| `RadialTurbine` | `"RadialTurbine"` | Flow from the rim to the eye in front. |
| `AxialTurbine` | `"AxialTurbine"` | A turbine rotor passed along the axis. |
| `GuideVanes` | `"GuideVanes"` | Standing vanes that give the flow its swirl. |
| `AxialFan` | `"AxialFan"` | A fan passed along the axis. |
| `Pump` | `"Pump"` | A radial wheel for a liquid. |
| `Diffuser` | `"Diffuser"` | The standing vanes around a radial compressor on a flat plate: `front_hub` and `back_hub` are the diameters of the plate, `front_tip` and `back_tip` those of the vanes. |

#### WheelFibres

How the lines of a blade from hub to tip run.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Free` | `"Free"` | The blade angles hold on every line of the flow. |
| `Straight` | `"Straight"` | Straight lines. |
| `Radial` | `"Radial"` | Every section across the axis is radial. |

#### WheelResult

What a Bladed Wheel makes.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Wheel` | `"Wheel"` | The wheel. |
| `Passage` | `"Passage"` | The fluid of one sector. |
| `Casing` | `"Casing"` | The housing around the blades. |

#### Volute

The room that collects the flow around a radial wheel, or its housing, added to the body. Its faces are `Side`: 1 to 4 the inlet, 11 to 14 and 21 to 24 the back and the front wall, 31 to 34 and 41 to 44 the flanks, 51 to 54 the wall outside, 60 the tongue, 71 to 74 and 80 the outlet; 100 and 200 more for the outside of a housing and of its outlet, 1000 more for every further piece.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `spec` | [VoluteSpec](#volutespec) |  | yes | The dimensions. |
| `result` | [VoluteResult](#voluteresult) |  | no | What is made. Absent: `Housing`. |
| `wall` | number | mm | yes | Thickness of the housing (parameter `Wall`). |
| `of` | integer >= 0 |  | no | Id of the Bladed Wheel whose flow it collects: `inlet`, `width`, `floor`, `clockwise` and, where its sizing or its vanes give it, `flow_angle` are taken from there. |
| `plane` | [Reference](#reference) |  | no | The plane its back stands on; the axis is its normal. Absent, and no `center`: where its wheel stands, else the XY plane. |
| `center` | [Reference](#reference) |  | no | A point on the axis. Absent: the point of the plane closest to the origin. |
| `reversed` | boolean |  | no | The front looks against the normal of the plane. Absent: `false`. |

#### VoluteSpec

The dimensions of a volute.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `inlet` | number | mm | yes | Diameter where the flow enters (parameter `Inlet`). |
| `width` | number | mm | yes | Width of the slit it enters through (parameter `Width`). |
| `floor` | number | mm | yes | Height of the back wall of the slit (parameter `Floor`). |
| `flow_angle` | number | rad | yes | Angle of the entering flow from the radial direction (parameter `FlowAngle`). |
| `clockwise` | boolean |  | yes | The flow turns clockwise seen from the front. |
| `base` | number |  | yes | Diameter where the slit opens over the inlet's (parameter `Base`). |
| `growth` | [VoluteGrowth](#volutegrowth) |  | yes | How the area grows with the angle. |
| `speed` | number |  | yes | Mean speed in the sections over the swirl at the inlet, for `MeanSpeed` (parameter `Speed`). |
| `shape` | [VoluteShape](#voluteshape) |  | yes | The section. |
| `flank` | number | rad | yes | Angle of the sides of a trapezium from the radial direction (parameter `Flank`). |
| `to_back` | boolean |  | yes | The room of a one-sided volute lies at the back. |
| `tongue` | number | mm | yes | Thickness of the edge of the tongue (parameter `Tongue`). |
| `outlet` | number | mm | yes | Inner diameter of the outlet (parameter `Outlet`). |
| `outlet_length` | number | mm | yes | Length of the outlet from the tongue on (parameter `OutletLength`). |

#### VoluteResult

What a Volute makes.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Housing` | `"Housing"` | The wall around the flow, open at both ends. |
| `Fluid` | `"Fluid"` | The room of the flow. |

#### VoluteGrowth

How the area of a volute grows.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Swirl` | `"Swirl"` | The swirl falls with the radius (constant angular momentum). |
| `MeanSpeed` | `"MeanSpeed"` | The same mean speed in every section. |

#### VoluteShape

The section of a volute.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Round` | `"Round"` | A circle through the ends of the slit. |
| `Trapezium` | `"Trapezium"` | Two sides that open outwards and an outer wall along the axis. |
| `OneSided` | `"OneSided"` | A circle beside the slit, on the plane of one of its walls. |

#### Lens

One piece of glass of a row of lenses, turned about the axis and added to its body. The first piece keeps the row, the others name it in `of`. Its faces are `Side`: 1 front, 2 the flat ring around it, 3 rim, 4 the ring around the back, 5 back.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `row` | [LensRow](#lensrow) |  | no | The surfaces. Without a meaning where `of` is given; absent: none. |
| `piece` | integer >= 0 |  | no | Which piece of glass of the row, from 0 on. Absent: 0. |
| `of` | integer >= 0 |  | no | Id of the lens that keeps the row and the place. Absent: this one. |
| `margin` | number |  | no | How far the glass goes past the larger of its two faces in mm (parameter `Margin`). Absent: 0. |
| `plane` | [Reference](#reference) |  | no | The plane the first surface touches on the axis; the light goes along its normal. Absent: the XY plane. |
| `center` | [Reference](#reference) |  | no | A point on the axis. Absent: the point of the plane closest to the origin. |
| `reversed` | boolean |  | no | The light goes against the normal of the plane. Absent: `false`. |

#### LensRow

Surfaces of lenses on one axis, from the front to the back.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `rows` | array of [LensSurface](#lenssurface) |  | yes | The surfaces. |
| `stop` | integer >= 0 |  | no | The surface whose rim limits the beam, from 0 on. Absent: 0. |

#### LensSurface

A surface of a lens and what follows it. Its height over the radius r is that of a conic with `radius` and `conic`, and `terms`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `radius` | number | mm | yes | Radius in the middle, positive when the centre lies behind the surface; 0: a plane (parameter `Surface.<n>\Radius`). |
| `distance` | number | mm | yes | Along the axis to the next surface; of the last one to the image, 0: looked for (parameter `Surface.<n>\Distance`). |
| `glass` | string |  | no | What lies behind the surface: a glass by its name, or index and Abbe number as `1.52/64`. Absent: air. |
| `diameter` | number | mm | yes | Of the clear face (parameter `Surface.<n>\Diameter`). |
| `conic` | number |  | no | 0 a sphere, -1 a parabola (parameter `Surface.<n>\Conic`). Absent: 0. |
| `terms` | array of number |  | no | The factors of r^4, r^6 and so on in mm. Absent: none. |

#### MouldHoles

Mould Holes: drilled lines for water, holes for ejector pins, or the pins for such holes. Its faces are `Side`: 16 times the number of the hole (from 0), and 1 to 3 the hole or the pin (wall, the end behind, the end in front), 4 to 6 the wider part behind, 7 to 9 a pin behind the body, 10 to 12 its foot, 13 to 15 its flat side.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `makes` | [HolesFor](#holesfor) |  | no | What is made. Absent: `Water`. |
| `places` | array of [Reference](#reference) |  | no | For `Water` sketches, lines or edges, all of them straight; for `Pins` points or sketches of points. |
| `pull` | [Reference](#reference) |  | no | The way the pins push: a line, an edge, an axis or a plane (its normal). Absent: z. |
| `reversed` | boolean |  | no | The other way. Absent: `false`. |
| `diameter` | number | mm | yes | Of the hole for water, or of the pin (parameter `Diameter`). `PinBodies` take that of their holes. |
| `from` | [DrilledFrom](#drilledfrom) |  | no | With `Water`: the ends of the lines that are carried on to the outside. Absent: `Start`. |
| `wall` | number | mm | yes | With `Water`: the least wall to the faces of the body that are no holes (parameter `Wall`). Less is a warning. |
| `apart` | number | mm | yes | The least wall to other holes, for `Pins` to every face (parameter `Apart`). Less is a warning. |
| `play` | number | mm | no | With `Pins`: the hole beyond the pin, on the diameter (parameter `Play`). Absent: 0. |
| `guided` | number | mm | no | With `Pins`: how far behind the face the hole fits the pin; 0: all through (parameter `Guided`). Absent: 0. |
| `relief` | number | mm | no | With `Pins`: how much wider the hole is behind that, on the diameter (parameter `Relief`). Absent: 0. |
| `of` | integer >= 0 |  | no | With `PinBodies`: the id of the Mould Holes of kind `Pins` they are for. |
| `behind` | number | mm | no | With `PinBodies`: how far they stand out at the back (parameter `Behind`). Absent: 0. |
| `foot_diameter` | number | mm | no | With `PinBodies`: of the foot (parameter `FootDiameter`). Absent: 0. |
| `foot_height` | number | mm | no | With `PinBodies`: of the foot; 0: no foot (parameter `FootHeight`). Absent: 0. |
| `flat` | boolean |  | no | With `PinBodies`: the foot has a flat side, so that a leaning head cannot turn. Absent: `false`. |

#### HolesFor

What Mould Holes make.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Water` | `"Water"` | Holes along lines, taken out of the body. |
| `Pins` | `"Pins"` | Holes through the body for ejector pins, taken out of it. |
| `PinBodies` | `"PinBodies"` | The pins for the holes of `of`, added to the body, their heads cut to the face they push. |

#### DrilledFrom

The ends of the lines that are carried on to the outside of the body.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Start` | `"Start"` | Where each line starts. |
| `End` | `"End"` | Where each line ends. |
| `Both` | `"Both"` | Both ends. |
| `Drawn` | `"Drawn"` | None: the lines are as long as they are drawn. |

#### CableBundle

A bundle of wires: points, runs between them and the wires that go through. Lines, thicknesses and lengths are worked out at every update. Its faces are `Side`, `StartCap` and `EndCap` with the id of the run, and `OtherSide` with the id of the point where runs meet in a knot.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `points` | array of [BundlePoint](#bundlepoint) |  | no | The places it passes. Absent: none. |
| `runs` | array of [BundleRun](#bundlerun) |  | no | The runs between the points. Absent: none. |
| `wires` | array of [BundleWire](#bundlewire) |  | no | The wires. Absent: none. |
| `packing` | number |  | yes | The diameter of a run of three or more wires over the root of the sum of the squares of theirs, at least 1 (parameter `Packing`). |
| `least_bend` | number |  | yes | The least radius of a bend over the diameter; below it the feature has a warning (`LeastBend`). |
| `allowance` | number | mm | yes | Added to every wire at each end (`Allowance`). |
| `step` | number | mm | yes | Lengths to cut go up to the next multiple of it; 0: they stay (`Step`). |
| `stiffness` | number | N mm² | yes | Of a run with slack against bending; 0: that of its wires (`Stiffness`). |
| `down` | [BundleDown](#bundledown) |  | yes | Where its weight pulls. |
| `tape` | [BundleTape](#bundletape) |  | no | Tape wound round all runs. Absent: none. |
| `board_radius` | number | mm | no | The radius of the corners in the drawing of the bundle laid flat. Absent: they are sharp. |

#### BundleTape

Tape wound round a cable bundle.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `width` | number | mm | yes | Its width (parameter `TapeWidth`). |
| `thickness` | number | mm | yes | Its thickness (`TapeThickness`). |
| `overlap` | number |  | yes | The part of a turn that lies on the one before, 0 to 0.9 (`TapeOverlap`). |

#### BundlePoint

A place a cable bundle passes or ends at.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Names its faces; its own among the points. |
| `name` | string |  | yes | Runs and wires name it by this; its own among the points. |
| `at` | `[x, y, z]` | mm | yes | Where it is when `place` is absent. |
| `place` | [Reference](#reference) |  | no | A point it lies on. |
| `along` | `[x, y, z]` |  | no | The direction of the bundle there, of any length: at an end out of the plug, elsewhere along the runs. Absent: between two runs that of its neighbours, else free. |
| `direction` | [Reference](#reference) |  | no | A plane, line or axis that gives the direction in the place of `along`. |
| `reversed` | boolean |  | no | The direction is turned round. Absent: `false`. |
| `straight` | number | mm | no | At an end: how far the run goes straight on. Absent: 0. |

#### BundleRun

A run of a cable bundle between two points.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Names its faces; its own among the runs. |
| `from` | string |  | yes | The name of the point it begins at. |
| `to` | string |  | yes | The name of the point it ends at. |
| `form` | [RunForm](#runform) |  | no | How long it is. Absent: `tight`. |
| `diameter` | number | mm | no | Without its sleeve. Absent: from the wires in it. |
| `sleeve` | number | mm | no | The wall of a sleeve round it. Absent: 0. |
| `not` | array of string |  | no | Groups of wires that do not go this way. Absent: none. |

#### RunForm

How long a run of a cable bundle is.

| Alternative | JSON form | Meaning |
|---|---|---|
| `tight` | `"tight"` | As short as the directions at its ends let it be. |
| `slack` | `{"slack": ...}`, value: number | Longer than tight by this part (0.01: 1 %). |
| `length` | `{"length": ...}`, value: number | This long from point to point, mm. |

#### BundleWire

A wire of a cable bundle; it takes the shortest way through the runs.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | As the list of wires calls it. |
| `from` | string |  | yes | The name of the point it begins at. |
| `to` | string |  | yes | The name of the point it ends at. |
| `diameter` | number | mm | yes | Over its insulation. |
| `mass` | number | g/m | no | Of a metre of it. Absent: not known. |
| `group` | string |  | no | Runs can be closed to a group. Absent: none. |

#### BundleDown

The way down in the part of a cable bundle.

| Alternative | JSON form | Meaning |
|---|---|---|
| `minus_z` | `"minus_z"` | Against the part's Z axis. |
| `plus_z` | `"plus_z"` | Along Z. |
| `minus_y` | `"minus_y"` | Against Y. |
| `plus_y` | `"plus_y"` | Along Y. |
| `minus_x` | `"minus_x"` | Against X. |
| `plus_x` | `"plus_x"` | Along X. |
| `none` | `"none"` | It has no weight. |

#### PipeRun

A run of pipe through corner points. Elbows, flanges, cut lengths and the list of parts are worked out at every update. Its faces are those of a tube: `Side`, `StartCap` and `EndCap`; to the element is added 2000 k for the stretch k and 2000 j + 1000 for the flange j, both from 0.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `points` | array of [PipePoint](#pipepoint) |  | no | Its ends and corners, in their order. Absent: none. |
| `items` | array of [PipeItem](#pipeitem) |  | no | What parts a leg. Absent: none. |
| `class` | array of [PipeSize](#pipesize) |  | no | The sizes of the class. Absent: none. |
| `size` | string |  | no | The name of the size it takes. Absent: the only one of the class. |
| `corners` | [PipeCorners](#pipecorners) |  | no | How corners are made. Absent: `long`. |
| `flanged` | array of boolean |  | no | Two values: a flange at the first point, at the last. Absent: none. |
| `fall` | number |  | no | The drop of level legs over their level length, 0.01 for 1 % (parameter `Fall`). Absent: 0. |
| `down` | [BundleDown](#bundledown) |  | no | Where it falls to. Absent: `minus_z`. |
| `give` | number | rad | yes | So far an elbow is turned at its welds; more has a warning (`Give`). |
| `cover` | number | mm | no | The thickness of a layer round the pipe (`Cover`). Absent: 0. |
| `saw` | number | mm | yes | Lost at every cut from a bar (`SawCut`). |
| `holders` | number | mm | no | Holders stand no farther apart along its middle (`HolderSpacing`). Absent: none. |

#### PipePoint

An end or a corner of a pipe run.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | `[x, y, z]` | mm | yes | Where it is when `place` is absent. |
| `place` | [Reference](#reference) |  | no | A point it lies on. |

#### PipeItem

Something that stands in a leg of a pipe run: a valve, two flanges, a weld.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | no | As the list of parts calls it. Absent: flanges or a weld alone. |
| `leg` | integer >= 0 |  | yes | The leg it stands in, from 1 on. |
| `at` | number | mm | yes | Where it begins, from the first point of the leg. |
| `length` | number | mm | no | Absent: 0. |
| `flanged` | boolean |  | yes | It stands between flanges; else it is welded in. |

#### PipeSize

A size of a pipe class. What is absent the class does not have.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its own in the class. |
| `outer` | number | mm | yes | The outer diameter; the width of a duct or tray. |
| `wall` | number | mm | yes | The thickness of the wall. |
| `height` | number | mm | no | The height of a duct or tray. Absent: it is round. |
| `open` | boolean |  | no | Open above, a cable tray; only with a height. Absent: `false`. |
| `long` | number | mm | no | The radius of the middle line of a long elbow. |
| `short` | number | mm | no | The same of a short one. |
| `flange` | number | mm | no | From the face of a flange to the pipe, with the gap of its weld. |
| `flange_diameter` | number | mm | no | Of the ring that is drawn; of a duct or tray the width of its frame, which goes as far beyond the height. |
| `flange_thickness` | number | mm | no | Of the ring that is drawn. |
| `gasket` | number | mm | no | The thickness of the gasket between two flanges. |
| `gap` | number | mm | yes | Left open for a weld. |
| `stock` | number | mm | yes | The longest piece there is; 0: any. |
| `bolts` | string |  | no | The bolts of one flange joint, in words. |
| `material` | string |  | no | In words, for the list of parts. |
| `pressure` | number | MPa | no | The pressure the class is made for. Absent: not told. |

#### PipeCorners

How the corners of a pipe run are made.

| Alternative | JSON form | Meaning |
|---|---|---|
| `long` | `"long"` | The long elbow of the class. |
| `short` | `"short"` | The short elbow of the class. |
| `bent` | `{"bent": ...}`, value: number | The pipe itself is bent, to this radius of its middle line, mm. |

#### Hose

A tube of a fixed length between two couplings, of which the second may go to other places. Its line, bends and twist are worked out at every update. Its faces are `Side` of element 1 outside and 2 inside, `StartCap` and `EndCap`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `ends` | array of [HoseCoupling](#hosecoupling) |  | yes | Its two couplings. |
| `places` | array of [HosePlace](#hoseplace) |  | no | Other places of the second coupling. Absent: none. |
| `shown` | integer >= 0 |  | no | The place it is made in, from 1 on. Absent: as the couplings are. |
| `length` | number | mm | yes | From coupling to coupling along its middle (`Length`). |
| `change` | number |  | no | The part it gets longer by under pressure, below 0 shorter (`LengthChange`). Absent: 0. |
| `outer` | number | mm | yes | The outer diameter (`Outer`). |
| `inner` | number | mm | yes | The inner diameter; 0: it is drawn full (`Inner`). |
| `straight` | number | mm | no | How far it goes straight on at a coupling with a direction. Absent: its outer diameter. |
| `least` | number | mm | no | The least radius of its middle line; below it the feature has a warning (`LeastRadius`). Absent: not told. |
| `twist` | number | rad | no | The most it may be twisted from place to place (`MostTwist`). Absent: not told. |
| `mass` | number | g/m | no | Of a metre with what is in it (`Mass`). Absent: it has no weight. |
| `stiffness` | number | N mm² | no | Against bending; needed with a mass (`Stiffness`). |
| `down` | [BundleDown](#bundledown) |  | no | Where its weight pulls. Absent: `minus_z`. |

#### HoseCoupling

An end of a hose.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | `[x, y, z]` | mm | yes | Where it is when `place` is absent. |
| `place` | [Reference](#reference) |  | no | A point it lies on. |
| `along` | `[x, y, z]` |  | no | The direction out of the coupling into the hose, of any length. Absent: it turns freely. |
| `direction` | [Reference](#reference) |  | no | A plane, line or axis that gives the direction in the place of `along`. |
| `reversed` | boolean |  | no | The direction is turned round. Absent: `false`. |
| `up` | `[x, y, z]` |  | no | A direction across it that is fixed to the coupling; with one at both ends the twist is told. |

#### HosePlace

A place the second coupling of a hose goes to.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | `[x, y, z]` | mm | yes | Where it is. |
| `along` | `[x, y, z]` |  | no | The direction out of the coupling. Absent: as it is drawn. |
| `up` | `[x, y, z]` |  | no | The direction fixed to it. Absent: as it is drawn. |

#### StandardPart

A part of the standard library, made again from its choice and added to the body. Its faces are `Side` with the number the family gives them, the same for every size.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `choice` | [StandardChoice](#standardchoice) |  | yes | Which part it is. |
| `plane` | [Reference](#reference) |  | no | The plane it sits on; its axis is the normal. Absent: square to `axis` through its origin, else the XY plane. |
| `axis` | [Reference](#reference) |  | no | A point, a line or a round face its axis passes through. Absent: the point of the plane closest to the origin. |
| `reversed` | boolean |  | no | The part is turned over. Absent: `false`. |
| `turn` | number | rad | no | Turned about its axis from the x of the plane, counter-clockwise seen from its head (parameter `Turn`). Absent: 0. |

#### StandardChoice

What was chosen in the library of standard parts.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `family` | string |  | yes | Id of the family (`hexagon_screw`). |
| `size` | string |  | no | The size as the family writes it (`M8`, `6204`); the parameter `Size` is its number (8, and 20 for the shaft of the bearing). Absent: the family has none. |
| `length` | number |  | no | Length in mm (parameter `Length`). Absent: the part has no length of its own. |
| `class` | string |  | no | Property class or material (`8.8`). Absent: the usual one. |
| `thread` | [StandardThread](#standardthread) |  | no | How the thread is shown. Absent: `cosmetic`. |
| `values` | object: string to number |  | no | The values the family leaves free (`wire` of a spring), lengths in mm. |

#### StandardThread

How the thread of a standard part is shown.

| Alternative | JSON form | Meaning |
|---|---|---|
| `cosmetic` | `"cosmetic"` | A plain cylinder. |
| `modelled` | `"modelled"` | The grooves of a thread, or the teeth of a gear, themselves. |

#### BarFrame

Bars of one profile along straight lines, cut where they meet. A bar has a key: the number of its line in `lines` and, of a sketch or a curve, the number of the element or edge after it. The key of a plate is 0 and its number.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `lines` | array of [FrameLine](#frameline) |  | yes | What the bars run along. |
| `section` | [FrameSection](#framesection) |  | yes | The profile of the bars and how it stands. |
| `others` | array of [FrameOwnSection](#frameownsection) |  | no | Bars with a section of their own. Absent: none. |
| `up` | [Reference](#reference) |  | no | The height of the sections points along this. Absent: Z, of a bar along Z X. |
| `two` | [FrameCornerKind](#framecornerkind) |  | yes | How two bars meet. |
| `more` | [FrameCornerKind](#framecornerkind) |  | yes | How three or more bars meet. |
| `corners` | array of [FrameCorner](#framecorner) |  | no | Corners made in another way. Absent: none. |
| `gap` | number | mm | no | Between the bars where they meet (parameter `Gap`). Absent: 0. |
| `flat` | boolean |  | no | `true`: bars are cut flat also where they end on something round. Absent: they are cut to its shape. |
| `parted` | boolean |  | no | `true`: lines that follow each other straight are a bar each. Absent: one bar together, with the key of the first. |
| `plates` | array of [FramePlate](#frameplate) |  | no | The plates on its ends and in its corners. Absent: none. |
| `own` | array of integer >= 0 |  | no | The key of the bar the body of the frame keeps. Absent: the first one. |
| `bodies` | array of array of integer >= 0 |  | no | The keys of the bars and plates that were given a body, also of those whose body was deleted since. Absent: none. |

#### FrameLine

What bars of a frame run along.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its number in this frame, greater than 0; it stays while others come and go. |
| `of` | [Reference](#reference) |  | yes | A sketch or a curve (all its straight lines), a reference line, a line of a sketch or a straight edge. |

#### FrameSection

A profile and how it stands on its line.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `profile` | [FrameProfile](#frameprofile) |  | yes | The profile. |
| `at` | [FrameOnLine](#frameonline) |  | no | The point of the section that lies on the line. Absent: `Middle`. |
| `offset` | `[x, y]` | mm | no | That point lies beside the line by so much, along the width and the height of the section. Absent: `[0, 0]`. |
| `turn` | number | rad | no | Turned about the line (parameter `Turn`). Absent: 0. |
| `mirrored` | boolean |  | no | `true`: left and right of the section are changed over. Absent: `false`. |

#### FrameProfile

Where the profile of a bar comes from.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Library` | `{"Library": ...}`, value: [StandardChoice](#standardchoice) | A profile of the standard library, without length. |
| `Drawn` | `{"Drawn": ...}`, value: integer >= 0 | The one closed outline of the sketch with this id. |

#### FrameOnLine

A point of a section: of its box, or its centre of mass.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Mass` | `"Mass"` | The centre of mass. |
| `Middle` | `"Middle"` | The middle of the box. |
| `Top` | `"Top"` | The middle of its upper side. |
| `Bottom` | `"Bottom"` | The middle of its lower side. |
| `Left` | `"Left"` | The middle of its left side. |
| `Right` | `"Right"` | The middle of its right side. |
| `TopLeft` | `"TopLeft"` | A corner of the box. |
| `TopRight` | `"TopRight"` | A corner of the box. |
| `BottomLeft` | `"BottomLeft"` | A corner of the box. |
| `BottomRight` | `"BottomRight"` | A corner of the box. |

#### FrameOwnSection

A bar with a section of its own.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `bar` | array of integer >= 0 |  | yes | The key of the bar. |
| `section` | [FrameSection](#framesection) |  | yes | Its section. |

#### FrameCornerKind

How bars end where they meet.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Mitre` | `"Mitre"` | Each is cut half way to the others. |
| `InTurn` | `"InTurn"` | The first runs to the far side of the others, each other one ends on those before it. |

#### FrameCorner

A corner that is not made by the rule of the frame.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `bar` | array of integer >= 0 |  | yes | It is where this bar begins. |
| `end` | boolean |  | no | `true`: where it ends. Absent: `false`. |
| `kind` | [FrameCornerKind](#framecornerkind) |  | yes | How it is made. |
| `order` | array of array of integer >= 0 |  | no | The bars that go before the others, the first one first. Absent: as the lines were picked. |

#### FramePlate

A plate on an end or in a corner of a frame.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its number in this frame, greater than 0. |
| `bar` | array of integer >= 0 |  | yes | It is where this bar begins. |
| `end` | boolean |  | no | `true`: where it ends. Absent: `false`. |
| `kind` | [FramePlateKind](#frameplatekind) |  | yes | Which plate. |
| `thickness` | number | mm | yes | Its thickness (parameter `Plate.<id>\Thickness`). |

#### FramePlateKind

The plates of a frame.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Cap` | `"Cap"` | The outline of the bar on its end; the bar gets shorter by it. |
| `Inside` | `{"Inside": {...}}`, members below | Inside a closed profile, flush with its end. |
| `Foot` | `{"Foot": {...}}`, members below | A rectangle on the end; the bar gets shorter by it. |
| `Gusset` | `{"Gusset": {...}}`, members below | A triangle in the corner between two bars, in their middle. |

Members of `Inside`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `room` | number | mm | yes | Between the plate and the wall. |

Members of `Foot`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `border` | number | mm | yes | It stands out over the box of the section by so much. |
| `hole` | number | mm | yes | Diameter of the holes at its four corners; 0: none. |
| `edge` | number | mm | yes | From the middle of a hole to the edges. |

Members of `Gusset`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `other` | array of integer >= 0 |  | yes | The bar it joins this one to. |
| `legs` | `[x, y]` | mm | yes | Its length along this bar and along the other one, from the corner between them. Of another one that passes, a negative length goes against its direction. |
| `clear` | number | mm | yes | Its inner corner is cut off by so much along both. |

#### Layup

Plies laid on a surface. The solid of the plies, with steps where they end, is added to the body. Its faces are `StartCap` (on the surface), `EndCap` (over the plies) and `Side`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `surface` | [Reference](#reference) or `null` |  | no | The whole surface that is laid on. `null` until one is picked. |
| `flip` | boolean |  | yes | `true`: laid on the side against the normal of the surface. |
| `direction` | [Reference](#reference) or `null` |  | no | The direction of 0 degrees: a line, an edge, an axis. `null` until one is picked. |
| `follow` | boolean |  | no | `true`: `direction` holds curves, and 0 degrees at a place is the direction of the curve at its nearest point. Absent: `false`. |
| `zero` | [ZeroBy](#zeroby) |  | no | `round` and `radial`: `direction` holds an axis (`radial`: or a point), and 0 degrees goes round it or away from it. Absent: `direction`. |
| `turns` | array of [LayupTurn](#layupturn) |  | no | By how much 0 degrees is turned at places; between them the directions are mixed by the square of the distance. Absent: none. |
| `stacks` | array of [NamedStack](#namedstack) |  | no | Laminates with names, which written ones may use. Absent: none. |
| `slant` | number | deg | no | Between the edges of a core within a contour and the surface. In degrees. Absent: 0, upright edges. |
| `materials` | array of [PlyMaterial](#plymaterial) |  | yes | The materials the plies are cut from. |
| `plies` | array of [PlyRow](#plyrow) |  | yes | The plies in the order they are laid, the first one on the surface. |
| `zones` | array of [LayupZone](#layupzone) |  | no | Zones with a laminate each. When there are any, the plies are made from them and `plies` is not used. Absent: none. |
| `net` | [LayupNet](#layupnet) |  | no | Curves over the surface whose cells are zones. Absent: none. |
| `out_of` | [LayupOutOf](#layupoutof) |  | no | The plies are those that fill a solid; `plies` and `zones` are not used then. Absent: they are not. |
| `table` | array of [LayupTableRow](#layuptablerow) |  | no | The plies told by the zones they lie in, the first one on the surface. When there are any, `laminate` of the zones is not used. Absent: none. |
| `borders` | array of [LayupBorder](#layupborder) |  | no | Borders of two zones at which the plies end in a way of their own. Absent: all end as `slope` says, the inner ones first and two in one place. |
| `keep_free` | [Reference](#reference) |  | no | Closed curves on the surface, each around a field in which no ply should end and no seam lies. Absent: none. |
| `keep_margin` | number | mm | no | How much wider these fields are taken. Absent: 0. |
| `seams` | [LayupSeams](#layupseams) |  | no | Plies without cuts of their own that are wider than their roll are divided along their fibres. Absent: they are not. |
| `slope` | number |  | yes | Length over height of the steps between zones (parameter `Slope`). With `out_of` what the ends of the plies are held against. |
| `mirrored` | [LayupMirrored](#layupmirrored) |  | no | It is the picture of another layup and follows it; only `solid` counts beside. Absent: it is a layup of its own. |
| `solid` | boolean |  | yes | `false`: the plies leave the body as it is. |
| `border` | number | mm | no | What is cut around every ply and trimmed off after curing. Absent: 0. |
| `joint` | number | mm | no | How far the pieces of a ply lie on each other where they meet; below 0 the gap between them. Absent: 0. |
| `stagger` | number | mm | no | How far the straight cuts (`cut_angles`) of plies cut at the same angle are moved apart, in turn. Absent: 0. |
| `places` | integer >= 0 |  | no | Over so many places these cuts are spread, 2 to 50. Absent: 3. |

#### LayupMirrored

The layup and the plane it is mirrored in. Angles, measured from the mirrored direction, have the opposite sign; the order of the plies stays, counted from the surface.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `layup` | integer >= 0 |  | yes | Id of a layup before this one that is no picture itself. |
| `plane` | [Reference](#reference) |  | yes | A plane or a flat face. |

#### LayupOutOf

Plies that fill a solid from the surface on. A ply covers the places over which the solid stands high enough for it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `solid` | integer >= 0 or `null` |  | no | Id of the body whose shape is wanted. `null` until one is picked. |
| `laminate` | string |  | yes | The layers from the surface up, laid over and over: `[45/-45/0/90]`. |
| `inside` | number |  | yes | How much of its thickness has to lie in the solid for a ply to reach a place: 1 all of it, 0.5 its middle, 0 nothing, so that the solid is filled. |
| `smallest` | number | mm | yes | Pieces of plies narrower than this are left out. |
| `covered` | boolean |  | no | `true`: the plies that reach farther lie over those that end sooner. Absent: `false`, under them. |
| `squeeze` | number |  | no | How much a ply may be thinner or thicker so that a whole number of them comes out, as a share. Used where the solid is equally thick everywhere. Absent: 0. |
| `left` | number | mm | no | Thickness on the far side that is laid from there. Absent: 0. |
| `core` | [LayupCore](#layupcore) |  | no | A core in the middle. Absent: none. |

#### LayupCore

A core between the plies on the surface and those of the other side.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `under` | integer >= 0 |  | yes | Plies between the surface and the core. Further ones lie only where there is no core. |
| `least` | number | mm | yes | The core ends where it would be thinner. |
| `body` | boolean |  | no | `true`: the feature makes the core in place of the plies. Absent: `false`. |

#### PlyRow

One ply.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name in the ply book. |
| `material` | integer >= 0 |  | yes | Which one of `materials`, from 0. |
| `angle` | number | deg | yes | From the direction of the layup to the fibres, anticlockwise seen from the top. In degrees, unlike the angles of geometry. |
| `contour` | [Reference](#reference) |  | no | Closed curves on the surface: the ply lies within the largest one and outside of the others. Absent: the whole surface. |
| `cut` | [Reference](#reference) |  | no | Curves on the surface, each from edge to edge of the ply, along which it is cut into pieces. Absent: none. |
| `cut_angles` | array of number |  | no | More such cuts, straight over the surface through the start of the ply: degrees from the direction of the layup there. Absent: none. |
| `rule` | string |  | no | In place of `contour`: where it lies, `tube(0,0,0; 0,0,1; 30) and not slab(0,0,0; 1,0,0; 20)`, numbers in mm. `ball(point; radius)`, `tube(point; direction; radius)`, `slab(point; direction; width)` with the point in its middle, joined by `and`, `or`, `not` and brackets. Absent: by `contour`. |
| `back` | number | mm | no | How far it is cut back from its contour all round; below 0 let out. Absent: 0. |

#### LayupNet

Curves over the surface in two directions, such as ribs and spars.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `curves` | array of [Reference](#reference) or `null` |  | yes | Two entries, one for each direction: curves that each run from edge to edge and do not cross those of their own direction, or `null`. |

#### LayupTableRow

A ply told by the zones it lies in.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name in the ply book. |
| `material` | integer >= 0 |  | yes | Which one of `materials`, from 0. |
| `angle` | number | deg | yes | From the direction of the layup to the fibres, as in `PlyRow`. |
| `zones` | array of integer >= 0 |  | yes | Which of `zones` it lies in, from 0, rising. |

#### LayupBorder

How plies end from one zone into its neighbour.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `zones` | array of integer >= 0 |  | yes | The two of `zones`, from 0, the smaller number first. |
| `order` | [PlyEnding](#plyending) |  | yes | Which plies end first. |
| `single` | boolean |  | yes | `true`: every ply ends alone. `false`: two end in one place. |
| `slope` | number |  | yes | Length over height of the steps. |
| `lengths` | array of number |  | no | From one end to the next in mm, in place of the slope; the last one counts for all that follow. Absent: the slope. |

#### PlyEnding

Which plies end first between two zones.

| Alternative | JSON form | Meaning |
|---|---|---|
| `inner` | `"inner"` | Those nearest to the middle, so that the outer ones cover all ends. |
| `outer` | `"outer"` | Those farthest from the middle. |
| `alternating` | `"alternating"` | In turn from the middle down and from the top in. |

#### LayupSeams

What the seams of plies wider than their roll keep.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `apart` | number | mm | yes | Between seams of plies in the same direction. |
| `least` | number | mm | yes | No piece is narrower than this. |
| `per_seam` | number | mm | no | With rolls of several widths: a seam counts as so much width of cloth. Absent: 0. |

#### LayupZone

A part of the surface with the same laminate all over.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name. |
| `contour` | [Reference](#reference) |  | no | Closed curves on the surface. Absent: the whole surface. |
| `laminate` | string |  | yes | The angles from the surface up, `[45/-45/0_2/90]s`, all of the first material; stacks of `stacks` may stand in it by their names: `[skin/0/skin@90]`. |
| `rule` | string |  | no | In place of `contour`: where it lies, `tube(0,0,0; 0,0,1; 30) and not slab(0,0,0; 1,0,0; 20)`, numbers in mm. `ball(point; radius)`, `tube(point; direction; radius)`, `slab(point; direction; width)` with the point in its middle, joined by `and`, `or`, `not` and brackets. Absent: by `contour`. |
| `cell` | array of integer >= 0 |  | no | A cell of `net` in place of a contour: how many curves of the first and of the second direction lie before it. Absent: none. |
| `strip` | number |  | no | A strip between two other zones, without a laminate of its own: the plies that end between those two end spread over it. The share of its width free of ends at both sides, 0 and more, below 0.5. Absent: it is none. |

#### ZeroBy

What 0 degrees is measured by.

| Alternative | JSON form | Meaning |
|---|---|---|
| `direction` | `"direction"` | One direction, or curves with `follow`. |
| `round` | `"round"` | Round an axis. |
| `radial` | `"radial"` | Away from an axis or a point. |

#### LayupTurn

0 degrees turned at a place.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `at` | array of number | mm | yes | Three coordinates. |
| `angle` | number | deg | yes | Anticlockwise seen from the top. In degrees. |

#### NamedStack

A laminate with a name.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Letters and digits, a letter first. |
| `laminate` | string |  | yes | As that of a zone. |

#### PlyMaterial

A layer of composite material. 1 is the direction of the fibres, 2 lies across them in the layer, 3 goes through it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name. |
| `kind` | [PlyKind](#plykind) |  | no | Absent: `one_direction`. |
| `thickness` | number | mm | yes | Of one cured layer. |
| `lamina` | [Lamina](#lamina) |  | yes | Elasticity and expansion. |
| `density` | number |  | no | kg/mm³. Absent: 0. |
| `strength` | [PlyStrength](#plystrength) |  | no | Strengths. Absent: not known. |
| `strains` | [PlyStrains](#plystrains) |  | no | Largest strains. Absent: the strengths over the moduli. |
| `toughness` | array of number |  | no | Energy of a crack between the fibres in N/mm, pulled open and sheared. Absent: not known. |
| `core` | [PlyCore](#plycore) |  | no | Values of a core. |
| `width` | number |  | no | Width of the roll in mm. |
| `more_widths` | array of number |  | no | Widths of the other rolls it comes on, mm. Absent: none. |
| `shear_limits` | array of number |  | no | Change of the angle between the threads in degrees that is marked, and that is not to be passed. Absent: 15 and 30. |
| `cost` | number |  | no | Money per mm². |
| `source` | string |  | no | Where the values come from, in words. Absent: not said. |

#### PlyKind

What a layer is made of.

| Alternative | JSON form | Meaning |
|---|---|---|
| `one_direction` | `"one_direction"` | Fibres along 1 only. |
| `fabric` | `"fabric"` | Threads along 1 and 2. |
| `core` | `"core"` | Light and thick, between two faces. |
| `even` | `"even"` | The same in every direction. |

#### Lamina

Elasticity of a layer in MPa.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `e1` | number |  | yes | Young's modulus along 1. |
| `e2` | number |  | yes | Young's modulus along 2. |
| `nu12` | number |  | yes | Contraction along 2 when pulled along 1. |
| `g12` | number |  | yes | Shear modulus in the layer. |
| `g13` | number |  | yes | Shear modulus through the layer along 1. |
| `g23` | number |  | yes | Shear modulus through the layer along 2. |
| `heat` | array of number |  | no | Expansion per kelvin along 1 and 2. Absent: 0. |
| `moisture` | array of number |  | no | Expansion per share of moisture along 1 and 2. Absent: 0. |
| `shrink` | array of number |  | no | Strain along 1 and 2 when the resin hardens; shrinking is below 0. Absent: 0. |

#### PlyStrength

Strengths of a layer in MPa, all above 0.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `pull1` | number |  | yes | Pulled along 1. |
| `push1` | number |  | yes | Pushed along 1. |
| `pull2` | number |  | yes | Pulled along 2. |
| `push2` | number |  | yes | Pushed along 2. |
| `shear12` | number |  | yes | Sheared in the layer. |
| `between` | array of number |  | no | Shear between the layers, along the fibres and across them. |

#### PlyStrains

Largest strains of a layer, all above 0.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `pull1` | number |  | yes | Pulled along 1. |
| `push1` | number |  | yes | Pushed along 1. |
| `pull2` | number |  | yes | Pulled along 2. |
| `push2` | number |  | yes | Pushed along 2. |
| `shear12` | number |  | yes | Sheared in the layer. |

#### PlyCore

What a core needs besides the values of a layer.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `e3` | number |  | yes | Young's modulus through the thickness, MPa. |
| `cell` | number |  | no | Width of a cell of a honeycomb in mm. Absent: no cells. |

#### SurfaceRevolve

A Surface Revolve: the data of a shaft without `thin`, and curves in place of the sketch. Faces are `Side` of the sketch element that swept them, or of the number of the curve (1, 2, ...) with `curves`. Added in version 43.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 |  | yes | Id of the sketch whose profile is revolved; 0 and unused with `curves`. |
| `axis` | integer >= 0 |  | yes | Id of a `Line` element of that sketch; unused with an axis below. |
| `first` | number | rad | yes | Angle 1: the turn right-handed about the axis (left-handed when `reversed`). |
| `second` | number | rad | yes | Angle 2: the turn to the other side; `first + second` is greater than 0 and at most 2 pi. |
| `reversed` | boolean |  | yes | Reverse Direction: both angles turn the other way. |
| `axis_line` | integer >= 0 |  | no | Id of a reference line used as the axis. |
| `axis_frame` | [FrameRef](#frameref) |  | no | An axis of an axis system or of the part origin used as the axis. |
| `axis_ref` | [Reference](#reference) |  | no | A straight edge, the axis of a face or a line of any sketch used as the axis. |
| `curves` | array of [Reference](#reference) |  | no | Curves revolved in place of a sketch's profile: edges, sketch elements, whole sketches, curves and boundaries. The axis is then one of the three above. Default empty. |
| `up_to` | [Reference](#reference) |  | no | Angle 1 ends where the profile first meets this plane, planar face or surface, whatever `first` is. |
| `up_to_second` | [Reference](#reference) |  | no | The same of Angle 2. |

#### HoldBy

What holds the profile of an explicit sweep along its guide.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Guide` | `"Guide"` | The frame that turns least about the guide. |
| `Surface` | `"Surface"` | The angle to `support`, a surface the guide lies on. |
| `TwoGuides` | `"TwoGuides"` | The second guide `guide2`. |
| `Direction` | `"Direction"` | The angle to `direction`. |

#### ProfileCarry

How the profile of an explicit sweep is held and sized on its way.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `hold` | [HoldBy](#holdby) |  | no | What holds it. Default `Guide`. |
| `width_only` | boolean |  | no | `TwoGuides`: only the width follows the second guide, the height stays. Default false. |
| `scale` | number |  | no | The size at the start, 1 as drawn; parameter `Scale`. Default 1. |
| `scale_end` | number |  | no | The size at the end for a law other than `Constant`; parameter `EndScale`. Default 1. |
| `scale_law` | [SweepLaw](#sweeplaw) |  | no | How the size runs along the guide. Default `Constant`. |
| `scale_by` | [Reference](#reference) |  | no | A Law that gives the size in place of these. |
| `moved` | boolean |  | no | The profile is drawn anywhere: it comes to the start of the guide by itself and stands square to it. Default false. |
| `anchor` | [Reference](#reference) |  | no | `moved`: its point that comes onto the guide; absent: where the guide crosses its plane, else its point nearest the guide. |
| `anchor2` | [Reference](#reference) |  | no | `moved` with `TwoGuides`: its point that comes onto the second guide; absent: the one farthest from the first. |
| `leave_folds` | boolean |  | no | Where the profile folds over itself the sheet is left out. Default false. |

#### Network

A smooth surface through two families of curves that cross. Its result is a sheet, faces `Side` of 1, 2, ....

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | array of [Reference](#reference) |  | no | The curves one way, in order across the surface. |
| `second` | array of [Reference](#reference) |  | no | The curves the other way. |
| `supports` | array of [Reference](#reference) |  | no | Faces, sheets or planes: where an outer curve lies on one, the surface leaves it tangent. |
| `tolerance` | number | mm | no | How far two curves may pass each other; the surface runs between them (parameter `Tolerance`). Default 0.01. |

#### Corner

An arc that touches two curves of one plane; without `second`, one at every sharp corner of `first`. Its result is a wire.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [Reference](#reference) |  | no | The first curve. |
| `second` | [Reference](#reference) |  | no | The second curve. |
| `support` | [Reference](#reference) |  | no | The surface or face the curves lie on, for curves in no plane: the corner then runs on it, everywhere `radius` in a straight line from one place of it. |
| `radius` | number | mm | yes | The radius; parameter `Radius`. |
| `solution` | integer >= 0 |  | no | Which of the arcs that touch both, the one nearest where the curves meet first. Default 0. |
| `trim_first` | boolean |  | no | The first curve cut at the arc and joined to it. Default true. |
| `trim_second` | boolean |  | no | The second curve cut at the arc and joined to it. Default true. |
| `own` | array of [CornerRadius](#cornerradius) |  | no | Without `second`: corners with a radius of their own, `point` counting them from 0 along the curve; 0 leaves one sharp. |
| `seen` | [Reference](#reference) |  | no | For two curves that share no plane: the direction they are looked at. The corner is an arc of `radius` in that view, and its height goes over from the one curve to the other. Absent: such curves are refused. |
| `soft` | boolean |  | no | The bend of the corner grows evenly from nothing and goes back to nothing, and `radius` is the least it has; between straight curves. Default `false`. |

#### SurfaceCheckKind

Which analysis a `SurfaceCheck` is.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Draft` | `"Draft"` | The angle of the faces against a pulling direction. |
| `Curvature` | `"Curvature"` | The curvature of surfaces, and combs of curves. |
| `Connect` | `"Connect"` | Gaps, angles and jumps of curvature between surfaces. |
| `Distance` | `"Distance"` | How far surfaces lie from others (`skin`). |
| `Light` | `"Light"` | Lines of light over surfaces (`skin`). |
| `Cuts` | `"Cuts"` | Plane cuts of surfaces with their curvature (`skin`). |
| `List` | `"List"` | Surfaces held against a list of rules (`skin`). |
| `Heights` | `"Heights"` | Lines of equal height over surfaces, bodies and meshes: `spacing` of `skin` from one to the next along `direction`, from the plane picked there or the part origin. |

#### SurfaceCheck

A kept check of surfaces and curves: what is looked at and how. The results are worked out from the model, never stored.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `kind` | [SurfaceCheckKind](#surfacecheckkind) |  | yes | Which analysis; the values of the others have no say. |
| `elements` | array of integer >= 0 |  | yes | The features whose results are looked at: surfaces, curves, bodies. |
| `direction` | [Reference](#reference) |  | no | `Draft`: the pulling direction. Absent: the z axis. |
| `reversed` | boolean |  | no | `Draft`: the other way. Default false. |
| `limit` | number | rad | yes | `Draft`: the angle a face needs (parameter `Limit`). |
| `colours` | integer >= 0 |  | no | `Curvature`: 0 Gaussian, 1 mean, 2 smallest, 3 largest, 4 by `radius`, 5 saddles, 6 the one of both principal curvatures that is nearer to 0. Default 0. |
| `radius` | number | mm | yes | `Curvature`: the smallest radius allowed (parameter `Radius`). |
| `own_range` | boolean |  | no | `Curvature`: the colours run from `low` to `high`, not between the values met. Default false. |
| `low` | number |  | no | Parameter `Low`. Default 0. |
| `high` | number |  | no | Parameter `High`. Default 0. |
| `comb_scale` | number |  | yes | `Curvature`: the length of the comb's teeth for a curvature of 1 (parameter `CombScale`). |
| `comb_density` | integer >= 0 |  | yes | `Curvature`: the teeth along an edge (parameter `CombDensity`). |
| `max_gap` | number | mm | yes | `Connect`: the largest gap a connection may have (parameter `MaximumGap`). |
| `internal` | boolean |  | no | `Connect`: the edges inside one element too. Default false. |
| `reading` | integer >= 0 |  | no | `Connect`: coloured by 0 distance, 1 angle, 2 jump of curvature. Default 0. |
| `from_distance` | number | mm | no | `Connect`: smaller ones are not shown (parameter `FromDistance`). Default 0. |
| `from_angle` | number | rad | no | The same of the angle (parameter `FromAngle`). Default 0. |
| `from_jump` | number | % | no | The same of the jump of curvature (parameter `FromJump`). Default 0. |
| `limited` | boolean |  | no | `Connect`: the joints are held against the three limits that follow. Default false. |
| `limit_distance` | number | mm | no | `Connect`: the largest distance of a joint (parameter `LimitDistance`). Default 0.01. |
| `limit_angle` | number | rad | no | The same of the angle (parameter `LimitAngle`). Default 0.5 degrees. |
| `limit_jump` | number | % | no | The same of the jump of curvature (parameter `LimitJump`). Default 10. |
| `shown` | boolean |  | no | Drawn over the model all the time, not only in its dialog. Written only when true. |
| `skin` | [SkinCheck](#skincheck) |  | no | What `Distance`, `Light`, `Cuts` and `List` look at. Written only when it differs from its defaults. |

#### SkinCheck

What a kept check of finished surfaces looks at. Values its kind does not use have no say.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `against` | array of integer >= 0 |  | no | `Distance`: the features compared with. Written only when not empty. |
| `both_ways` | boolean |  | no | `Distance`: looked at from the other side too. Default false. |
| `reach` | number | mm | no | `Distance`: places farther away do not count (parameter `Reach`). Default 10. |
| `allowed` | number | mm | no | `Distance`: the largest one allowed (parameter `Allowed`). Default 0.1. |
| `spike_scale` | number |  | no | `Distance`: spikes so many times as long as the distance, 0 none (parameter `SpikeScale`). Default 0. |
| `light` | [LightKind](#lightkind) |  | no | `Light`: which lines. Default `Isophotes`. |
| `step_angle` | number | rad | no | `Isophotes`: from one angle to the next (parameter `StepAngle`). Default 15 degrees. |
| `lamp` | [Reference](#reference) |  | no | `Highlight` and `Reflection`: a point the middle lamp goes through; the lamps run along `direction`, or along the x axis. Absent: above the middle of the surfaces. |
| `eye` | [Reference](#reference) |  | no | `Reflection`: the point it is looked at from. Absent: high above the middle of the surfaces. |
| `spacing` | number | mm | no | From one lamp or cut to the next (parameter `Spacing`). Default 10. |
| `count` | integer >= 0 |  | no | How many lamps or cuts (parameter `Count`). Default 9. |
| `offset` | number | mm | no | `Cuts`: all moved by this along the normal of the planes, which is `direction`, or the z axis (parameter `Offset`). Default 0. |
| `bend_scale` | number |  | no | `Cuts`: the length of a tooth in mm for a curvature of 1/mm (parameter `BendScale`). Default 100. |
| `rules` | array of [SkinLimit](#skinlimit) |  | no | `List`: the rules that are on. Written only when not empty. |

#### SkinLimit

A rule a surface is held against.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `rule` | [SkinRule](#skinrule) |  | yes | Which rule. |
| `limit` | number |  | yes | Its limit: mm, rad, a part of 1 or a number, as the rule is. |

#### SkinRule

The rules of a list.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Gap` | `"Gap"` | The gap at a joint, at most, mm. |
| `Angle` | `"Angle"` | The angle at a joint, at most, rad. |
| `Jump` | `"Jump"` | The jump of curvature at a joint, at most, a part of 1. |
| `OpenEdges` | `"OpenEdges"` | Edges of one face only: at most so many. |
| `ShortEdge` | `"ShortEdge"` | The length of an edge, at least, mm. |
| `NarrowFace` | `"NarrowFace"` | Twice the area of a face over the length of its border, at least, mm. |
| `LeastRadius` | `"LeastRadius"` | The least radius, at least, mm. |
| `InnerLines` | `"InnerLines"` | Inner knots of a B-spline face in one direction, at most. |
| `Degree` | `"Degree"` | The degree of a B-spline face, at most. |

#### LightKind

Which lines of light.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Isophotes` | `"Isophotes"` | Where the surface has the same angle to the light, which comes along `direction`, or the z axis. |
| `Highlight` | `"Highlight"` | Where the normal meets a straight lamp. |
| `Reflection` | `"Reflection"` | Where an eye sees a straight lamp mirrored. |

#### DeformKind

The shape a Deform gives.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Bend` | `"Bend"` | The axis becomes an arc of `angle`, as long as it was. |
| `Twist` | `"Twist"` | Turned about the axis, by `angle` at its end. |
| `Taper` | `"Taper"` | `factor` times as wide about the axis at its end. |
| `Stretch` | `"Stretch"` | `factor` times as long along the axis. |
| `Shear` | `"Shear"` | Moved sideways, by `distance` at the end of the axis. |
| `Pull` | `"Pull"` | Moved by `distance` at `center`, fading out within `radius`. |
| `Flow` | `"Flow"` | Set from its axis, or from the curve `base`, onto the curve `onto`: a place keeps its distances up and across. |
| `Size` | `"Size"` | `sizes` times as large along each part axis, about `center`, else the part origin. |
| `FlowSurface` | `"FlowSurface"` | Set from the rectangle it stands on, or from the face `base`, onto the face `onto`: a place keeps its share of the way across in both directions and its height. |
| `Cure` | `"Cure"` | The tool that gives the element as a part of plies: its bends are opened by what they close while the part cures and cools; the face `base` is held. |
| `Cage` | `"Cage"` | Follows the points of the box round it, a Bezier volume; `cage_sides` says how many, `cage` moves them. |
| `Raise` | `"Raise"` | The area inside `outline` moved off its face by `distance` (against its normal when `reversed`), the edge coming up over `soft` without a jump in slope or bend. |
| `Bulge` | `"Bulge"` | An element of one face moved by `distance` along `direction`, else off its face, in the middle of its surface, less and less towards the border of that surface, which keeps its place, slope and bend. |
| `Carry` | `"Carry"` | Carried along by the curves `from`, each onto the one of `to` with its number. |

#### Hold

What of a held border stays.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Point` | `"Point"` | Its place. |
| `Tangent` | `"Tangent"` | Its place and the slope across it. |
| `Curvature` | `"Curvature"` | Its place, the slope and the bend across it. |

#### CagePoint

A moved point of a `Deform` by a cage.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `point` | integer >= 0 |  | yes | Its number from 0: x + a (y + b z), each counted from 0 at the low side of the box round the element to the high one, with a and b points along X and Y; x + 3 y + 9 z for three to each side. |
| `by` | array of number | mm | yes | How far along X, Y and Z; parameters `Point.<n>\X`, `\Y`, `\Z`, counted from 1. |

#### Deform

An element with a smooth map of space applied to it. Its result has the faces, edges and vertices of the element, copied.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | [Reference](#reference) |  | no | A surface, a curve, a sketch, a face or an edge. |
| `skin` | boolean |  | no | A face stands for the whole skin of its body. Default false. |
| `kind` | [DeformKind](#deformkind) |  | yes | The shape given. |
| `axis` | [Reference](#reference) |  | no | A line or straight edge; absent: the part axis the element is longest along, through its middle. |
| `to_ends` | boolean |  | no | From one end of the element to the other along the axis, whatever length the axis has. Default true. |
| `reversed` | boolean |  | no | The axis the other way; for `Pull` the other direction; for `Cure` what a tool of this shape gives. Default false. |
| `from_middle` | boolean |  | no | `Bend`, `Twist`: half to each side of the middle of the axis. Default false. |
| `direction` | [Reference](#reference) |  | no | `Bend`, `Shear`, `Pull`: where to; absent: the part axis most square to the axis, for `Pull` off the surface. `Flow`: up along both ways; absent: the normal of the plane `onto` lies in, else the part axis most square to it. |
| `center` | [Reference](#reference) |  | no | `Pull`: the point; `Size`: the point that stays, absent: the part origin. |
| `angle` | number | rad | yes | `Bend`, `Twist`; parameter `Angle`. |
| `factor` | number |  | yes | `Taper`, `Stretch`; greater than 0; parameter `Factor`. |
| `distance` | number | mm | yes | `Shear`, `Pull`, `Raise`, `Bulge`; parameter `Distance`. |
| `radius` | number | mm | yes | `Pull`; `Cage` with `held` and `Carry`: how far from the curves; parameter `Radius`. |
| `onto` | [Reference](#reference) |  | no | `Flow`: the curve the element is set onto, without corners and jumps of curvature; `FlowSurface`: the face. |
| `base` | [Reference](#reference) |  | no | `Flow`: the curve it is taken from; absent: its axis; `FlowSurface`: the face, absent: the rectangle it stands on seen along `direction`, else along the part axis it is thinnest in; `Cure`: the face that is held, absent: the largest. |
| `stretch` | boolean |  | no | `Flow`: the way it is taken from is spread over all of `onto`; else lengths along it stay. Default false. |
| `sizes` | array of number |  | no | `Size`: three factors greater than 0, along X, Y and Z; parameters `FactorX`, `FactorY`, `FactorZ`. Default 1, 1, 1. |
| `cage` | array of [CagePoint](#cagepoint) |  | no | `Cage`: the points that moved. Default none. |
| `cage_sides` | array of integer >= 0 |  | no | `Cage`: how many points it has along X, Y and Z, 2 to 9 each. Default 3, 3, 3. |
| `cage_local` | boolean |  | no | `Cage`: a moved point acts on the part near it only (cubic B-splines); absent: on all of it. |
| `cage_frame` | [Reference](#reference) or `null` |  | no | `Cage`: a plane whose axes and normal the box lies along, and the moves of its points with it; absent: the axes of the part. |
| `held` | array of [Reference](#reference) |  | no | `Cage`: borders of the element that stay; the change grows from them within `radius`. |
| `hold` | [Hold](#hold) |  | no | `Cage`: what of the held borders stays. Default `Curvature`. |
| `outline` | [Reference](#reference) or `null` |  | no | `Raise`: a closed smooth run of curves on one face of the element. |
| `soft` | number | mm | no | `Raise`: how wide the soft edge inside the outline is (parameter `Soft`). Default 6. |
| `from` | array of [Reference](#reference) |  | no | `Carry`: the start curves. |
| `to` | array of [Reference](#reference) |  | no | `Carry`: as many target curves, in the same order; a closed one goes with a closed one. |
| `fades` | boolean |  | no | `Carry`: nothing moves farther than `radius` from the start curves; absent: everything does. |
| `cure` | [Cure](#cure) |  | no | `Cure`: how the part changes. Default: not at all. |

#### Cure

How a stack of plies changes from the tool to the finished part, along the skin and through its thickness, and the tool until the resin sets.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `growth` | array of number |  | yes | Two numbers: growth of the laminate along the skin and through it, millionths per kelvin; parameters `GrowthAlong`, `GrowthThrough`. |
| `cooled` | number |  | yes | By how much the part cools, K; parameter `Cooled`. |
| `shrink` | array of number |  | yes | Two numbers: how much it shrinks with its resin along the skin and through it, per cent; parameters `ShrinkAlong`, `ShrinkThrough`. |
| `tool` | number |  | yes | Growth of the tool, millionths per kelvin; parameter `ToolGrowth`. |
| `warmed` | number |  | yes | By how much the tool gets warmer until the resin sets, K; parameter `Warmed`. |
| `measured` | number | rad | yes | By how much a right angle was measured to close, in place of what follows from the growth; 0: not measured; parameter `Closes`. |

#### Near

The connected piece of a result nearest an element.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | [Reference](#reference) |  | no | A surface or curve result of several pieces. |
| `near` | [Reference](#reference) |  | no | A point, a curve, a plane or a surface. |
| `furthest` | boolean |  | no | The piece furthest away instead. Default false. |

#### Untrim

A face without its borders: all of a free-form surface, of another the part between the least and the most of its parameters. Its result is a sheet of one face for each face.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | [Reference](#reference) |  | no | A face, or a surface: each of its faces. |
| `more` | array of [Reference](#reference) |  | no | Further faces and surfaces. |
| `holes_only` | boolean |  | no | Only the holes are closed; the outer border stays. Default false. |

#### RepeatedSurface

A surface or curve repeated, the element itself the first copy. Faces are those of the element, copied by the feature as instance 1, 2, ....

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | [Reference](#reference) |  | no | A surface or curve, or a sketch. |
| `round` | boolean |  | no | Round an axis; else in rows. Default false. |
| `direction` | [Reference](#reference) |  | no | The direction of a row, or the axis. |
| `reversed` | boolean |  | no | The other way. Default false. |
| `count` | integer >= 0 |  | yes | How many, the element counted; parameter `Instances`. |
| `spacing` | number | mm | yes | The step of a row; parameter `Spacing`. |
| `angle` | number | rad | yes | The step round the axis; parameter `Angle`; unused with `whole_turn`. |
| `whole_turn` | boolean |  | no | Spread evenly over the whole turn. Default false. |
| `direction2` | [Reference](#reference) |  | no | A second direction of rows; absent: one row. |
| `count2` | integer >= 0 |  | yes | How many rows; parameter `Instances2`. |
| `spacing2` | number | mm | yes | The step between rows; parameter `Spacing2`. |
| `staggered` | boolean |  | no | Every other row moved by half a step. Default false. |
| `by` | [PatternBy](#patternby) |  | no | At points or along a curve instead of rows or round an axis; `round`, the directions and the second row are then unused. |
| `points` | array of [Reference](#reference) |  | no | Where the copies go: points, or elements that give several. Points at one place count once. |
| `anchor` | [Reference](#reference) |  | no | The point of the element that comes to lie on each of `points`; absent: the first of them. |
| `curve` | [Reference](#reference) |  | no | The curve the copies go along, from its start (`reversed`: its end) by `spacing`, or with `whole_turn` spread evenly over all of it. |
| `turning` | boolean |  | no | Along a curve: the copies turn as it does. Default false. |
| `left_out` | array of integer >= 0 |  | no | The numbers of copies left out; the element is 1 and stays. The others keep their numbers. |

#### PatternBy

A way to repeat a surface or curve.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Points` | `"Points"` | A copy at each point. |
| `Curve` | `"Curve"` | Copies along a curve. |

#### FormFinding

A Form Finding (docs/design/form-finding.md): the surface that forces give between curves, a sheet through a net in balance.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `kind` | [FormKind](#formkind) |  | no | What gives the shape. Default `Film`. |
| `boundary` | array of [Reference](#reference) |  | no | One closed curve, or the first of two. Default empty: the feature fails. |
| `second` | array of [Reference](#reference) |  | no | The curve opposite the first; both open or both closed. Default empty. |
| `corners_only` | boolean |  | no | Without `second`: held at its four sharpest corners only, the edges between them free. Default `false`. |
| `direction` | [Reference](#reference) |  | no | `Membrane`: along which `tension` acts. `Hanging`, `Standing`: what is up; absent: the part's Z axis. |
| `tension` | number | N/mm | no | The tension of a film, or of a membrane along the direction (parameter `Tension`). Default 1. |
| `across` | number | N/mm | no | The tension of a membrane across the direction (parameter `CrossTension`). Default 1. |
| `pressure` | number | MPa | no | The pressure on one side of a film or a membrane, on the other when negative (parameter `Pressure`). Default 0. |
| `cable` | number | N | no | The force in the cable along each free edge of a film or a membrane (parameter `Cable`). Default 500. |
| `rise` | number | mm | no | `Hanging`, `Standing`: how far the net goes beyond its held curves (parameter `Rise`). Default 20. |
| `cells` | integer >= 0 |  | no | Steps of the net along the longest side, 8 to 64 (parameter `Cells`). Default 24. |

#### FormKind

What gives a `FormFinding` its shape.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Film` | `"Film"` | The same tension in all directions. |
| `Membrane` | `"Membrane"` | A tension along a direction and one across it. |
| `Hanging` | `"Hanging"` | The own weight, all pulled. |
| `Standing` | `"Standing"` | The hanging net turned over, all pressed. |

#### CageSkin

A Cage Skin (docs/design/cage.md): the smooth surface of a coarse cage.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `cage` | [Cage](#cage) |  | yes | The cage as it stands. |
| `mirror` | [Reference](#reference) |  | no | A plane: the other half is the picture of the cage behind it. Absent: the cage is the whole. |
| `sharp_middle` | boolean |  | no | With `mirror`: a sharp line where the halves meet. Default `false`. |
| `rounds` | integer >= 0 |  | no | Rings of ever smaller patches round each corner where other than four edges meet, 0 to 4. Default 3. |
| `through` | boolean |  | no | The surface goes through the points of the cage instead of within them. Default `false`. |

#### Cage

Faces over points. An edge has one face or two that run against each other along it, and the faces at a point lie round it in one fan.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `points` | array of `[x, y, z]` | mm | yes | The points. |
| `faces` | array of array of integer >= 0 |  | yes | Each face: the indices of its three or more points, against the clock seen from outside. |
| `creases` | array of [CageCrease](#cagecrease) |  | no | The edges that are not smooth. Default empty. |
| `corners` | array of integer >= 0 |  | no | The indices of points where a sharp line or a border has a corner of its own. Default empty. |

#### CageCrease

How sharp an edge of a cage is.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `edge` | array of integer >= 0 |  | yes | The indices of its two points. |
| `sharp` | number |  | yes | 0 smooth; up to 5 rounded over less and less of the faces beside it; 5 a sharp line. |

#### BodyOperation

The data of a boolean feature (Add, Remove, Intersect, Assemble). The feature lies in the target body; the operated body is shown under it in the tree and not on its own.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `body` | integer >= 0 |  | yes | Id of the operated body: a body other than the main body, operated by this feature only, and not one the target body is operated into. |

#### RectPattern

A rectangular pattern: instance `(i, j)` (0-based) is the object moved by `i - (first.row - 1)` spacings along the first direction and `j - (second.row - 1)` along the second; the original is instance 1, the other cells are numbered 2, 3, .. in order, the first direction first.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `first` | [PatternDirection](#patterndirection) |  | yes | The first direction. |
| `second` | [PatternDirection](#patterndirection) |  | yes | The second direction; one instance leaves it off. |
| `objects` | array of integer >= 0 |  | yes | Ids of the features to copy (pads, pockets, shafts, grooves, holes of the pattern's body), each re-applied with its own tool at every instance; empty: the current solid of the body is copied and united. |
| `skipped` | array of integer >= 0 |  | yes | Instance numbers (2 or more, up to the count) that are not made. |
| `keep_specs` | boolean |  | no | Keep specifications: every instance of a pad or pocket in `objects` is built again with the feature's limits resolved at its place (Up to Next / Last / Plane / Surface may then give each instance its own length) instead of copying its shape; shafts and grooves are copied; a hole, or an empty `objects`, fails. Default `false`; written only when `true`. |
| `rotation` | number | rad | no | Both directions turned in their plane, right-handed from the first to the second (parameter `RotationAngle`); both then need a `reference`. Default 0. |
| `stagger` | [Stagger](#stagger) |  | no | Every other row of the second direction, the second, fourth, ... of the grid, moved along the first direction. Default none. |
| `rules` | [CopyRules](#copyrules) |  | no | Sizes that change from copy to copy, and what a copy that misses the part does. Default: all copies equal, misses counted. |

#### Stagger

How far every other row of a rectangular pattern is moved.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Half` | `"Half"` | Half the spacing of the first direction. |
| `Step` | `{"Step": ...}`, value: number | This many mm along the first direction. |

#### PatternDirection

One direction of a rectangular pattern. At most 1000 instances in all.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `mode` | [SpacingMode](#spacingmode) |  | yes | Which two values give the instances. |
| `instances` | integer >= 0 |  | yes | The count, the original included, 1 or more (`InstancesSpacing`, `InstancesLength`; kept in the other mode). |
| `spacing` | number | mm | yes | Between two instances, greater than 0 (`InstancesSpacing`, `SpacingLength`). |
| `length` | number | mm | yes | From the first instance to the last (`InstancesLength`, `SpacingLength`). |
| `reference` | [Reference](#reference) or `null` |  | no | What gives the direction, as for a translation: a plane or planar face (its normal), a straight edge or sketch line (start to end), a cylindrical or conical face (its axis). Also a curve (a sketch or an element of one, a curve feature, a curved edge with those tangent to it): the instances are then counted by length along it, from the place next to the middle of the object. Needed when the direction has more than one instance. Default `null`. |
| `reversed` | boolean |  | yes | The instances go the other way. |
| `row` | integer >= 0 |  | no | Position of Object in Pattern: the row of this direction the original lies in, 1 to the count; the others are laid on both sides of it. A row past the count fails the pattern. Default 1 (the first: every copy on the side of the direction); written only when not 1. |
| `steps` | array of number | mm | no | `Unequal`: the spacing from each instance to the next, greater than 0; one past the end of the list is `spacing`. Default empty. |
| `follow` | boolean |  | no | Along a curve: the copies turn with it. Default `false`, they only move. |
| `stretch` | [Stretch](#stretch) |  | no | `InstancesSpacing`: `spacing` is the first one and changes from one instance to the next. Default none. |

#### Stretch

How the spacings of a direction change. No spacing may become 0 or less.

| Alternative | JSON form | Meaning |
|---|---|---|
| `By` | `{"By": ...}`, value: number | Every spacing this many mm longer than the one before. |
| `Times` | `{"Times": ...}`, value: number | Every spacing this many times the one before, more than 0. |

#### CopyRules

What the copies of a pattern may do besides being equal.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sizes` | array of [Growth](#growth) |  | no | Sizes that change from copy to copy; the tool of such a copy is made anew. Default none. |
| `on_miss` | [OnMiss](#onmiss) |  | no | What is done with a copy that changes nothing of the part. Default `Count`. |

#### Growth

A size that changes from copy to copy.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `feature` | integer >= 0 |  | yes | Id of the feature that has the size: one of the objects, or its sketch. |
| `path` | string |  | yes | The parameter of the feature, as a formula names it. |
| `way` | [GrowWay](#growway) |  | yes | How it changes. |
| `columns` | boolean |  | no | Counted along the first direction only. Default `false`: every copy counts, the first direction first. |

#### GrowWay

The value of a size at copy `k`, counted from the original (0), `v0` being the original's. Lengths in mm, angles in radians.

| Alternative | JSON form | Meaning |
|---|---|---|
| `By` | `{"By": ...}`, value: number | `v0 + k d`. |
| `Times` | `{"Times": ...}`, value: number | `v0 q^k`. |
| `List` | `{"List": ...}`, value: array of number | One value for each copy; the last one holds for all after it. |
| `Formula` | `{"Formula": ...}`, value: string | A formula of `k`, `n` (the count), `i` and `j` (along the two directions) and `v0`. |

#### OnMiss

What is done with a copy that changes nothing of the part.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Count` | `"Count"` | The feature says how many there are. |
| `Name` | `"Name"` | Each is named with its share of what the original did, also those only partly there. |
| `Remove` | `"Remove"` | It is not made. |
| `Fail` | `"Fail"` | The pattern fails. |

#### Places

Places of a user pattern that no feature gives.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Fill` | `{"Fill": ...}`, value: [FillPlaces](#fillplaces) | A flat face filled with copies. |
| `Table` | `{"Table": ...}`, value: [TablePlaces](#tableplaces) | A table of places. |

#### FillPlaces

A flat face filled with copies. A copy is made where it keeps the border to every edge of the face; holes and feet of the copied features themselves do not count. Copies are numbered from the middle outwards, so they keep their numbers when the face grows.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `face` | [Reference](#reference) or `null` |  | no | The face. `null`: none yet. |
| `kind` | [FillKind](#fillkind) |  | no | How the places lie. Default `Square`. |
| `step` | number | mm | yes | From one place to the next, greater than 0. |
| `border` | number | mm | yes | What stays free along every edge, 0 or more. |
| `to_middle` | boolean |  | no | The border is measured to the middle of the copies, not to their edge. Default `false`. |
| `angle` | number | rad | no | How far the rows are turned in the face. Default 0. |
| `centred` | boolean |  | no | Laid evenly on the face. Default `false`: one place is where the object is. |

#### FillKind

How places lie on a filled face.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Square` | `"Square"` | In rows and columns. |
| `Hexagon` | `"Hexagon"` | In rows `sqrt(3) / 2` steps apart, every other one moved by half a step. |
| `Rings` | `"Rings"` | On rings a step apart, `floor(2 pi m)` places on ring `m`. |

#### TablePlaces

Places from a table. Row `n` below the header makes copy `n + 1`.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `text` | string |  | yes | The table: a header with `x` and `y` (or `u`, `v`), and if wanted `angle`, `name`, `on` and sizes by the names of their parameters, then a row for each place. A unit in brackets in the header holds for the column; else mm and degrees. |
| `file` | string |  | no | Where it was read from. Absent: typed. |
| `plane` | [Reference](#reference) |  | no | The plane or flat face `x` and `y` lie in. Absent: the xy plane. |

#### SpacingMode

How a direction of a rectangular pattern gives its instances.

| Alternative | JSON form | Meaning |
|---|---|---|
| `InstancesSpacing` | `"InstancesSpacing"` | `instances` and `spacing`. |
| `InstancesLength` | `"InstancesLength"` | `instances` and `length`: the spacing is `length / (instances - 1)`. |
| `SpacingLength` | `"SpacingLength"` | `spacing` and `length`: as many instances as fit, `floor(length / spacing) + 1`. |
| `Unequal` | `"Unequal"` | `instances` and `steps`: a spacing of its own between every two. |
| `WholeCurve` | `"WholeCurve"` | `instances`, spread evenly over the whole curve `reference` names: from its start to its end, or round a closed one. |

#### CircPattern

A circular pattern: copy `k` is the object turned `k - (row - 1)` angular spacings about the axis, right-handed about the axis direction. A copy that lands on the original or an earlier copy is not made.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `mode` | [AngularMode](#angularmode) |  | yes | Which values give the instances. |
| `instances` | integer >= 0 |  | yes | The count, the original included, 1 to 1000 (all modes but `AngleTotal`). |
| `angle` | number | rad | yes | Between two instances, greater than 0 (`InstancesAngle`, `AngleTotal`). |
| `total` | number | rad | yes | From the first instance to the last (`InstancesTotal`, `AngleTotal`). |
| `axis` | [Reference](#reference) or `null` |  | no | The axis, as for a rotation: a straight edge, a sketch line, or a cylindrical or conical face. Default `null` (the pattern then fails). |
| `reversed` | boolean |  | yes | The instances turn the other way. |
| `objects` | array of integer >= 0 |  | yes | As for a rectangular pattern. |
| `skipped` | array of integer >= 0 |  | yes | As for a rectangular pattern. |
| `crown` | [Crown](#crown) |  | no | The crown definition. Default: one circle (`{"circles": 1, "mode": "CircleSpacing", "spacing": 20, "thickness": 20, "radial_alignment": true}`); written only when not the default. |
| `keep_specs` | boolean |  | no | As for a rectangular pattern. Default `false`. |
| `row` | integer >= 0 |  | no | Position of Object in Pattern, Row in angular direction: the angular instance the original is, 1 to the count; the others turn both ways from it. Default 1; written only when not 1. |
| `axial` | [AxialRows](#axialrows) |  | no | All of it repeated in rows along the axis: the cell of angular instance `k` on circle `c` of row `a` is `k + (c + a circles) n`. Absent: one row. |
| `rules` | [CopyRules](#copyrules) |  | no | As for a rectangular pattern. |
| `steps` | array of number | rad | no | `Unequal`: the angle from each instance to the next, greater than 0; one past the end of the list is `angle`. Default empty. |

#### AxialRows

Rows of a circular pattern along its axis.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `rows` | integer >= 0 |  | yes | The number of rows, the original's included; 1: no more. |
| `spacing` | number | mm | yes | Along the axis from one row to the next; not 0, negative goes against it. |
| `outward` | number |  | no | mm away from the axis from one row to the next (a cone). Default 0. |
| `staggered` | boolean |  | no | Every other row is turned by half an angular spacing. Default `false`. |

#### AngularMode

How a circular pattern gives its instances.

| Alternative | JSON form | Meaning |
|---|---|---|
| `InstancesAngle` | `"InstancesAngle"` | `instances` and `angle`. |
| `InstancesTotal` | `"InstancesTotal"` | `instances` and `total`: the angle is `total / (instances - 1)`. |
| `CompleteCrown` | `"CompleteCrown"` | `instances` spread over a full turn: the angle is `2 pi / instances`. |
| `AngleTotal` | `"AngleTotal"` | `angle` and `total`: as many instances as fit, `floor(total / angle) + 1`. |
| `Unequal` | `"Unequal"` | `instances` and `steps`: an angle of its own between every two. |

#### Mirror

A mirror: the object and its image in a plane; the copy is instance 2.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `element` | [Reference](#reference) |  | yes | The mirroring element: a plane feature or a planar face. |
| `objects` | array of integer >= 0 |  | yes | As for a rectangular pattern. |
| `sheet` | boolean |  | no | Of a sheet metal body, with no `objects`: the image is made of the sheet's walls and bends, and both halves are one sheet. Default `false`: the image of the solid. |

#### ChamferObject

What a chamfer or an edge fillet is applied to, by topological name in the body before the feature.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Edge` | `{"Edge": ...}`, value: array of [FaceName](#facename), or [NumberedMeet](#numberedmeet) | An edge, named as in `SubName`: the names of the faces that meet there, sorted (feature, role, element, piece), numbered when several edges lie between the same faces. |
| `Face` | `{"Face": ...}`, value: [FaceName](#facename) | A face: all its edges except seams. |
| `Between` | `{"Between": ...}`, value: [Between](#between) | All the edges between two features. |
| `All` | `"All"` | Every edge at which the faces of the body meet at an angle, found anew at each update; not those of the faces earlier rounds and chamfers made. |
| `Except` | `{"Except": ...}`, value: array of [FaceName](#facename), or [NumberedMeet](#numberedmeet) | An edge that is left out with the edges that go on tangentially, whichever other object it belongs to. It stands behind the others, whose faces are numbered by their places. |

#### Between

All the edges at which a face made by one feature meets a face made by the other, found anew at each update, so edges a later change adds count too. The copies a pattern makes of a feature are that feature's, and all copies of a pattern are the pattern's. A face both features made (they lie flush) has no edge between them.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `one` | integer >= 0 |  | yes | The id of one feature, the smaller one. |
| `other` | integer >= 0 |  | yes | The id of the other feature. |

#### ChamferMode

How a chamfer is dimensioned.

| Alternative | JSON form | Meaning |
|---|---|---|
| `LengthAngle` | `"LengthAngle"` | `length1` and `angle`. |
| `TwoLengths` | `"TwoLengths"` | `length1` and `length2`. |
| `ChordAngle` | `"ChordAngle"` | `length1` is the width of the chamfer face, from face to face, as the faces stand at the edge; and `angle`. |
| `HeightAngle` | `"HeightAngle"` | `length1` is the distance from the edge straight down to the chamfer face; and `angle`. |

#### Propagation

Which edges a chamfer takes besides its objects.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Tangency` | `"Tangency"` | Edges that continue a selected edge tangentially (and share a face with it) too. |
| `Minimal` | `"Minimal"` | Only the selected edges. OpenKangal refuses the chamfer, with a message, when a selected edge continues tangentially into another. |

#### Hole

A hole: a profile revolved a full turn about an axis normal to the plane of the positioning sketch, through the sketch's first `Point` element, removed from the body. The hole goes against the sketch normal (into the material of a face), along it when `reversed`. Its faces are named `Side` 1 (the wall), `Side` 2 (the wider cylinder of a head), `Side` 3 (a counterbore's shoulder), `Side` 4 (a countersink or counterdrill cone), `EndCap` 1 (the bottom), `StartCap` 1 (the disc on the sketch plane). When the hole is concentric to a circular edge, the sketch also holds a `Construction` circle or arc linked to that edge (`links`, kind `Projection`) and a `Coincident` constraint between its centre and the point; the update recomputes the circle and the solver moves the point with it, so the hole follows the edge.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 |  | yes | Id of the positioning sketch, which the hole owns: on the face or plane the hole starts at, holding the point that is its centre. |
| `kind` | [HoleType](#holetype) |  | yes | The type. |
| `diameter` | number | mm | yes | The diameter (at the top, for a tapered hole). |
| `limit` | [Limit](#limit) |  | yes | Which limit it has. `Dimension` is Blind: `length` is the depth from the sketch plane to the end of the wall (a V bottom's tip lies beyond). The up-to types and `offset` as for a pocket, measured along the hole. |
| `bottom` | [HoleBottom](#holebottom) |  | yes | The bottom of a blind hole, and of an up-to one with `own_bottom`. |
| `bottom_angle` | number | rad | yes | The full point angle of a `V` bottom. |
| `taper` | number | rad | yes | `Tapered`: the angle between the wall and the axis; the hole narrows with the depth. |
| `head_diameter` | number | mm | yes | `Counterbored`, `Countersunk`, `Counterdrilled`: the diameter at the top, greater than `diameter`. |
| `head_depth` | number | mm | yes | `Counterbored`, `Counterdrilled`: the depth of the wider cylinder. |
| `head_angle` | number | rad | yes | `Countersunk`, `Counterdrilled`: the full angle of the cone from the head down to the hole. |
| `reversed` | boolean |  | yes | Reverse: the hole goes along the sketch normal. |
| `thread` | [Thread](#thread) |  | yes | The thread definition, data only (no geometry). |
| `anchor_middle` | boolean |  | no | `Counterbored`: Anchor Point Middle, the positioning point at the floor of the counterbore (the head stands out of the face); the depth still counts from the top. Default `false` (Extreme). |
| `direction` | [Reference](#reference) |  | no | Direction: a line, a straight edge, a sketch line or a plane or planar face (its normal) the hole runs along from the point instead of normal to the sketch plane; `reversed` flips it. The hole is a full cylinder about that axis, its top disc normal to it; the depth and up-to limits count along it. Absent: Normal to surface. |
| `all_points` | boolean |  | no | A hole at every `Point` element of the sketch but the construction ones, not at the first only; the others are copies of the feature numbered by their point's id. A sketch without points that holds only circles counts by their centres. Default `false`. |
| `screw` | string |  | no | The screw size that set the diameters (`"M8"`); it counts only while they are that size's. Absent: no size was chosen. |
| `own_bottom` | boolean |  | no | An up-to hole ends with its `bottom` where its axis meets the limit, as a blind hole of that depth. Default `false`: the limit trims it and the bottom has the limit's shape. |
| `end_diameter` | number | mm | no | `Tapered`: the diameter where the axis meets the depth or the limit; it sets the taper, and `taper` is not used. Absent: `taper` does. |
| `tolerance` | [HoleTolerance](#holetolerance) |  | no | How far the finished diameter may be off; the hole is cut at `diameter`. Absent: none. |
| `more` | [HoleMore](#holemore) |  | no | A recess at the far end, the head under the face, ground cleared flat. Absent: none of them. |

#### HoleMore

What a hole has beside its everyday values (docs/design/hole-extras.md).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `far` | [FarHead](#farhead) |  | no | The recess where the axis leaves the material; not with a `Dimension` limit. Its faces are `Side` 7 (wall or cone), `Side` 8 (shoulder) and `EndCap` 2. Absent: none. |
| `under` | number | mm | no | How far the head of the screw lies under the face: the recess at the mouth is deeper by this, 0 or more; before a countersink a cylinder of its diameter (parameter `Under`). Absent: 0. |
| `flat` | number | mm | no | The diameter of the ground cleared flat round the mouth, square to the axis, at the lowest place of the ground inside it; the depths count from the flat (parameter `FlatDiameter`). Its faces are `Side` 5 (wall) and `Side` 6 (the flat). Absent: not cleared. |
| `own_thread` | string |  | no | The row of the part's own thread table (`HoleRules`) the thread was taken from; it counts only while the thread has the row's values. |

#### FarHead

The recess at the far end of a hole through the material.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Bore` | `{"Bore": {...}}`, members below | A wider cylinder. |
| `Sink` | `{"Sink": {...}}`, members below | A cone. |

Members of `Bore`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `diameter` | number | mm | yes | The diameter, greater than the hole's (parameter `Far\Diameter`). |
| `depth` | number | mm | yes | The depth from the far face (parameter `Far\Depth`). |

Members of `Sink`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `diameter` | number | mm | yes | The diameter at the far face, greater than the hole's (parameter `Far\Diameter`). |
| `angle` | number | rad | yes | The full angle of the cone (parameter `Far\Angle`). |

#### HoleRules

What all holes of a part share (docs/design/hole-extras.md).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `play` | number | mm | no | What a printer makes holes too small by: every hole without a thread, a tolerance or a taper, and every recess, is cut this much wider than its values say. Absent: 0. |
| `threads` | array of [OwnThread](#ownthread) |  | no | The part's own threads. Absent: none. |

#### OwnThread

A thread that is in no table of the program.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | Its name; no two of a part have the same. |
| `diameter` | number | mm | yes | The major diameter. |
| `pitch` | number | mm | yes | The pitch, less than half the diameter. |
| `drill` | number | mm | no | The diameter drilled before tapping. Absent: the major diameter less the pitch. |
| `fifty_five` | boolean |  | no | The flanks stand at 55 degrees, not at 60. Default `false`. |

#### HoleTolerance

The tolerance of a hole's diameter, said and not modelled.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Deviations` | `{"Deviations": {...}}`, members below |  |
| `Class` | `{"Class": ...}`, value: string | A tolerance class of ISO 286 for holes (`"H7"`). |

Members of `Deviations`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `upper` | number | mm | yes | The upper deviation from the diameter. |
| `lower` | number | mm | yes | The lower deviation; not above `upper`. |

#### HoleType

The type of a hole. Members of `Hole` a type does not use are kept but ignored.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Simple` | `"Simple"` | A cylinder. |
| `Tapered` | `"Tapered"` | A cone narrowing with the depth (`taper`). |
| `Counterbored` | `"Counterbored"` | A wider cylinder at the top (`head_diameter`, `head_depth`). |
| `Countersunk` | `"Countersunk"` | A cone at the top (`head_diameter`, `head_angle`). |
| `Counterdrilled` | `"Counterdrilled"` | A wider cylinder, then a cone down to the hole (`head_diameter`, `head_depth`, `head_angle`). |

#### HoleBottom

The bottom of a blind hole, or of an up-to hole with `own_bottom`.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Flat` | `"Flat"` | A plane at the depth. |
| `V` | `"V"` | A cone of `bottom_angle` below the depth (a drill point). |

#### Thread

A thread definition, stored as data only: it makes no geometry.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `threaded` | boolean |  | yes | The hole is threaded. |
| `diameter` | number | mm | yes | The nominal (major) diameter of the thread. |
| `depth` | number | mm | yes | How deep the thread goes from the top of the hole. |
| `pitch` | number | mm | yes | The pitch. |
| `standard` | [ThreadStandard](#threadstandard) |  | no | The table `diameter` and `pitch` were picked from. Default `"Custom"`. |
| `left_handed` | boolean |  | no | A left-hand thread. Default `false`. |

#### ThreadStandard

Where a thread's size came from (a hole's `Thread`, a `ThreadTap`). Informational: `diameter` and `pitch` are always stored, so a reader needs no table.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Custom` | `"Custom"` | Typed values, no table. |
| `MetricCoarse` | `"MetricCoarse"` | A size of the ISO metric coarse series (ISO 261 diameters, ISO 262 pitches, M1.6 to M64): `diameter` is the nominal diameter and `pitch` the coarse pitch of that size. The hole's own `diameter` was set to the tap drill, nominal minus pitch, when the size was picked, and may have been changed since. For a `ThreadTap` on a shaft `diameter` is the size's external minor diameter instead (nominal - 1.226869 x pitch, ISO 724). |
| `MetricFine` | `"MetricFine"` | A size of the ISO metric fine series (ISO 261 fine pitches, M1.6x0.2 to M64x4); `diameter` and `pitch` as for `MetricCoarse`. |
| `UnifiedCoarse` | `"UnifiedCoarse"` | A size of the Unified coarse series (UNC, ASME B1.1), No. 1 to 2 inches, in mm. |
| `UnifiedFine` | `"UnifiedFine"` | A size of the Unified fine series (UNF), No. 0 to 1 1/2 inches, in mm. |
| `PipeParallel` | `"PipeParallel"` | A size of the parallel pipe thread G (ISO 228-1), 1/16 to 4: `diameter` is the thread's major diameter. |
| `PipeTaper` | `"PipeTaper"` | A size of the pipe thread with a taper of 1 in 16 (ISO 7-1), R1/16 to R2: `diameter` is the major diameter at the gauge plane. |

#### Translation

A translation of the body's solid. Every face keeps its topological name.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `mode` | [TranslationMode](#translationmode) |  | yes | How the vector is given. |
| `direction` | [Reference](#reference) or `null` |  | no | `Direction`: a plane or planar face (its normal, out of the material for a face), a straight edge (from its start to its end) or a sketch line (from `a` to `b`). Default `null`; kept but unused in the other modes. |
| `distance` | number | mm | yes | `Direction`: the length of the move along the direction; negative goes the other way. |
| `vector` | `[x, y, z]` | mm | yes | `Coordinates`: the move. |
| `points` | array of [Reference](#reference) |  | no | `PointToPoint`: the start point and the end point (a point, a vertex, a sketch point, an axis system's origin); the move goes from the first to the second. Default empty. |

#### TranslationMode

How a translation gives its vector.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Direction` | `"Direction"` | A direction element and a distance. |
| `Coordinates` | `"Coordinates"` | The vector's X, Y and Z. |
| `PointToPoint` | `"PointToPoint"` | From a start point to an end point (`points`). |

#### Rotation

A rotation of the body's solid about an axis. Every face keeps its topological name.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `mode` | [RotationMode](#rotationmode) |  | no | How the axis and the angle are given. Default `AxisAngle`; written only when not the default. |
| `axis` | [Reference](#reference) or `null` |  | no | `AxisAngle`, `AxisTwoElements`: a straight edge, a sketch line, or a cylindrical or conical face (its axis); directed as for a translation's direction, a face's axis along the surface frame's z. `null` or absent in `ThreePoints` (optional). |
| `angle` | number | rad | yes | `AxisAngle`: the turn, right-handed about the axis direction. Kept but unused in the other modes. |
| `elements` | array of [Reference](#reference) |  | no | `AxisTwoElements`: the first and the second element, each a point (a point, vertex, sketch point: the direction from the axis to it), a straight edge or line (its direction) or a plane or planar face (its normal), seen in the plane normal to the axis; the turn about the axis takes the first to the second. `ThreePoints`: three points; the turn is about the axis through the second, normal to their plane, by the angle from the first to the third (less than a half turn). Default empty. |

#### RotationMode

How a rotation gives its axis and angle.

| Alternative | JSON form | Meaning |
|---|---|---|
| `AxisAngle` | `"AxisAngle"` | An axis and an angle. |
| `AxisTwoElements` | `"AxisTwoElements"` | An axis and two elements (`elements`). |
| `ThreePoints` | `"ThreePoints"` | Three points (`elements`). |

#### Symmetry

The body's solid replaced by its symmetric image. Every face keeps its topological name.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `reference` | [Reference](#reference) |  | yes | A plane or planar face (a mirror), a vertex or sketch point (symmetry about the point), a straight edge or sketch line (a half turn about it). |

#### Reference

Geometry a transformation or a pattern refers to, by persistent name; resolved again at every update, at the feature's place in the update order.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Plane` | `{"Plane": ...}`, value: integer >= 0 | A plane feature, by feature id; also a reference Point, Line or Plane feature. |
| `Sub` | `{"Sub": ...}`, value: [SubName](#subname) | A face, edge or vertex of the body as it is just before the feature (for a reference element: of the body that holds it, at the element's place in the update order), by topological name. |
| `Element` | `{"Element": {...}}`, members below | An element of a sketch, in the sketch's plane. |
| `Frame` | `{"Frame": ...}`, value: [FrameRef](#frameref) | A part of an axis system, or an arrow (or the origin point) of the part origin: a point, an axis or a plane. |

Members of `Element`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `sketch` | integer >= 0 |  | yes | Id of a sketch before the feature. |
| `element` | integer >= 0 |  | yes | Id of a `Line` or `Point` element of that sketch. |

#### SubName

The topological name of a face, edge or vertex. An edge or a vertex is named by the faces that meet there, sorted by (`feature`, `role`, `element`, `piece`); a seam edge lists its face twice. When several edges (or vertices) lie between the same faces, the name is numbered (`NumberedMeet`); otherwise it is the plain list of faces.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Face` | `{"Face": ...}`, value: [FaceName](#facename) | A face. |
| `Edge` | `{"Edge": ...}`, value: array of [FaceName](#facename), or [NumberedMeet](#numberedmeet) | An edge: the faces on its two sides. |
| `Vertex` | `{"Vertex": ...}`, value: array of [FaceName](#facename), or [NumberedMeet](#numberedmeet) | A vertex: the faces around it. |

#### ExternalLink

Where an external reference comes from (design in context): the product it was made in and the element of another component it copies. While that product is open, the reference follows its source; when the source is gone the reference fails until it is isolated.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `product` | string |  | yes | The permanent id of the product document. |
| `instance` | array of integer >= 0 |  | yes | The edited part's instance: component ids from the product down, through the product documents it holds. |
| `source` | array of integer >= 0 |  | yes | The source's instance, the same way. |
| `document` | string |  | yes | The permanent id of the source's part document. |
| `feature` | integer >= 0 |  | yes | The feature of the source part whose result holds the element (a body, or a feature with a result of its own). |
| `element` | [SubName](#subname) |  | no | The face, edge or vertex, by topological name in the source part. Absent: the feature itself, a plane, line or point, or the plane of a sketch. |
| `offer` | [OfferRef](#offerref) |  | no | The offered element that was taken: it is found by this first, also in another part put in the source's place. Absent: found by `feature` and `element`. |
| `frozen` | boolean |  | no | `true`: the copy keeps its place when the source moves. Absent: it follows. |
| `taken` | string |  | no | The day the copy was last taken from its source, `2027-01-31`. Absent: not known. |

#### OfferRef

An offered element of another part, as a link took it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its number there; it stays when the element gets a new name. |
| `name` | string |  | yes | Its name there when it was taken. |

#### Offers

The elements a part offers to others by a name (docs/design/in-context.md).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `list` | array of [Offer](#offer) |  | no | The elements, in the order they were offered. Absent: none. |
| `only` | boolean |  | no | `true`: others take nothing but these from the part. Absent: anything. |
| `next` | integer >= 0 |  | no | The number of the next one. Absent: 0. |

#### Offer

An element with a name for others.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its number, never used again in the part. |
| `name` | string |  | yes | Its name; no two of a part have the same. |
| `feature` | integer >= 0 |  | yes | The feature whose result holds it. |
| `element` | [SubName](#subname) |  | no | The face, edge or vertex. Absent: the feature itself. |
| `note` | string |  | no | What it is for. Absent: nothing said. |

#### NumberedMeet

An edge or vertex name among several between the same faces, or an edge name with the faces at its ends. The edges (vertices) between those faces are ordered by their midpoints (positions) along the world axis on which these spread the most, then along the next axes in the cycle x, y, z (as the pieces of a split face are numbered); `k` is the place in that order, from 1. The number holds while dimensions change, as long as the edges do not pass each other.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `faces` | array of [FaceName](#facename) |  | yes | The faces that meet there, sorted as for a plain name. |
| `k` | integer >= 0 |  | no | The number, from 1; absent when the name is not numbered. |
| `ends` | array of array of [FaceName](#facename) |  | no | An edge's two ends: at each end vertex the other faces that meet there (besides `faces`), sorted, the ends in sorted order. When a later feature splits the edge, the name stands for every piece of it that runs between a vertex matching one end and a vertex matching the other (docs/design/naming.md, Edges that split). Absent for a closed edge, or an end with no other face. |
| `seen` | [Seen](#seen) |  | no | Of an edge or a vertex that was picked: what it was then. When others lay between faces of the same names but for the numbers it is found by this first; else it says where it lay when it is lost. |

#### PartNotes

Sizes, tolerances and texts on the faces of the part, and the planes they are written in.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `planes` | array of [PartNotePlane](#partnoteplane) |  | no | The planes. One no note is written in is dropped. |
| `notes` | array of [PartNote](#partnote) |  | no | The notes, in the order they were made. |
| `last` | integer >= 0 |  | yes | The id the last note or plane got; ids are never reused. |
| `facing` | boolean |  | no | The view shows only the notes whose plane it looks at, up to 45 degrees off. Default: false. |

#### PartNotePlane

A plane notes are written in. Its axes have length 1 and are square to each other.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `name` | string |  | yes | Its name: `xy`, `yz`, `zx` or `Face`. |
| `origin` | `[x, y, z]` | mm | yes | A point of it. A note lies parallel to it, through the point it is about. |
| `x` | `[x, y, z]` |  | yes | The reading direction. |
| `y` | `[x, y, z]` |  | yes | Up. |

#### PartNote

A note on faces of the part.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | integer >= 0 |  | yes | Its id. |
| `kind` | [PartNoteKind](#partnotekind) |  | yes | What it says. |
| `targets` | array of [Reference](#reference) |  | yes | The faces it is about, by lasting names. When one is gone the note stays and is shown as lost. |
| `plane` | integer >= 0 |  | yes | The id of its plane. |
| `offset` | `[x, y]` | mm | yes | From the point it is about to its letters, along the axes of the plane. |
| `anchor` | `[x, y, z]` | mm | yes | The point it was put on; it is about the point of the face nearest to it. |
| `height` | number | mm | no | The height of its letters on the part. Absent: the same on the screen at every zoom. |
| `hidden` | boolean |  | no | It is not shown. Default: false. |
| `stays` | boolean |  | no | It stays in the part: a drawing is not offered it. Default: false. |

#### PartNoteKind

What a note says.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Size` | `{"Size": {...}}`, members below | The diameter of a round face or the distance of two faces. The value is measured, never stored. |
| `Frame` | `{"Frame": {...}}`, members below | A tolerance frame. |
| `Datum` | `{"Datum": {...}}`, members below | A datum feature. |
| `Roughness` | `{"Roughness": {...}}`, members below | A surface texture. |
| `Text` | `{"Text": {...}}`, members below | A text. |

Members of `Size`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `upper` | number | mm | no | The upper deviation. Absent: none said. |
| `lower` | number | mm | no | The lower deviation, not above the upper one. Absent: none said. |
| `class` | string |  | no | A class of ISO 286 (`H7`) in place of the two. Default: none. |

Members of `Frame`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `characteristic` | string |  | yes | `Straightness`, `Flatness`, `Roundness`, `Cylindricity`, `LineProfile`, `SurfaceProfile`, `Parallelism`, `Perpendicularity`, `Angularity`, `Position`, `Concentricity`, `Symmetry`, `CircularRunout` or `TotalRunout`. |
| `diameter_zone` | boolean |  | no | The zone is a cylinder. Default: false. |
| `value` | string |  | yes | The tolerance as written (`0.05`), mm. |
| `modifier` | string |  | no | `M` (maximum material) or `L` (least). Default: none. |
| `datums` | array of string |  | no | The datums in their order (`A`, `A-B`, `A(M)`). Default: none. |

Members of `Datum`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `letter` | string |  | yes | Its letter. |

Members of `Roughness`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `value` | number | µm | yes | The mean roughness Ra. |

Members of `Text`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `text` | string |  | yes | The text; a line break starts a new line. |

<!-- END GENERATED FIELD REFERENCE -->

## 6. Versioning

The envelope's `version` is a single integer, increased by one with every
incompatible change. The program writes the newest version it knows.

**A reader that finds another version** than the one it implements, older or
newer, MUST refuse to open the file and MUST say that it is of another format
version and which program made it, as `written_by` says (OpenKangal: "This file
was made by OpenKangal 0.9.0, in a version of its format that this program does
not read."). It MUST NOT try to read it, and MUST NOT write
over it.

**A file that does not hold together** is refused as not valid.
Before using the document, OpenKangal checks (`Document::check`):
every feature `id` appears once and `next_id` is above all of them; every
feature a feature refers to exists or is a broken reference (an id below
`next_id`; a sketch's support, a pad's or pocket's
sketch and limit targets, a shaft's or groove's sketch, the features named in
a chamfer's or edge fillet's objects, a hole's sketch and limit target, the
features of a transformation's reference, a boolean's body); every sketch and
solid feature lies in a body (none comes before the first body;
a classic feature acting on a texture result may lie in a set), every
reference element and sketch in a body or a geometrical set; a boolean's
`body` is a body other than the main body, operated by no other boolean, and
the booleans make no cycle; `in_work`, when it names a feature, is a body or
a feature of one (an id no feature has reads as the main body); in every
sketch every element `id` appears once, `next_element` is above every element id and `next_constraint`
above every constraint id, every element a constraint refers to exists, and
every link names an element of its sketch that no other link
names. A link whose source no longer resolves is not a file error: the
element keeps its stored curve and the sketch fails at update.
OpenKangal says "This is not a valid OpenKangal part file." and names the first
problem. A reference that exists but no longer resolves (a face name a
rebuild no longer finds, a revolution axis element deleted from its sketch) is
not a file error: the feature fails at update and says why.

**Compatible additions and version bumps.** A change that other readers of the
same version can read correctly by ignoring what they do not know is
*compatible* and does **not** change `version`: a new optional member with a
stated default (`piece`, `id`, `properties`), whose absence reads as before. A
change is *incompatible*, and increases `version`, when it
- removes or renames a member, or changes its type, unit or meaning,
- adds a member a reader must understand to read the rest correctly,
- adds an alternative to an enumeration or choice (a new element kind, constraint
  kind, feature kind or limit type), because another reader cannot represent it
  and would fail with a confusing error instead of the clear message about
  the version,
- changes how stored data is interpreted.

Until the first public release additions belong to version 1: a file saved
before one still opens with the same result, and nothing that is there is
renamed or given another meaning.

Every incompatible change adds an entry to the change log below, and the samples
(`crates/kangal-core/tests/samples`) are written in the new version.

**Unknown members.** A reader MUST NOT fail because an object holds a member it
does not know. It SHOULD keep such members and write them back when it saves the
document, so that a tool of a newer minor addition, or a data management system,
can add its own members without a format change. OpenKangal guarantees this at
these levels:

| Level | Where | Kept |
|---|---|---|
| Envelope | members of the top-level object | yes |
| Document | members of `document` | yes |
| Feature | members of an entry of `features` | yes |
| Sketch | members of the object under `{"Sketch": ...}` | yes |
| Constraint | members of an entry of `constraints` | yes |
| everywhere else | elements, curves, limits, planes, properties, face names, `Ref`s | **not guaranteed**: dropped when the file is saved |

Unknown members are part of the document, so they take part in undo and redo
and are kept by Save and Save As. A tool that adds data SHOULD use a namespaced
member name (`"vault.state"`, `"x-acme"`) to avoid colliding with a member a
future version defines. To attach data to something below the guaranteed
levels, put it at the nearest level above (for an element, in its sketch,
keyed by the element id). The `revision` member and `properties.custom` are the
reserved places for revision data and free key / value pairs.

## 7. Change log

| Version | Change | Description |
|---|---|---|
| 1 | First version | Everything this document describes. |

## 8. Reading and writing a file in another language

**Reading.**
1. Parse the text as JSON. Require an object with `"format": "kpart"`; else
   report "not an OpenKangal part".
2. Read `version`. If it is not the version you implement, stop and tell the
   user so.
3. Read `document.features` in order. Keep a map from id to feature. For each
   feature switch on `kind`: a string (`"Body"`) or a one-member object whose
   name is the kind (`Plane`, `Sketch`, `Pad`, `Pocket`).
4. For a `Sketch`, read `support` (the plane feature's `Plane` data, or follow a
   `Face` name into the solid built by the features before it), and place
   the sketch's origin and axes on it as `support` says (section 5, `Sketch`)
   and as its `positioning`, if any, changes them. Then read the
   elements. The profile is the elements with role `Standard`. Chain lines and
   arcs end to end into closed loops; circles are loops by themselves.
5. For a `Pad` or `Pocket`, take the sketch's profile in the sketch plane's
   frame (`x`, `y`, normal = `x` cross `y`, origin), extrude it between the
   limits (`Dimension`: a distance from the plane; negative reaches the other
   side) and add it to (pad) or subtract it from (pocket) the body's solid.
   The up-to limits need the solid built so far; a reader that cannot
   evaluate them may show the feature as unsupported.
   For a `Shaft` or `Groove`, revolve the profile about its `axis` line by the
   two angles and add (shaft) or subtract (groove) the result. An `axis_ref`
   is read on the solid built so far; with `thin`, the profile's curves are
   thickened first (as a thick `Rib` profile) and open ends with
   `merge_ends` are carried on up to the material or out of it.
   For a `Chamfer`, find its edges by name in the solid built so far and
   chamfer them; a reader without chamfers may show the feature as
   unsupported and keep the solid as it was.
   For a `Hole`, take the first `Point` of its sketch on the sketch plane,
   revolve the hole's meridian (section 5, `Hole`) about the line through it
   normal to the plane, and subtract the result.
   For a `RectPattern`, `CircPattern` or `Mirror`, compute the motion of
   every instance (section 3, Patterns and Mirror) and unite the moved solid,
   or add and remove the moved tools of its objects; a reader without
   patterns may show the feature as unsupported and keep the solid as it was.
6. Ignore members you do not know, and, if you write the file again, keep them.

**Writing.** Write the envelope with `format`, `version` (the version this
document describes), a fresh `id` (a
version 4 UUID) for a new document, and `document`. A writer that does not
solve constraints writes the geometry as it is and either no constraints or the
constraints it knows to hold. Maintain the counters. Everything else is optional.

**A minimal file**: one sketch with a closed profile of four lines, on the xy
plane, padded 4 mm (a 10 x 5 x 4 mm block):

```json
{
  "format": "kpart",
  "version": 1,
  "id": "6f1c2a3e-8d4b-4c7a-9e21-0a5b7c9d1e33",
  "document": {
    "name": "block",
    "next_id": 7,
    "counters": { "Sketch": 1, "Pad": 1 },
    "features": [
      { "id": 1, "name": "xy plane", "hidden": false,
        "kind": { "Plane": { "origin": [0, 0, 0], "x": [1, 0, 0], "y": [0, 1, 0] } } },
      { "id": 2, "name": "yz plane", "hidden": false,
        "kind": { "Plane": { "origin": [0, 0, 0], "x": [0, 1, 0], "y": [0, 0, 1] } } },
      { "id": 3, "name": "zx plane", "hidden": false,
        "kind": { "Plane": { "origin": [0, 0, 0], "x": [0, 0, 1], "y": [1, 0, 0] } } },
      { "id": 4, "name": "PartBody", "hidden": false, "kind": "Body" },
      { "id": 5, "name": "Sketch.1", "hidden": false,
        "kind": { "Sketch": {
          "support": { "Plane": 1 },
          "elements": [
            { "id": 1, "curve": { "Line": { "a": [0, 0],  "b": [10, 0] } } },
            { "id": 2, "curve": { "Line": { "a": [10, 0], "b": [10, 5] } } },
            { "id": 3, "curve": { "Line": { "a": [10, 5], "b": [0, 5] } } },
            { "id": 4, "curve": { "Line": { "a": [0, 5],  "b": [0, 0] } } }
          ],
          "next_element": 5,
          "constraints": [],
          "next_constraint": 1 } } },
      { "id": 6, "name": "Pad.1", "hidden": false,
        "kind": { "Pad": {
          "sketch": 5,
          "first":  { "kind": "Dimension", "length": 4, "target": null, "offset": 0 },
          "second": { "kind": "Dimension", "length": 0, "target": null, "offset": 0 },
          "reversed": false,
          "mirrored": false } } }
    ]
  }
}
```

(This example is opened by a test of OpenKangal; it is part of the proof that this
text and the program agree.) The JSON Schema validates the structure, not the
rules that need the whole document: that ids are unique, that references point
to earlier features of the right kind, that a profile is closed.

## 9. What is not in this format

- Solids, meshes and thumbnails (a later, compact container will hold a B-rep
  cache and a thumbnail; it will be another format, with this one as its source).
- Application settings and view state.
- Assemblies, drawings and links between documents (planned: product and drawing
  documents refer to parts by `id`).
- Revision history and access rights (plan track P: a data management system
  keeps them; the file only has room for a revision label and an id).
