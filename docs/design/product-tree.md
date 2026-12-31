# The tree of a large product

A large product is mostly screws, washers and nuts. One row for each, with the
designation twice, would lay a wide and long tree over the model. This note says how
rows, names and width are kept small without losing anything. What a row is and
what a click does stays as in [assembly.md](assembly.md), "Tree"; the tree's settings
are in [interface-customize.md](interface-customize.md).

## 1. Rows and lines

`Workspace::product_tree` lists every row. Agents, macros and tests read
these: nothing below changes them, the product or its file.

`kangal_core::product_lines::arrange` makes of the rows the **lines** that are drawn. It
is given the settings (`Look`), the branches remembered, what is selected and what is
typed in the filter, and holds nothing itself.

| Part | Where |
|---|---|
| Lines: folds, the group, closed branches | `kangal-core/src/product_lines/arrange.rs` |
| Names of a component | `product_lines/names.rs` |
| What open branches are remembered under | `product_lines/keys.rs` |
| Filter, for every tree | `product_lines/find.rs` |
| Short names of standard parts | `kangal-standard/src/short_name.rs` |
| Names of new instances | `kangal-model/src/instance_name.rs` |
| Width, edge, cut names | `kangal-app/src/tree_room.rs` |
| The filter's box | `kangal-app/src/tree_find.rs` |
| Drawing | `kangal-app/src/product_tree.rs`, `product_many.rs` |

## 2. Folds and groups

- **Equal neighbours**, instances of one document beside each other, are one line from
  the number in `tree_fold_from` on (4): `12 x M3x10 ISO 4762`. A click opens it.
- **Standard parts** of one product stand together below the other components, from the
  same number on, equal ones beside each other: a set of screw, washer and nut placed
  twenty times has no equal neighbours otherwise. The group starts closed. A product of
  nothing but standard parts has none.
- **Constraints** and mechanisms can be closed too. More than 24 constraints start
  closed. The option `tree_constraints`, or *Leave Out of the Tree* on the row, does not
  list them; they are listed all the same while one is broken, conflicting or not
  satisfied. Constraints have no symbols in the view of a product, so there is nothing
  else to hide.
- The menu of a fold or the group selects, hides and shows all its components, hiding in
  one undo step. While some are shown it hides those, else it shows all.

A closed line loses nothing:

- the icon has the mark of an error, of hidden and of fixed ones and of a newer
  revision in the vault; the hint counts them;
- what is selected in the view has its own row below the closed line, until something
  else is selected, and is brought into sight. If all of them are selected, the line is;
- the product being edited keeps its row.

A nested instance has a key of its own (its path): opening one does not open those
beside it in the same sub-product. The keys are kept per file.

## 3. Names

A row says each thing once. `tree_names` chooses part number and instance, only the part
number, or only the instance.

| Part number | Instance | Row |
|---|---|---|
| Bolt | Bolt.2 | `Bolt .2` |
| Bolt | Left hinge | `Bolt (Left hinge)` |
| Socket head cap screw ISO 4762 - M3 x 10 - 8.8 | the same with .7 | `M3x10 ISO 4762 .7` |
| the same | M3x10 ISO 4762.7 | `M3x10 ISO 4762 .7` |

The number stands apart: `M3 x 10.1` would read as a length.

**Standard parts.** The short name is size, length and standard, and the class where it
is not the usual one. New instances are named with it; the designation stays the part
number, so the bill of material shows it. Copies and patterns of such an instance go
on with its short name.
A part number of the user's own is shown and not replaced.

The hint has the whole part number and instance name. Whoever reads the window without
looking (screen readers, tests) gets the whole text of the row, `Bolt (Bolt.2)`.

## 4. Width

`tree_width` (320) holds for the tree over the view, in a panel and in its window. Its
edge is dragged; a double-click on the edge gives the width the names in sight need. The
tree never takes more than half of the space, whatever is stored. It starts below the
ribbon, at the top of the view.

A longer name is cut **in the middle**, with more left of its end than of its start:
size and number are at the end. A deep row keeps seven letters; the tree scrolls
sideways then (Shift + wheel). The wheel over the tree does not reach the view.

All trees do this: part, product, drawing and analysis.

## 5. Filter

View > Tree > Filter the Tree, Ctrl+Shift+F. The rows with every word typed stay, with
the branches that lead to them. Spaces do not matter (`M3x10` finds `M3 x 10`), and a
standard part is found by its short name and by its designation. In a product
components, constraints and mechanisms are looked at, not the features inside the parts.
Enter selects the first row found, Esc shows the whole tree. From 40 components on the
box is there unasked. Edit > Search stays the tool for conditions and sets.

## 6. A thousand rows

The lines are made in every frame, in one pass over the rows. A tree of more than 200
lines is drawn only where it is in sight; the others take their room. The degrees of
freedom in the hint are read for the row itself and not from a list of all components,
which was made once for every row.

## Not built

- Folding equal features of a part (the instances of a pattern are one feature already).
- A small picture of the whole tree to jump in.
