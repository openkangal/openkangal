# The `.kgraph` file format

Specification of OpenKangal's design graph file, **format version 1**. The design is in
[docs/design/design-loop.md](../design/design-loop.md). The key words MUST, SHOULD and MAY
are used as in RFC 2119. Section 3 and the JSON Schema
([kgraph.schema.json](kgraph.schema.json)) are generated from
`crates/kangal-model/src/graph_format/`.

## 1. Identity of the format

| | |
|---|---|
| Name | OpenKangal design graph |
| File extension | `.kgraph` |
| Encoding | UTF-8 text, one JSON document (RFC 8259) |
| Magic | `"format": "kgraph"` as a member of the top-level object |

The constants are in `kangal_model::design_loop`. The envelope is that of the part format
([kpart.md](kpart.md) §2). A file whose `version` is greater than the reader's MUST be
refused.

## 2. Content

| Member | Holds |
|---|---|
| `documents` | the analyses named: `id`, `name` and where the file was |
| `graph` | the blocks and wires as in an Artisan feature, their layout, and `feedback` |
| `history` | the rounds that were run |
| `same` | which states of the documents the rounds are of |

**Feedback.** Each has `from`, `to` (block and port) and `start`, the values of the first
round. An input has one feedback wire or ordinary wires. Without the feedback wires the
graph MUST have no circle, also none through the design: every block of type
`design.study_result@1`, `design.part_value@1` (whose option `of` is `<document>|<parameter>`) and
every block `study.<kind>@1` depends on every design variable.

**Names of other documents.** The option `of` of a design variable is
`<document id>|<parameter>`, the option `study` of a study result `<document id>|<study id>`.
The blocks `study.<kind>@1` have the option `study` too; `design.condition@1` and
`design.condition_over_time@1` have `of` as `<document id>|<study id>|<item id>|<place of the
value>`. A reader MUST keep names it does not find.

**Results.** A value `Handle` stands for a whole result: `of` and `what` in words, and `stamp`,
which is the same only for the same result; `state` (default 0) counts the states of a study
computed one after the other under one stamp. The result itself is not in the file.

**History.** `rounds` holds for each round `design` (block and value), `fed` (what the
feedback wires carried in), `values` (what the ports gave), `holds` and `troubles`. `first`
is the round where the ones that follow from each other begin; `end` says why they ended;
`best` which a search found best, counted from `first`, and in `finer` that design once
more, a round computed on finer meshes (absent: not computed). `designs` keeps the answers of
every design computed, `tasks` what the study blocks gave, by the key of what they were computed
from. A reader MAY drop the history: it is computed again.

**What a reader does not take over.** Options whose names begin with `=` are what a run
hands to its blocks: a file MUST NOT hold them, and a reader MUST take them out. A history
that names rounds it does not have (`first`, `best`, the round of a circle) MUST be dropped.

Lengths are mm, angles degrees, stresses MPa, masses kg, frequencies Hz.

## 3. Compatibility

A reader MUST refuse a file of another version, and say so. The sample is
`crates/kangal-core/tests/samples/graph.kgraph`.

## 4. Field reference

<!-- BEGIN GENERATED FIELD REFERENCE -->

#### Envelope

The whole file: a JSON object. `format` and `version` tell a reader what it holds; the rest is about the file; `document` is the design graph. The envelope members are those of a part file.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `format` | string |  | yes | Always `"kgraph"`. A file with another value is not an OpenKangal design graph. |
| `version` | integer >= 0 |  | yes | The format version the file was written in. This specification describes version 1. |
| `id` | string |  | no | The permanent id of the document: a UUID in text form, given when the graph is created and never changed by Save. |
| `origin` | string |  | no | The `id` of the document this one was copied from. Absent for a document that is not a copy. |
| `written_by` | [WrittenBy](#writtenby) |  | no | The program that wrote the file. Informational. |
| `created` | string |  | no | When the document was created: RFC 3339 UTC. Absent when the creating platform had no clock. |
| `modified` | string |  | no | When the file was last written, in the same form. |
| `revision` | [Revision](#revision) |  | no | Reserved for a data management system. Readers keep it verbatim and never interpret it. |
| `document` | [DesignGraph](#designgraph) |  | yes | The design graph. |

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

#### DesignGraph

The design graph: the documents it names, its blocks and wires, and the rounds that were run.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `name` | string |  | yes | The graph's name. A reader that opens the file names the graph after the file instead. |
| `part_number` | string |  | no | The document's number, when it is not the name. |
| `description` | string |  | no | A description. |
| `properties` | object: string to string |  | no | User properties (name to text). Default: none. |
| `units` | string |  | no | The units the document is shown and typed in: `mm`, `m`, `cm`, `in` or `ft-in` (feet with inches). The numbers of the file do not follow it: lengths are always mm. Absent: a program shows it in the units its user has chosen. |
| `documents` | array of [Link](#link) |  | no | The analyses its blocks name, each once. Default: none. |
| `graph` | [Blocks](#blocks) |  | yes | The blocks and wires. |
| `history` | [History](#history) |  | no | The rounds that were run. Default: none; a reader may drop it, since it is computed again. |
| `same` | [Same](#same) |  | no | Which states of the documents the rounds are of. Default: none known. |

#### Link

A document blocks name. Its identity is `id`; `path` only says where it was last found (the product file's link).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `id` | string |  | yes | The permanent `id` of its file. |
| `kind` | [LinkKind](#linkkind) |  | yes | What the document is. |
| `name` | string |  | yes | Its name when the graph was last saved (its file name without the extension). |
| `part_number` | string |  | no | Its part number when it is not `name`. |
| `path` | string |  | no | Where the file was when the graph was last saved: relative to the folder of the graph's file, with `/` between folders; absolute only when no relative path exists. Absent while the document was never saved. |
| `revision` | [LinkRevision](#linkrevision) |  | no | The revision the graph was saved against, as in the product file's link. Written by a vault at check-in. |

#### LinkKind

What a document is.

| Alternative | JSON form | Meaning |
|---|---|---|
| `analysis` | `"analysis"` | An analysis (`.kanalysis`): the only kind this version writes. |
| `part` | `"part"` | A part (`.kpart`). |
| `product` | `"product"` | A product (`.kproduct`). |

#### LinkRevision

The revision a link was saved against.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `label` | string |  | yes | The revision and iteration label of the document pointed to: `B.2`. |
| `content_hash` | string |  | no | The content hash of that document then, with its algorithm prefix. |

#### Blocks

The blocks with their wires. Without the feedback wires the graph has no circle (section 2).

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `graph` | [ArtisanGraph](#artisangraph) |  | yes | The blocks (nodes) and wires. `outputs` is empty: a design graph publishes nothing. |
| `layout` | [ArtisanLayout](#artisanlayout) |  | no | Where the blocks are drawn, their groups, names and colours. Absent: nothing placed. |
| `feedback` | array of [Feedback](#feedback) |  | no | The feedback wires. Default: none. |

#### Feedback

A wire that carries the values of the round before.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `from` | [ArtisanPort](#artisanport) |  | yes | The output. |
| `to` | [ArtisanPort](#artisanport) |  | yes | The input. |
| `start` | array of [Value](#value) |  | yes | The values of the first round. |

#### Value

One value on a port. Lengths are mm; angles in the units the blocks state.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Number` | `{"Number": ...}`, value: number | A number. |
| `Integer` | `{"Integer": ...}`, value: integer | A whole number. |
| `Bool` | `{"Bool": ...}`, value: boolean | An answer. |
| `Text` | `{"Text": ...}`, value: string | A text. |
| `Point` | `{"Point": ...}`, value: `[x, y, z]` | A point. |
| `Vector` | `{"Vector": ...}`, value: `[x, y, z]` | A vector. |
| `Plane` | `{"Plane": ...}`, value: [ValuePlane](#valueplane) | A plane. |
| `Domain` | `{"Domain": ...}`, value: [ValueDomain](#valuedomain) | An interval of numbers. |
| `Handle` | `{"Handle": ...}`, value: [Handle](#handle) | A result that is not in the file. |

#### ValuePlane

A plane: its origin and two unit axes at right angles.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `origin` | `[x, y, z]` |  | yes | Its origin. |
| `x` | `[x, y, z]` |  | yes | Its first axis. |
| `y` | `[x, y, z]` |  | yes | Its second axis. |

#### ValueDomain

An interval of numbers, either way round.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `start` | number |  | yes | Where it begins. |
| `end` | number |  | yes | Where it ends. |

#### Handle

Stands for a whole result, such as the temperatures of a study at all its nodes. The result is computed again when the program no longer holds it.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `of` | string |  | yes | What it came out of, in words. |
| `what` | string |  | yes | Which of its results. |
| `stamp` | integer >= 0 |  | yes | The same only for the same result (64 bits). |
| `state` | integer >= 0 |  | no | Which of the states computed under this stamp, counted from 0. Default: 0. |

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

#### History

The rounds that were run and what was computed for them.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `rounds` | array of [Round](#round) |  | no | The rounds, the oldest first. Default: none. |
| `first` | integer >= 0 |  | no | The round where the ones that follow from each other begin, counted from 0: those before were run with other settings. Default: 0. |
| `end` | [End](#end) |  | no | Why no further round was run. Absent: none was run. |
| `best` | [Best](#best) |  | no | The best a search has found. Absent: nothing was searched. |
| `next` | array of array of [Value](#value) |  | no | What the feedback wires carry into the next round, in their order. |
| `stamps` | object: string to integer >= 0 |  | no | What the blocks were when the last round was run, by block id: another number once a block or what it depends on is another. Default: none. |
| `designs` | [Designs](#designs) |  | no | The designs computed. Default: none. |
| `tasks` | array of [Task](#task) |  | no | What the study blocks gave, the oldest first. Default: none. |

#### Round

One round.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `design` | array of array of number |  | yes | The design variables: pairs of the block's id and its value. |
| `fed` | array of array of [Value](#value) |  | no | What the feedback wires carried into it, in their order. Default: nothing. |
| `values` | array of array of [ArtisanPort](#artisanport), or array of [Value](#value) |  | yes | The numbers, answers and texts the blocks gave: pairs of an output and its values. Long lists are left out. |
| `holds` | boolean |  | no | Whether the conditions hold. Absent: there are none, or one is unknown. |
| `troubles` | array of [Trouble](#trouble) |  | no | The blocks that gave nothing. Default: none. |

#### Trouble

A block that gave nothing, and why.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `node` | integer >= 0 |  | no | The block's id. Absent: the design itself could not be made. |
| `why` | string |  | yes | Why, in words. |

#### End

Why no further round was run.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Once` | `"Once"` | One round was asked for, or there is nothing to repeat. |
| `Holds` | `"Holds"` | The conditions hold. |
| `Settled` | `{"Settled": {...}}`, members below | The values fed back stay as they are. |
| `Circles` | `{"Circles": {...}}`, members below | The values are those of an earlier round: those between would come again and again. |
| `Searched` | `"Searched"` | The search has nothing better in sight. |
| `Most` | `"Most"` | The most rounds allowed were run. |
| `Failed` | `{"Failed": ...}`, value: [Trouble](#trouble) | A block gave nothing to hand back. |
| `Stopped` | `"Stopped"` | The user stopped it. |

Members of `Settled`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `holds` | boolean or `null` |  | yes | Whether the conditions hold in the last round; `null`: there are none, or one is unknown. |

Members of `Circles`:

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `with` | integer >= 0 |  | yes | The earlier round, counted from 0. |

#### Best

The best a search has found.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `rounds` | array of integer >= 0 |  | yes | The round, counted from `first`; of two goals all rounds that no other one beats in both. |
| `allowed` | boolean |  | yes | `false`: no round keeps all limits, and this one comes nearest. |

#### Designs

Designs with what they gave, so that none is computed twice.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `stamp` | integer >= 0 |  | yes | The state of the documents they were computed from. |
| `all` | array of [Design](#design) |  | yes | The designs. |

#### Design

One design.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `settings` | array of [Setting](#setting) |  | yes | Its dimensions. |
| `made` | [Made](#made) |  | yes | What it gave. |

#### Setting

A dimension with a value.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `of` | string |  | yes | The dimension, `<document id>\|<parameter>`. |
| `value` | number |  | yes | Its value: mm or degrees. |

#### Made

What a design gave.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Ok` | `{"Ok": ...}`, value: array of array of [Ask](#ask), or [Answer](#answer) | The questions asked of it: pairs of a question and its answer. |
| `Err` | `{"Err": ...}`, value: string | Why it cannot be made. |

#### Ask

What a block wants to know of a design.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `block` | string |  | yes | The type of the block. |
| `options` | object: string to [Value](#value) |  | yes | Its settings. |

#### Answer

The answer to a question.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Ok` | `{"Ok": ...}`, value: array of [Value](#value) | The values. |
| `Err` | `{"Err": ...}`, value: string | Why there are none. |

#### Task

What a study block gave.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `key` | integer >= 0 |  | yes | The same only for the same study with the same inputs (64 bits); results have it as the `stamp` of their `Handle`. |
| `made` | [Outputs](#outputs) |  | yes | What it gave. |

#### Outputs

The outputs of a study block.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Ok` | `{"Ok": ...}`, value: object: string to array of array of [Value](#value) | By the name of the output: lists of values, one for each branch. |
| `Err` | `{"Err": ...}`, value: [Refusal](#refusal) | Why there are none. |

#### Refusal

Why a study block has no outputs.

| Alternative | JSON form | Meaning |
|---|---|---|
| `Design` | `{"Design": ...}`, value: string | There is no such design: every block of it fails. |
| `Task` | `{"Task": ...}`, value: string | The design is there; this block alone fails, and what it leads to. |

#### Same

Which states of the documents the rounds are of. The designs of one series differ in the values of the variables alone.

| Key | Type | Unit | Required | Meaning |
|---|---|---|---|---|
| `stamp` | integer >= 0 |  | yes | The state the series began with (64 bits). |
| `sources` | array of integer >= 0 |  | yes | The states that belong to it. |

<!-- END GENERATED FIELD REFERENCE -->
