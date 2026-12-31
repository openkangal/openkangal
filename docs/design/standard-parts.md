# Standard parts

- **Code:** the crate `kangal-standard`, the feature, the commands in the
  part and in the product, bolts in the analysis.
- **Use:** pick a kind, a size, a length and a class; get the exact part
  with its designation, data and matching parts, and change the size later
  without a new part.

## 1. The crate

A **family** (hexagon screw, plain washer, deep groove bearing) is one file
in `families/`: its table of sizes, its shape and its data. `catalogue`
lists them, finds them by words ("M8x30 hex", "6204") and answers for a
**choice**: family, size, length, class, free values (springs), thread look.
A choice is small, plain data; the document keeps it, so a change of size is
an edit of the same part.

For a choice a family gives

- the designation as it is written on an order,
- dimensions with symbol, meaning and, where a fit depends on it, limits,
- class with strengths, clearance holes, tapping drill, tightening torque,
- matching parts (washer and nut of a screw, groove of a ring),
- the hole to make for it where its thread or seat does not say it, and what
  its place decides (`Reach`): a stand-off fills a gap, a rivet holds a
  thickness, an insert is in one hole, a grommet in a panel,
- where the part seats (`Seat`): the plane z = 0 and the axis Z. A head, a
  nut or a washer presses on z = 0; the shank of a screw runs to -Z. A
  countersunk head is flush with z = 0. A bearing or ring starts at z = 0. A
  stand-off or sleeve stands on z = 0 and goes up, its stud down; an insert is
  flush with z = 0; the panel of a grommet is just below it,
- the exact solid, every face with a number of its own that stays the same
  from size to size, so that references to faces survive a change of size.

Threads are cosmetic: the solid has the nominal cylinder, `Shape::threads`
says where the thread runs. A modelled helix is a choice. Its groove goes 0.02
pitches below the root in a shank: the chamfer ends at the root, and two faces
with one rim between them, one of them swept, are left to chance.

## 2. Computed values

Mass: volume times density, with the material of the thread grooves taken
off at the pitch diameter. Tightening: pull and twist together reach 90 % of
the yield strength at a friction of 0.12 (`tightening.rs`); the program
shows these assumptions with the number. Load ratings of ball bearings are
estimated from the balls as drawn (`bearing_load.rs`) and are marked so; no
maker's ratings are kept.

## 3. Numbers and where they come from

Dimensions are facts; the texts, tables and drawings of the standards are
not used. The numbers were compared between the published data of at least
two suppliers. A
family names what it was compared with (`Source::compared`) and the values
that could be compared with fewer than two (`Source::to_check`); the program
marks those "to be checked". A size that could not be settled is left out.
Where two sources differed, the value of the present standard was kept if a
third or the rule behind the table settled it.

Confirmed by one source only: the pins (`parallel_pin`, `taper_pin`) and the
disc springs. Not compared with any source, and marked "to be checked" in the
window: the copper rings 8, 20, 26, 27, 33 and 42 (the others were compared),
all shaft seals but 15x26x7, the low head screws M3, M16 and M20 except their
head diameter, and the thickness of the large washers above M12. The root radii of the wide beams (`beam_hea`, `beam_heb`) are confirmed by the
published masses alone, which the drawn section meets within 0.3 %.

### Lengths of screws

The present ISO standards name fewer lengths than are sold: M3 with a socket
ends at 30 mm there, at 50 mm in the older table. `families/stock.rs` keeps the
wider ranges by size, read from the published mass tables (fasten.it) of DIN 912,
DIN 7984, DIN 7991, DIN 933, DIN 931, DIN 939 and ISO 7380-1; one source, so the
length stays "to be checked". What is listed is the union of both ranges, and
the length taken first is still one of the standard's.

### Parts without a standard

Stand-offs, sleeves, rivet nuts, heat-set inserts and grommets follow no
standard; their makers differ. The library has *usual sizes*: rounded values
that lists of several suppliers have in common, not the series of one maker. Such a family
has no `standard`, the list says "usual sizes", the data table "none", and the
dimensions that depend on the maker are free values (`Family::inputs`, with the
usual value for each size), so the user sets those of the part at hand. A
usual value follows a change of size, one the user gave stays
(`catalogue::resized`).

| Family | Sizes | What the values rest on |
|---|---|---|
| `stand_off`, `stand_off_stud` | M2 to M6 | widths and lengths: trfastenings.com; widths, studs and depths of thread: dremec.de |
| `spacer_sleeve` | M2 to M8 | inner diameter: the close hole of ISO 273; outer one: single sizes for M3 to M5, the rest from memory |
| `rivet_nut` | M3 to M12 | hole, flange, lengths and sheets: westfieldfasteners.co.uk, rounded; how much of the length is thread: assumed half |
| `heat_set_insert` | M2 to M8 | albanycountyfasteners.com; holes of M2 to M5 agree with accu-components.com and mcmaster.com within 0.2 mm |
| `rubber_grommet` | holes 5 to 25 | a set shown by rs-online.com, rounded to whole holes; the 12 also essentracomponents.com |

All but the widths, studs and lengths of the stand-offs are marked "to be
checked". No strength is given for any of them: it depends on the maker, the
sheet and the plastic.

Blind rivets do have a standard, ISO 15977 (aluminium body, steel mandrel):
diameters, heads, grips from its published pages and fasten.it; holes, mandrel
and the least forces from the first only. The standard leaves the alloy open;
the mass is reckoned with EN AW-5754. Rivets and rivet nuts are drawn as bought,
without the mandrel: the bulge behind the sheet depends on the tool.

## 4. The feature

`FeatureKind::StandardPart` (`kangal_model::standard_part`) keeps the choice and
the place: the plane the part sits on and what its axis passes through, a
point, a line or a round face. Without a plane it sits where the axis
starts, without both on the XY plane. The solid is made again from the
choice at every update; the last ones are kept by the kernel's store of
recent results, so instances and previews of one size cost one build. A face
is named `Side` with the number of the family: references hold when the size
changes.

The choice is stored with everything written out (size, length, class, free
values), so a later change of the usual length does not change saved files,
and the length and the free values are parameters. So is the size, by its
number (`size_number.rs`): 8 for M8, the shaft of a bearing, the height of a
beam. A number between two sizes takes the larger one, of several with the same
number the one written most like the present size: M8 stays coarse, 6204 stays
in its series. A formula `Size = ShaftDiameter` so chooses the bearing.

A document whose only solid feature is a standard part is one
(`whole_part`). Its part number is the designation, its description the name
of the family, its nomenclature the standard, its source bought, its material
from the library: the bill of material and title blocks read those
properties and need nothing of their own. When the size changes, the texts the
program wrote follow; what a user wrote stays.

`turn` turns the part about its axis from the x of its plane (parameter `Turn`):
profiles, keys, nuts, eye bolts.

## 5. Choosing

Those used last come first, at most 12, in the order of the sum of
`0.5^(age / 30 days)` over their uses (`standard_chooser/used.rs`). They are counted by
family, size and length in the preferences of the person, never in a document.

`StandardChooser` (`kangal-cmd-base`) is the same in both commands: a search, a
group, a list with pictures, then size, length in stock, length, class and
the designation; thread look and a table of all data under More. What was
set stays when another part is chosen, as far as that part has it.

The pictures are drawn from the solids when they are first shown
(`standard_chooser/picture.rs`), so a new family needs no drawing. They are
`Command::pictures` of a list row: any other list can have them.

In Part Design the part is added to the body, for a frame that starts from a
length of beam or the part document of a screw.

## 6. In a product

Standard Parts takes holes and shafts: a round face, or the edge at its end.

- `bores.rs` finds the holes and shafts of a solid. A chamfer or countersink
  at the mouth belongs to the hole, so a screw sits on the face around it
  and a countersunk one flush with it.
- `sites.rs`: the end next to the click, the face around it, holes like it
  in the same part (as wide, opening at the same height), and the *stack*,
  the holes in line below through all parts, up to a flat face on the far
  side or a closed end.
- `set.rs`: the part, a washer below the head, on the far side washer and
  nut. With a nut the length is the shortest in stock that leaves two turns
  of the thread out of it.
- What lies below the head and below the nut is chosen for each side: plain, large
  or spring washer, a spring washer on a plain one, or none; a thin second nut goes
  below the nut. Heights add up in `set.rs` (`Layers`), and the least thread out of the
  nut is a value (2 turns to start with).
- *Take all empty holes* (`Ground::empty`): the holes whose size is that of the chosen
  screw and in which no shaft of another part stands; a stack counts once.
- `reach.rs`: what the place decides for a part with a `Reach`. A stand-off or
  sleeve stands at the end of the hole that looks to another hole in line and
  is as long as the gap to it (`Ground::across`), in stock or not, which is
  said. A blind rivet or rivet nut takes the length made for the sheets below
  it, an insert its usual length or the longest its hole is deep enough for, a
  grommet the thickness of its panel. A length typed by the user stays.

The size is the one that belongs to the hole or shaft (`size_for`, within
3 %). Every part is held by two constraints on its own origin: its Z axis in
line with the hole, its XY plane on the face or at the height of the washer.
They do not name faces of the part, so any size keeps them.

The command only asks (`asm_requests::StandardRequest`); the workspace makes
the documents (`workspace_standard.rs`). One part and size is one document,
found again among the open ones. Everything is one undo step in the
product. "Make the holes fit" gives the holes the medium clearance
diameter, or the hole of the part itself (`Data::hole_to_make`: an insert, a
rivet), in their own documents, one undo step in each (`hole_width.rs`): a
Hole by its diameter, and a head too small for the screw with it; a circle in
the sketch of a pad or pocket by its dimension; any other round face, of an
imported solid too, by a Thickness on it. Each way is checked by the face it
leads to and undone if the part does not follow; a hole nothing changes, or a
tapped one, is named in the message.

One document stands behind all instances of a part, and constraints hold its
origin, not its faces. So another size *or kind* chosen in that document is an exchange
at all places.

## 7. In an analysis

A solid whose part is a screw of the library is told to `kangal-connect` as a
bolt (`Placed::is_bolt`), any other standard part but nuts and washers as
none: a parallel pin in two plates is not taken for one. Rivets, rivet nuts
and inserts are left to their shape. The reason of the
connection names the designation, the tightening torque and the preload its
class allows. The preload is not set by itself: that is a load the user
decides on. Connection offers it as a force, as what a property class allows,
or as the torque that gives it (`bolt_tightening.rs`), with the relations of
section 2; only the force is kept, the other two are read back from it.

A thread cut into the solid is read like a plain one
([connections.md](connections.md), "Bolts").

## 8. Own parts

The part files of a user or a firm are further rows of Standard Parts in a
product, in a group of their own and in every search. Options > Files names
their folder (`own_parts_folder`), and so does a row of the dialog; an
administrator can set and lock it for a whole firm.

- There is no index file. When the dialog opens, the front end reads the
  `.kpart` files in the folder and up to three folders below it, 500 at
  most (`FileRequest::OwnParts`, `Workspace::read_own_parts`). A file that has
  not changed keeps what was computed of it.
- A search looks for every word in the name, the properties (part number,
  description, nomenclature, definition, material, own ones) and the folder
  below the library's: folders are the key words.
- Pictures are drawn from the solids, a few at a time, so a long list opens
  at once and fills up.
- The part is seated as the library's are: its origin on the seat, Z away from
  it, held by the axis and the XY plane of its origin. The document is the
  file itself, shared by all instances, not a copy: a change of the file is a
  change of every product.
- Templates in these files are offered by Insert Template in every part
  ([feature-templates.md](feature-templates.md)).

Instances of the library's parts are named with the short name (`M8x35 ISO 4014.1`),
the designation is the part number ([product-tree.md](product-tree.md) section 3).

An own part has the one size its file has: it is not sized from the hole, and
washer, nut and "Make the holes fit" are not offered with it. A family of
sizes is a file for each size. A browser reads no folders and does not
show the group.

## 9. Springs, gears and pulleys

They have no table: their values are `Family::inputs`, and what follows is worked out.
A value that is no length has its unit (`Dimension::other`).

**Spring to pull** (wire `d`, middle diameter `D`, `n` coils, wound with the force `F0`,
half hooks): rate `R = G d^4 / (8 D^3 n)`, longer by `(F - F0) / R`, nothing below `F0`.
Stress in the hook `F (K 16 D / (pi d^3) + 4 / (pi d^2))` with
`K = (4 c^2 - c - 1) / (4 c (c - 1))`, `c = 2 r1 / d`; in the bend
`(4 c - 1) / (4 c - 4) 8 F D / (pi d^3)` with `c = 2 r2 / d` (Gopinath and Mayuram,
Machine Design II). The hook goes about the axis from the end of the bend, so
`r1^2 = (D / 2)^2 + r2^2`. How much `F0` can be wound in is not told: no open source.

**Spring to turn**: rate `E d^4 / (64 D n')` with `n' = n + (l1 + l2) / (3 pi D)` for
straight legs loaded at their ends; stress with the same `K` at `c = D / d`; the coils close
to `D n / (n + turn / 2 pi)`. On a pin friction makes it a little softer to turn, which is
not in the numbers.

Both are drawn with 1 % of air between the coils, so that these do not melt into one.

**Spur gear**: pitch diameter `m z`, tips `+ 2 m`, roots `- 2.5 m`, involute flanks of 20
degrees, no shift, no play, no round at the root. Teeth in touch
`(sqrt(ra1^2 - rb1^2) + sqrt(ra2^2 - rb2^2) - a sin 20) / (pi m cos 20)`. Below 18 teeth the
foot is undercut, which is said and not drawn. Plain it is a disc of the pitch diameter:
it weighs about as much and touches its mate without reaching into it. No load is
told.

**Toothed pulley**: pitch diameter `p z / pi`; outside smaller by twice the distance of the
pitch line, which depends on the belt. Always a plain disc.

Left out for want of two open sources: eye bolts other than M8 to M16, further unequal angles,
wing nuts, wood and self-tapping screws, housings, plain bushes, chain wheels, couplings,
guides, slotted aluminium, profiles of other countries but for one row of pipe.
