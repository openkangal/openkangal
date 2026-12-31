# Wires of the canvases

The study map ([study-map.md](study-map.md)), the design graph ([design-loop.md](design-loop.md)) and the Artisan canvas
([artisan-core.md](artisan-core.md) section 11) draw boxes joined by wires. How a wire runs is worked out in one place for all three:
`kangal-app/src/node_canvas/route/`. Each canvas says only where its boxes and dots are.

## What a reader can rely on

- No wire runs behind or through a box, neither one it joins nor another. The only exception is a dot that is itself covered by
  another box: there the wire comes out from under that box.
- The words over and under a block (what it is of, how its value went) are part of its box: no wire runs through them. Words too long
  for the block are cut at their beginning; its tooltip has all of them.
- A wire leaves its output to the right and comes in from the left. One that runs back goes round the boxes and has an arrow on the
  piece that runs back. In the study map, where inputs have no dot, each wire ends in an arrow.
- All that leaves one output is one trunk. Where it splits stands a dot. A crossing without a dot is no joint.
- Wires of different outputs side by side keep a gap of 7 units; where the room between two boxes is too narrow for all, half of it or
  a quarter.
- Wires keep 14 units from boxes, 7 at least after they were put side by side; between boxes that stand closer, what there is.

## How

Everything is in units of the canvas. Moving and zooming the view changes no way.

1. **One net at a time** (`search.rs`). A net is an output with all its inputs. The nearest input is led first; each further way counts
   only what is new of it, so it follows the trunk as long as that is shorter, and it is charged for coming upon its own trunk again. A
   straight line, one step, and a lane beside a box are tried, the cheapest free one is taken. A corner costs 10 units of way.
2. **A search between the boxes** (`detour.rs`), on the lines along their sides, where none of these fits or the way goes far round.
   It aims at the end, so little beside the way is looked at.
   It looks at the boxes near both ends first. A way always exists as long as boxes do not close a ring.
   Where the two ends stand close together, only the first and last piece of the way get shorter; the wire keeps its
   distance from all other boxes.
3. **Side by side** (`lanes.rs`). Pieces of several nets on one line are spread to both sides of it, in the order in which they nest
   and do not cross, each within the room to the next box. First and last pieces stay: they are at the height of their dots.
4. **Bends** (`shape.rs`) are rounded, but for the corner where a trunk splits: there stands the dot.
   A bend beside the corner of a box is made smaller, so that it does not cut that corner.

`Wiring::update` gets all boxes and nets, on the study map only when the map or a dragged card changed. It keeps the ways of a net whose ends stand where they did and that has no
box on its way or near it that moved, came or went. Steps 1 and 2 run only for the others, step 3 for all when anything changed.

**How long it may take** (`effort.rs`). Ways are looked for while a frame is drawn. Step 2 has 60 000 places to look at in a frame in
which something moved, for all wires together. Where that is not enough, the wires left over have a simple way for the moment and are
looked for in the next frame, with twice as much as long as nothing moves, up to 960 000. So a drag stays fluent among many boxes, and
the right ways are there a few frames after it ends.

**Far out.** Something can be put a million units from the middle ([study-map.md](study-map.md)). Ways are looked for within twice
that; a box or a dot farther out counts as standing at that edge. One that is no number has no wire.

**Names.** The result a wire carries is named on it (`study_map/names.rs`): over the middle of its longest level piece, and where a card
covers that, at another place on the wire, under it, or on more lines. Names are painted after the cards: one without any free place
stands over them, never behind.

The wire that is being dragged is a plain curve over the boxes until it is let go.

## Forks

In the model an output can be named by any number of wires, and a study's result by any number of inputs. On the canvas a drag off a
wire is the same as one from its dot, the ways share a trunk, and a branch is cut by itself. Where a click meets a common piece the
menu names each branch.

## Columns

`kangal-artisan/src/columns.rs` puts boxes in columns: each right of all that feed it, so that no wire runs back unless the wires make a
circle, and within a column at the height of its neighbours, which leaves few crossings. Arrange on the study map and Arrange by Wires
on the other two canvases use it. A feedback wire of a design graph is left out: it has to run back.

## Tests

`route/tests.rs`: sixty arrangements by chance, close and wide, in which no wire meets a box; the lanes of wires that run back; the
trunk and its splits; that a moved box among 400 leaves the ways far from it untouched; boxes over each other and places that are no
numbers, or the largest there are; that a search ends when its effort does and all wires come to rest. In the window `app_canvas_wires_tests.rs`, `app_study_map_tests.rs` and `app_design_graph_tests.rs`: forks off a dot and off a
wire, a branch cut alone, undo. Pictures: `study_map`, `study_map_branches`, `study_map_way_back`, `design_graph`,
`artisan_wheel_canvas`.
