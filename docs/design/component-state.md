# What counts of a component

Code: `crates/kangal-model/src/component_state.rs` (the rule and another
holder), `numbering.rs`, `asm_place.rs`, `crates/kangal-core/src/`
`workspace_mass.rs`, `workspace_bill.rs`, `workspace_drawing_bill.rs`,
`workspace_new_part_at.rs`, `crates/kangal-drafting/src/drawing_bom.rs`,
`crates/kangal-cmd-assembly/src/commands/component_state/` (the dialogs).
Tests: beside the code, `tests/assembly/session_component_state_tests.rs` and
`tests/drafting/session_drawing_bill_tests.rs` in `crates/kangal-commands`.

## The switches

Whether its document is loaded is another matter:
[large-products.md](large-products.md).

Each component of a product has four, all off in a new one and in an older file:

| Switch | Then |
|---|---|
| `off` | It is not there: view, clash, constraints, mechanisms, STEP and light copies, lists, masses |
| `not_listed` | Bills of material, balloons, numbers and costs leave it out |
| `weightless` | Masses leave it out |
| `lifted` | Lists count what is below it one level up, in its place |

`hidden` (Hide/Show) is about the picture only: a hidden component is solved,
counted and weighed. Bill of Material says how many of its rows are hidden.

`State::below` puts the switches of a component and of all that hold it together;
every walk over a product asks it and has no rule of its own. `lifted` is not
passed on to what is below. A constraint rests (`Product::rests`) while a
component it needs is off: not solved, not failed. A Fix Together goes on with
the others while two are left. A joint of a mechanism with a part that is off is
told as broken: a machine without the part would move another way.

## Mass

A component weighs what was typed for it, else a sub-product the sum of what
weighs in it, else a part its bodies by their material. What is not known makes
the sum "at least". The mass typed for the outermost holder counts. Measure
Inertia shares a typed mass out over the solids as their materials would; a
component without a solid has no place for its mass there, but lists count it.

Example, the test: a frame of 5.2 kg, two gearboxes, each a case of 3 kg, four
bolts of 0.02 kg and a lifted kit of two seals of 0.01 kg and four bolts: 11.56
kg. First level: frame 1, gearbox 2. In a gearbox: case 1, bolt 8, seal 2. All
parts: frame 1, case 2, bolt 16, seal 4.

## Numbers

The product holds them (`Product::numbers`): document, or name of a component of
its own, to number; those of a sub-product under its id. Trees, bills, drawings and
balloons read them from there. A number whose part is gone stays held: no other
part gets it, and the part has it again when it comes back. Only Replace gives
all from the first again. The next number is the next step after the highest ever
given.

The parts of a lifted component of the product's own are numbered with those
beside it. Those of a lifted product document show no number: the ones they have
belong to the list of their own product.

## Lists

`bill.rs` lists for the dialog, `workspace_drawing_bill.rs` for drawings, by the
same switches. A drawing keeps the rows as last taken, with the key of each part,
its number and the texts a column can show; Update takes them again, and the
drawing says it is out of date when a bill would read differently. A balloon keeps
the key of its part, so its text follows the number; one typed over keeps its text.

A row shows its number; where no row of a list has one, its place (`2.1` in a list
of all levels); `-` for one without beside others that have one. Texts sort with
digits by value: P-9 before P-10. `BomLook` holds columns, levels, order, pieces
and direction.

## Another holder

`Product::move_below` puts a component below another product of the same document:
`place = inverse(world of the holder) * world of the component`, so it stays where
it is. A constraint goes to the deepest product that holds all its components; the
note names those. Refused: into itself, into a part, and with a joint on it, whose
frame belongs to the mechanism's product.

Into another product *document* is not offered: it changes two files.

## A new part on a face

New Part at a Place gives the instance the frame of the face clicked: origin where
it was clicked, z out of the material, x along the longest straight edge of the
face towards the positive axis. The part itself is empty and has its usual planes.
No constraint is made.

## Not here

- A template for new parts and one table of the properties of all documents of a
  product: see the backlog.
- Switches by a variant or a value: they come with the family tables.
