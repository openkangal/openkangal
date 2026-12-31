# Which trade has a workbench of its own

A person who opens a workbench sees at 1280 points the tools used most, each with its button; what is special stands under its own
name in the workbench menu. Code: `crates/kangal-commands/src/modules/workplaces.rs` (the table), `crates/kangal-core/src/registry/moves.rs`,
`crates/kangal-core/src/insert_menu.rs`.

## The order

| Workbench | Groups |
|---|---|
| Part Design | SKETCH, REFERENCE, CREATE, MODIFY, SURFACE-BASED, TRANSFORM, BODIES, INSPECT |
| PIPES AND FRAMES | SKETCH, REFERENCE, PIPES AND CABLES (Tube, Pipe Run, Hose, Cable Bundle), FRAMES (Bar Frame) |
| MACHINE PARTS | SKETCH, REFERENCE, WHEELS AND CASINGS (Bladed Wheel, Volute, Stages), ELECTRICAL (Machine Layout, Choke or Transformer, Antenna), OPTICS (Lens) |
| Manufacturing | CHECK, MOULDS (Mould Halves, Mould Holes), the groups for sheets, printing, cost and shop |
| CNC Programs | SHOP, Tool Paths |

The other workbenches are as they were.

## Decisions

- A workbench of a trade is a tab of Part Design with a row of its own in the workbench menu, as Sheet Metal is: it works on the same
  part, and nothing is opened or closed on the way there.
- The commands keep their ids. Macros, shortcuts, scripts and the agent interface do not see the move.
- The modules go on saying where a command stands among its own; one table, registered last, moves groups. A command that a module
  adds to a moved group comes along.
- One Analysis stays. Its groups for one kind of study follow the open study instead ([study-kinds.md](study-kinds.md)).
- Tool search tells where a tool is with the name of the row in the workbench menu, so it leads there.
- The Insert menu has the groups of the ribbon first, then a sub-menu for each other workbench of the document, in the order of the
  workbench menu. One list of all of them did not fit on a screen.

`workplaces_tests.rs` goes over every command and looks for it in a workbench, a bar or a menu. A command that is started only by
something else is named there with the reason.
