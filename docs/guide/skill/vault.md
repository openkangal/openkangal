<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Versions and release

Check out, check in, revisions, states, baselines, where used.

**Begin.** vault_attach names the folder, vault_save puts a document in; then vault_check_out, change, vault_check_in.

**Tools.** `tool_sets {"on": "vault"}` lists those that are not in the first set.

**Limits.**

- Releasing is left to a person.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Every workbench › DATA**

- `vault_search`: Finds items of the vault by words, state, author and date
- `vault_check_out`: Takes an item to work on: locks it and writes a working copy
- `vault_check_in`: Puts your changes into the vault as a new iteration and releases the lock
- `vault_promote`: Moves the newest revision of an item up the lifecycle: In Work, Frozen, Released, Obsolete
- `vault_where_used`: Lists the revisions of other items whose links name this item
- `vault_history`: Lists the iterations of an item with author, date, comment and state; opens or promotes an old one

**Menus**

- `vault_new`: Makes a vault in a folder: the place that keeps every revision of your documents
- `vault_open`: Opens the vault in a folder
- `vault_save`: Puts the open documents into the vault as new items at revision A.1, In Work, checked in
- `vault_open_item`: Opens an item from the vault by a revision rule, read-only
- `vault_undo_check_out`: Gives up a check out: the lock goes and the working copy is replaced by what the vault holds
- `vault_demote`: Takes a Frozen revision back to In Work
- `vault_revise`: Makes the next revision of a Released item (B.1) and checks it out
- `vault_impact`: Lists where an item is used all the way to the top, with the states
- `vault_compare`: Shows what changed between two iterations, or between an iteration and the open document: a list of the changes, and both shapes over each other
- `vault_baselines`: Records a product with every part at the iteration it uses, under a name, and opens such a record again
- `vault_changes`: Follows a change from the request to the release: what is wrong, which items, who decided, what was released
- `vault_verify`: Reads every document in the vault and compares it with its record

## Then

[Files and exchange](files.md), [Assembly](assembly.md). More: [the chapter of the guide](../files.md).
