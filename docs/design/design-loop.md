# Design graph: design, analyse, change, analyse again

A graph that changes dimensions, has the design analysed and goes on from what
came out, until the requirements hold. It is a document of its own: it names the
part, product and analysis it works with, and these know nothing of it.

## Layers

| Layer | Holds |
|---|---|
| `kangal-artisan` | nodes, wires, values, one evaluation of a graph |
| `kangal-loop` | feedback wires, rounds, conditions, history. No document, no analysis: both are behind the trait `World` |
| `kangal-model`, `design_loop` | the document's data, its file, its edits |
| `kangal-core` | the document kind, what it knows of other documents, session events, undo and journal |
| `kangal-cmd-graph` | above design and analysis: it implements `World`, registers the blocks that ask for results, and has the commands |

## A part's Artisan feature, or a design graph?

| | Artisan feature | Design graph |
|---|---|---|
| makes | geometry of its part | nothing: it chooses dimensions |
| is computed | with every update of the part | when it is run; minutes |
| reads | the part | results of studies |
| circles | never: an update must end | feedback wires |
| lives in | the part | a document of its own |

A pattern whose spacing follows a formula is an Artisan feature. A thickness that
follows from a stress is a design graph. Both together: the part has an Artisan feature
with a parameter, and the design graph varies that parameter.

## A round

A round computes one design:

1. Blocks that lead to a **Design Variable** run; every variable has its value.
2. The world makes the design with these values and computes what the blocks that
   ask for results want to know.
3. All other blocks run.

So a result depends on every variable, although no wire says it. A wire from a
result to a variable would close a circle **through the design**: it is not
refused but offered as a feedback wire.

## Feedback wires

A feedback wire carries the value of the round before and has start values for
the first round. Within a round the graph has no circle, so every round is well
defined. An input has one feedback wire or ordinary wires, never both. Lists are
carried, the branches of a tree are put into one list.

A graph with a feedback wire, a **Round** block or a **Repeat** block runs in rounds;
any other graph runs once. Repeat has the most rounds (20 when there is no such block)
and the conditions. Rounds end when

| End | Means |
|---|---|
| holds | every condition is true (or, when Repeat waits for that, they are true and the values have settled) |
| settled | no value fed back changes by more than 0.1 % (adjustable); says whether the conditions hold |
| circles | the values are those of an earlier round: it would go on like this for ever |
| most rounds | not settled within them |
| failed | a block gave nothing to hand back; the block and its reason are named |
| failed at once | all that is wrong with a design is what every other one lacks as well, such as a load a study was never given (`World::never`): no further design is tried |
| stopped | the user stopped it; finished rounds stay |

Repeat can ask for 10,000 rounds and Goal Search for 1,000 designs; more is refused. The
feedback wires carry a million values at most over all rounds, for each round keeps its own.

A value that is not a finite number goes nowhere: as the answer of an analysis it is a
failure of its block with the reason, as the value of a dimension it is refused, and the
search counts a point with one as failed.

A design that cannot be made ends rounds only when a feedback wire needs its
results. A Round block without feedback goes through a list of designs and leaves
such a design out.

## What is kept

The history has each round with its variables, the numbers of its blocks and its
troubles, and every design computed with its answers. A design is not computed
twice while the documents hold: `World::stamp` says what they are, without the
values of the variables, so giving a design to the model does not make the others
wrong. Going on after a stop, or with more rounds allowed, begins where it ended.

Each block has a stamp of itself and of all it depends on, through wires,
feedback wires and the design. A block whose stamp is another than that of the last
run is out of date.

By hand: **Run Once** computes one round and adds it to those there are, so a value can be
changed, looked at and changed again.

## Documents

The graph names **analyses**, by the id of their document; through them it reaches the
parts and products they are of. Those know nothing of it. A dimension is kept as document
and parameter, a study as document and id, so that renaming either breaks nothing. A
document is looked for beside the graph's file when the graph is opened. While one is not
open its blocks say so and nothing runs; the rounds that were run can still be read.

`Workspace::sync_graphs` keeps copies of the analyses and their designs in the
graph's context. A run works on copies of these copies
(`kangal_cmd_analysis::design_bench::DesignBench`, which Parameter Study uses too).

The bench computes the studies asked for and all whose results go into them, over any number
of steps: each once for a design, after those it takes from. A study that lacks something or
fails is named with its reason; what goes on from it is not blamed for it.

Giving a design to the model is the only thing that changes other documents: Apply to
Model, or the button in Compare Designs. It is one undo step over the graph and the
designs. The state it leads to belongs to the same series (`Same`), so the rounds hold on.

## Running

Run and Run Once are long operations: the window stays alive, the progress names the
design, Cancel keeps the designs that are finished. What came out is one undo step in the
graph. Opening a graph computes nothing. All studies the blocks ask for are solved for
every design, and all their numbers kept, so asking for another number of the same study
computes nothing.

## On the canvas

The canvas is the one of Artisan (`kangal-app/src/artisan_canvas`); what differs between the
two kinds of graph is asked of `Home`. It fills the window. A block shows what it stands
for, its value with its unit, and under it how the value went over the designs (`5 → 7.44`),
for the round chosen in Compare Designs (of a list its first value, and once how many there are:
`81.2 > 79.5 (first of 6)`), else for the best a search found, else for the last; what went wrong in it; and
whether it is out of date. The line over the canvas says where the rounds stopped and why,
green when the requirements hold. A wire that closes a circle is offered as a feedback wire with a first value;
it is drawn dashed and runs round the blocks ([canvas-wires.md](canvas-wires.md)). Dimensions, studies and numbers are chosen from
lists in the settings of their block.

**Names** (`fitted.rs`, on the canvas of a part as well). A name seen from far is broken between
words only: it is written smaller where that helps, else its middle gives way to an ellipsis. Near,
the title and the names at both ends of a row share the width of the block. Hovering tells all of it.

**The circle.** A result depends on every variable of its design, though no wire says so.
The canvas draws that part of the way too (`design_way.rs`, from `GraphReport::way_round`):
between variables and results stands a box for each analysis, with the parts that are
varied and the studies that are asked for; dotted lines lead from the variables into it and
out of it to the results, and from Goal Search back to all it changes. They follow from the
blocks, are in no file, and cannot be drawn or cut. The box looks for a free place between
the two, else it stands under all blocks; Arrange by Wires leaves it a column.

A mass is that of the part as drawn, and so are the other sums: reactions, the force of a blow,
energy and heat (`blocks.rs`, `SUMS`). Where the study holds the part by a Surface Slider or
a plane of symmetry for heat, the words over the block say **the part as drawn**: a part cut
along its planes of symmetry weighs, carries and takes up only its share.

## Units

A graph has mm, degrees, MPa, kg, Hz.

## Blocks

- **Study Result** (`kangal-cmd-graph`): a number of a study; what a study gives is asked of
  its kind (`gives`), so a new kind of study brings its numbers with it.

- **Part Value** (`kangal-cmd-graph`): a parameter of the design that follows from others: a cost
  ([cost.md](cost.md)), what a formula or an Artisan graph gives. It needs no study.
- **Design Choice** and **Catalogue**: see "Choices" below.
- **Design Variable**: a dimension, its range and step, or a list of the only values it may
  have (`values`: 1; 1.5; 2; 3), which Goal Search treats as choices. Without a value it has the
  one of the model. A value beyond the range is held at its end, with a warning.
- **Requirement**: a value, at most or at least a limit: kept or not, the reserve,
  and how much of the limit is used (above 1: broken). It **holds** at a reserve of 0 or
  more; one kept only by the tolerance of the block reads "Missed, but within 0.2 %", on the
  canvas, in the table and in how the run ended, and `graph_read` lists it under
  `missed_within_tolerance` (one rule: `is_only_within` of `kangal-loop`). Goal
  Search goes by the use, without it.
- **Goal Search**: see below. **Round**: the number of the round. **Repeat**: when to end.

Blocks that ask for results are registered by the crates that have them
(`Blocks::add` with `Role::Ask`); their settings are handed to the world as they are.

## Choices

What one can buy has names, not values: a block with the role `Choice` gives what belongs
to one of several names. It has an input and an output `item` (the name), an output `fits`
(all names, the best first) and the setting `search`, which leaves the choice to Goal
Search unless something leads into `item`.

- **Design Choice**: a typed list, `25x1.5; 25x2; 30x1.5`, with the numbers in the name as
  an output.
- **Catalogue** ([market-items.md](market-items.md)): the items that fit the need are the
  choices. Their columns are wired into Design Variables, so one item changes several
  dimensions at once; mass and price go into the goals.

What fits is asked once, before the first design. Where the need itself changes with the
designs, an item that no longer fits fails in its block and is not computed. The rounds
keep the name, so they stay readable, and a search goes on with them when the list has
changed. Compare Designs and Apply to Model show the names.

## Goal Search

The block **Goal Search** chooses the designs itself, with the search of `kangal-optimize`
([goal-search.md](goal-search.md)), in place of feedback wires and Repeat. It tries every
Design Variable that has a range and no value of its own, beginning with the model as it is.

- **least**, **most**: one or two values, each a wire. Two goals give the designs no other
  beats in both.
- **limits**: how much of each limit is used, from Requirement; none may be above 1.

It ends when nothing better is in sight or the most designs are computed.
`History::best` names the best rounds, or the one nearest to the limits when none keeps them.
Its state is the rounds themselves: `Search::going_on` begins from any that were kept, so a
search can be stopped, saved and allowed more designs.

**On a finer mesh.** A limit kept by a hair on a coarse mesh is often broken on a finer one.
When the search is over, its best design is computed once more with every mesh one step finer
(0.7 of the element size, about three times the elements; `finer_mesh.rs`), when there is one
goal, all limits are kept and a study is computed on a mesh of the bodies. The end of the run says
whether the limits hold there too and how far the results moved; Compare Designs has both
numbers under **Notes**. It is kept as `Best::finer` and is no design of its own: it changes
neither the rounds nor which of them is best, since the others are known only on the usual
mesh. The setting `finer` of the block turns it off.

The least number of designs is two more than there are values to change
(`least_designs`); the block says so beside the setting, and warns while fewer are allowed.

A design that could not be computed is no bad design. It is a round with its reason that
neither holds nor does not (`Round::holds` is absent), the table says **Not computed**, and
the end of the run says how many there are. The next run tries each once more in its old
place, before new ones (`Round::repeated`); one that a limit of time or memory ended is tried
in every run, any other not a third time. It shuts out no others: a part that does not rebuild or a
study that fails is a reason to keep some distance, and one that a limit of time or memory
ended (`World::unfinished`, `Trouble::unfinished`) says nothing at all
([goal-search.md](goal-search.md)).

### Meshes that follow

With the setting **follow** (on for a block added now, off where a file has none) all designs get the mesh of the design
as it is, moved to their shape ([mesh-follow.md](mesh-follow.md)); the search then sees no jumps from one mesh to the next.
The stamp of a design says whether it was computed so.

### Slopes

With the setting **slopes** of Goal Search the search also learns at every design how its
goals and limits change with its variables. `World::slopes` says it of the answers: for one
more of each dimension, or why it is not known. From there to the goals the graph itself is
run a little to both sides (1e-4 of the range), with the answers changed by what the world
said; that computes no design, and holds for any block between. A dimension that follows a
variable by a rule counts with it. `Round::slopes` keeps the changes, `Designs` what the
world said.

For analyses the world asks the adjoint of the study ([adjoint.md](adjoint.md), "In Goal
Search"). Each result followed takes about as long as its study again. The changes are off until asked for, and
switching them on makes no design computed before wrong.

With **steps** it goes along these changes from the design as it is
([goal-search.md](goal-search.md), "Steps"). Several load cases are several Requirement
blocks: each limit is kept by itself, which is the worst of them.

An answer that is a list is not followed, so a frequency case has to have one mode.

How often the changes foretold the way from a design to its neighbour is kept with the
history (`History::told`). Where that is less than half the search goes by the values alone.
Compare Designs shows both under **Changes**: those at the chosen design, and how good they
were.

## Chains

Every kind of study is a block, `study.<its command>@1`, made from its description
(`docs/patterns/study-kinds.md`) by `kangal-cmd-graph/src/chain/ports.rs`. A kind made later has
its block without anything here. Its setting `study` names the study it computes; an input
without a wire is as that study has it.

| Input | From |
|---|---|
| a result by its name (`temperature`, `loaded`, `solution`, `film`, `swinging`) | the feeds of the kind |
| `pressure` | kinds that have a pressure among their loads and take temperatures |
| `moment` | which moment of a result over time goes in, s |
| `conditions` | values of supports and loads, from **Condition Value** and **Condition Over Time** |
| `material`, `curve` | the name of a material of the library; the table of the study as points |
| `place` | of a body that stands several times in the other analysis, which one, from 1 |
| `<setting>_course` | a size over time of a described kind (`forms/courses.rs`), as points |
| the settings of the kind by their names | `analysis::leaves`: every number, switch and name the kind is written with |

| Output | Is |
|---|---|
| a result by its name | a handle: what it is of, and a key. The values stay with the documents |
| the numbers of the kind, `safety_factor`, `mass` | `Gives::numbers` |
| `states` | of a study in several states, the time of each, s, or its number |
| `steps`, `<field>_history` | what each step is at, and the largest value of the field on it |
| `<table>_table`, `<chart>_curve` | of a described kind: one branch for each column or line |

**Running.** The blocks of a chain run after the variables, each after those that lead into
it (`kangal-loop/src/chain.rs`). The key of a block is what it is computed from: the study with
its mesh, material and bodies, the design with the values of the variables, and what the
wires bring. A known key is not computed again, so a change computes only what stands behind
it. Handles are kept for one design; one that is needed again later is computed again by
itself. A study that fails stops only what goes on from it; a design that cannot be made
stops them all. Cancel stops at once and keeps what is finished.

**Copies.** A block computes a copy of its study in a copy of the analysis
(`design_bench/chain.rs`), so the same study can stand in a chain several times with other
settings. The open analysis gets results only on demand (below).

### States

A study whose inputs have several values is computed once for each: a **state**
(`chain/states.rs`). They come from

- **Condition Over Time** on a value the study has only one of, such as the speed of a
  rotation or a force. The states are at the times of all tables together; each value is read
  between its rows. Results over time that go in are taken at the same times, unless `moment`
  says another one: so the stresses of a start-up follow both the speed and the warming;
- a list on `conditions`, a setting, `material`, `moment` or `place`;
- the states of a study before it.

All that vary have to have the same number of values. What comes out is a list with one value
for each state, or a branch for each where a state gives several. Every state is a whole
computation at rest: what is left of the state before, such as flowed metal, does not go on.
That needs a nonlinear case with its own course. At most 200.

### Results into the analysis

**Results into the Analysis** (`put.rs`) makes what the chain solved the solutions of the open
analyses. A study with the same stamp gets the solution itself; else a new study is added with
the loads, settings, material and links the chain gave it, and only if its stamp then is the
one it was solved for. So a result never stands beside a design or a load it is not of. The
command takes the studies of the last run; when they are of another design it computes the
chain for the design as it is, without the values the graph gives its variables. Left out with
its reason: what a result of another analysis loads, for the analysis could not say so. One
undo step in the graph takes back that in the analysis.

**Wires.** Ports say what they carry; a wire between two that differ is refused with both
names. Beyond that, a study says why it cannot take a result, such as another mesh where the
same one is needed.

### Results that travel

Within one analysis a result goes from study to study as the Study Map links them. To a study
of another analysis go

- **temperatures**: read at the nodes of the other mesh in the elements around them. A node
  farther outside than half an element refuses the whole result;
- **the pressure on walls**: on every face within half a triangle of the walls that looks the
  same way as they do, at the integration points of the face, along its own normal. In a
  nonlinear case that bends far it turns with the faces, even over each element's side;
- **the temperatures a flow has on walls**: inside the body they settle as heat passes only
  through these walls and nothing is made inside (`heat::from_walls`). With heat made inside,
  or another way out, a study of heat between the two is right.

A role is no other quantity: the stresses of a case go into the second or the constant ones of
a fatigue case, temperatures into the warmth of a burst case (`Feed::carries`).

**Calculated bearings** (`docs/design/bearings.md`) give their stiffness and damping at every
speed to the shaft bearings of a rotor, and their heat to heat flows. One result goes to all
of them that have none; several go one to each, in the order of the wires. One whose study is
linked to a bearing already goes there (`design_bench/placed.rs`).

Between a part and a product the way is found by the body itself: the same body of the same
part in both. Where it stands several times there, `place` says which one is meant; a list of
places is a state for each.

### Conditions

`design.condition@1` names one value of a support or load, such as the speed of a rotation or
one direction of a force, and gives it the value on its input. What it measures is asked of
the load or kind itself (`analysis::measured`), for names of settings repeat among them. The text on its wire is
`<analysis>|<study>|<item>|<place>=<value>`. Temperatures are kelvins on a wire, as everywhere
in a graph. A load over time follows a table through `design.condition_over_time@1`.

### Sizings

Blocks that work out measures before there is a shape: pump, fan, radial compressor, axial
and radial turbine, gas heating, nozzle (`kangal-turbo`). They are plain blocks; their numbers go
into variables, loads and settings.

### Templates

**Insert Chain** puts in the studies of an analysis, wired as its Study Map has them, or a
template: a part that is to be strong, stiff, lasting and light; a pump wheel with its flow;
a small turbojet. A template is a list of general blocks and wires with names
(`templates/`). **Fill Inputs** lists every block that names something in the documents and
what it can name. A graph with names on its blocks is a template of one's own: open it, choose
other analyses, fill its inputs, save it under another name. **Studies as a Graph** in an
analysis makes the graph and opens Insert Chain.

### Limits

- A dimension that follows from the result of a study closes a circle through the design: it
  needs a feedback wire.
- From one analysis to another go temperatures and wall pressure only, and only into a static
  or nonlinear case. All other results go between the studies of one analysis.
- A fatigue case behind a study in states gives a life for each state, not one for the whole
  course.
- A setting that a file leaves out while it is as usual has no input. Described kinds write
  all of theirs.
- An output that is no finite number fails its block with the reason. A study that has no
  number, such as a safety without load, leaves the output empty.

## Checks

`kangal-loop/tests`: a cantilever whose thickness a feedback wire brings to the one of
the hand formula, a rule that runs in circles, one that does not settle, a design
that cannot be made, stop and go on, what is computed again after a change. A bracket, with
a stand-in for the design and one for the analysis: its thickness by a rule until stress and
mass hold, and its least mass by Goal Search over thickness and fillet against a fine grid.

`kangal-commands/tests/analysis/session_design_graph_tests.rs`: the same with a real part and
a real static study: by a rule, by Goal Search, a design that cannot be made, Apply to Model
as one undo step, save and open, the ready example.
