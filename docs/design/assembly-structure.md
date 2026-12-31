# Assembly structure and analysis tools

Code: `crates/kangal-cmd-assembly/src/commands/asm_structure.rs`,
`commands/asm_distance.rs`, `commands/clash.rs`, `crates/kangal-model/src/product.rs`,
`crates/kangal-model/src/params/mod.rs`.
Tests: `crates/kangal-commands/tests/assembly/session_asm_values_and_numbering_tests.rs`.

## Constraint values as parameters

Every valued constraint is listed in the parameter tree under
`Constraints\<name>\<value>` and a formula can drive it. Here:

- An Offset constraint has the parameter `Offset` (a length); an Angle
  constraint with a value has `Angle`. Other constraints have none.
- The parameter is a `ParamRef::Feature` whose feature is the constraint's
  selection id (`product::constraint_item`), so the Formula dialog, f(x) on
  the constraint dialog's value row, `resolve_param` and MCP all work as for
  a part feature's value. The `Constraints\` prefix may be left out when a
  name is typed.
- The product file stores the plain constraint id instead of the selection
  id (`{f:12:Offset}`), so a file does not carry an internal bit layout.
- A formula changes the value at once; the component moves on Update, as
  after an edit of the value by hand.
- Deleting the constraint, or making it one without a value, drops the
  relation that drove it (the same prune as for a deleted feature).
- A new constraint's dialog takes a formula on its value row; it is bound to
  the constraint OK makes.

## Product properties

Description, Nomenclature, Revision, the custom properties and the product-only Definition and Source (Unknown, Made, Bought) are saved with the
product.

## Generate Numbering

Numbers the components of the chosen product (none: the product itself),
the references in tree order: every instance of one document, or a
component of the product's own, gets the same number. Integer or Letters
(A..Z, AA..); existing numbers kept (new references go after the highest)
or replaced. One undo step. Stored as `Component::number`.

## Graph Tree Reordering

A list of the product's direct components with Move Up / Move Down; OK
writes the order in one undo step. Placements and constraints do not
change.

## Define / Fast Multi Instantiation

New instances of a component, each a spacing further along the product's
X, Y or Z (Reverse turns it). An edge or a plane normal as direction is not offered yet; only the product axes are here. Instances get the
next names (`Bolt.3`), the source's number, and no constraints. Define as
default keeps the values for Fast Multi Instantiation (tool memory, the
session only). A component of the product's own is copied with its tree;
its ids are new.

## Distance and Band Analysis

A dialog-only analysis. Type Minimum or Band; pairs inside one selection, one against all
the others, or between two selections.

- Minimum: per pair the exact distance of the kernel's closest-points
  query (`kangal_kernel::measure`), with the vertex gap of the meshes as the
  search reach; parts that overlap or contain each other read 0 (Clash is
  the tool for interference). Imported mesh parts use the mesh distance.
- Band: the triangles of selection 1 whose centres lie between the minimum
  and maximum distance of selection 2's tessellation are shaded green and
  their area summed; the result follows the tessellation.

## Not built

- A colour per component has no command (`Component::color` is stored and no
  command sets it), and STEP export does not write it.
- Multi instantiation along an edge or a plane normal.
- A distance analysis saved as a feature.
