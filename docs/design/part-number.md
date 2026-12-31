# Part Number apart from the file name

- **Code:** `kangal-model` `part_number.rs` (the rule, the shared list, the edits),
  `product.rs` and `product_format.rs`; `kangal-core` `workspace_part_number.rs`
  (sharing, the conflict queue, applying edits) and `workspace_assembly.rs` (tree,
  instance names, New Part / New Product); the commands
  `kangal-cmd-base/src/commands/part_number.rs` (the Part Number Conflict panel,
  `asm_part_number_conflict`), `kangal-cmd-assembly/src/commands/component.rs` (Rename
  Instance's Part number row) and `kangal-cmd-general/src/commands/properties.rs` (the
  editable Part number).
- **Tests:** `session_part_number_tests.rs`, `product_format_tests.rs`,
  `part_number.rs`.
- **Behaviour source:** a reference program, measured through its automation interface.

## The rule

A document's part number is `properties.part_number` when it is set and not
empty, otherwise the document's name (its file stem). A product document keeps its part
number in the same `Properties`; in the product file that is
`document.part_number`.

- The tree shows the part number: `BRK-001 (BRK-001.1)`; the top row shows the
  product's part number.
- A new instance is named after the part number with one counter per part
  number (`BRK-001.1`, `.2`). Changing a part number later does not rename
  instances.
- A product's link records the part number it last saw
  (`Link::part_number`, absent when it equals the name), so a product whose
  part is not open still shows the right row.
- A part number is unique among the documents of a product (the documents
  and the product's own components, at every level).

## Where it changes

- **File > Properties** of a part or product: the Part number row is
  editable; OK sets it as one undo step. Refused (`err_part_number_taken`)
  when another document of a product it belongs to has it.
- **Rename Instance** in a product: a Part number row next to the instance
  name; the top row of the tree has the part number only. For an instance of
  a document the edit goes to the workspace (`Edit::Set`), which sets it in
  that document (one undo step there; the document then needs saving). For a
  component of the product's own, it is the component's name.
- **New Part, New Product, New Component** skip part numbers in use
  (`Part2` when `Part1` is taken).

## Existing Component conflict

The usual command opens a rename panel when an inserted file's part
number is already in the product; its automation inserts it without asking
(the panel is suppressed in batch). We follow the interactive behaviour.

The workspace checks each inserted document against the product's list. A
clash is queued and the **Part Number Conflict** panel opens in the product:

- **Rename** (and OK): the inserted document takes the new part number (a
  free one is proposed: `BRK-001-2`) and goes in.
- **Keep the existing document:** an instance of the document already there
  goes in instead; the inserted one is closed if nothing else uses it.
  Disabled when the part number belongs to a component of the product's own.
- **Cancel:** nothing goes in.

With several files, the panel comes back for each conflict in turn. The same
document inserted again is no conflict.

## How the pieces talk

Sessions do not see each other. The workspace gives each session the part
numbers of the products it belongs to (`cx.constraints.part_numbers`, kept
current in `sync_products`), so Properties and Rename can refuse a taken one
without asking. Changes that touch another document go out through
`cx.constraints.part_number_edits` and are applied by the workspace at the
next sync, the conflict panel's answer included (`Edit::Resolve`).

## Limits

- A part opened alone, in no open product, checks nothing: uniqueness is
  checked against the open products only. A product opened later with a
  clash shows both; the next Rename or Properties edit resolves it.
