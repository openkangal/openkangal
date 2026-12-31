# Sheet metal

**Belongs here:** walls, bends, flanges, stamps, corners, the flat pattern. Order of bends and files for the cutter
stand in [making](making.md).

**Where:** `kangal-cmd-part` (`sheet_*`), `kangal-model/src/sheet_metal`, `kangal-kernel`; tests in
`kangal-commands/tests/sheet_metal`. Notes: [design](../design/README.md#sheet-metal-composites-standard-parts-manufacturing).

## The standard

| Of | What holds |
|---|---|
| Flat | Every shape made here can be laid flat, or the command refuses it. The flat length follows the stated rule of the bend |
| Rule of the part | Thickness, radius and factor are set once; a wall may differ and shows that it does |
| Folded and flat | Two looks at one part; a cut made in one is there in the other |
| Refusal | Says which wall or bend, and what is too short |
| Shop | Names, bend lines and directions reach the files with their layers |

## With every change

- [A new command](fitting-together.md#a-new-command).
- Folded, unfolded and folded again: the same volume and the same names of faces.
- Both sides of the sheet, mirrored, and with the largest and smallest radius.
- The flat file, the bend table and the drawing are looked at.

## Tests

`tests/sheet_metal/*`; `every_bend_has_its_die_and_its_force` in `kangal-make`. Lengths are held against the formula worked by hand.

## Who else is touched

Nesting, bend table, cost, drawings of the flat, thin studies that read the wall thickness.

## Judged here

- A flat length that differs from the shop's: first ask for their factor. The same factor and another length is weight 1.
- A stamp of one firm is a row in the punches of the person; a new sort of stamp is a kind in the command.
- No command here has a block yet. A new one says so or brings the first.
