# Design note: the MCP server (agent interface)

- **Transports:** stdio and Streamable HTTP; hosted headless or in the GUI against
  the live window, with a screenshot tool.
- **Crates:** `crates/kangal-mcp` (library `kangal_mcp`, binary `openkangal-mcp` for development);
  `crates/kangal-app/src/remote.rs` (hosting in the GUI).

## 1. Purpose

An AI agent must be able to drive OpenKangal completely: build a part, constrain a
sketch, edit features, save and open documents, and look at the result. It does
so through the [Model Context Protocol](https://modelcontextprotocol.io) (MCP),
which agent clients (command line agents, desktop assistants, IDEs, other MCP hosts) speak.

The MCP server is **just another front end** (ARCHITECTURE.md §3): every tool
reports the same `Session` events the GUI reports (`run`, `click`, `click_sub`,
`point`, `set_field`, `ok`, …) and reads the same state back (`prompt`,
`dialog`, `cx`, `sketch_solved`, …). It contains no modelling logic. A flow an
agent can do is a flow a user can do with the mouse, with the same prompts,
selection filters, dialogs and errors; a command added to `kangal-core` is
immediately available to agents through `run_command`, with no change here.

## 2. Architecture

```
 stdin / stdout (newline-delimited)          POST http://127.0.0.1:PORT/mcp
              │                                         │  (connection threads)
 transport::serve_lines                       http::serve ──► Mailbox::call ── wait ──┐
              │                                         │                             │
              │                    mailbox: Call {message, reply} ──► the thread that │
              │                                         │            owns the session │
              ▼                                         ▼                             │
       Server::handle ──────────────► Handler::handle_message(&mut Session, msg) ──── reply
                                                 │
                                  tools::call ───┤ Session events, state::*
                                                 │
                            Handler::service ────┘ answers cx.file_request (Storage);
                                                   drops view requests when headless
```

Hosts: `openkangal --mcp` (stdio, or HTTP with its main thread owning a
`Server`) and the GUI (`openkangal --mcp-port PORT`: egui's UI thread owns the
session, §7).

- `Handler` (library) speaks the protocol and owns only protocol and file state
  (agreed version, the document an Open is waiting for, the path a Save is
  waiting for, the `Storage`). **It does not own the session**:
  `Handler::handle(&mut self, session: &mut Session, message: &str) ->
  Option<String>` acts on whatever session it is given. This is what lets the
  GUI host it against its own live `Session` (§7).
  `Handler::handle_message(...) -> Outcome` is the same, except that a
  `screenshot` call is handed back to a host that can take one
  (`Handler::screenshots`) as `Outcome::Screenshot(id)`; the host answers later
  with `kangal_mcp::screenshot_response(id, png)`.
- `Server` = a `Handler` plus its own `Session`: the headless server.
  `Server::handle(&mut self, message) -> Option<String>` is the pure, testable
  entry point (one JSON-RPC message in, the response out, `None` for
  notifications).
- `transport::serve_lines(input, output, handle)` reads lines, calls `handle`,
  writes each response as one line and flushes. It knows nothing about MCP.
- `http` (not on the web) is the Streamable HTTP transport (§3.1): `bind(port)`
  (127.0.0.1 only), `serve` / `spawn(listener, dispatch)`, a connection per
  thread. It calls a `Dispatch = Arc<dyn Fn(&str) -> Option<String> + Send +
  Sync>` with each body and knows nothing about sessions.
- `mailbox` hands messages from transport threads to the one thread that owns
  the session: `Mailbox::post(message)` queues a `Call { message, reply }` and
  wakes the owner (the GUI: `request_repaint`); `Mailbox::call(message,
  timeout)` waits for the answer and, when there is none in time (or the call
  was dropped), returns a JSON-RPC `-32603` error with the request's id.
- `storage::Storage` reads and writes documents named by a path. The core never
  touches storage (`FileRequest`); the handler answers `cx.file_request` after
  every tool call through the storage. The binary and the GUI use the file
  system (`FileSystem`); `MemoryStorage` serves tests; `NoStorage` (the default of `Server::new`) refuses
  paths, so a sandboxed client moves documents as text.
- `state` turns session state into JSON and computes the change summary;
  `tools` holds the tool definitions and the translation of each tool into
  events; `render` draws an SVG wireframe.
- `base64` encodes image content (a few lines instead of a dependency).
- Dependencies: `kangal-core` and `serde_json` only (both already in the
  workspace). No async runtime, no HTTP library, no MCP SDK: the HTTP server is
  a small HTTP/1.1 implementation on `std::net`. The whole crate, binary
  included, builds for `wasm32-unknown-unknown` (`http` is compiled out; the
  binary's `main` is empty there).

Requests to the front end other than files: `cx.view_request` (camera) and
`cx.tree_focus` have no meaning without a window. With `Handler::headless`
(default `true`) they are taken and dropped after every call.

## 3. Protocol subset

JSON-RPC 2.0. stdio: one message per line; logs only on stderr. HTTP: §3.1.

| Message | Behaviour |
|---------|-----------|
| `initialize` | Answers the client's `protocolVersion` if it is one of `2025-06-18`, `2025-03-26`, `2024-11-05`, else `2025-06-18`. `capabilities: {tools: {listChanged}, resources: {}, prompts: {}}` (`listChanged` true on stdio), `serverInfo {name: "openkangal", title, version}`, `instructions`: the top of the map of abilities and how to work ([ability-map.md](ability-map.md)) |
| `notifications/cancelled` | Stops the call its `requestId` names, of the same client, as Cancel stops the window's own long operations: the document stays as it was; a call still waiting is not begun and answered with error `-32800` (`asked.rs`) |
| `notifications/initialized`, any other notification | Never answered; nothing to do |
| `_meta.progressToken` of a request | `notifications/progress` while the call updates features (`progress`, `total`, `message`: document and feature), on stdio before the answer, over HTTP in the stream (§3.1) |
| `resources/list`, `resources/templates/list`, `resources/read` | The open documents: `openkangal://document/<id>/state`, `/file`, `/journal`, `/parameters`, `/picture`, `openkangal://format` (`resources.rs`), the map: `openkangal://abilities` and its pages, and the guide: `openkangal://guide` for agents, `openkangal://guide/<chapter>` (`guide.rs`); an unknown address is `-32002` |
| `prompts/list`, `prompts/get` | `draw_part`, `review_part`, `make_drawing`, `check_strength`, `put_together`, `compute_study`, `design_loop`, `sheet_metal_part`, `find_best_size` (`prompts.rs`); each names its page of the map |
| `ping` | `{}` |
| `tools/list` | The tools of the first set and of those the client has turned on ([ability-map.md](ability-map.md), "Tool sets"), with `name`, `description`, `inputSchema` (JSON Schema, `type: object`), and `outputSchema` (§3.2) with `--output-schemas`. No pagination. A tool that is not listed can be called all the same |
| `notifications/tools/list_changed` | Sent on stdio after the answer of the `tool_sets` call that turned something on |
| `tools/call` | `{content: [{type: "text", text}], structuredContent, isError}` (`structuredContent` per §3.2). Tool-level failures (bad arguments, a refused command, a command error, a notice given by the call that something was not done, also when the same one stood there before (`Session::give_notice` counts them); one that remarks on what was, `note_...`, is told in `notice` only) are results with `isError: true`, so the model sees them. Arguments are checked against the tool's `inputSchema` first, on one path for every tool (`tools::check_arguments`): an unknown argument or a missing required one is an `isError` result that names it and lists what the tool takes ("unknown argument 'name'; missing argument 'parameter'; set_parameter takes: document, parameter, value") |
| Batches (arrays) | Each element handled; the array of responses (none if all were notifications) |
| Responses from the client | Ignored (the server sends no requests) |

Errors: `-32700` parse error (id `null`), `-32600` invalid request (not an
object, `jsonrpc` not `"2.0"`, no method, id neither string nor number, empty
batch), `-32601` unknown method, `-32602` unknown tool / missing tool name /
arguments not an object, `-32603` a tool panicked (caught; the session stays
usable). Tools may be called before `initialize` (lenient).

### 3.1 Streamable HTTP transport

MCP's Streamable HTTP transport (protocol 2025-06-18): a single endpoint. A
response is a single JSON body, except for a request that asked for progress.

| Request | Response |
|---------|----------|
| `POST /mcp` with a JSON-RPC request (or a batch with requests) | `200`, `Content-Type: application/json`, the response |
| `POST /mcp` with a request that has a `progressToken`, from a client that accepts `text/event-stream` | `200`, `text/event-stream`: the progress, then the response, then the connection closes (`http_stream.rs`). Such a call has no answer time. When nothing goes on, a comment line every ten seconds shows whether the client is there; for one that is gone nobody waits, and the call goes on |
| `POST /mcp` with `initialize` | The response with `Mcp-Session-Id`. Sending it is optional; an unknown one is `404`, and the client initializes again |
| `DELETE /mcp` with `Mcp-Session-Id` | `204`, the session is over (`404` for an unknown one, `400` without) |
| A wrong or missing token, when the server asks for one | `401`, `WWW-Authenticate: Bearer` |
| More requests a second than allowed | `429`, `Retry-After: 1`. `/source`, other paths and wrong tokens are counted apart from the clients |
| `POST /mcp` with only notifications or responses | `202 Accepted`, no body |
| `POST /mcp` with a body that is not JSON, or not a JSON-RPC message (the handler's error has `id: null`) | `400 Bad Request`, the JSON-RPC error (`-32700` / `-32600`) as the body |
| `POST /mcp` for a method or tool that fails | `200` with the JSON-RPC error or the `isError` result (it is a valid request with an id) |
| `GET`, any other method on `/mcp` | `405 Method Not Allowed`, `Allow: POST, DELETE` (the server says nothing outside a call, so there is no stream to open) |
| `GET /source` | `200`, the URL of the source code (AGPL-3.0 section 13) |
| Any other path (the query string is ignored) | `404` |
| `Origin` present and not `http(s)://localhost`, `127.0.0.1` or `[::1]` (any port); or `Host` not one of those names | `403` (DNS rebinding protection); without `Host`, in HTTP/1.0 too, `400` |
| `MCP-Protocol-Version` naming a version not in the list above | `400`; without the header the client is taken to speak 2025-03-26, which needs nothing different here |
| `Accept` present without `application/json`, `application/*` or `*/*` | `406` |
| `Content-Type` present and not `application/json` | `415` |
| `POST` without `Content-Length` or chunked body / body over 32 MiB / head over 64 KiB / not HTTP/1.x | `411` / `413` / `431` / `400` |

Why `400` for a malformed body: the specification says input that is a
request must be answered with a JSON body, and input the server cannot accept
gets an HTTP error status, optionally with a JSON-RPC error without id. A body
that does not parse cannot be a request, so it is not accepted: `400` with the
parse error as the body (clients that read only the body still see `-32700`).

HTTP/1.1 keep-alive is supported (`Connection: close` and HTTP/1.0 close after
the response); chunked request bodies are decoded; an idle connection is closed
after five minutes. A session tells the clients apart: whose call a cancellation
means, and the name a vault records for what the call does (`Handler::handle_call`; a client that
sends no session is `mcp` there). It is no key: that is the token. Of 256 sessions the one used
longest ago goes first. Two calls that wait with one id of one client, or of clients without
a session, cannot be told apart, so a cancellation stops neither. The documents are
shared by every client that connects. A stream that broke
is not resumed: the call goes on (the specification: a disconnection is no cancellation), and
`get_state` tells what became of it.

At most 128 MB of messages wait for the session thread, one of them counted as 512 KB at least
(`mailbox.rs`); what comes beyond is answered with an error at once. A `get_state` answered from the
last state meanwhile is not begun any more.

### 3.2 Structured results

Every tool has an output schema (`output::output_schema`; `tools/list` gives it with
`--output-schemas`, see [ability-map.md](ability-map.md)), and every result whose answer has a structure carries it as
`structuredContent` next to the text, with the same option: the same long
content twice helps no other client. A picture always tells its size there.

**Long answers.** An answer has at most 20,000 characters (`answers.rs`; `--answer-limit N`, 0 for no
limit). A longer one keeps the first rows of its lists; `left_out` names the places with how many there are,
and `read_more {"answer", "at", "from"}` reads on. A text says it in a text beside it. The last 16 whole answers are kept, each for
its client, so the parts fit together and no tool runs twice; `characters` gives a script more at once.
`tests/long_answers.rs` holds the limit on large samples.

| Answer | `structuredContent` |
|--------|---------------------|
| A JSON object (the summary of every changing tool, `get_state`, `list_subs`, `find_subs`, `list_documents`, ...) | The same object |
| Text: `get_document_text`, `get_format_spec`, `get_journal`, `render` | `{media_type, text}`: the format's media type, `text/markdown` or `application/schema+json`, `text/plain`, `image/svg+xml` |
| `screenshot` (image content) | `{media_type: "image/png", width, height, bytes}` |
| A plain error message (bad arguments, an unknown feature, no document) | None: `isError` is true and the text says why |

A refusal of a changing tool, also of the file it names, is still its summary (with `failed`), so it has
structured content and `isError: true`. Each schema is
`{type: object, anyOf: [the answer, the still-running answer]}`: through the
application window a call that runs past the answer time is answered
`{still_running, tool, waited_seconds, note}` (§7), and `get_state` while
busy may be `{stale, activity, note}` only. The schemas are a plain subset of
JSON Schema (type, properties, required, items, enum, const, anyOf); they
name the fields an agent relies on and leave the others open, so new fields
do not break a client. `output::validate` checks a value against one; the
test `every_tool_declares_an_output_schema_and_its_structured_content_meets_it`
calls every listed tool and checks its real answer.

### 3.3 Numbers in texts

Every number in an answer has a point, and a number in a typed text is read by the
point (`1,250` is 1250), whatever decimal sign the person chose for the window.
`Handler::handle` says so in one place (`Workspace::for_program`, `units::reader`;
[parameters.md](parameters.md) §6), for stdio, HTTP, the window and the browser.
What a person wrote (a name, a text) and the names of the choices stay as they are.

## 4. Tools

Units: **lengths and coordinates in mm; angles in degrees in every tool**
(arguments and results). The core keeps radians; conversion happens only in
`kangal-mcp`. Sketch coordinates are in the frame of the sketch plane (`plane` in
`get_state.sketch`: origin, x, y, normal in model space).

Every mutating tool returns a compact summary: `changes` (one line per fact that
appeared, disappeared or changed: features, solids with volume and topology
counts, sketch elements and constraints, selection, workbench, active command,
solve status, messages), `prompt`, `workbench`, `active_command`, the open
`dialog` with its fields, `error` / `notice` / `question` when present, `notes`
(file work) and `failed` (why the tool could not do what it was asked).

**Volume changes.** When a call changed a body's solid (a
feature made, edited, deleted, updated, undone; a body that appeared or
went), the summary carries `volumes`: one row per such body, `{body,
features, before, after, delta, bbox_before, bbox_after,
volume_approximate}`. `before` / `after` are the volume in mm3 from the
exact geometry, as `get_state` `solids` gives it (null when the body had or
has no solid), `delta` is after - before, the boxes are `{min, max}` like
`solids[].bbox`, and `features` lists the body's features the call added or
changed (whose change line it has). A dialog value changed with live
preview makes no solid yet: no row until OK. The numbers come from the
change snapshot (`Snapshot::volume_changes`), which already measures every
body before and after each call (`measure::solid_properties` keeps the last
results by fingerprint), so they cost nothing extra. `get_state` keeps the
last such change of the document as `last_volume_change` `{tool, volumes}`,
for a call whose own answer did not come (`still_running`). Volumes per
feature inside one update (what each feature of a long update added) are not
given; only the body before and after the call.

The change lines name the features a tree operation touched:
Reorder gives `moved feature Pocket.2: after Sketch.3 -> after Pad.1` (a
feature moved with its sketch is one `moved features Sketch.3, Pocket.2: ...`
line; the order is compared by its longest common subsequence, ties broken
by the selection, which Reorder sets to what it moved); Deactivate and
Activate change the feature's line (`..., deactivated`); a sketch dimension
given with `set_parameter` or `set_formula` changes its `dimension
Sketch.1\Length.5` line (sketches not being edited; the sketch being edited
reports its constraints). A feature with a new name is the same feature, told
by its id: `feature Section 2412 -> Section 2415 (table_curve)` is its one
line, and its solid or wire and what stands on it are not told again
(`state/renamed.rs`).

**Why a feature dialog cannot make its feature** (features.md §11): the
dialog's note row, present only then, is a field of `type: "text"` whose
`value` is the reason in the session's language with its detail (the faces,
the sketch element): `f_extrude_state` (Pad, Pocket), `f_revolve_state`,
`f_hole_state`, `f_chamfer_state`, `f_fillet_state`, `f_transform_state`.
`ok` is refused (`error`) with the same
reason. A missing input (an empty box) has no note: `ok` says what is missing.
A file `open` / `load_document_text` refuses because it does not hold together
(`Document::check`) gives the `notice` "This is not a valid OpenKangal part
file. (the first problem)".

| Tool | What it does (Session event) |
|------|------------------------------|
| `abilities`, `tool_sets`, `call_tool` | The map of what can be done, more tools, and any tool by its name: [ability-map.md](ability-map.md) |
| `get_state` | Everything a front end reads: prompt, workbench, active command and what it waits for, dialog fields (selection boxes with the readable name from `pick_name`), selection, error / notice / save question as text, document (name, location, modified, undo / redo), tree (ids, names, kinds, depth, hidden, update errors, pad and sketch parameters; an unsolved sketch's `unsolved`: `conflicting` constraint names and blamed `elements`, features.md §14; `depth` is the nesting on every row: a Thread/Tap row has its Thread Depth as `thread_depth`, the length after its bottom type as `threaded_length` and the copies patterns carried as `copies`, a pattern row the same as `threads`, thread_tap.md §5), solids (volume, bounding box, face / edge / vertex counts, closed), `update` (`feature_runs`, `updates`: cumulative counts; `last`: the last update's `total_ms`, `features`, `features_run`, `stages` and the `slowest` five features with `ms`; `file_open`: `parse_ms`, `load_ms`, `rebuild_ms` of the last file opened, docs/design/diagnostics.md), `activity` when served through a mailbox (HTTP, the window: §7 Long operations), preview, rubber band, dimension preview; in the Sketcher the sketch (plane, elements with ids / coordinates / roles / status, constraints with ids / kinds / refs / values / problems, solve status and DOF, and `analysis`: Sketch Analysis in the document's context, `usable` true for a closed profile or, in a Hole's positioning sketch or a User Pattern's positions sketch, for its points, counted in `positioning_points`; such a point is not an isolated element) |
| `list_commands` | Without arguments the workbenches with the number of their commands. By `query`, `aim` or `workbench` the commands: id, name, `enabled` or `why_not`, the reason of a greyed one; with `full` also workbench, location, checked, shortcut, ribbon place, family |
| `read_more` | The rest of a long answer (§3.2) |
| `run_command` | `run(id)`. A command ends the one running with its dialog and values, also the same command started again (view, filter and option commands leave it running); the reply's `notes` then name the cancelled command, so that a dialog showing an error is not replaced without a word. `on` (names of components) with `hide_show` puts these away or back while the running command and its picks stay |
| `click_feature` | `click(feature, additive)`; feature by name or id. In a drawing a sheet, view, dimension, note, table or block (`arguments_drawing.rs`); several with one name on the sheet in front are refused with their ids. Also a group of the tree (its members) and, in a product, a plane, axis or point of a part (`Shaft.1\xy plane`, `tree_rows.rs`): `pick_element`, for a constraint that waits for one |
| `list_subs` | Faces (plane origin / normal, cylinder, ...), edges (end points, curve, seam), vertices of a solid, with index and topological name. Every face also has its extent: `box` (`min`, `max`: the bounding box of the face itself in model coordinates, not of its triangles), `area` and `centre` (mm²; exact by `measure::face_area_if_exact` where one quadrature pass gives them, otherwise from the display triangles with `area_approximate: true`: the exact numeric integration of a B-spline or torus face takes seconds each) and `inside`, a point on the face away from its edges and holes (the centre of its largest display triangle put on the surface), safe as `click_sub`'s `at`; a cylinder or cone also `axial_range` `[from, to]` along its axis from the surface origin. Coplanar faces are told apart by these. Every face, edge and vertex also has `display`, the name the dialogs and the selection show (`Session::pick_name` of `Pick::Sub`): the feature that made it (for an edge or vertex the newest feature among its faces) and its number counted from 1 in the body's solid, so `Pad.1 Edge.2` is index 1. Selection items (`get_state.selection`) carry the same `display`. A face that carries a thread has `thread`: `{feature}` for the Thread/Tap's own face, plus `pattern` and `instance` for a pattern's copy of it |
| `find_subs` | A geometric query over the same data as `list_subs` (`state::surface_json`, `curve_json`, `face_extent`), built only for the matches: the faces, edges and vertices of a body (`feature`: any feature of it; default the body in work, else the first body with a solid; in a product or an analysis all solids, each match then with its own `feature`) that pass every filter given. `kind`; `type` (surface: plane, cylinder, cone, sphere, torus, extruded_spline, swept, bspline; curve: line, circle, ellipse, intersection, bspline, spline; or a list); `normal` (planar faces, outward normal, same sense) and `axis` (cylinder / cone / torus / extrusion faces, circle and ellipse edges, the direction of straight edges; either sense) within `angle_tolerance` degrees (1); `radius` within `radius_tolerance` (0.001 mm) or `radius_min` / `radius_max` (cylinder, cone at its origin, sphere, torus minor radius, circle edges); `within` `{min, max}` (a face's centre of area, an edge's middle, a vertex); `near` `[x, y, z]` sorts by distance (`distance`: to the display triangles of a face, to the curve of an edge); `limit`; `made_by` (faces the feature made, edges and vertices on one); adjacency `between` `[A, B]` (edges), `adjacent_to` A (faces), `of_face` A (edges, or vertices with `kind` vertex), faces by index or any name. Reply `{feature, count, matches}`; a match has `kind`, `index`, `name`, `display`, for a face `label` (`Pad.1\EndCap.1`, as face boxes and messages show it), `made_by`, `surface`, `area`, `centre`; for an edge `curve`, `start`, `end`, `middle`, `length`, `faces`; for a vertex `position`; and `description`, one line ("cylinder, axis (0, 0, 1) through (30, 10, 0), radius 4, concave (hole side), ..."). The cheap filters run first; a face's area and centre are computed only for a position filter or a returned row |
| `click_sub` | `click_sub(feature, SubRef, additive)`, by kind + index or by a name in any form (below); with a name `feature` may be left out. In a drawing `drawing_click_part(view, name)` ([drafting.md](drafting.md), section 17) |
| `click_empty` | `click_empty()` |
| `activate` | `Workspace::open_item(item)`, what a double-click on the row does, whatever document is active: a feature opens its dialog, a sketch the Sketcher; in a product a constraint, mechanism or joint opens its dialog, a component the document it stands for in its place, the product at the top is the active one again; in a drawing a view, dimension or note opens its properties, a sheet becomes the active one; in an analysis the dialog that made the row. What has nothing to edit, or cannot be edited now, is refused with the reason. Rows that are no features by name (`tree_rows.rs`): group, parameter, formula, design table, rule, check, `material`, `PartBody\material`, and the product a part is edited in |
| `select_trapped` | `select_items(items, op)` (`op`: replace, add, remove, toggle; `additive` is add), into the waiting box while a command runs; an item `{name}` (with `feature` optional) is a face, edge or vertex by any name |
| `sketch_point` | `point(p, tolerance)`; default tolerance 0.01 mm. In a drawing `drawing_click(p)`, mm of the sheet. `snap` holds the point as the contextual menu and the keys do (end_point, middle, center, crossing; parallel, perpendicular, tangent to the element at `snap_at`; hold: Ctrl, off: Shift) |
| `sketch_hover` | `hover(p, tolerance)`; in a drawing `drawing_hover(p)` |
| `click_element` | `click_element(id, additive)` |
| `click_point` | `click_point(Ref, additive)`: element start / end / center, origin, h_axis, v_axis |
| `click_constraint` | `click_constraint(id, additive)` |
| `click_handle` | `click_handle(index)`: a point of `overlay.handles` (a pattern's instance, removed / restored) |
| `drag_handle` | `drag_handle(index, by)`: a point of `overlay.handles` dragged by `[x, y, z]` mm (Control Points moves that pole, Plane mode) |
| `move_grip` | `move_grip(field, to)`: an arrow of the running command (`get_state` `grips`) to a value or to the place nearest to a point ([grips.md](grips.md)) |
| `edit_constraint` | `edit_constraint(id)` (double-click a dimension); with `active` `set_constraint_deactivated` instead, for any constraint |
| `drag` | `drag_start`, `drag(targets)` in `steps` interpolated positions, `drag_end`. In a drawing `drawing_move_all`: every target is checked first, then all move as one undo step, or none |
| `drag_label` | `drag_start`, `drag_label(id, at)`, `drag_end` |
| `set_field` | `set_field(key, value)` (short reply, below): length mm, angle degrees, bool, selection box `"activate"` / `"clear"` (what a click on the box reports), an absolute element (`"Z Axis"`), or what fills it: a feature name or a face, edge or vertex name in any form, or a list of them: the box then holds exactly these (it is emptied, and each is clicked into it as the user does, made active again before each; a click that took out an item the box held is repeated, so a prefilled item is never toggled off); `additive: true` adds them to what it holds; a pick the box refuses is the summary's `error`. A number the row does not take (below its least) is told in `notes` with what the row holds (`tools/taken.rs`). A selection row reports its content as `filled` and, like every row, as `value` |
| `ok`, `cancel` | `ok()`, `cancel()` |
| `preview` | `preview_now()`: the dialog's Preview button. With the option Live preview off (`o_live_preview`) the result is shown only after it; `get_state` `dialog` reports `live_preview` and `preview_waiting` (values changed since the last Preview). OK always computes |
| `list_parameters` | `param_rows()`: user parameters, then every feature number by path (`Pad.1\FirstLimit\Length`), kind, value (mm, degrees, the number), text in the display units, formula (parameters.md) |
| `add_parameter`, `set_parameter`, `set_formula`, `rename_parameter`, `delete_parameter` | `add_parameter` / `add_parameter_value`, `set_parameter` (a formula string) / `set_parameter_value` (a number: mm, degrees), `set_formula` / `remove_formula` (empty formula), `rename_parameter`, `delete_parameter`: one undo step each, refusals with the reason. `set_field` takes a string for a value row: a formula (`"H * 2"`) or a value with a unit (`"2 in"`); `get_state` reports `parameters` (user, relations, errors), `formulas` of each tree row (the driven numbers by path) and `formula` / `text` of every value row |
| `open_file` | `run("open")`; the Open request is answered by reading the path |
| `save_file` | `run("save")`, or with a path `run("save_as")`; the Save request is answered by writing |
| `export_file` | The command of the window that writes the format, by the kind of the document (`tools/exports.rs`): `export` (part, product), `sm_flat_dxf` (part, dxf), `asm_bill` (product, csv), `drawing_export_pdf` / `_svg` / `_dxf`, `ana_report` (html). See "Files out" |
| `get_document_text` | `document_text()` (no file touched) |
| `get_journal` | `journal().text()`: the journal of the session, JSON lines (docs/design/journal.md) |
| `save_bug_report` | `run("save_bug_report")` (Help > Save Bug Report...): one zip with the part, the journal, the log tail and `report.json` (version, system, last timings, failed features, docs/design/diagnostics.md); written to `path`, or without one returned as base64 in the summary's notes. Does not cancel the running command |
| `problem_report` | `open_problem_report`, `problem_report_mut`, `keep_problem_report`, `close_problem_report`: the report to the project's site, every part as it would be sent; sending stays with the person ([site.md](site.md)) |
| `run_macro` | `kangal_macro::Run`: a macro of the user, one kept in the part the person agreed to, or a text, with `answers` ([macros.md](macros.md)) |
| `macros` | The texts: `set_macro_text`, `keep_macro`, `add_macro`; lists the user's and those of the part ([macros.md](macros.md), "In a document") |
| `plugins` | `kangal_plugin::all`, `read_materials`; on, off and removal are the person's ([plugins.md](plugins.md)) |
| `program_window`, `recent_files` | `order_window`, `order_canvas`, `close_tool_windows`, `set_tree_filter`; `recent_files`, `forget_file` ([interface-customize.md](interface-customize.md)) |
| `ready_graphs`, `catalogue_file` | `open_artisan_example`; `fill_catalogue`, `read_catalogue_again`, `save_catalogue` ([market-items.md](market-items.md)) |
| `run_journal` | `run_macro(text)` / `replay`: stops at the first refused step and says its number, the step and the reason |
| `load_document_text` | `run("open")`; the Open request is answered with the given text |
| `answer` | `answer(Yes / No / Cancel)`, and `other_name` / `open_theirs` when the file of a save was changed by somebody else; for yes on a never-saved document and for `other_name`, a path. `get_state` lists the answers the question takes |
| `dismiss_notice` | `dismiss_notice()` |
| `stop_calls` | Nothing of the session: the calls of this client that run or wait are cancelled where calls are posted (`mailbox.rs`, §7); `all`: of every client; answers `{stopping, running, running_stops}` at once, on stdio in its turn but with effect at once |
| `try_variants` | For each set of values: `set_parameter`, the given calls, undo; `{variants: [{values, results or error}], stopped}` ([generators.md](generators.md)) |
| `running_work` | Nothing of the session: `{busy, running, last_call, doing?, seconds?, percent?, answer?, answer_of?, answer_note?, earlier_answers?}` of `Activity`, answered where calls are posted while one runs (§7) |
| `messages` | `Workspace::messages()`: what the program told in this run, by `kind`, `after` a number, at most `limit`; read only ([messages.md](messages.md)) |
| `set_language` | `Session::lang` (en, tr) |
| `render` | SVG wireframe (solid edges from `mesh.edges`, visible sketches, the sketch being edited highlighted, construction dashed) in a standard view (iso, front, back, left, right, top, bottom: the same axes as the GUI's view requests) or normal to the sketch being edited. `from` [x, y, z] looks from that side instead, upright; `on` fills the picture with one feature or component; `zoom` (`look.rs`). The same for `render_shaded` and `pick_point` |
| `render_shaded` | The model shaded as a PNG, 64 to 2048 pixels square, without a window (`shade.rs`): faces in their colours, translucent ones over the others, sharp edges, visible sketches and the preview. Same views and framing as `render`. While a section is on it is cut open and filled as in the window (`shade/cut.rs`); `whole` shows all. `path` writes the PNG to a file |
| `pick_point` | What a pixel of a picture of `render` or `render_shaded` shows (same `view` and `size`), or what a line given in the model meets (`origin`, `direction`): `{count, hits: [{feature, kind, index, name, display, point}]}`, nearest first; `kind: edge` gives the edges within four pixels that are seen. `click` clicks the nearest (`ray.rs`). `reading`: the value of the open draft or curvature analysis there |
| `screenshot` | **Only when connected to the running application** (listed only there): the window as the user sees it, ribbon, tree, dialogs, status bar and the shaded 3D view, as MCP image content `{type: "image", mimeType: "image/png", data: <base64>}` in physical pixels, times `scale` (0.1 to 1). Taken on the next painted frame. Headless it is not listed, and calling it returns `isError` "not available headless ...; use render". It must be called on its own, not inside a batch |

**Files out.** A command that makes a file asks its front end where it goes
(`FileRequest::Export`). `export_file` runs that command for the active
document; the format comes from the name or the path's ending, and one the
document does not have is refused with those it has. A PDF holds every sheet,
SVG and DXF the active one, as from the window. Tables and pictures that belong
to a dialog (results along a path, clashes, a ply book, a design table) are
saved with that dialog's button: `set_field`, `ok` and `run_command` take a
`path` for the file they write. Without a path the file is in the notes as
base64; a path that no file went to is said in the notes. `render` of a
drawing is the SVG of its active sheet, `render_shaded` a PNG of it
(`sheet_picture.rs`, `size` along the longer side); `pick_point` works on
models only.

**Points.** One shape for a point everywhere: an array,
`[x, y]` in the sketch plane's frame or `[x, y, z]` in the model (mm), the
shape every output writes (`get_state`, `list_subs`). Inputs take it:
`sketch_point`, `sketch_hover` and `drag_label` (`at`), `drag` targets
(`to`), `sketch_drag` (`from`, `to`), `click_sub` / `click_feature` (`at`,
3D). The object forms `{x, y}` / `{x, y, z}` are accepted
wherever an array is, and so are the separate numbers `x`, `y`
(`sketch_point`, `sketch_hover`, `drag_label`, a `drag` target).
Journals record Session events, not tool arguments.

Features are named as in the tree (`"xy plane"`, `"Sketch.1"`, `"Pad.1"`) or by
numeric id. Topological names are shown as `Face(Pad.1:Side.2)`,
`Edge(Pad.1:EndCap.1,Pad.1:Side.2)`, `Vertex(...)`: each face with the
feature that made it, its role and sketch element, whichever feature
list_subs is asked about. A split face
carries its piece (`Side.2[1]`), a pattern copy's face the original's
feature and the instance (`CircPattern.1:Side.2<Hole.2#3>`). The faces of an
edge or vertex may be given in any order. click_sub still
takes the short form for the faces the given feature made. Where the
feature already stands in front (`Pad.1/Face(EndCap.1)`: selections,
references, supports) its own faces stay short.

**Short replies.** The selection and field-change tools
(`click_feature`, `click_sub`, `click_element`, `click_frame`,
`click_point`, `set_field`, `select_trapped`) give the open dialog in a
short form when it is the same dialog as before the call, by its `command`
(`state::short_dialog`): `{command, title, short: true, changed, can_ok, why_not,
note, active_box, empty_boxes}`. `changed` holds only the rows whose value
the call changed (a filled box, the value typed, the note row that came or
went); `note` is the dialog's note (why the values cannot make the feature);
`can_ok` says whether OK would make the feature now and `why_not` why not
(the missing input or the failure, as OK would say it); `active_box` is the
selection box the next click fills, `empty_boxes` the boxes still empty.
Both say the faces and the missing things the dialog names
(`state::refused_text`), and so does `failed` of a refused `ok`. A click that
the running command does not take changes nothing and is no error; a note says
what it takes (`tools/ignored.rs`).
When the call opened the dialog or another one replaced it, the whole dialog
is given; `"verbose": true` on any of these tools gives the whole dialog
always. The whole dialog (in every summary and in `get_state`) carries
`can_ok` and `why_not` too. `can_ok` comes from the command
(`Command::ok_ready`, `Session::ok_ready`): the feature dialogs that compute
their result while open (Pad, Pocket, Shaft, Groove, Hole, the dress-ups,
Draft, Shell, Thickness, Stiffener, Rib / Slot, Multi-sections, patterns,
transformations, Boolean, reference elements, Change Sketch Support, Thread /
Tap, Reorder) tell; for the others it is null and OK decides.

In a window the preview of a dialog comes after the answer
(long-operations.md, "Previews"). The answer still tells what the call
caused: before it is written the command follows the event without the work
of the kernel (`Session::catch_up`), so boxes and rows are those of now. If
the kernel was needed for the result (`Session::verdict_waits`), the dialog
has `computing` with `can_ok` null and no `why_not` or `note`: `get_state`
waits for the preview and has them. A result that is not there yet is never
told as a failed one.

**Names of faces, edges and vertices.** Every tool that takes
one (`click_sub`, `select_trapped`, `set_field` on a selection box, the
`find_subs` adjacency filters) takes it in any of the forms the program
writes (`names::find_sub`): the topological name (`Face(Pad.1:Side.2)`), its
short form for the given feature's own faces (`Face(Side.2)`), the display
name of the dialogs (`Pad.1 Face.3`, `Pad.1 Edge.2`: the feature that made it
and its 1-based number in the body's solid) and, for a face, the label of
selection boxes and messages (`Pad.1\Side.2`, with a piece `[1]` or a
pattern instance as written). Without a feature the name is looked up in
every body, the body in work first. An unknown name says how names are
written. The other way round, a face a message names by its label (a refusal
such as "it would consume or cut through these faces (Shaft.1\Side.5)", a
dialog note, an update error) is given back with its names: the summary's
`named_faces` (from `error`, `notice`, `failed`, `changes`, `notes` and the
dialog's text rows), `get_state` `failed_features[].faces` and the tree row's
`update_error_faces`, each `{label, name, display, body}`
(`names::faces_in_text`; labels are matched longest first, so an instance's
label is not taken for its original's).
In a product and in an analysis the solids are those of other documents
(`Session::names_on`, `state::OnSolid`): faces are named by the features of
their own part, and label and display name stand after the component, as the
window shows them (`Plate.1\Pad.1\Side.2`; a part of a sub-product
`Pump.1\Flange.2\...`, one body of several `Plate.1\Body.2\...`; an analysis
of one part needs no component). With the component given beside it the name of
the part alone will do; without, a name that stands on several components is
refused with the whole names. Names by the number of the feature
(`Face(#10:Side.1)`, `\Side.1`) are taken too. A solid is called as its
component, and every tool takes that name. `find_subs` without `feature` goes
over all solids there, and each match names its own in `feature`. A face the current solids no longer
have (a reference lost upstream) has no names to give and is left out.
Constraints are named `Length.5`, `Coincidence.2` (kind and id).

File flows follow the workspace (docs/design/workspace.md): New and Open add a
document and make it active (nothing is asked; a file already open is made
active); Close on a modified document raises the save question (`question` in
the summary); the agent replies with `answer`; a yes saves (to the document's
location, or the path given to `answer`), then closes. `run_command open` alone
has nothing to read and is cancelled with a hint.

**Several documents.** `list_documents`, `new_document`, `activate_document`
and `close_document` (`discard`) manage the open documents; every tool that
addresses a document takes an optional `document` (id or name) and runs
against it without changing the active one. Details, and which tools take no
`document`, in workspace.md §MCP.

**Recovery.** `list_recovery`, `answer_recovery` (`answer`, `keys`: the
question the window asks at start), `recover_document` (`key`) and
`discard_recovery` (`key`) work on the recovery records of an earlier run that
ended unexpectedly; the server itself writes records of unsaved work behind the
option `o_recovery` (recovery.md §MCP).

## 5. Example session

```
→ {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"demo","version":"1"}}}
← {"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{},"resources":{},"prompts":{}},"serverInfo":{"name":"openkangal",...},"instructions":"..."}}
→ {"jsonrpc":"2.0","method":"notifications/initialized"}
→ {"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"run_command","arguments":{"command":"sketch"}}}
← ... "text":"{\"changes\":[\"active command: none -> sketch\"],\"prompt\":\"Select a plane or a planar face\",...}"
→ {"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"click_feature","arguments":{"feature":"xy plane"}}}
← ... "added feature Sketch.1: sketch on xy plane", "workbench: part_design -> sketcher" ...
→ run_command rectangle; sketch_point {x:0,y:0}; sketch_point {x:40,y:20}
← ... "added element Line.1: line (0, 0) to (40, 0)", ..., "added constraint Coincidence.1: ...", "sketch solve: ..."
→ run_command exit_sketch; run_command pad
← ... "dialog":{"title":"Pad Definition","fields":[{"key":"f_length","type":"length","value":20,"unit":"mm"},{"key":"f_profile","type":"selection","filled":"Sketch.1","active":true},...]}
→ set_field {key:"f_length", value:10}; ok
← ... "added solid Pad.1: volume 8000, 6 faces, 12 edges, 8 vertices" ...
```

Over HTTP the same messages are bodies of `POST /mcp`; an `initialized`
notification is answered `202 Accepted`. Driving the real window (§7):

```
POST /mcp  {"jsonrpc":"2.0","id":1,"method":"initialize",...}       → 200 {"result":{"protocolVersion":"2025-06-18",...}}
POST /mcp  {"jsonrpc":"2.0","method":"notifications/initialized"}   → 202
POST /mcp  tools/call run_command {"command":"sketch"}               → 200, the window's prompt changes
POST /mcp  tools/call click_feature {"feature":"xy plane"}           → 200, the view turns normal to the plane
POST /mcp  tools/call screenshot {}                                  → 200 {"result":{"content":[{"type":"image","mimeType":"image/png","data":"iVBORw0KGgo..."}],"isError":false}}
POST /mcp  ... with Origin: http://evil.example                      → 403
```

## 6. Registering it with a client

### The running application (live window)

Start the application with the port open (off by default):

```bash
openkangal --mcp-port 8765
```

or set `OPENKANGAL_MCP_PORT=8765` (the option wins; `0` takes any free port). The
address is printed on stderr and shown at the right end of the status bar
(`MCP: http://127.0.0.1:8765/mcp`); if the port cannot be opened the status bar
says so and the application runs without it. Clients take the URL as a Streamable
HTTP server entry, e.g.
`{"mcpServers": {"openkangal": {"type": "http", "url": "http://127.0.0.1:8765/mcp"}}}`.
Use `127.0.0.1`, not `localhost`: the port listens on IPv4 loopback only, and
some clients try `::1` first.

### Headless

The program itself, started with `--mcp` as its first word: `openkangal --mcp`
(`kangal_mcp::headless`). For development there is `openkangal-mcp`, which is the same without the parts of the
window and builds faster (`cargo build -p kangal-mcp`); it is in no package. On Windows the program has no console: what it prints is there for a client
that holds its pipes, and not for somebody who types the command. Over HTTP:
`openkangal --mcp --http 8765` (prints the URL on stdout once listening), then the
same entry as above. Over stdio, clients take this entry:

```json
{
  "mcpServers": {
    "openkangal": { "command": "/path/to/openkangal", "args": ["--mcp"] }
  }
}
```

Paths given to `open_file` / `save_file` are relative to the working directory
of the server or application (the client or the user decides it). Over HTTP
they stay inside the root folder: relative to it, or full paths that begin with
it (see Security).

### Files that are there

A tool that writes to a `path` does not write over a file that is there: it
refuses, and names the argument that allows it, `overwrite: true`
(`replacing.rs`). It is asked before and not told afterwards, for then the file
is lost already. The document's own file needs no word, and one that somebody
else changed asks its question. The argument has the same name in every such
tool (`save_file`, `answer`, `export_file`, `render_shaded`, `set_field`, `ok`,
`run_command`, `save_bug_report`, `problem_report`, `catalogue_file`,
`vault_paper`); a test holds new tools to it. Files whose place a dialog names
(copies sent to a folder) take the place of the same document freely, that of
another one only with the argument. A file that another version of the program
made is not written over with it either ([workspace.md](workspace.md)).

### Security

Anyone who can connect to the port can drive the program: build, change, open
and save files (the paths of `open_file` / `save_file`, inside the root folder
below), and take screenshots of the window. Therefore:

- **Files stay in one folder** over HTTP (`openkangal --mcp --http`, and the
  window's `--mcp-port`): `--root DIR` (the window also reads
  `OPENKANGAL_MCP_ROOT`), by default the process's current directory. A path
  is joined to the root; a full path is taken when it begins with the root
  (compared by its text, `root_path.rs`: a path outside is refused without
  looking at it), a `..` component is refused,
  and the resolved path (for a new file, its nearest existing folder) must lie
  inside the canonical root, so a symbolic link cannot lead out. A refusal is a
  tool error naming the root; like every file an agent names that cannot be read
  or written it goes to the agent alone, and the window shows no message box. The stdio server takes any
  path, relative ones to the working directory (the host that starts it is
  trusted like the user), unless `--root` is given. A root that does not exist
  keeps the HTTP port closed. The `location` of `load_document_text` is held to the same
  (`Storage::takes_place`), for a document is saved to its location and its results lie beside it;
  the store of kept geometry of such a server refuses every place outside the root itself as well
  (`geometry_store::user_within`), also for a document that was recovered.
- **What stays with the person at the window.** While a tool runs, the program notes for its thread that an
  agent acts (`kangal_core::acting`; steps of a macro or plugin are noted in the same way). What only a person decides
  asks there, so that no way round is left: `Options::set`, the one way to give a setting a value, refuses the address
  of the site, whether it is asked for notices and, beside a person, the folders the window reads by itself. That holds for
  `set_setting`, `import_settings`, the Options window and every other dialog. `get_settings` marks them `person_only`.
  A linked file an agent asks for is read by its own storage or not at all
  ([linked-files.md](linked-files.md), "Asked by an agent or a macro").
- **Resource limits** of the HTTP server: a request must arrive within 120 s of
  its first byte (`408` otherwise), writes time out after 30 s, at most 64
  connections are served at once (`503` beyond), bodies are read as they
  arrive (a large `Content-Length` costs nothing until sent) and a chunk size
  that overflows is `413`.
- **Pictures end**: a document may come from anywhere, so a point that is no place does not
  count for the frame and costs only its own lines, lines are cut into dashes only on the
  paper, a model wider than 1e150 mm is refused, and the pixels are reserved when it is known that there
  is something to draw.
- **Source offer** (AGPL-3.0 section 13): `serverInfo` and `get_state` carry
  `license` (`AGPL-3.0-or-later`) and `source` (the repository URL), and
  `GET /source` answers `200` with that URL.

- The port is **off by default**, opened only by an explicit option or
  environment variable, and the status bar shows it while it is open.
- It listens on **127.0.0.1 only**; other machines cannot connect. Other
  programs and users of the same machine can.
- Browsers: a request with a foreign `Origin` (or `Host`) is refused (`403`),
  so a web page cannot drive it through DNS rebinding.
- **A token** (`guard.rs`): with `OPENKANGAL_MCP_TOKEN` set, every request to `/mcp`
  must carry `Authorization: Bearer <token>`. It is a variable, not an option,
  because other programs can read a command line. Without it anyone who can
  connect can drive the program.
- **A rate**: 100 requests a second, five seconds of them at once
  (`OPENKANGAL_MCP_RATE`, 0 for no limit).
- Use from another machine is not offered: the port has no encryption. A tunnel
  (ssh) to the local port, with a token, does that.

## 7. Hosting the handler in the GUI

`crates/kangal-app/src/remote.rs`. With `--mcp-port PORT` (or
`OPENKANGAL_MCP_PORT`), `main` calls `Remote::listen(port, &cc.egui_ctx)` and
`App::set_remote`. The `Remote` holds a `Handler` with `headless = false` (camera
and tree requests are left for the real viewport and tree) and `screenshots =
true`, a `FileSystem` storage, and the receiving end of a mailbox.

```
connection thread                         UI thread (owns App and Session)
─────────────────                         ────────────────────────────────
POST /mcp ─► Mailbox::post ─► channel ──► App::logic and start of App::root:
             request_repaint                Remote::serve_one: one waiting message
             wait (60 s) ◄── reply ───────  ─► Handler::handle_message(&mut session)
                                            then the frame lays out the new state
             (screenshot) ◄── reply ──────  egui screenshot callback after paint:
                                            PNG ─► screenshot_response
```

- **Threading.** Network I/O happens on background threads (one per
  connection; std only). A message is posted to the mailbox, which wakes egui
  with `request_repaint` (thread-safe), so an idle window responds at once.
  The UI thread handles it in `Remote::serve_one`, called from `eframe::App::logic`
  (every pass, including the logic-only passes eframe runs for a hidden or
  covered window) and at the start of `App::root` (the entry point the GUI tests
  drive): at most two messages per frame, before the frame is laid out, so the
  frame shows their result. Windows draws a window that lies behind another
  one only about four times a second and does not say so. A call that waited
  longer than 100 ms therefore counts as late: the pass that takes it goes on
  answering calls for as long as the next one comes within 40 ms, 250 ms at the
  most (`Remote::stay`), as it does for a minimized window. The
  waiting connection thread gives up after 60
  seconds (for example while a long update runs, or a native file dialog of
  the user blocks the UI thread): a tool call is then answered
  `still_running` (below), anything else with a JSON-RPC error.
- **Calls beside the window.** On a desktop a call that may compute or read much
  (every tool but those that only fill a dialog, and `screenshot`) goes with the
  session to the worker of the long operations
  ([long-operations.md](long-operations.md)) and is answered from there. The window
  paints on; after 0.3 s it says that an agent works, with the progress and Cancel.
  `open_file` is answered before everything is computed: its answer then has
  `computing`, and the next call that reads or changes a document waits for the rest
  ([kept-geometry.md](kept-geometry.md), "Opening shows what there is").
- **Long operations.** The session thread handles one
  call at a time, so a long one (an update of a large part, a minute or
  more) keeps every other call waiting. The mailbox therefore shares an
  `Activity` (`kangal_mcp::activity`) with the handler of its owner
  (`Handler::activity`, set by `Remote::new` and by the `--http` server):
  the handler marks the tool call it runs (tool, start) and, when it ends,
  `last_call` (tool, seconds, is_error); it keeps the text of the last plain
  `get_state` answer. The connection thread then answers:
  - a plain `get_state` (no `document` argument) at once while a call runs,
    or after 5 seconds when the owner has not taken it (the user's own long
    operation in the window): the last `get_state` answer with
    `"stale": true`, a `note`, and `activity`: `{"busy": true, "running":
    {"tool", "seconds"} or null, "last_call": ...}`;
  - a tool call that runs past the 60 s answer time with a normal result
    (`isError` false) `{"still_running": true, "tool", "waited_seconds",
    "note"}`: the call goes on in the application and its own answer is
    kept for its client (`late.rs`: four of a client, 32 in all). The client polls `running_work` until `busy` is
    false: that answer is short, comes at once, and has the kept one as `answer`, `answer_of` with the tool it is
    from, `answer_note` when it was cut, and older ones as `earlier_answers`, until the client calls another tool.
    Another client does not see it. Whether a client still waits is noted at each call (`Wait`), so two calls of the
    same tool are not mixed up;
  - a notification at once, always: nothing answers one, and a stop takes effect here;
  - while a call runs also `initialize`, `ping`, `tools/list`, `prompts/list` and `resources/templates/list`, so that
    who connects again is not kept waiting. In `get_state` `activity.last_call` names the tool; `update.updates` counts the
    updates run so far (cumulative, next to `update.feature_runs`), so a
    finished update shows even when every feature came from the cache.
  Who has not the id of the request for `notifications/cancelled`, as most
  models, calls `stop_calls`: every call of its client that runs or waits is
  cancelled, from the connection thread, while the session thread is busy.
  Clients without a session count as one client. Who connects again has a new
  session; `running_stops`
  says whether the call that runs is among those stopped, and `all` stops the
  calls of every client.
  A `get_state` the session thread answers itself has `activity` with
  `busy` false (it is free to answer). Seconds are whole seconds of the
  system clock (`null` without one).
- **Turn taking.** Agent calls and the user's clicks are events on the same
  session, applied in the order they arrive; the agent sees what the user did in
  the next summary or `get_state`, and the user sees every step of the agent.
- **Screenshot.** `handle_message` returns `Outcome::Screenshot(id)`;
  `serve` calls `egui::Context::request_screenshot` with a callback that owns the
  reply channel. eframe 0.37 delivers the painted frame (3D view included) to
  the callback on a later frame (`ViewportCommand::Screenshot`; a pending
  screenshot makes eframe paint even a hidden window); the callback encodes an
  RGB PNG and answers. The UI thread never waits. If the frame never comes (no
  renderer), the callback is dropped and the client gets a JSON-RPC error.
- **Files.** File requests raised by a tool call (`open_file`, `save_file`,
  `answer` yes) are answered by the handler inside that call, through the file
  system and the path the agent gave. `FileIo` (the native dialogs) only ever
  sees requests the user raised, so the dialogs are unchanged for the user and
  an agent never opens a dialog in front of the user (a `run_command save_as`
  without a path is cancelled with a hint instead).
- **PNG.** The `png` crate (MIT OR Apache-2.0), which egui / eframe already
  depend on, so no new crate is compiled; `kangal-mcp` stays free of image code
  and only base64-encodes the bytes.
- **Web build.** `kangal_mcp::http`, `Remote::listen` and the option parsing are
  compiled out on `wasm32`; the rest of `remote.rs` compiles but is unused.
- **Status bar.** `MCP: http://127.0.0.1:8765/mcp` at the right end (the hover
  text says that anyone who can connect can drive the window), or `MCP: the port
  could not be opened (8765)`; texts `mcp_status`, `mcp_status_hover`,
  `mcp_failed` in `i18n.rs`. Nothing is shown when no port was asked for.

Tests: `kangal-mcp/tests/http.rs` (the transport over a real socket, and the
`--http` binary), `kangal-app/src/app_remote.rs` (messages posted to the same
mailbox the network threads use, handled by `App` in a kittest harness: a part
built by MCP appears in the tree, the viewport honours a view request, a user's
click between two calls is respected, files never reach the dialogs, the
screenshot hand-over with a synthetic frame and, with `--features snapshots`, a
real rendered frame).

## 8. Limits

- **HTTP transport:** local only; no stream is resumed.
- **Screenshot timing:** the picture is of the next painted frame; a camera
  animation started by the previous call (about a quarter of a second) may still
  be under way.
- **Covered window on Windows:** while the window gets no redraw from the OS
  (covered, display off), eframe runs a logic-only pass only after its 250 ms
  missed-redraw timeout, so each call then takes about 250 ms (measured); a
  window that is being redrawn answers within a frame.
- **No subscriptions:** the list of resources is asked for; the server sends nothing outside a
  call. That the list of tools has changed is said on stdio only.
- **Long calls:** over HTTP a call without a progress token is answered
  `still_running` after its time (§7) and goes on; one with a token
  waits. Cancel works for both. What Cancel can stop is what the window's Cancel can
  (long-operations.md): updates, previews, meshing, clash checks, and pictures
  (`render_shaded` asks between lines and between triangles); a file being
  written is finished.
- **Snapping tolerance:** the default 0.01 mm assumes an agent gives exact
  coordinates; the GUI uses a few pixels. Agents pass `tolerance` to snap wider.
- **One workspace per server**: every client shares its open documents and
  the active one; a client that must not disturb the others addresses its
  document with `document` instead of `activate_document`.
- **Structured results** (§3.2) repeat the text's JSON: an answer is sent
  twice in one result. The text stays because clients differ in which of the
  two they read.
