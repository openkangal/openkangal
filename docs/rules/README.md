# How we work: the tree and the way of judging

A suggestion, a fault or a pull request arrives. These pages say where it belongs, what standard holds
there, how it is judged, and what has to go with the change. The [patterns](../patterns/README.md) say
what the code of a layer looks like; they are linked here and not repeated.

| Page | For |
|---|---|
| this one | The tree, and the rules that hold on every branch |
| [judging.md](judging.md) | How a thing that arrives is judged, step by step, and in which order work is done |
| [answers.md](answers.md) | What to tell the person, and the labels |
| [program-or-plugin.md](program-or-plugin.md) | Program, table, example, macro, plugin or no |
| [fitting-together.md](fitting-together.md) | What a new command, study, block, format, option or message needs, and the test behind each; what no test guards |
| [tests.md](tests.md) | **Tests**: what one must ask for, what to do when one fails, what runs when |
| [hardware.md](hardware.md) | **Fit for the hardware**: processor or graphics card, and that the person chooses |
| [people.md](people.md) | **Fit for people**: what a person may expect, limits of time, the trial by hand |
| [examples.md](examples.md) | Ten cases walked through |
| [lessons.md](lessons.md) | Thirty rules learned from our own faults |
| [updates.md](updates.md) | Updates and releases: what holds before 1.0.0 and what from then on; at every release these rules are judged themselves |

## The tree

```text
roots      geometry ── documents ── session, commands and window
branches   design     sketch, solids, surfaces, sheet metal, composites, assembly, drawing
           making     manufacture, cost, tool paths
           graphs     textures and voxels, Artisan, design graph
           analysis   every kind of study on one shared mesh
           things     materials and standard parts, files in and out
           reach      agents and macros, plugins, site and messages, guide
```

| Part of the tree | Page | Crates |
|---|---|---|
| Geometry | [geometry.md](geometry.md) | `kangal-geom`, `kangal-kernel`, `kangal-solve` |
| Documents and features | [documents.md](documents.md) | `kangal-model`, `kangal-vault` |
| Session, commands, window | [session-and-window.md](session-and-window.md) | `kangal-base`, `kangal-core`, `kangal-cmd-base`, `kangal-cmd-general`, `kangal-commands`, `kangal-app` |
| Sketch | [sketch.md](sketch.md) | `kangal-sketch`, `kangal-cmd-sketch` |
| Solids | [solids.md](solids.md) | `kangal-cmd-part` |
| Surfaces | [surfaces.md](surfaces.md) | `kangal-cmd-surface`, `kangal-form`, `kangal-cage` |
| Sheet metal | [sheet-metal.md](sheet-metal.md) | `kangal-cmd-part` (`sheet_*`) |
| Composites | [composites.md](composites.md) | `kangal-cmd-composite`, `kangal-composite`, `kangal-layup`, `kangal-wound` |
| Assembly and motion | [assembly.md](assembly.md) | `kangal-cmd-assembly`, `kangal-connect`, `kangal-motion` |
| Drawing | [drawing.md](drawing.md) | `kangal-cmd-drafting`, `kangal-drafting`, `kangal-notes` |
| Making | [making.md](making.md) | `kangal-cmd-make`, `kangal-make`, `kangal-paths` |
| Textures and voxels | [textures.md](textures.md) | `kangal-cmd-texture`, `kangal-implicit`, `kangal-mesh`, `kangal-voxel` |
| Artisan | [artisan.md](artisan.md) | `kangal-artisan`, `artisan_*` in `kangal-model` |
| Design graph | [design-graph.md](design-graph.md) | `kangal-cmd-graph`, `kangal-loop`, `kangal-optimize` |
| Analysis | [analysis.md](analysis.md) | `kangal-cmd-analysis`, `kangal-analysis`, one crate for each field of physics |
| Materials and standard parts | [materials-and-parts.md](materials-and-parts.md) | `kangal-matdata`, `kangal-standard` |
| Files in and out | [files.md](files.md) | `kangal-exchange` |
| Agents and macros | [agents-and-macros.md](agents-and-macros.md) | `kangal-mcp`, `kangal-macro`, `kangal-script`, `kangal-run` |
| Plugins | [plugins.md](plugins.md) | `kangal-plugin` |
| Site, update, messages | [site-and-messages.md](site-and-messages.md) | `kangal-net`, `kangal-update`, `site/` in `kangal-core` |
| Guide and help | [guide.md](guide.md) | `docs/guide`, `help/` of each command crate, `tools/guide.py` |

A thing belongs to the **lowest** part of the tree where its cause lies, not to the window where it was
seen. A fault in a drawing view that comes from a wrong edge of the body is a fault of the geometry.

## Rules of the trunk: they hold on every branch

1. **A clear refusal is better than a wrong result**, and a refusal says in words what is in the way, with
   the number and its unit.
2. **Behaviour stands below the window.** What only the window can do, no script, agent or test can reach.
3. **One thing has one owner and one way.** A second user moves it to a shared place; nobody copies it.
4. **An ability is a command of its workbench first.** Blocks, agents and macros use the command's operation.
5. **Nothing entered is lost without a word**: typed text, picks, results, files.
6. **What works stays.** A change that makes one thing better is held against the others that use it.
7. **The class is repaired, not the case**, and the test covers the siblings.
8. **Everything needed for the work is in it:** test, help, note, words, icon. See
   [fitting-together.md](fitting-together.md).
9. **Only our own work**, from open literature or our own thinking ([VISION.md](../VISION.md)).
10. **A decision stands as a short comment, with its reason, right above the code it concerns.**
11. **The person says where a long computation runs**; the program advises and gives its reason. See [hardware.md](hardware.md).

What a person may expect of every command ([more, and how it is tried](people.md)): its dialog opens at once with boxes for what it needs; what was
selected before is already in the box; an empty box is no error until OK; numbers take units and formulas;
the result is shown before OK; OK is one undo step; Cancel leaves nothing behind; while something long
runs, the window goes on and can be told to stop.

**Something arrived?** Begin at [judging.md](judging.md).
