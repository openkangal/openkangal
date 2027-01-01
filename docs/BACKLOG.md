# Backlog

What is open in OpenKangal, by subject: things that are missing, wrong or slow. What a user should
know of the faults, with the way round, stands in the [known faults](KNOWN-FAULTS.md). What the
program can do today stands in [TOOLS.md](TOOLS.md), where it goes in the
[roadmap](ROADMAP.md), what has changed in the [changelog](../CHANGELOG.md).

**How to take something**

1. Read [AGENTS.md](../AGENTS.md); it says where things are and what to read for which task.
2. Look the command up in [TOOLS.md](TOOLS.md). A point here may have been closed since.
3. Open an issue and say what you want to do and how. For anything larger than S, wait for an
   answer before you write much code.
4. When the work is merged, its point leaves this list.

**How to read it.** Within a group the most valuable points come first. The size is a rough
guess: **S** is a small change in one place, **M** a piece of work with its own design and
tests, **L** a large one, often with new geometry or a new solver. Names in `code` are crates
under `crates/`; links lead to the design note that says more. Many notes also have a section
on limits, with smaller points than those listed here.

## Next in design and making

The first part of each of these is in the program. What is left stands here, in the order it is planned.

- **Middle sizes as a state of the part** (M, `kangal-model`, [middle sizes](design/middle-sizes.md)). Today
  it is a copy that does not follow the part.
- **A view that stays fluent within a time** (L, `kangal-app`, [large products](design/large-products.md)).
  Leaving out what is smaller than two pixels while the view moves is there, off at first; choosing by size
  until the time is used up is not. The view without a graphics card draws everything.
- **Lines of equal height in a drawing** (S, `kangal-drafting`, [judging skins](design/judge-skins.md)).
- **Edges prepared for a weld** (M, `kangal-kernel`, [welds](design/welds.md)). Round roots (J and U), curved
  edges, and the cut list that knows of them.
- **Stamps pressed part way** (S, `kangal-kernel`, [stamps](design/sheetmetal-stamps.md)) as signs in the cut
  file.
- **One set of rules for many parts** (M, `kangal-model`, [check list](design/check-list.md)). All Checks asks
  the checks each part holds; a set of a firm that is kept once does not exist.
- **A layup taken over to another skin**, such as that of the mould (M, `kangal-composite`,
  [composites](design/composites.md)). The mirrored one is there.
- **Cable bundles on a board of a given size** (M, `kangal-cable`, [cable bundles](design/cable-bundles.md)).
  Turned and folded runs, clamps that slide. Laid flat with round corners they are.
- **One program from more kinds of paths** (L, `kangal-paths`, [tool paths](design/tool-paths.md)). Paths over
  a form and on a lathe, and raw pieces that are no box.
- **Find Sizes** (M, `kangal-optimize`, [find sizes](design/find-sizes.md)). More than four sizes, counts and
  choices, several starts, the volume inside a hollow body.
- **Runs that find their way** (L, `kangal-pipe`, [pipes](design/pipes.md)). Pipe Run lays pipes, ducts and
  trays along your corners and lists holders. Tees, drawn supports and a way round obstacles are missing, for
  cables too.
- **A way out for parts one after the other** (L, `kangal-model`, [way out](design/way-out.md)). The parts of
  a step come out as one stiff body. Not finding a way is no proof that there is none.
- **Tools corrected in rounds** (L, `kangal-analysis`, [printing](design/additive.md), [sheet
  forming](design/sheet-forming.md)). Bend Against Warping takes one step for a mould; a part that was
  measured cannot be given to it.
- **Follow a Program on more machines** (L, `kangal-paths`, [tool paths](design/tool-paths.md)). Tables and
  heads that turn, several zeros, the shape of the machine.
- **Touch Program for more kinds of control** (M, `kangal-paths`, [touch program](design/touch-program.md)).
  One kind is written; the way of the ball is not looked at against the part.

## Held against our own rules

What the program and its papers did not keep of the [rules](rules/README.md) when they were written, the heaviest first.

- **Whole stages of rows of blades** (M, `kangal-analysis`, [blade passage](design/blade-passage.md)). The next row now gets all the
  swirl, and Results warns when the moments do not balance; two tests of whole stages are still switched off.
- **No trial by a person on record** (M, [people](rules/people.md)). Tests press buttons like a person for about a dozen whole parts and
  products, but neither the papers nor the log tell of a command tried by somebody who did not write it. Begin with the everyday jobs of the release.
- **The list of licences and the tables of the guide fall behind** (S, `tools/third_party.py`, `tools/guide.py`). They are written again
  by hand before a release. Let a test run their `--check`.
- **This backlog is behind the program** (S). At least these look built: openings across a bend, stamps, rolled walls, a
  solid read as sheet, DXF into a sketch, full numbers for macros, filling a mould, a size for each instance; and tool paths, stamps
  and rolled walls in the table at the end. Hold each row against [TOOLS.md](TOOLS.md).
- **The person chooses where a study computes** (M, `kangal-cmd-analysis`, `kangal-core`, `kangal-card`, [hardware](rules/hardware.md)).
  Today one option for all studies stands in Tools > Options, and "automatic" decides by itself. Wanted: the choice at the study, beside
  Compute, with our proposal, its reason and the time expected; kept for the next time; the same row for agents and macros.
- **Proposals for the card by shape and field, measured** (S, `kangal-card/tests/times.rs`). Automatic waits for 400,000 unknowns, though a thin plate
  gains much from 125,000 on; heat and large flows were never measured on a quiet computer.
- **Waves over time on the graphics card** (L, `kangal-pulse`, `kangal-card`), then the other steps of a flow.
- **No start with factory settings** (S, `kangal-app`, [updates](rules/updates.md#what-each-version-still-gets)). A report asks for it, but it
  takes several steps: *Reset to defaults* covers the options, *Standard Layout* the ribbon and bars; shortcuts, places of windows and plugins have their own ways.
  Wanted: an argument `--factory-settings` and an entry beside *Report a Problem* that start once without reading or writing the preferences (`prefs.rs` has
  a store in memory for the tests) and without plugins. The report from the program should say so, and ask in which version it last worked.
- **Older formats are not read** (L, `kangal-model`, `xtask`, [updates](rules/updates.md)). To be there before 1.0.0; until then an older
  file may be refused. Also members an older program does not know: below the upper levels it drops them.
- **Papers that contradict each other** (S, `docs`). Two decisions have the number 0012, one with two lines of status; four
  formats say in front that only a newer version is refused and at the end any other; the registry note names a test that is not there;
  [VISION.md](VISION.md) promises what ADR-0008 does not.
- **Modelling commands without a block** (L, `kangal-model`, `kangal-cmd-texture`, [coverage](design/artisan-coverage.md)). About 70:
  all of sheet metal, layups, move and replace face, tritangent fillet, thread, weld edge, combine, develop, the free-form tools, tubes and
  pipes, wheels, moulds. The coverage note lists two groups only. First the list "block, or why not".
- **Answers that hang on the clock** (M, `kangal-model`: clash, shape comparison, taking apart). Six time limits decide what stays open.
  It is told, but a busy computer leaves more open. Count work instead.
- **Blocks without a test** (M, `kangal-artisan`, `kangal-model`). About 30 of 247 types of blocks appear in no test, among them revolve,
  sweep, mirror, variable fillet and four fields; the comparison of block and command takes a sample. The help of no block names a test.
- **Tools for one trade** (M). Motor, choke and antenna makers, lenses, and the engine half of *Stages* with its template of a design
  graph: [program or plugin](rules/program-or-plugin.md) says plugin for most. The owner decides; nothing is moved before.
- **Commands of studies no test names** (M, `kangal-commands`). 62, most of them loads of networks, mechanisms, forming and particles.
  Some are reached through lists of forms. Look which are never set and computed.
- **Fitness for people that no test sees** (M, `kangal-app`). Texts cut off, dialogs at a small size or a large scaling, order of Tab, colour without a
  sign, Stop for each long command, the time of a frame.
- **Large files** (L). 88 files have over 1000 lines, where the brief says to split; a crowd stands just below 1500, where the check begins.
- **Texts written in the window** (S, `kangal-app`). A handful: *Results* over a wide table, groups and one refusal of the Artisan
  canvas, the name of a kind of file. They belong in the text tables.
- **Commands without a design note** (S). 52: 24 of the sketcher and 28 general ones. One note for the plain drawing
  tools and one for files and selection would do.
- **Aims without a recipe** (M, `kangal-mcp`, `docs/guide/agents.md`). 10 of 27: measure, composite, motion, life, sound, electric, shape,
  process, vault, window. Workbenches without one stand in `tests/seen_by_agents.rs`.
- **Dead or waiting code** (S). Loads of a mechanism for a static case (`forms/mechanism/handed.rs`) and one function of the fillet law; the
  parts of `kangal-simulation` nobody calls. Use them or take them out.
- **A command crate that leans on another** (S, `kangal-cmd-graph` on `kangal-cmd-analysis`). Against the pattern: move what both need, or
  write the exception down.
- **Commands that do nearly the same** (S). *Edge Fillet* of a body and of a surface, *New Drawing* in two places, two *Rename*, two
  *Reorder*, *Fixed Part* of a mechanism and *Fix* of a component. See whether one with a choice serves better.

## Kernel robustness

A refused operation is better than a broken solid, but each refusal stops somebody's work.

- **Lofted blades are united slowly** (M, `kangal-geom`). A pair of blades that overlap at the hub takes 35 to 50 s,
  most of it in the deep check of the surface pairs.
- **Cuts very close to a line where two faces touch** (L, `kangal-geom`,
  [booleans](design/booleans.md)). A plane between a thousandth and a millimetre from the line
  where a flat face runs smoothly into a round one can fail. The ignored test in
  `boolean/tests_near_line.rs` shows it.
- **Surfaces that nearly touch along a long way** (L, `kangal-geom`,
  [intersections](design/intersections.md)). Tracing the intersection gives up, and gaps of
  about ten times the tolerance are refused. Users meet it with bearing seats and with faces
  that are almost flush.
- **Cuts through imported free-form solids** (L, `kangal-geom`). Some planes and holes are refused,
  for example a plane that runs almost along a thin nose.
- **Uniting halves that are tangent along a curve** (L, `kangal-geom`,
  [fillet options](design/fillet-options.md)). A body cut across a conic or curvature-continuous
  fillet cannot be put together again. Therefore a draft with a parting element across such a
  fillet is refused.
- **Two tubes end to end, slightly out of line** (M, `kangal-geom`). Two tubes of the same radius
  whose directions differ by a ten-thousandth of a radian are not united. Exactly in line they
  are, but slowly.
- **Extruded splines against other faces** (L, `kangal-geom`, [spline](design/spline.md)). Some
  pairs with oblique planes, cones, spheres and tori are refused, as is an extruded spline face
  that lies partly on another face.
- **Partly overlapping flush faces** (M, `kangal-geom`, [rib and slot](design/rib_slot.md)). The cap
  of a rib that is flush with a part of a face may be refused.
- **A pipe that touches the rim of another body from inside** is refused (S, `kangal-kernel`,
  [long operations](design/long-operations.md)).
- **Lofts that turn** (M, `kangal-kernel`, `loft`). A quarter turn over the height of a tower is
  refused as twisted, though the shape is sound.
- **Offsets of sweeps with a kink** (M, `kangal-kernel`,
  [surface fitting](design/surface-fitting.md)). A sweep whose pieces do not meet smoothly has no
  offset, so Shell and Thickness refuse it.
- **A test for crossing tools that stay inside** (S, `kangal-kernel`, `fillet/tests_reach.rs`). The
  boolean of two rounds that cross in a thin web has no test in which the shapes are possible.
- **A straight tube and a bend of the same radius** (M, `kangal-geom`). They touch along a circle and are not
  united.
- **Corners of fillets with radii of their own** (L, `kangal-kernel`). On curved faces, or where the small
  fillet leans over the face of two larger ones, the corner is closed by a patch that cuts deeper than the
  ball would.
- **Sizes that differ by a millionth to a hundred-thousandth of a millimetre** (M, `kangal-geom`). Such bodies
  are refused. So is a hole that touches a ball from inside.
- **Open meshes after some thirty cuts** (M, `kangal-kernel`). Rare; the solid is right, its triangles have a
  gap.
- **Thick Surface at corners along free-form edges** (M, `kangal-kernel`), and walls square to a trimmed rim.

## Speed

Times are from single computers and older builds. Measure first; the timing tests are in
`crates/kangal-commands/tests/timings`.

- **Shells of free-form bodies** (L, `kangal-kernel`, [shell](design/shell.md)). Half a minute to
  some minutes on a housing with many blended faces, and some are refused only at the end. Most
  of the time goes into subtracting the cavity and into the deep check of the solid.
- **Drawing views and clash checks of surfaced parts** (L, `kangal-drafting`, `kangal-model`,
  [large documents](design/large-documents.md)). Views of a part with many free-form faces take
  minutes; so do single pairs in Clash.
- **Triangles of large spline skins** (M, `kangal-kernel`). Several seconds for one long skin, felt
  at every change.
- **Helical grooves and modelled threads** (M, `kangal-kernel`). About two seconds a groove;
  Shell and Draft on a threaded body are slow.
- **Fillet corners** (M, `kangal-kernel`, [fillet setback](design/fillet-setback.md)). A part with
  eight corners of three fillets takes 5 to 10 seconds.
- **Pipes and unions along long splines** (M, `kangal-kernel`). A bundle of cables grew more than in
  proportion to the number of wires. A repair is in; it needs measuring and probably more.
- **Unions with a bladed wheel** (M, `kangal-geom`). Many faces against few: the work should grow
  with the faces that are touched, not with all of them. Measure Inertia of such a body also
  integrates every free-form face.
- **Faces with 60 to 100 holes, patterns with hundreds of copies** (M, `kangal-geom`). One to five
  seconds for each change.
- **First opening of a part with many free-form blades** when it holds no stored geometry (M,
  `kangal-model`, [kept geometry](design/kept-geometry.md)). It takes minutes.
- **Opening a product** (M, `kangal-core`, [large documents](design/large-documents.md)). Instances
  of one part are still built one by one.
- **Sketches with about 60 points** (M, `kangal-sketch`, `kangal-mcp`). Drawing one through the agent
  interface has taken more than a minute. Find out where.
- **Textures at full quality** (M, `kangal-implicit`, `kangal-mesh`). OK of a texture on a large part
  takes much longer than its preview; the last steps run on one thread.
- **Visibility of long threads in the view** (S, `kangal-app`). It is tested again in every frame,
  piece by piece; keep it until the view moves.
- **Triangles of tiny rounds** (M, `kangal-kernel`). Fillets of 1 mm take nearly half of all triangles of a
  machine part. A lower limit for the step needs a comparison of volumes before and after.
- **Clash of a whole product on a busy computer** (M, `kangal-model`). A pair of a large casing and a bladed
  ring can stay undecided.

## Dress-ups

- **Fillet along a rim where the faces change smoothly on both sides** (L, `kangal-kernel`,
  [general fillets](design/fillet-general.md)). The bottom rim of a bottle, or a spout that meets
  a body with rounded corners, is refused with that reason. An acceptance test in `kangal-app`
  waits for it.
- **Fillets that run into something** (L, `kangal-kernel`, [fillet corners](design/fillet-corners.md)).
  Refused are: a fillet beside a boss closer than its radius; a small fillet that runs out on
  a larger one; fillets of different sizes that meet in a mitre; two fillets that overlap on a
  face.
- **Corners with rounds and hollows together** (L, `kangal-kernel`,
  [fillet corners](design/fillet-corners.md)). More mixtures of convex and concave edges at one
  vertex, corners at earlier fillets of another radius, and part of the loop round the foot of a
  boss.
- **Chamfers at difficult places** (L, `kangal-kernel`, [chamfer](design/chamfer.md)). Concave corners
  at a root, edges that end on a cone, sphere or torus, corners of more than three faces, edges
  to keep.
- **Draft of more kinds of faces** (L, `kangal-kernel`, [draft angle](design/draft_angle.md)).
  Free-form faces, and cylinders or cones that do not stand along the pulling direction, are
  refused. A curved neutral or limiting face cannot be used. The pulling arrow cannot be clicked.
  Two-sided drafts are not fitted to meet at the parting line.
- **Shell of difficult bodies** (L, `kangal-kernel`, [shell](design/shell.md)). A wall thicker than
  the round beside it, and removed faces that run smoothly into faces that stay.
- **Face-Face and Tritangent Fillets** (M, `kangal-kernel`,
  [tritangent fillet](design/fillet-tritangent.md), [options](design/fillet-options.md)).
  Tritangent takes parallel flat ribs, not ribs that get thinner nor curved walls. Face-Face has
  no hold lines on both sides and no limits.
- **Remove Face and Replace Face beside free-form faces** (L, `kangal-kernel`,
  [remove face](design/remove-face.md)). Remove Face refuses such neighbours and does not find a
  whole boss from one click. Replace Face does not extend a surface that is too small.
- **Shapes that were removed cannot be picked again** (M, `kangal-core`,
  [remove face](design/remove-face.md)). While Remove Face or Shell is edited, the view shows the
  body with the feature applied. Show its input instead.
- **Preview while editing an early fillet or chamfer** (M, `kangal-core`). It leaves out the features
  that come later.
- **The foot of slanted webs and ribs** (M, `kangal-kernel`, `fillet`), and the rim of a loft from a square to
  a circle, are refused.
- **Ridges between unlike rounds** (M, `kangal-kernel`, [fillet corners](design/fillet-corners.md)). Two
  rounds over a narrow web meet in a ridge only when they are alike.

## Solids

- **Several faces as one limit** (L, `kangal-kernel`, [up-to limits](design/up-to-limits.md)). Up to
  next works on a stepped floor in many cases, but Up to last and an offset are refused there, as
  is a hole whose circle meets several faces.
- **Free-form faces as limits** of Pad, Pocket, Shaft and Hole (L, `kangal-kernel`,
  [up to surface](design/up-to-surface.md)). They are refused today, also for a sketch plane
  tangent to an extruded spline.
- **Multi-sections Solid** (M, `kangal-kernel`, [multi sections](design/multi_sections.md)).
  Couplings by picked points, a closing point chosen by a click, smoothing.
- **Multi-Pad and Multi-Pocket** (M, `kangal-cmd-part`, [multi pad](design/multi-pad.md)). Limits up
  to a face, thickness and draft for each region.
- **Negative material** in Assemble (M, `kangal-model`). A body holds positive material only.
- **Sketches and features moved into a new body** in one step (M, `kangal-model`), and a body inside a
  geometrical set.
- **Geometrical sets** (L, `kangal-model`, [features](design/features.md)). Ordered sets, in which
  the order counts; moving a set into another one in the tree.
- **Axis systems** (S, `kangal-model`). Left-handed systems and "set as current".
- **Union Trim** with faces to keep and to remove chosen together (M, `kangal-kernel`).
- **Ribs and slots** (M, `kangal-kernel`, [rib and slot](design/rib_slot.md)). A path taken from the edge
  between two curved faces is refused, and Merge ends leaves an end that lies partly in material as it is.
- **Stiffeners** (M, `kangal-kernel`, [stiffener](design/stiffener.md)). Splines, ellipses and circles in the
  profile are refused; a patterned copy is not fitted to the material at its new place.
- **Threads** (M, `kangal-standard`, [thread table](design/thread-table.md)). The modelled shape of a thread
  in a hole, tables read from a file, taper pipe threads held against their gauge lengths.
- **Patterns** (M, `kangal-model`, [part options](design/part-options.md)). Dress-ups as pattern objects where
  an edge is split at a copy; copies that lie idle among overlapping pads are not told.
- **Single areas of a sketch** picked for a Pad (M, `kangal-cmd-part`).

## Sketcher

- **Corners on splines** (M, `kangal-sketch`, [spline](design/spline.md)). Corner and
  Chamfer along spline edges.
- **Infinite lines are 200 m long** (S, `kangal-sketch`,
  [infinite line](design/sketch-infinite-line.md)). A larger part would see their ends, and a trimmed one
  is measured as such a line.
- **Measure 3D geometry from inside a sketch** (S, `kangal-cmd-general`, [measure](design/measure.md)).
  Only the curves of the sketch are offered.
- **Writing on a face with one command** (M, `kangal-cmd-part`, [sketch text](design/sketch-text.md)).
  Text in a sketch and a Pad do it in two steps today. Pairs of letters keep the plain distance of
  the font, and scripts that join their letters are not shaped.
- **A picture under the sketch** (S, `kangal-sketch`), and formulas kept with a curve made from them.
- **Layers of a DXF file** chosen before it comes into a sketch (S, `kangal-exchange`).

## Surfaces and curves

- **Healing that bends surfaces** (M, `kangal-kernel`, [join](design/join.md)). Trimmed free-form faces
  are filled at the gap, not moved to each other. T-junctions stay open.
- **Fillets and drafts across free-form faces** (L, `kangal-kernel`,
  [free-form faces](design/nurbs-face.md)). Fillets need more tests there; drafts are missing.
- **Joins with three faces on one edge** (L, `kangal-kernel`, [join](design/join.md)). They are
  refused. Groups of faces that count as one are missing too.
- **Trim a surface with a curve** (M, `kangal-kernel`,
  [cutting tools](design/cutting-tools.md)). Only surfaces trim surfaces.
- **Close Surface meets its cap with a crease** (S, `kangal-kernel`). A cap tangent to the sheet
  should be possible.
- **Multi-sections Surface** (M, `kangal-kernel`). Tangent supports at the inner sections, not only at
  the ends.
- **A surface through a table of rows and columns** of points (M, `kangal-model`,
  [table curve](design/table-curve.md)). Curves from a table exist.
- **Projection with all solutions** (S, `kangal-cmd-surface`, [wireframe](design/wireframe.md)). Only
  the nearest one is given.
- **Axis To Axis and Affinity for surfaces**; Affinity of curved faces across their axis (M,
  `kangal-kernel`, [axis to axis](design/axis-to-axis-affinity.md)).
- **Control-point surfaces** (M, `kangal-form`, [free-form](design/freeform-core.md)). Matching onto trimmed
  or rational surfaces, and Rebuild that does not fit the whole surface for a trimmed face.
- **Develop** (M, `kangal-kernel`). A choice of the seam, and flat pieces beside bent ones.

## Assembly and motion

- **Contacts are not conflicts** (S, assembly, *Clash*). The window writes "Conflicts 71" for 71 places where parts only touch, as a bearing in its seat does.
  Count clashes, contacts and gaps apart.
- **False alarms when a product opens in the window** (S, `kangal-core`, assembly). A product of 48 parts and 39 constraints told "Coincidence.2: an element
  it refers to is gone", another time "18 features failed", though no constraint was broken and without a window it opens clean. Likely the constraints are
  looked at before all parts have their shape.
- **A mechanism with gears moves slowly** (M, `kangal-core`, kinematics). Eight pairs of gears in 48 parts take some 8 seconds for each position, so the
  motion cannot be watched. Bodies that only turn should not be computed again.
- **The value of a drive as text** (S, kinematics). `f_kin_value` refuses "37 deg" and takes the bare number; every other row of an angle takes both.
- **Record a motion** as a picture sequence or video (M, `kangal-app`).
- **Flexible sub-assemblies more than one level deep** (M, `kangal-core`,
  [assembly](design/assembly.md)). What lies deeper stays rigid.
- **Colour of an instance** (S, `kangal-cmd-assembly`,
  [assembly structure](design/assembly-structure.md)). It is stored, but no command sets it and
  STEP does not write it.
- **Replace Component** with constraints matched by hand where names differ (M, `kangal-core`).
- **Loading by itself** (M, `kangal-core`, [large products](design/large-products.md)). A check does not load
  the parts it needs, and nothing is unloaded when memory runs low.
- **Pockets through several parts** of a product (M, `kangal-model`). Holes go through several, pockets do
  not.
- **Sectioning** (M, `kangal-cmd-assembly`, [assembly](design/assembly.md)). A box of six planes; an exploded
  view in a drawing.
- **Clash report with pictures** (S, `kangal-cmd-assembly`, [clash](design/clash.md)).
- **Joints on curves** (M, `kangal-motion`, [kinematics](design/kinematics.md)). Their forces, a tensioner
  that moves, and the envelope of an edge.
- **Welds** (M, `kangal-model`, [welds](design/welds.md)). Welds between bodies of one part, plug and spot
  welds. With Another density typed for parts, Measure Inertia leaves out the weld between them.
- **Tolerance Chain kept in the product** (S, `kangal-model`). It is a window today.
- **Copies of a sub-product and of parts in joints** by Symmetry and by a pattern along a curve (M,
  `kangal-model`).

## Drawings

- **What was selected is lost after an update** (S, `kangal-core`). Only notes stay selected; views,
  dimensions and tables should too. Decide first whether a command then takes a selection
  the user did not make.
- **Dimensions between two views** (M, `kangal-drafting`, [drafting](design/drafting.md)). A dimension
  belongs to one view.
- **Trim, break, corner and pattern of lines drawn on the sheet** (M, `kangal-cmd-drafting`). Only
  Line, Circle and Arc exist.
- **Detail sheets with symbols to place many times** (L, `kangal-drafting`).
- **Other drawing standards** (M, `kangal-drafting`). ISO is the only one.
- **A revolved section laid over its view**, and one opening shown in two views at once (M,
  `kangal-drafting`, [drawing views](design/drawing-views.md)).
- **Texts** (M, `kangal-drafting`). Bold and italic, a second leader, notes changed many at
  once, text templates.
- **Tolerances** (S, `kangal-drafting`). Projected zone and free state.
- **PDF letters of Arabic, Hebrew and East Asia** (M, `kangal-exchange`). The font that is embedded has Latin, Greek and
  Cyrillic; other letters vanish without a word.
- **Tables** (S, `kangal-cmd-drafting`). Split a long table; the saw list on a drawing.
- **DXF of a drawing** (S, `kangal-exchange`). Angles, chamfers, chains and limits are drawn as lines, not as
  dimensions.
- **General tolerances looked up**, named styles of dimensions, fractions of an inch (M, `kangal-drafting`).
- **True lengths in isometric views** (M, `kangal-drafting`). Untrue dimensions are refused there.

More refinements by command: [product and drawing options](design/product-drawing-options.md).
- **Views of a part shown flat** (S, `kangal-core`). While a sheet part is shown unfolded, its drawing views read as out of date. Take the
  folded solid always.

## Sheet metal

- **Flanges on curved edges and with a drawn profile** (L, `kangal-kernel`).
- **Flat lengths against measured bends** (S, tests). They follow the usual formula; compare them with
  measured parts.
- **Hoppers**, and openings in cones and transitions (L, `kangal-kernel`).
- **Fold lines of a transition in the bend table** (S, `kangal-make`), and a layer of the cut file for
  engraved marks.
- **Rolling direction** in the checks of bends (S, `kangal-make`).
- **Patterns of flanges**, and corners beside arcs (M, `kangal-kernel`).
- **Bent tubes** (M, `kangal-make`). Flattening, wrinkles, the mandrel and springback are not reckoned.
- **Skins that are slightly saddled** laid flat with the stretch told (L, `kangal-kernel`).

## Composites

- **Resin wedges where plies end** (M, `kangal-composite`, [composites](design/composites.md)). The
  solid steps down without them.
- **Groups and sequences of plies**, contours that limit a ply (M, `kangal-cmd-composite`).
- **Draping that shears least** (M, `kangal-composite`). The cloth is laid from a point; the second usual
  way, darts proposed at the limit, and tension in the cloth are missing.
- **Thickness of plies in the material library** (S, `kangal-matdata`). It has to be typed.
- **Layups over several faces** that go on smoothly, or that close round (M, `kangal-composite`).
- **Free fields and seams in the file of a layup** (S, `kangal-cmd-composite`).
- **Winding** (M, `kangal-wound`). Paths held by friction, and stress during the cure.

## Generated shapes and graphs

- **Convert to Solid of some textured plates misses its tolerance** (M, `kangal-mesh`,
  [implicit bodies](design/implicit-core.md)). A plate with fillets came out 0.58 mm off at a limit
  of 0.5 mm; a few folds stay in flat faces. Two tests wait for it.
- **Freely shaped regions as smooth surfaces** (L, `kangal-mesh`, `kangal-kernel`). Convert to Solid keeps
  them as facets. Patches fitted to them would make optimised shapes editable.
- **Cells that follow the faces** of a part (L, `kangal-implicit`). A cell size may change from place
  to place, but the cells do not turn with a curved skin.
- **Results of studies in graphs of a part** (L, `kangal-artisan`,
  [graphs](design/artisan-core.md)). Blocks that read a field of an analysis, not only numbers in
  a Design Graph.
- **Grid cells cut at the border of a face** (M, `kangal-artisan`). They come out whole or not at all.
- **Edges chosen by convexity** (S, `kangal-artisan`,
  [block coverage](design/artisan-coverage.md)).
- **Own blocks other than clusters linked to the library** (S, `kangal-artisan`). They are placed as
  copies.
- **Picks held by number** (M, `kangal-model`, [naming](design/naming.md)). The faces that the blocks
  of a graph make should have names from their blocks, so that a pick survives a change of the
  graph. Untested: edges between a sheet of a list and another face.
- **One slow block cannot always be stopped** (M, `kangal-artisan`). Cancel acts between blocks and in
  some long ones.
- **Two blocks very close together** leave a wire no room but through them; the first Fit of a wide
  graph shows names only (S, `kangal-app`, [wires](design/canvas-wires.md)).
- **Display of implicit bodies on the graphics card** (L, `kangal-app`), for previews without meshing.
- **More control over fills** (M, `kangal-implicit`, [general options](design/general-options.md)). Own unit
  cells; cells along a free skin.
- **Stiffness of printer infills** in Lattice from Result (M, `kangal-analysis`). Only their share of solid is
  told.
- **Lids that follow a curved edge** when a scan is closed (M, `kangal-voxel`). A hole at a sharp edge gets a
  flat lid that cuts the edge off.

## Parameters, templates and macros

- **Tables from spreadsheets** (S, `kangal-model`, [design table](design/design-table.md)). Only text
  files are read.
- **Macros in products, drawings and analyses**, and over several documents (M, `kangal-macro`,
  [macros](design/macros.md)).
- **Plugins** (L, `kangal-plugin`, [plugins](design/plugins.md)). Features and kinds of study of their
  own, blocks with geometry, families of standard parts. In products and drawings a plugin's
  work is not remembered.
- **Sizing of a whole engine as a plugin** (M, `kangal-turbo`). It serves one field only, so it should leave
  the program; bladed wheels stay.
- **Values looked up in a table** by a formula, and measures of products as inputs (M, `kangal-model`).
- **A macro that runs a command of a plugin** (S, `kangal-macro`), only of one the person turned on.

## Import and export

- **Exact shapes recognised** (M, `kangal-exchange`). Spline patches that are really cylinders, spheres
  or cones should become them, which helps every later operation.
- **Choose bodies** of a STEP file before they are read; a list of the names that will be lost before
  a solid is replaced (M, `kangal-exchange`).
- **IGES files with many thousand entities** (S, `kangal-exchange`). The reader has not been tried on
  many real ones.
- **Notes and tolerances from STEP files** (M, `kangal-exchange`). They are written, not read.
- **Skins read as one body for each shell**, and points and colours of IGES files (S, `kangal-exchange`).
- **Meshes** (M, `kangal-mesh`). Colours of PLY and OBJ, fewer triangles, borders of a patch drawn on a mesh.

## Analysis: structures

- **A sensor at a place, and of a reaction** (M, `kangal-cmd-analysis`). Sensors watch largest values only.
- **Carried masses** in the studies of wheels, rotors, impact, motion, walls and bars (L, `kangal-fe`,
  [carried masses](design/carried-masses.md)). They are refused by name.
- **Warm parts** (M, `kangal-fe`). A Static study with yielding, or with temperatures from another
  analysis, keeps one stiffness; a Wheel Response study takes no temperatures; a temperature free of
  stress for each body is missing.
- **Stresses at the borders of connections** (M, `kangal-analysis`). False peaks are marked in most
  studies, but not there, nor in parameter studies and fatigue.
- **Reserve of strength by direction** in solids as a picture and a smallest value (S, `kangal-cmd-analysis`).
  Plies have it, solids do not read these strengths.
- **Too few elements across a loaded wall** (S, `kangal-analysis`). With two the stresses are about 4 % off. Swept bodies
  say it by name; tetrahedra and the wall of a closed ring that is swept along its axis do not yet.
- **Elements foreseen for parts with thin blades** (M, `kangal-volmesh`, [told
  before](design/told-before.md)). A bladed sector got more than twice as many as told, so the first forecasts
  of time and memory are too low.
- **Supports from a distant point** in buckling, thin parts, frames, impact and mechanisms (M, `kangal-fe`).
  Static studies take them.
- **Details computed finer** (M, `kangal-analysis`). Walls, bars and temperatures at the cut faces.
- **Temperature of refusals and notes** (S, `kangal-cmd-analysis`). Digits follow the person, the unit stays
  °C.
- **Bolts** (M, `kangal-fasten`, [connections](design/connections.md)). Repeated shear on the shank, a load
  that goes from pull to push, and tightening lost by creep are not judged.
- **Pressure in vibrations keeps its direction** (M, `kangal-fe`). A note says so.
- **Settling Ground, and bars in the ground** (M, `kangal-coupled`). Sand, layers, piles that act on each
  other, supports with a gap.
- **Sea Waves** (M, `kangal-float`). Current, growth on the bars, steep waves, waves over time.

## Analysis: vibration, impact and machines

- **A blow at a narrow gap of a round face** (M, `kangal-impact`, [impact](design/impact.md), "Contact"). Middle nodes that
  the mesher pulled off the drawn face make the gap begin too small, and between two solids an overlap that is not there
  is pushed out in the first step. The result warns of it. Each body needs the offset of such nodes to the drawn face,
  counted at the node and across its facet in every step (`contact.rs`, `wall_contact.rs`). Check: a shaft in a coarse
  bore 0.01 mm wider stays at rest and no energy appears.
- **One design tool for turbomachinery** (L, `kangal-turbo`, `kangal-cmd-part`, [bladed wheel](design/bladed-wheel.md)).
  Grown out of Bladed Wheel, it starts from the machine and its duty: pump, fan, blower, compressor or turbine; radial,
  mixed or axial; liquid or gas. A first size with speed, estimated efficiency and the usual limits, then the shape step by
  step: flow path in side view, blade angles from hub to tip, thickness, edges, number of blades, standing vanes, volute.
  Velocity triangles, loading along the blade and area along the channel are shown beside it. Stages in any number and order,
  each taking the state of the fluid from the one before, on one or several shafts with the power balanced. It gives on the
  solid, the fluid of one sector and the wheel to the studies. Missing as kinds: mixed flow and an axial compressor stage.
  Stages, with its four fixed rows, goes when this can do them. Cycles and burning stay outside, as templates of blocks.
- **Bladed wheels** (M, `kangal-kernel`, [bladed wheel](design/bladed-wheel.md)). Some shapes are refused
  without a clear pattern. Return vanes between two pump wheels are not made.
- **Running gaps** (M, `kangal-analysis`, [running gap](design/running-gap.md)). The bending of the shaft
  is not taken from a Rotor Dynamics study; creep and the force of rubbing are not computed.
- **Volutes sized from the duty of a turbine**, double volutes (M, `kangal-turbo`,
  [volute](design/volute.md)).
- **Impact** (L, `kangal-impact`, [impact](design/impact.md)). Walls that tear, strength at speed in walls,
  bars against bars, edges on edges in walls, worn elements given a new skin.
- **Squeal** (M, `kangal-fe`). Only bodies that turn, no straight sliding.
- **Vehicle over a Course** (S, `kangal-vehicle`). Maps of engines, gears that are chosen.
- **Moving Field** (L, `kangal-electro`). Bodies that turn, solid conductors, iron that remembers in the
  field.
- **Bodies that bend in a mechanism** (M, `kangal-condensed`). Their stresses, and their bent shape in the
  picture.

## Analysis: fatigue and cracks

- **Fatigue of laminates and wood by direction** (L, `kangal-fatigue`). Counted as alike in all
  directions today, with a remark.
- **Curves of hot materials** (L, `kangal-matdata`). The library has fatigue curves at room temperature
  only. Measured data with a source that may be used is needed first.
- **Surfaces of aluminium and cast metals** (S, `kangal-fatigue`). The rule for roughness is that of
  steel. A free source is wanted, also for shot peened, nitrided and rolled surfaces.
- **Life at any place clicked** (M, `kangal-cmd-analysis`), not only at the worst one.
- **Charts** (M, `kangal-cmd-analysis`): the cycles as a coloured matrix, the diagram of mean and
  alternating stress, the stress-strain loops of the worst place.
- **Relaxation by creep** and slow loss of stress in fatigue (L, `kangal-fatigue`,
  [fatigue](design/fatigue.md)).
- **The place of the shortest life in Creep Life** (S, `kangal-cmd-analysis`). It looks at the most used place only;
  Fatigue names both places.
- **Warm seams** (M, `kangal-fatigue`). Their fatigue strength is that at room temperature; Weld Fatigue says so
  where the part is known to be warm. Wanted: classes that fall with the temperature.

## Analysis: heat and flow

- **Openings at the rim of a thin wall** (S, `kangal-flow`, [flow](design/flow-core.md)). Where the wall is thinner than a
  cell the study is refused and names the size it needs; it could divide the cells there by itself.
- **Turbulent flow in branched parts does not always settle** (L, `kangal-flow`). The balance of forces
  stays open and the result is called doubtful. Try a smoother limiter, or steps in time with a mean.
- **Flows with shocks** (L, `kangal-flow`, [gas](design/flow-gas.md)). On coarse cells a nozzle with a
  shock may not settle, and the number of rounds hangs on the last digit. It is also slow.
- **Rows of blades one behind the other** (M, `kangal-analysis`, [blade passage](design/blade-passage.md)).
  In a gas the rows do not come to agree, and in water the vanes take a quarter less moment than the
  wheel gives. Two ignored tests in `rows_case.rs` show both.
- **Friction at walls at low speeds** (M, `kangal-flow`). At a Reynolds number of ten thousand it comes
  out 13 to 17 % high.
- **Tetrahedra for flow** (L, `kangal-flow`, `kangal-volmesh`, [flow](design/flow-core.md)). Sizes and thin
  layers are shared with strength and heat, but a flow still builds cells of its own. In a trial tetrahedra
  gave a channel 8 to 14 % too little.
- **Fluids** (M, `kangal-matdata`). Glycol, more refrigerants, water round its critical point.
- **Flow and Structure, Moved Part** (L, `kangal-analysis`). Large turns, thin walls, heat, pressed gases, a
  film in a shut gap; it is slow.
- **Wheels in a flow** (L, `kangal-flow`, [blade passage](design/blade-passage.md)). Wakes from row to row
  that slide past each other, uneven inflow, sectors with heat through the blades.
- **Shining walls in a flow** (M, `kangal-flow`). Shine by directions, a sun that moves.
- **Shallow liquid in Splashing** (M, `kangal-particles`, [liquids](design/grains-and-free-surfaces.md)). Parcels keep a
  little off the walls, so a layer eight parcels deep stands 7 % too high.
- **Free Surface** (L, `kangal-flow`). Boiling at the surface, bubbles as a share, waves that break.
- **Ice** (M, `kangal-ice`). Horns, crystals, ice that falls off.
- **Networks** (M, `kangal-network`, [network](design/network.md)). A drawn diagram, warm metal beside streams
  that boil.
- **Engine Cylinder, Fuel Cell, Coated Channel** (M, `kangal-burn`, `kangal-battery`). Not yet held against
  measured machines.

## Analysis: sound, electric fields, waves and light

- **Fields inside the room** (M, `kangal-app`, `kangal-post`). Pictures of electric, magnetic and wave studies
  show skins only.
- **Conductor matrices at high frequency** (M, `kangal-waves`, [waves](design/waves.md)), and antennas
  larger than a few wave lengths.
- **Mirrors in a row of lenses**, faces that are not round about the axis, files of measured lamps (M,
  `kangal-optics`, [optics](design/optics.md)).
- **Electric machines** (M, `kangal-machine`). Measured machines to compare with, losses in thick wires,
  magnets that lose strength.
- **Antennas on large bodies** (L, `kangal-surface-waves`). More edges than ten thousand, metal with loss,
  real ground.
- **Cables and Pulse through a Wall** (M, `kangal-pulse`). Insulation, twisted pairs, slanting waves.
- **Sound over long times** (M, `kangal-sound`). Other standards of loudness, a spectrum over time.
- **Circuits drawn as a plan** and boards laid out in the program (L, new). Put off to a later version.
- **A pulse in a room that rings beside the band** (S, `kangal-pulse`). The run goes on to its longest time though the asked band has
  settled. End it by the band.

## Analysis: mesh

- **How far the cells of a flow are** (S, `kangal-flow`, `kangal-analysis`). While a passage of some million cells is divided the share shown stays at 0 %. The
  blocks of `sheets.rs` and `links.rs` can tell it.
- **Bladed wheels on coarse sizes** (M, `kangal-volmesh`, [joined faces](design/mesh-joined-faces.md)). They mesh, but a
  turbine wheel at 3 mm holds 2,200 elements with an angle below 10 degrees, and middle nodes lie beside the surface.
  Making the elements better takes most of the time; fewer rounds of it made them worse.
- **Edges split and points placed for the mesh** (M, `kangal-volmesh`), and elements that run over the
  common edge of two wide faces that were joined.
- **Several solids with different size wishes** (S, `kangal-analysis`). When the studies of a structure ask for
  different sizes of one body, only the last mesh is kept.
- **Pyramids between swept layers and tetrahedra** (L, `kangal-volmesh`, [meshes of several
  shapes](adr/0012-meshes-of-several-shapes.md)). Also: Adjoint and export of results take tetrahedra only.
- **Refinement of thin and flat meshes by their error** (M, `kangal-analysis`).

## Analysis: design studies and optimisation

- **Start from the design before** (M, `kangal-analysis`). A nonlinear or flow study begins each design
  from nothing.
- **The next best design** (M, `kangal-loop`). When the best one breaks a limit on the finer mesh, the
  second is not tried; with two goals nothing is checked.
- **Inputs that scatter together** (S, `kangal-optimize`). Each scatters by itself today.
- **Adjoint** (L, `kangal-analysis`, [adjoint](design/adjoint.md)). Heat over time, pressed gases, natural
  frequencies in bands, contact that opens, fatigue as the goal.
- **Studies that answer each other** (M, `kangal-loop`). Agreement as a block of the design graph, and rings
  over time.
- **Fast Field with a slider** that shows the picture at once (M, `kangal-fast`).

## Analysis: making parts

- **Sheet forming** (L, `kangal-forming`, [sheet forming](design/sheet-forming.md)). Tools that bend, a sheet
  that warms up, a yield surface that moves: without it springback comes out too large after bending there and
  back, which the study says.
- **Mould Filling** (L, `kangal-mould`). The direction of fibres, hot runners, a mould whose temperature
  differs from place to place, and a measured filling to compare with.
- **Bulk Flow** (M, `kangal-particles`, [grains](design/grains-and-free-surfaces.md)). Pressed tablets, films
  that dry, several liquids in a spray.
- **Dies and Screws, Blown Sheet** (M, `kangal-dies`). The strand that swells behind the die, blowing of
  hoses.

## Manufacture and cost

- **More ways to make a part** (L, `kangal-make`, [manufacturability](design/manufacturability.md)). Sand and
  investment casting, forging, extrusion, wire and spark erosion have no rules yet.
- **Milling and turning programs** (M, `kangal-paths`, [tool paths](design/tool-paths.md)). Left-hand and
  milled threads, engraving, bores and inside threads on the lathe. The rest stands under "Next in design and
  making".
- **Moulds** (L, `kangal-mould`). Slides, several cavities, electrodes, inserts with play, the best places of
  pins and cooling.

## Materials and standard parts

- **Values to be checked against their standards** (M, `kangal-matdata`,
  [material data](design/material-data.md)). Many built-in values are typical ones and marked so. Help from
  people who have the standards is very welcome.
- **Sizes of standard parts to be checked** (M, `kangal-standard`, [standard parts](design/standard-parts.md)).
  The same mark is used there.
- **Materials without a readable source** (M, `kangal-matdata`). Aluminium alloys for wheels over
  temperature, stiffness of cast nickel alloys, glass-filled plastics, rubbers, European woods, heat values
  of die casting alloys, strength of prints by direction.
- **Values by density** or by another field, not by temperature alone (M, `kangal-model`).
- **Fasteners** (S, `kangal-fasten`, [connections](design/connections.md)). Slotted holes, jam nuts, and pins
  behind the nut.
- **A list of the sizes a firm keeps**, and favourites (S, `kangal-standard`).

## Files and vault

- **Several people on a server** (L, `kangal-vault`, [vault](design/vault.md)). Users, rights for each state,
  approval by several people. A vault is a shared folder with a lock today.
- **Exact measures kept with the part** (M, `kangal-model`, [kept geometry](design/kept-geometry.md)). A
  free-form solid is measured again after opening, which takes seconds.
- **File types registered with the system** (S, packages). A double-click on a document should open it.
- **A pasted link looks only at open parts** (S, `kangal-core`, [paste special](design/paste-special.md)). It is
  not looked for on the disk; surfaces and curves cannot be pasted this way.
- **New document from a template**, open read only (S, `kangal-core`).
- **Compare analyses as pictures** (M, `kangal-core`, [shape compare](design/shape-compare.md)). Of parts,
  products and drawings it is done; of analyses the differences are listed.
- **Remarks of a reviewer** kept with a document (M, `kangal-model`).

## Window and view

- **The icon in the task bar from the first moment** (S, `kangal-app/src/main.rs`, `logo.rs`). Seen on Windows after the program had been started
  and closed very often: the task bar shows the blank icon of Windows, while the file, the shell and the window itself have the right one. The window gets its
  large icon only some frames after it opens, and only once it is in front (`eframe`, `app_icon.rs`); until then the task bar has to ask the file, and
  keeps what it was given. Wanted: the icon of the file set while the window is made, and a name of our own for the group in the task bar. The cause is likely, not proven.
- **A design graph beside the design it works on** (M, `kangal-app/src/artisan_canvas/panel.rs`, `document_panes.rs`, `kangal-core/src/interface/program_window.rs`).
  Its canvas always takes the whole window; Split and 3D exist for the graph of a part only. Wanted: the same three buttons, and in the free
  half the part and the analysis the graph names, painted as in tiled documents and turned with the mouse. The same work takes away the strip of
  2 points at the left edge, left so that the view keeps its size and camera: people take it for a second screen that is open behind.
- **Windows of the system** (L, `kangal-app`, [interface](design/interface-customize.md)). Several documents share
  one window; none can be put on a second screen.
- **Rounds shown in straight pieces** (M, `kangal-app`). The preview of a thread, and curvature combs near the
  eye. Some revolved faces show bands.
- **The section plane** (M, `kangal-app`, [view](design/view-display.md)). Turn it by handles, tie it to a moving
  plane, cut each component of a product or not.
- **A style for each object** (M, `kangal-app`). One body as wires, the others shaded. Exact order of several
  transparent bodies; line widths on the graphics card; colours of planes, edges and constraints
  ([graphic properties](design/graphic-properties.md)).
- **Arrows that can be clicked and dragged** (M, `kangal-app`): directions and lengths of Pad, Revolve and Draft.
- **Groups and searches** (M, `kangal-core`, [selection](design/selection.md)). Groups inside groups and in products,
  finer search conditions inside a product.
- **Preview and result look different** (S, `kangal-app`). A preview is lit by its flat triangles.
- **Tree** (S, `kangal-app`, [product tree](design/product-tree.md)). A small picture of the whole tree to jump in;
  equal features folded; a new name shown before OK.
- **The 3D view once stayed empty** while the tree was right (M, `kangal-app`,
  [renderer](design/renderer.md)). It came back after a change of the view mode and was never reproduced. A lost
  graphics device is handled since; reports with a log are welcome.
- **Measure** (M, `kangal-cmd-general`, [measure](design/measure.md)). Chains from end to end, points and lines made
  from a result, area moments of a section, thickness at a place.
- **Free-form faces where a section meets them** (M, `kangal-app`). In a very heavy product the outline of the
  cut has corners, since the faces are drawn coarser; the status bar says so.
- **Memory of very heavy products** (M, `kangal-app`). A limit for the shapes that are kept, and smaller
  points for the graphics card.
- **The group PRODUCT STRUCTURE** of assemblies is long (S, `kangal-cmd-assembly`). It should be parted.

## Browser, packages and languages

- **Program in the browser** (M, `kangal-app`). It can be tried at [openkangal.com/try](https://openkangal.com/try), but opening and saving
  files there has not been tried enough. `index.html` shows only the icon while some 26 to 43 MB come over the line: tell how far it
  is, and say so when the start fails. Its files are asked for at the root of the host: they should be found in any folder.
- **Vault in the browser** (M, `kangal-vault`, [vault](design/vault.md)). It fits in a few megabytes of page storage.
  The larger file store of browsers needs calls that wait.
- **Signed packages** (S, releases, [releasing](RELEASING.md)). Windows warns before an unsigned program. Linux and
  macOS need regular builds and people who try them.
- **Translations** (L, `kangal-core`). Every text has a key; only English is written.
- **Linux packages for older systems** (S, packages). The package is built on Ubuntu 24.04 and needs its C library (2.39) or a newer one.
- **The words of the system in our messages** (S, `kangal-update`). A refusal while updating ends with the text of the system in the
  system's language.

## Agents and automation

- **Encryption for remote use** (M, `kangal-mcp`, [agent interface](design/mcp.md)). The port has a token but no
  encryption; a tunnel is needed.
- **One workspace for each client** (L, `kangal-mcp`). All clients of a server share the open documents.
- **A parameter study names what moved** (S, `kangal-cmd-part`). A hole keeps its distance from a corner of the face; when
  that corner moves, the hole moves with it. The table of the study should say so.
- **Points past the end of a narrow face** (M, `kangal-geom`, [booleans](design/booleans.md)). A point beyond the end can be
  taken to lie in the face. The extents look for themselves now; booleans still ask the old way.
- **Distances of meshing gears are slow** (M, `kangal-cmd-assembly`). Distance Analysis of a pair can take over a minute.
- **Studies on Other Computers** (M, `kangal-remote`, `kangal-simjob`). The closed room in which the study of
  somebody else is computed is written and holds its tests on Windows; it is off on every system until it has
  been looked through once more. Then Linux and macOS.
- **Two gaps of the closed room** (S, `kangal-remote`). An answer of a helping computer is loaded before its size is looked at, and
  what a broken run leaves in its folder has no limit on the disk.
- **Packed models in the closed room** (M, `kangal-packed`). A packed model you allow runs with all your rights today.

## Tests and documents

- **The verification table takes hours to write** (S, `kangal-verify`,
  [verification](design/verification.md)). One run computes all problems at every size and writes nothing
  before the end: write each as it is solved, and go on from there. Problems newer than the table run as tests
  only.
- **Studies tried on real parts** (L, all analysis crates). Many kinds of study are held against known answers, but
  few have been used in the window on a part from daily work. Try one and report what is unclear.
- **More reference problems** (M, `kangal-verify`, [verification](design/verification.md)). Gas in a room with large
  differences of temperature, a wall warmed suddenly, layers between two streams, iron with a curve at a
  frequency, thin saturated plates, slanted contact between body and flow, fields that change over a parameter
  study.
- **The slowest union in the tests** (M, `kangal-kernel`, `base_tests/bicycle.rs`). It is ignored because its deep check
  takes minutes.
- **Large source files** (M, `kangal-app` and others). The list is in `xtask/src/file_size_tests.rs`;
  `viewport/sketcher.rs` is a good one to begin with.
- **Checks that run by themselves** (M, repository). All tests run by hand on one's own computer.
- **Design notes that lag behind** (S, `docs/design`). Some sections on open points list things that were built
  since. Correct them when you meet them.
- **Acceptance lists** for products, drawings and surfaces, as they exist for parts and sketches (M, `docs/test`).
- **Legal review of the contributor agreement** (S, `docs/legal`). Whether a comment on GitHub is enough as the written form that Turkish law
  asks for, or a signature is needed. To be settled before code of others is part of a version sold under other terms.
- **The permission for models given out, read by a lawyer** (S, `crates/kangal-given-out/src/notice.rs`). The library beside the program
  carries an additional permission under section 7 of the AGPL. Its words are our own.
- **Remarks of clippy** (S, many crates). The newest clippy has some 430 remarks on style, so the check with warnings as errors does not
  pass today; none that was looked at is a fault. Most are comparisons written so that a value that is no number counts as wrong, which is
  meant: allow that one for all crates, and mend the others.

## Commands of established programs that are missing here

Names only, as people coming from another program may look for them. Not all of them have to be built, and some
are covered in part by another command.

| Workbench | Not there |
|---|---|
| General | Video, Lock Parameter, Reaction |
| Curves and surfaces | Conic in space, Contour, Adaptive Sweep, Ordered Geometrical Set, Wrap Surface |
| Volumes | Volume Extrude, Volume Revolve, Multi-sections Volume, Volume Sweep |
| Body panels | Junction, Diabolo, Mating Flange |
| Drawings | New Detail Sheet, Instantiate 2D Component, Text Template Placement; Spline, Rectangle, Corner, Chamfer, Trim, Break and transformations of drawn lines |
| Sheet metal | User Flange, Hopper, Point or Curve Mapping |
| Workbenches not begun | Photo-like rendering, a person in the model |
