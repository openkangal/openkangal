# The local folder vault

Code: `crates/kangal-vault` (the rules, no I/O), `kangal-core` (`workspace_vault.rs`
and the files `workspace_vault_*.rs`, `vault_bridge.rs`), `kangal-cmd-general`
(`commands/vault.rs`, `commands/vault_stages.rs`), `kangal-mcp` (`vault_store.rs`,
`vault_tools.rs`, `vault_stage_tools.rs`), `kangal-app` (`vault_web.rs` for the browser).

## Layout

A vault is a folder (or a localStorage namespace in the browser) behind the
`VaultStore` trait: `get`, `put`, `put_new` (create only: the atomic step of a
lock), `delete`, `list(prefix)`, `append`.

| key | content |
|---|---|
| `vault.json` | name, settings (`agents_may_release`, default false) |
| `items/<id>.json` | the item: name, kind, part number, revisions, iterations, pins |
| `objects/<2hex>/<rest>.json` | a document's `document` member, keyed by its content hash; written once, read-only |
| `geometry/<2hex>/<rest>.kgeom` | the computed geometry of the part of that hash ([kept-geometry.md](kept-geometry.md)), written once; without it the part is computed |
| `papers/<id>/<letter>.json` | what the paper of a released drawing was made from ([hand-over.md](hand-over.md)); written before the release, never after |
| `paper_files/<hex>.txt` | the PDF of a paper as base64, keyed by its own hash |
| `locks/<id>.lock` | who has the item checked out, since when, the work path |
| `baselines/<key>.json` | a baseline, written once; `<key>` is made of the hash of its name |
| `changes/<key>.json` | a change request |
| `log/<yyyy-mm>.jsonl` | one event per line: action, item, user, agent, time |

In a folder the objects are gzip files (`<rest>.json.gz`), which any tool
opens, and gzip is in the program already. A vault whose layout has a later
version is not opened, and not written either when a newer program took it over
while it was open here (`layout.rs`). The envelope `revision` (label, author, date, comment, content hash) is not stored
in the object: it is stamped on read.

## Lifecycle

States: In Work, Frozen, Released, Obsolete. Promote moves one step; Demote is
Frozen back to In Work only. A check-in makes a new iteration (A.1, A.2 ...)
only when the content hash changed. Revise needs a Released newest revision
and makes the next letter (A..Z without I, O, Q, S, X, Z; then AA), iteration
1, In Work, checked out. Freezing is refused while the item is checked out.

Release rule: every pinned link must be Released. "Promote them too" promotes
the linked revisions first (Frozen, then Released). A link to a document that
is not in the vault cannot be fixed.

## Agents

Agents may check in, freeze and query. Release and Obsolete are refused for an
agent (`Error::HumanOnly`) unless the vault setting `agents_may_release` is on;
an agent cannot change that setting.
A person changes it with the check box of Data > Promote; an OK that changes
it moves no revision, since a Release cannot be taken back. Through MCP the client name from
`initialize` is the agent; every event records it.

## Pins and opening

On save or check-in each link to a vaulted item gets `revision {label,
content_hash}`: an existing valid pin is kept, else the newest iteration; with
"pin latest" every link goes to the newest. Link path hints are dropped (they
are part of the hash); working copies are found by id beside the product.
Open from Vault takes a rule: as saved (the product's pins), latest, latest
released. Opened copies are read-only.

## Read-only reasons

`read_only_vault_checked_in`, `_frozen`, `_released`, `_obsolete`, `_other`
(checked out by someone else). A document is editable only if the lock is
yours and the document sits at the lock's work path. Only these reasons are
lifted by a check-out; a read-only file stays read-only.

## Commands (Data menu) and tools

`vault_new`, `vault_open`, `vault_save`, `vault_open_item`, `vault_check_out`,
`vault_check_in`, `vault_undo_check_out`, `vault_promote`, `vault_demote`,
`vault_revise`, `vault_where_used`, `vault_impact`, `vault_history`,
`vault_compare`. Every dialog has pick lists; an empty selection never errors.
The MCP tools mirror them (`vault_attach`, `vault_status`, `vault_search`,
`vault_save`, `vault_open`, `vault_check_out`, `vault_check_in`,
`vault_undo_check_out`, `vault_history`, `vault_diff`, `vault_where_used`,
`vault_impact`, `vault_promote`, `vault_demote`, `vault_revise`, `vault_paper`).
`vault_attach`, `vault_status`, `vault_search` and `vault_open` are about the
vault and take no `document`; the others act on a document (the active one,
or the one `document` names), and those that name an `item` also run with no
document open.

## Search

Data > Search Vault. Every word must be found in the name, the part number,
the kind or a property of the newest iteration (nomenclature, description, the
user's own; read from the document only when the item file does not answer).
State, author and days narrow the list. Days are compared as text, so a month
(`2026-03`) or a year alone works, whole at both ends.

## Working folders

What is stored or locked cannot be taken back when the working copy cannot be
written. So the folders an order writes into (`Workspace::vault_order_folders`:
the work folder named or proposed, a baseline's own, for a check in and an undo
the folder of the working file) are made and tried first. An order of a dialog
waits while the front end does that (`FileRequest::PrepareFolders`, answered
with `Workspace::folders_ready`); the agent's tools do it before they give the
order. When a folder cannot be used nothing is stored, locked or closed, and
the message names the folder and the reason. A browser has no folders.

## Compare

Data > Compare sets two iterations of an item against each other, or one and
the open document (the item itself when it is open, else the one in front).
Whichever way round they are chosen, the older one comes first. It lists what
the documents say differently and draws both shapes over each other
([shape-compare.md](shape-compare.md)). A product is put together from the
iterations it pinned when it was checked in, read into a workspace of their
own (`workspace_vault_compare.rs`); the open documents and the work folder stay
as they are. `vault_diff` of the agents' tools gives the list.

## Baselines

A baseline is a named record of a product at an iteration and of everything it
pins, all the way down: id, name, iteration, hash. It is written with
`put_new` and never changed; its name is taken for good (case and outer space
do not count). A linked document outside the vault is named as missing. Opening
one writes read-only copies into `<work folder>/<name>.baseline`. A document
is open once in the program, so one that is open at another iteration is
opened again at the recorded one, and one you have checked out stays as you
have it; the status bar names it.

## Changes

One record from the request to the end: Draft, Submitted, Approved or
Rejected, Implemented, Closed, each step with user, date and comment. Each
item is listed with the newest revision that was Released then. The step to
Implemented needs a later revision of every item, checked in, and releases
them together by the release rule; it checks all of them before it releases
the first. Approving and rejecting are a person's, as Release is. One approver:
routes with several need a server.

## Verify

Data > Verify Vault reads every iteration and compares the content hash, and
names item files that cannot be read, missing and damaged documents, papers
that are missing, damaged or not of their revision, and locks without an item. It changes nothing.

## In the window

The DATA toolbar (Search, Check Out, Check In, Promote, Where Used, History) is
in the bottom bar of every workbench while a vault is open. Behind the name at
the top of the tree stands `BRK-001 A.3 · In Work · checked out by you`; a
component whose document has a newer iteration than the product pins carries
the update mark, and its tooltip names the newer one. Check In with "Pin the
links to the newest revisions" takes it over.

Checking a product out writes the newest iterations of its parts and opens the
ones that were open at an older iteration again. Open from Vault of an item you
have checked out opens your working file.

## Limits

- **Browser:** the vault is in the page's local storage, a few megabytes,
  uncompressed. The origin private file system needs a store whose calls are
  asynchronous; `VaultStore` is not.
- **Shared folder:** the lock file is the only atomic step; two people who
  change one item at the same moment are told (`Error::Changed`), not queued.
- Compare draws the shapes of parts and products; of drawings, analyses and
  design graphs it lists the differences only.
