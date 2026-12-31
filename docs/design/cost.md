# Cost as a parameter

What a part costs is a number of the design like its mass: it can be read by a formula, held by a check, made
least by a design graph and added up over a product. What it follows from is as open: a price is a value with a name,
which a person, a parameter or an item of a catalogue gives. It is general: any part, any way of making it.

It is a **rough estimate** to compare designs, processes and prices. It is no offer, and the windows say so.

## A price

`kangal_base::price::Price` is the one notion of it in the program:

| Member | |
|---|---|
| `amount` | none: not known. That is not 0. |
| `per` | a kilogram, a metre, a square metre, an hour, a piece, or a piece of stock of a size (mm; a side of 0 is as large as needed) |
| `currency` | empty: that of who reads it |
| `date` | when it was asked |
| `source` | who asked it |

`Rates` say what another money is worth, as prices too. `amount_in` gives the amount in a money, or `Unknown`:
not given, no rate, does not fit, says nothing here.

The program ships **no prices**. A shop has none until the user gives them; typing an amount dates it. Nothing is fetched from
a network.

An item of a catalogue says the same in its columns: a price whose unit is the currency, a source, a date
(`item::Role::{Price, Source, Date}` in `kangal-model`). Read into the program it is this type, `Per::Piece` unless a
column says otherwise. It reaches a costing through a parameter of the part (below).

## In a shop

`Limit` still names every value; those whose unit is money are prices (`Limit::is_price`), without a usual value. The shop also
has prices of materials by their name, which go before the one for light metal, steel, plastic or sheet when a body is
of that material (`Shop::for_material`). Material a printer or a mould takes is asked for apart.

## The estimate

`kangal_make::cost`: an `Estimate` holds what is done and bought (`Charge`): minutes for each piece, minutes once for the batch, a blank,
things paid once, an area, the whole piece. `Estimate::priced` asks a shop what that costs. So another price or count needs no new
look at the part. A `Priced` has each line's money or none, what is missing and why, and sums by `Share`: material, work,
setting up, mould, finishing. A sum with an unknown line is only "at least" what is known.

### Material

`Blank` is the box the part is cut from, with the waste of cutting in its weight. By the kilogram its weight counts, by the metre its longest
side, by the square metre its two longest. Of a piece of stock it takes one over the blanks that come out of it, set side by side in
the best of the six ways of turning them. A side of the stock that is open (0) is no longer than one blank needs: a bar of 3000 x 50
gives 30 blanks of 100 x 50 x 10, not 300 stood on their smallest face. Saw cuts are counted for a part cut from a bar only. A blank that does not fit has no price.

### Cut from a bar

`cost::bar` takes a part as a piece of a bar when it has two flat ends (slanted ones too), all other faces run straight from one to the
other, and only round holes break them. It must be longer than its section is wide by a value of the shop, else a plate or a block would be
sawn. The price is by section times length and one saw cut, half of the cuts at both ends; the check then keeps only findings at the holes.

### Threads and fits

The shape shows neither, so `commands::fine` counts them in the document: threaded holes, threads on faces, and holes whose tolerance is narrower
than the shop drills, each copy of a pattern as one more. Each costs a time of the shop: on the mill's hour when the part is machined, else
by hand. The stamp of a costing holds the counts, but only when there are any, so older costings keep theirs.

## In the part

`Parameters.costs`: a `Costing` names a body and a way of making it and holds the shop it rests on, whole. So the part costs the
same for whoever opens it, and a new price in the user's shop changes no part by itself; Part Cost takes them over when asked.

Its results are user parameters (`Cost.1`, and `MaterialCost.1` and so on when asked for). Nobody types them.
A value of the shop can be given by a parameter (`links`): a price, the hourly rate, the pieces in a batch. Such a parameter
can be varied by a design graph, set by a design table or read from a catalogue.

After each update of the shape `Session::refresh` calls the hook `Registrar::part_costs` (`commands::costing::work_out`). It works out the
costings whose stamp changed: the corners, volume and area of the body, its material, the shop with what parameters give. A file opens
with the costs it has. Then the formulas run again.

**Circles.** The cost follows from the shape, so nothing of the shape may follow from the cost. A formula that reads a cost counts as reading every driven number of
a feature and the parameters that give its prices; a circle is refused as every other one. Laws and Artisan graphs that shape the part refuse to read one.
Such a wish, "as thick as 20 euros allow", is a search: a design graph does it.

**Not known.** `Document::known_value` refuses a cost that lacks a price, with what is missing. Formulas, checks, fields and graphs read
through it; lists of parameters say "not known".

## In a design graph

The block **Part Value** gives a cost, or any other value that follows, for the design of the round, also without a study. A
Requirement holds a limit on it; Goal Search makes it least beside limits of stress or mass. A price that is a parameter can be a Design Variable.

## Part lists

Bill of Material adds up what the parts say (`Document::part_cost`, the costings that count) times their number. One part without a
known cost, or in another money, makes the sum "at least". The batch is the one each part names, not its number in the product.
Items of catalogues a part uses are added with the prices of their catalogue ([market-items.md](market-items.md), 7).

## What if

Cost over Price or Count: every way the part can be made in over a price or the count. Over a price a cost is a straight line, over the count one in
1/n, so where two cost the same is worked out, not searched; of counts the first whole one from which on the other way is the cheaper is given.

## Checks

By hand, `kangal-make/src/tests/cost.rs`: a plate of 96 x 46 x 6 mm with 2 mm to take off all round, 2700 kg/m³, 60 an hour, 4 a kilogram.

- block 100 x 50 x 10 = 50 cm³ = 0.135 kg: **0.54**
- roughing 50 - 26.496 = 23.504 cm³ at 60 cm³/min: 0.392 min = **0.392**
- finishing 105.36 cm² at 20 cm²/min: 5.268 min = **5.268**
- setting up 20 min for each clamping, shared by 10 pieces

## Not built

- Nesting of unlike parts; stock is filled with one kind of blank.
- Steps of price by quantity; the count changes what is shared, not what a kilogram costs.
- Transport, tax, overhead and profit.
- The machine time of a sheet's or a mould's second cavity.
