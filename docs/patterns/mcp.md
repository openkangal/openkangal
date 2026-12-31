# Pattern: agent interface (`kangal-mcp`)

MCP tools drive the same `Session` the GUI drives. A new command needs no tool
here, only its aim in `src/map/aims.json` when its ribbon group and its id tell none
(`tests/abilities.rs` says so), and a line in `kangal-macro/src/allowed.rs` or a reason why it is closed to macros: `run_command` takes any command id, and dialogs are reached through
`set_field` / `pick` / `ok`. Add a tool only for something that is not a
command (reading state, workspace actions).

## Tool

- Defined in the `defs_*.rs` file of its family in `src/tools/` (listed by
  `definitions()`):
  `tool(name, description, schema(json!({...}), &["required"]))`. Reuse the
  property helpers (`feature_prop`, `point2_prop`, `tolerance_prop`,
  `additive_prop`, `document_prop`). The description says what it does, its
  units and an example.
- A tool that does not address a document goes in `WORKSPACE_TOOLS`; one that
  needs no open document in `WITHOUT_DOCUMENT`.
- Dispatch: workspace tools in `call()`, the rest in the `match name` of
  the family's `calls_*.rs` (chained by `call_on()`).
  - Reading: `Reply::ok(state::<thing>_json(s).to_string())`.
  - Changing: wrap in `mutate(h, s, |h, s| -> Result<Vec<String>, String>)`;
    it diffs before / after and reports the change, or `"failed"` with
    `isError`.
- Arguments through the helpers (`number`, `string`, `flag`, `integer`,
  `feature`, `point2_arg`, `selection_item`), all `Result<_, String>`.

## Values

- Wire units are millimetres and degrees; convert to radians on the way in
  (`set_field`, `param_from_number`) and back on the way out.
- Every `FieldValue` variant has a branch in `state::field_value_json` and in
  the `set_field` input. A new variant in core is incomplete until both exist.
- Errors are plain sentences that list the valid choices ("the dialog has no
  field 'x'; fields: ...").

## Tests

`tests/tools/` style: `Agent::new`, `a.try_call(name, args)`, assert the
JSON reply. Tests tell a story on a realistic part ("an agent cuts a pocket and
a through hole and reads the faces"). Storage is `MemoryStorage`.

The window and the interface offer the same (`tests/window_parity`,
[note](../design/agent-parity.md)): a new way of the window is called here too,
or gets a line in `ways.rs`.

## Do not

- Decide behaviour here; if the session lacks something, add it in core.
- Use disk or network outside `#[cfg(not(target_arch = "wasm32"))]`.
