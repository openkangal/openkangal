# Design tables, rules and checks

Design Table, Rule and Check, in the parameter model of
[parameters.md](parameters.md). Code: `kangal-model/src/params/{table,condition,
rule,evaluate,knowledge}.rs`, `commands/knowledge/`, `session_knowledge.rs`.

## 1. Data

All three live in the parameter table (`Parameters`), not in the feature list:
`tables`, `rules`, `checks`, with ids and names from the same space as user
parameters and relations.

A **design table** is its header row and its rows as written, the links
(column to `ParamRef`), the linked file (optional) and the id of one Integer
user parameter, `DesignTable.1.Row`, whose value is the active configuration
(1 is the first). Making the configuration an ordinary parameter means a
formula, a rule, the Formula dialog and `set_parameter` over MCP all switch
sizes with no mechanism of their own. The part keeps the cells, so it never
needs its file to update.

## 2. Text format

Tab, semicolon or comma separated (the separator is read off the header), CSV
quoting. Row 1 holds the column names, optionally with a unit: `Bore (mm)`,
`Angle (deg)` (`mm cm m in deg rad`). A cell may carry its own unit (`5mm`). A
number without unit is in the header's unit, else mm and degrees, as in a
formula. Columns without a link may hold anything (a size's name). `.xlsx` is
not read: no spreadsheet reader is in the dependency tree. The one reader of
CSV in the program is `kangal_base::csv`; catalogues ([market-items.md](market-items.md)),
materials and macros use it too.

## 3. Refusals

A link or new cells are refused as a whole when a linked cell gives its
parameter no value, naming it (`Row 3, column Bore: ...`), when a column would
drive a parameter another formula, table or rule sets, or when parameters
would read each other.

## 4. The linked file

The core reads no files: [linked-files.md](linked-files.md) says when the front
end does, and why it waits for the user. A file that
differs from the table is reported; **Synchronize
from file** takes it, **Write to linked file** replaces it with the table
(`FileRequest::WriteFiles`), **Save a copy** exports CSV. **Open file...** uses
File > Import's request while the dialog is open. A browser cannot read a file
by name, so there a table is re-read only by opening the file again.

## 5. Update order

Formulas, table cells and rule assignments are all *drivers* of one parameter
each and are evaluated together in the order of what they read
(`params/evaluate.rs`): a table's cells read its configuration parameter, a
rule's assignment reads the conditions that choose it and its own formula. One
driver per parameter.

## 6. Rules and checks

```text
rule      := statement*
statement := name "=" formula
           | "if" condition block ("else" "if" condition block)* ("else" block)?
block     := "{" statement* "}"
condition := formula ("<"|"<="|">"|">="|"=="|"<>") formula
           | "not" condition | condition ("and"|"or") condition | "(" condition ")"
```

A rule whose taken branch does not set a parameter leaves it as it is. A check
is one condition with a type (Silent, Information, Warning) and a message; it
changes nothing, is red in the tree when violated, and an Information or
Warning check says so when it becomes violated.

## 7. Dialogs

Like the Formula dialog, the Design Table dialog applies each change at once as
one undo step; the Rule and Check dialogs write at OK. An empty dialog closes
without error. The parameter list of a new table can be narrowed by a name
filter and by a feature picked into the **Parameters of** box.

## 8. Chosen differences from the usual way

The table is kept in the part, not in a file beside it; it is
edited as text in the dialog rather than in a spreadsheet program; units
default to mm and degrees, not SI; vertical orientation only; no ranges `[ ]`
or default values `< >`; a rule has no `Message()` and no activity actions; no
update mode per relation.

## 9. Rows that stay

Every row has a number of its own (`params/table_rows.rs`), given once and never
again; in an older file the rows have 1, 2, 3 in their order. The active
configuration, a component and a version hold the number, not the place. When
the cells are taken anew (typed, read from the file), a row is found by its name
first, then by its place when neither the old name nor the new one is elsewhere.

The name of a row is its cell in the column `Name` (or a like head), else in the
first column whose cells all differ, else `Row 3`. Columns headed `Part number`
and `Description` give a component of that row its own.

## 10. A size per component

A component of a product can show a row of its part's table that is not the
active one: [product-versions.md](product-versions.md). A table made in the
product itself drives the parameters of the product.
