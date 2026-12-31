# Site, update and messages

**Belongs here:** what the program tells the person by itself; news and updates; reports of problems; the account.

**Where:** `site/` in `kangal-core`, `kangal-net`, `kangal-update`; modules `site.rs`, `site_update.rs` in
`kangal-cmd-general`. Notes: [site](../design/site.md), [recovery](../design/recovery.md),
[diagnostics](../design/diagnostics.md).

## The standard

| Of | What holds |
|---|---|
| Messages | They wait in one panel. Nothing lies over the model until the person opens it; a new one may show at the edge for some seconds. Only what needs an answer before work can go on stays: unsaved documents, recovery |
| Memory | What was told once can be read again in the panel, with the way to its place |
| Network | Nothing is sent that the person did not send. Without the network everything works |
| Update | Fetched and started by the person. Checked by its signature before it is read; when the new version does not come up, the old one comes back |
| Report | Shows all it will send before it goes; without a connection it becomes a file |
| Support | Asked for quietly, never beside an error or during work; one tick hides it for good |
| Secrets | A sign-in word is in no file, log, report or answer to an agent |

The panel of messages is built on a branch and comes with its own note; until it is joined, notices still stand over the view.

## With every change

- [A message](fitting-together.md#a-message).
- Anything about the update is tried whole: from an older program, without rights, with the power taken away in the middle.
- An answer from outside is data: bounded, checked, shown as text.

## Tests

`kangal-net/tests/server.rs`, `site_tests.rs`, `site_account_tests.rs`, the units of `kangal-update`, `app_update_self_tests.rs`.

## Who else is touched

Every branch has messages. Agents read them and answer none that is the person's to answer.

## Judged here

- An update that loses files, settings or the program itself is weight 1.
- One more thing that asks for attention: does work stop without an answer? If not, it goes to the panel.
