# Items: things of the outside world as parameters

A design is made around things one can buy: a bearing, a tube, a gear of a
series, a pump. This note says how a graph chooses among such things, so that a
search or a slider ends with something that is on the market.

## 1. An item and its catalogue

An **item** has a name and typed properties: numbers with a unit, or texts. Some
properties have a role the program knows: maker, order number, mass, price
(the unit is its currency), source of the data and date of the data. All others
are free: no field of engineering is built in.

- A property that is not known is **empty**, never 0. An empty value leaves its
  output without a value; a need that asks for it is neither kept nor broken,
  and says "not known".
- Items of one kind stand in a **catalogue**: a table with a column for each
  property and a row for each item. It is typed, pasted, read from CSV, or it is
  a family of the standard library.
- The catalogue is kept in the graph. A file is read when a person asks for it,
  and what changed is said. The program reads nothing from a network and ships
  no data of makers, only standard sizes; people bring their own catalogues.

Code: `kangal-model/src/item/`. Limits: 10 000 items, 200 columns.

## 2. The blocks

**Catalogue** (`item.catalogue@1`) and **Standard Part** (`item.standard@1`)
choose one item and give its properties, an output for each column. Lengths are
in mm and angles in degrees or radians as everywhere in a graph; every other
number is as it stands in the table, in the unit of its column.

The item is, in this order: the one at the input `item` (name, order number, or
number from 1), the one chosen in the block, the best one that fits the need.
Another item keeps all wires; the geometry behind them follows.

Standard Part also gives the solid on a plane, the designation, the mass and the
length. A length or a free value (the width of a stand-off) left at 0 is the usual
one of the item found. It reads the tables of `kangal-standard`; the graph keeps the family and
the choice alone. Sheets are no family of that library, so they are none here:
a catalogue holds them.

## 3. From need to item

`need` is a condition over the columns: `load >= 1850 and mass <= 160 and bore = 5`.
It is the condition language of rules and checks
([design-table.md](design-table.md), 6), in which

- a number without a unit has the unit of the column,
- a text stands in quotes: `maker = "X"`,
- a name that is no column becomes an **input** of the block, so the design
  itself says what it needs: `Bore >= shaft`.

`best` names the column that decides between several that fit. The block gives
the chosen item, all that fit (best first), and the next smaller and larger one
in that column. If nothing fits, that is an error that names the nearest item
and what it misses. Items of which something is not known are counted in a
warning.

"Nearest" is the item with the smallest sum of relative misses. An item with
an unknown value in the need is not called the nearest while another is there.

## 4. Changing a catalogue

`ArtisanEdit::Catalogue` with a `CatalogueEdit` (`item/edit.rs`), from the table
window on the canvas (double-click the block, or Edit Table) or from an agent.
A changed catalogue is one undo step. A renamed column takes its wires along; a
removed one leaves its wires at the block, marked, and the blocks behind it say
which output is gone.

Two names that differ only in case are one name. A table with a name twice is
refused: which of the two was meant would be a guess.

For agents `catalogue_file` fills the catalogue of a block from a file or a text, reads the file again and stores it.

## 5. Ports of a block's own

The ports of these blocks follow from their settings
([artisan-core.md](artisan-core.md), 3). Settings are therefore set before the
constants when blocks are pasted.

## 6. Where the rest goes

- **Search:** Goal Search of a design graph takes the items that fit as a set of
  choices ([design-loop.md](design-loop.md), "Choices"). A design graph has the
  block Catalogue alone: Standard Part makes geometry, which such a graph has none of.
  Angles are in degrees there.
- **Shape:** an item of one's own with a shape is a cluster that holds the
  catalogue, its geometry, and as outputs the places where it joins (hole
  pattern, shaft, face), with the chosen item as a setting on its outside. It goes to
  the library of blocks ([artisan-core.md](artisan-core.md), 19).

## 7. Part list

The blocks have an input `count`: how many of the item are used, or how much of one
sold by the metre, square metre or hour; 1 without a wire, 0 for none. After a run
the graph keeps which items it used (`item/bought.rs`, `Results::bought`), read from
what the blocks gave, not from their settings: a wire that chooses another item or a
whole list of them is followed. These lines are kept with the geometry of the part, so
a file that was opened has its list without a run.

*Part List* (`part_bill`) shows them for a part; *Bill of Material* of a product lists
them below their part, and together with all others in *All parts with totals*. Equal
items are one row. Mass and price are summed as far as they are known, and the sum then
says "at least" ([cost.md](cost.md), "Part lists"). The price is that of the catalogue:
`kangal_base::price::Price` with its currency, what it is for (a piece, a kilogram, a metre,
a hundred), source and date, read from the columns in one place (`item/price.rs`).

The mass of an item sold by the metre is not known, as catalogues differ in whether they
mean a metre or a whole piece. The items of a design graph are choices of a search and
are not listed.
