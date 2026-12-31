# Materials and standard parts

**Belongs here:** values of materials with their source, laws, own libraries; screws, nuts, bearings, gears, profiles, threads.

**Where:** `kangal-matdata`, `kangal-standard`, `kangal-fasten` (rules for joints), `kangal-calibrate` (laws from tests);
windows in `kangal-cmd-base` and `kangal-cmd-general`. Notes: [material data](../design/material-data.md),
[materials](../design/materials.md), [standard parts](../design/standard-parts.md), [market items](../design/market-items.md).

## The standard

| Of | What holds |
|---|---|
| Value | Has a unit, a source, and says whether it is guaranteed, typical or estimated |
| Missing | Empty, never nought |
| Range | Temperature and state it holds for; outside it is said |
| Source | A public standard or an open publication, in our own words and tables. No table is copied whole from a book or a maker |
| Size | A designation leads to one size and back |
| Own library | Files of the person; an update of the program never changes them |

## With every change

- A new value of a material: slot, unit, window, file of the library, and each study that should read it.
- A new family of parts: closed solids for every size, short name, picture, bill, search, the block *Standard Part*.
- A corrected value: the changelog names material, old and new value.

## Tests

`every_material_is_sound_and_has_a_name_of_its_own`, `every_value_says_where_it_comes_from`,
`every_strength_says_whether_it_is_guaranteed`, `every_value_of_every_material_has_a_slot`,
`every_size_is_a_closed_solid_with_its_data`, `every_family_has_a_picture`.

## Who else is touched

Mass and price, all studies (their stamps), bills, drawings, holes and threads.

## Judged here

- A wrong strength is weight 1.
- A product of one maker is a row in the person's catalogue. A size of a standard is a row here.
