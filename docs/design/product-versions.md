# Versions of a product, sizes of a component

Code: `crates/kangal-model/src/product_versions.rs` (the table and choosing),
`variant.rs` (a row or a version of a document), `params/table_rows.rs` (rows
that keep their numbers), `crates/kangal-core/src/workspace_variants.rs` and
`workspace_docs.rs` (the shapes), `crates/kangal-cmd-assembly/src/commands/versions/`
(the dialogs). Tests: beside the code and
`crates/kangal-commands/tests/assembly/session_versions_tests.rs`.

## A size of a component

`Component::which` says which row of the design table of its part, or which
version of its product, an instance shows. None: the document as it stands,
as in every older file.

For each row or version in use the workspace makes one hidden document, a
variant, with the id `document#row=T.R` or `document#version=N`. It is built like
any other and thrown away when nothing shows it. Everything that walks a product
(view, mass, lists, STEP, drawings, clash) asks for `Component::shown_id` and
reads the variant without knowing of rows. Two instances of one row share one
variant.

The part number of a variant is what its table or version says, else the number
of the document, a dash and the name of the row. Two sizes are two rows of a list.

When the row is gone, the component is not shown and says so. No other row is
taken for it. When a formula of the part chooses the row, a component cannot
choose another one; that is said too.

## Versions

A product has at most one table of versions. The first version is the product as
it was; each other one comes from a version and says only what differs. A cell
sets one of four things: whether a component is there, which size it shows,
whether a constraint holds, the value of a parameter. The first version says
something for every column; what is taken out of it is the same in all.

**The document always stands as the active version.** So nothing else needs to
know of versions. What a person changes outside the dialog is found by comparing
(`take_version_edits`): where the version has a cell of its own, that one
changes; else the one it is taken from, so the change counts for all that take
it. With "changes count for the version shown only" the version gets a cell of
its own.

Choosing a version is one undo step: the places of the version left are kept, the
cells are set, the components go to the places this version had. Then the
constraints are solved from there, and only when one of them does not hold.
Starting from the version's own places matters: a linkage has two ways to close,
and a solver finds the one next to where it starts. A version chosen again
therefore stands where it stood to the last bit.

Features, sketches and constraints belong to all versions; a constraint can be
off in one.

## Drawings

A drawing offers the versions of the products it shows as sources of their own;
its link holds the id with the version. The active one stays the plain id.

## Left out

- Parts of a row that equal those of another row are built again for each.
- Mirrored and linked copies of a part read its document, not the row.
- A list with one column of amounts for each version.
- Rows of a part as a source of a drawing; put the part in a product.
- A version of a sub-product that was never shown is not solved: its components
  stand where they stand.
