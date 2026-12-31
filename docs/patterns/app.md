# Pattern: GUI (`kangal-app`)

The window reports events to `Session` and draws what it returns. It holds no
command-specific code: a new command normally needs only an icon here.

## Events and dialogs

- Handlers forward: `self.session.run(id)`, `run_sticky(id)`, `set_field`,
  `ok()`, `cancel()`. Enablement comes from `session.enabled(id)` and
  `disabled_reason(id)`.
- Dialogs are generic: `App::dialog()` reads `session.dialog()`, titles it
  with `<id>_title`, draws rows with `field_grid` (`tool_settings.rs`) and sends
  changes back with `session.set_field`. A new kind of row is a new
  `FieldValue` in core plus its drawing in `field_grid`, not a special dialog.
- A command dialog keeps its value column `VALUE_WIDTH` wide from the
  start: notes wrap and long box names are shortened (whole in the
  tooltip) within it, so a pick never widens the dialog or moves its
  buttons. A list is as tall as its rows (up to about ten);
  a list under a heading of its own name shows that name once.
- Text: `tr(lang, key)` on keys from the core; errors are
  `tr(lang, session.error)`. No literal user text in the app.

## Icons

One file per core module, `src/icons/<area>.rs`, with
`pub(super) fn register(r: &mut IconRegistrar)` and `r.icon("<command id>",
draw_fn)`. A drawing is `fn name(pen: &Pen)` in a unit square using
`pen.closed / line / fill / arrow / dot` and the `fg` / `accent` colours.
Original drawings only. `icons::check()` fails in debug when one is missing.

## Tests

- Click tests in `app_<area>_tests.rs`, included from `app/test_modules.rs`. Helpers
  `harness`, `press`, `click_at` from `app/tests/mod.rs`: build a part in
  `h.state_mut().session`, `run_steps`, press the tool by its label, click in
  the viewport (`viewport.screen_of(point)`), assert on the session.
- Snapshots in `app_snapshots/` (feature `snapshots`): `let _gpu = gpu();`,
  `harness()`, build, `snap(&mut h, "name")`. Refresh with
  `UPDATE_SNAPSHOTS=1`, then look at every new or changed image. Parts in
  snapshots are realistic, not single blocks.
- Build a part the way a user does: whole parts (sketch, constraints,
  features, edits) driven through the harness by pressing tools, clicking in
  the viewport and tree, typing values and pressing keys, not only through
  `Session` calls. Session tests keep the exact geometry checks.
- Tests never touch user files (`MemoryFiles`).

## Do not

- Compute geometry or decide behaviour; ask the session.
- Add dependencies that are not permissive (no MPL / GPL), or native-only code
  outside `#[cfg(not(target_arch = "wasm32"))]`.
