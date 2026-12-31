# Parameters, formulas and design tables

Every number in a part has a name. Give your own names to the ones that matter, and let the others follow
them.

## Example: a flange in two sizes

Open the flange from [Your first part](start.md).

1. Choose **Formula...** in the Tools menu. Select the type Length, click **New Parameter**, rename it
   `Bore` and give it the value `25`.
2. Select `Hole.1\Diameter` in the list and enter `Bore` in the Formula box.
3. Select `Pad.2\FirstLimit\Length` and enter `Bore + 5mm`. The part looks the same, but the boss now depends on
   the bore. Close the window.
4. Choose **Check...** in the Tools menu. Enter the condition `Bore < 40mm` and the message
   `The boss gets too thin`, then click OK. The check is shown in green in the tree and turns red when the condition is not met.
5. Choose **Design Table...** in the Tools menu and enter this table:

   ```text
   Name;Bore
   Small;20
   Large;30
   ```

   The `Bore` column is matched to the parameter with the same name. Click a row, and the part takes
   that size.

The first row gives a boss 25 mm high, the second one 35 mm.

## Writing formulas

| You enter | Meaning |
|---|---|
| `Width / 2 + 3mm` | Numbers can have units. Without a unit, lengths are in mm and angles in degrees |
| `max(Bore, 10mm)` | A function. Also available: min, abs, sqrt, round, floor, ceil, sin, cos, tan |
| `Pad.1\FirstLimit\Length * 2` | A dimension of a feature, given by its path |
| `if(Width < 50mm, 8mm, 10mm)` | One of two values. Also: `<=`, `>`, `>=`, `=`, `<>`, and, or, not |
| `"Bracket " + text(Width, 1)` | A text with a number in it |
| `Measure.1\Volume` | What a kept measure reads |
| `=Width / 2` in a dialog | A formula in place of a number |

## A feature that is only sometimes there

1. In **Formula...** choose the type Yes or No, click **New Parameter** and name it `Vented`.
2. Type `active` into the filter. The list now shows for each feature whether it is there.
3. Select `Pocket.1\Active` and enter `Vented` in the Formula box, or a condition such as `Width > 50mm`.

A design table can have a column `Vented` with yes and no. While a formula says whether a feature is there,
you cannot deactivate it by hand.

## A feature that follows a measure

1. Measure the height with **Measure**, tick **Keep measure** and click OK. The tree shows `Measure.1`.
2. Give a later feature the formula `Measure.1\Distance - 0.2mm`.

The measure is taken just after the last feature above it, so features further down can use it.

## Rules and checks

- A **Rule** sets parameters depending on conditions: `if Bore > 25mm { Wall = 8mm } else { Wall = 5mm }`.
- A **Check** monitors a condition but changes nothing. Add one before you start switching between sizes.

## Troubleshooting

| Problem | What to do |
|---|---|
| You cannot change a number | A formula controls it. Change the parameter it depends on, or remove the formula |
| The table rejects a cell | The message gives the row and column. The cell contains text instead of a number, or an unknown unit |
| Formulas depend on each other in a circle | This is not allowed; the message names the way round. Give one of the numbers a fixed value |
| You delete a parameter that formulas use | The window lists them. Choose whether they keep its value or are deleted too, then click **Delete Now** |
| One of the sizes breaks the part | Look at the first red feature. A check on the thinnest wall would warn you earlier |

## Limits

A table is stored in the part. If it came from a file, later changes to that file are not picked up
automatically; use **Synchronize from file**.

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Part Design › WIREFRAME › Repetition and Law**

| Command | What it does |
|---|---|
| [Law](../TOOLS.md#law-know_law) `know_law` | A named formula of a parameter t, or the distance between two curves, that other tools follow. |

**Menus**

| Command | What it does |
|---|---|
| [Document Units](../TOOLS.md#document-units-document_units) `document_units` | Gives the document units of its own, kept in its file. |
| [Formula](../TOOLS.md#formula-formula) `formula` | Lists the parameters of the part, adds user parameters and gives any parameter a value or a formula that drives it. |
| [Design Table](../TOOLS.md#design-table-know_design_table) `know_design_table` | A table of sizes (configurations) that drives parameters: one row is active and sets them. |
| [Rule](../TOOLS.md#rule-know_rule) `know_rule` | Conditions that set parameters: if ... { name = value } else { ... }. |
| [Check](../TOOLS.md#check-know_check) `know_check` | A condition that should hold, shown green or red in the tree. |
| [All Checks](../TOOLS.md#all-checks-know_all_checks) `know_all_checks` | Asks all checks of a part, or of every part of a product, and lists those that do not hold. |
| [Equivalent Dimensions](../TOOLS.md#equivalent-dimensions-know_equal) `know_equal` | Makes numbers of the part equal and keeps them so: one parameter drives them all. |
| [Knowledge Inspector](../TOOLS.md#knowledge-inspector-know_inspector) `know_inspector` | Shows what a parameter is computed from, what follows it, and what another value would change. |
| [Find Sizes](../TOOLS.md#find-sizes-know_sizes) `know_sizes` | Searches sizes of the part within limits for the least mass or surface, or for a wished volume. |

<!-- commands: end -->
