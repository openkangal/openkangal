# Known faults

What goes wrong in OpenKangal, as far as we know it, and what to do meanwhile. State: version 0.1.1.

> **Do not rely on these without a second check**
>
> - **Speeds in a flow far above what the stream can give.** Around one model aircraft, 1738 and 3444 m/s came out of a stream of 12.2 m/s, as a result called doubtful at most. Such a result is wrong.
> - **Stresses in a wall with one or two elements across it.** About 4 % off with two. Take three or four, or halve the size and compare.
> - **Blows where a round part sits in a narrow gap.** On coarse elements the gap begins smaller than drawn, and force and energy can come from nothing.
> - **Pressure loss in branched pipes and at low speeds.** Sharp branches come out too small, friction at low turbulent speeds too high.
> - **The height of shallow liquid in *Splashing*.** 7 % too high in our trial, with a layer of eight parcels.
> - **Corners where fillets of different sizes meet on curved faces.** More material can be taken away than the radii say.
>
> The program is an early version. A number that decides about safety, much money or an order is confirmed another way:
> [how to judge a result](guide/trust.md).

**How to read the tables.** The heaviest come first. *How bad:*

| Word | Meaning |
|---|---|
| **Wrong** | A result that is not right |
| **Refused** | It cannot be done though it should, or something else happens than told. Your work is not harmed |
| **Slow** | It comes, but you wait |
| **Looks** | Only the picture or a small detour |
| **Take care** | It works as told, but it can do harm in the wrong hands |

*Does it say so?* tells whether the program warns you itself. *Seen in* is the version. We know of no crash and no loss of work that is
not repaired. What the program does not have yet stands in the [backlog](BACKLOG.md); what a tool does not do by design stands in its
help (F2).

**Something else went wrong?** Help > Report a Problem, or the [issues](https://github.com/openkangal/openkangal/issues). Holes in security
are reported [privately](../SECURITY.md) and are not listed here.

## Repaired, not yet in the download

These are mended in the source, but **the version you can download still has them**. They come with the version named here.

| What happens | When | How bad | What to do meanwhile | In | Comes with |
|---|---|---|---|---|---|
| The gas at the tips of the blades gets far too hot, by hundreds to thousands of degrees; efficiency and pressure come out wrong, or the flow blows up | *Blade Passage* with a gas pressed together, where blades run close to a curved housing that stands still, as in a radial or a mixed-flow wheel. Straight blades in a plain pipe were hardly touched in our trial | Wrong | Do not rely on efficiency, temperature and pressure of such a run, also not when it settled. Look at the temperature: a spot much hotter than the gas behind is this fault. Compute such studies again with the repaired version | 0.1.1 | 0.1.2 |
| A housing that stands still brakes a liquid too much; how much is not known for real wheels | *Blade Passage* with a liquid, and zones that turn with the fluid, where such a wall is cut into pieces that do not follow the round | Wrong | Take torque and efficiency with care, and compute again with the repaired version | 0.1.1 | 0.1.2 |
| The view does not turn with two mouse buttons | In a browser | Looks | *Turn Left*, *Turn Right* and the standard views | 0.1.1 | 0.1.2 |

## Drawing parts

Sketches, solids, surfaces, sheet metal, textures and graphs.

| What happens | When | How bad | What to do meanwhile | Does it say so? | Seen in |
|---|---|---|---|---|---|
| Every triangle stands twice in the file, and the area reads double | *Export* to STL while a surface and the solid closed from it are both shown | Wrong | Hide the surface before you export | No | 0.1.1 |
| *Close Surface* does not join the new solid to the body | The body has material already, and the closed surface runs into it | Refused | Make the piece with *Multi-sections Solid*, or the whole skin as one *Cage Skin* | Yes | 0.1.1 |
| *Split* says the plane does not cut, though it goes through the middle | The plane runs along edges the body has, as in a body with two equal halves | Refused | Move the plane a little, by half a millimetre | Yes, but with the wrong reason | 0.1.1 |
| *Blend* is refused, by a few thousandths of a millimetre | The edge it starts from was cut by *Split*, or the faces are strongly curved | Refused | Make the passage with *Cage Skin* | Yes | 0.1.1 |
| *Edge Fillet* and *Shape Fillet* are refused where a wing meets its body, even with small radii | Free-form wings and bodies | Refused | Draw the passage into the shape with *Cage Skin* | Yes | 0.1.1 |
| *Split* and *Projection* say the curve does not lie on the surface, or cannot be fitted | Curves that run almost along the surface where they meet it | Refused | Cut with a tube or a surface that crosses it steeply | Yes | 0.1.1 |
| *Cage Skin* is not built, and the message names numbers of an edge and a face, not the place | Seen once, with a cage that likely had a bad point | Refused | Look for points that lie on each other or out of line | Yes, without the place | 0.1.1 |
| The corner between fillets loses more material than balls of these radii would take | Radii of their own meet at one corner, on curved faces or where the small one leans over the face between two larger ones | Wrong | Give the edges one radius, or look at the corner with a section and *Measure* | No | 0.1.1 |
| *Convert to Solid* strays a little farther from the texture than the tolerance: 0.58 mm for 0.5 | Some plates with pockets or fillets that are filled with a lattice | Wrong | Type a smaller tolerance, and look at the deviation in the dialog | Yes | 0.1.1 |
| The triangles of a body have a small gap; the solid itself is right | Very seldom, after some thirty cuts in one body | Wrong | Give the part on as STEP, or let the printer's program close the mesh | No | 0.1.1 |
| A line cut from an infinite line is measured up to 100 m long | *Trim*, *Break* or *Corner* on an infinite line leaves an end nobody set | Refused | Draw an ordinary line where a length counts | No | 0.1.1 |
| A hole moves although only the outline was changed | It was placed by its distance from a corner of the face, and that corner moves, for example in a parameter study | Refused | Place it by a sketch, or by distances from planes that stay | No | 0.1.1 |
| A fillet is refused | It runs into a boss or another fillet closer than its radius; fillets of different sizes meet in a mitre or overlap on a face; raised and hollow edges meet at one corner; the foot of a slanted rib or web; a rim that runs on smoothly on both sides | Refused | Take a smaller radius, make the larger fillet first, or put all edges into one fillet | Yes | 0.1.1 |
| A chamfer is refused | Hollow corners, edges that end on a cone, ball or ring, corners of more than three faces | Refused | Cut the corner with a pocket | Yes | 0.1.1 |
| *Shell* or *Thickness* is refused | The wall is thicker than the round beside it; a removed face runs smoothly into one that stays; the body has a sweep with a kink | Refused | Shell first and round afterwards; give the path of the sweep a small round | Yes | 0.1.1 |
| Bodies that nearly touch along a long way are not united or cut | Bearing seats, faces almost flush, sizes that differ by less than a hundredth of a thousandth of a millimetre | Refused | Let them overlap clearly, or make them exactly flush | Yes | 0.1.1 |
| A straight tube and a bend of the same radius are not united; nor are two tubes very slightly out of line | Pipes put together from pieces | Refused | Draw the run as one *Rib*, or use *Pipe Run* | Yes | 0.1.1 |
| A cut is refused | Free-form solids from other programs; planes less than a millimetre beside the line where a flat face runs into a round one; splines pulled into walls that meet slanted planes, cones or balls | Refused | Move the cut a little, or make it before the free-form face | Yes | 0.1.1 |
| A body cut across a soft fillet (conic, or with even curvature) cannot be put together again | Also a *Draft Angle* with a parting element across such a fillet | Refused | Make the draft first, the fillet last | Yes | 0.1.1 |
| *Multi-sections Solid* calls a sound shape twisted | The sections turn by about a quarter over the height | Refused | Add sections in between | Yes | 0.1.1 |
| *Rib* is refused | Its end lies flush with a part of a face, or a pipe touches the rim of another body from inside | Refused | Let it end a little inside the material | Yes | 0.1.1 |
| A face taken away cannot be picked again | *Shell* or *Remove Face* is opened to be changed: the view shows the body as it became | Refused | Take the row out of the list, or delete the feature and make it again | No | 0.1.1 |
| Some seconds to some minutes for one step | *Shell* of free-form bodies; cut threads and helical grooves; corners with many fillets; long skins; bladed wheels united with a hub; faces with a hundred holes; textures on large parts | Slow | Make these steps last, or switch the feature off while you work on others | It shows what it does | 0.1.1 |
| *Cancel* waits for the block at work | One slow block on the Artisan canvas | Slow | Try coarser values first | It shows what it does | 0.1.1 |
| The preview leaves out the later features | An early fillet or chamfer is changed | Looks | Press OK to see all | No | 0.1.1 |

## Assemblies

| What happens | When | How bad | What to do meanwhile | Does it say so? | Seen in |
|---|---|---|---|---|---|
| *Clash* leaves a pair undecided | Two large free-form parts close to each other, above all on a busy computer | Refused | Check that pair alone, with nothing else running | Yes, with how near they are | 0.1.1 |
| *Distance Analysis* takes over a minute | Teeth of gears in mesh | Slow | *Measure Between* two faces | It shows what it does | 0.1.1 |
| Opening takes minutes | Products of many parts whose files hold no stored shape | Slow | Open and save the parts once; afterwards it is quick | It shows what it does | 0.1.1 |

## Drawings

| What happens | When | How bad | What to do meanwhile | Does it say so? | Seen in |
|---|---|---|---|---|---|
| Letters are missing in the PDF | Texts in Arabic, Hebrew, Chinese, Japanese or Korean. Latin, Greek and Cyrillic letters are there | Refused | Write such texts in Latin letters | No | 0.1.1 |
| Views are marked out of date | Drawings of a sheet metal part while the part is shown flat | Looks | Show the part folded again | No | 0.1.1 |
| The selection is gone | A view, a dimension or a table was selected and the drawing was updated | Refused | Select it again before the next command | No | 0.1.1 |
| Views take minutes | Parts with many free-form faces | Slow | Leave out hidden lines, and update only the view you need | It shows what it does | 0.1.1 |

## Analysis: strength, vibration and blows

| What happens | When | How bad | What to do meanwhile | Does it say so? | Seen in |
|---|---|---|---|---|---|
| Stresses are about 4 % off | Two elements across a thick wall under pressure or bending | Wrong | Three or four elements or layers across the wall | Yes for swept bodies, in the notes of the mesh, save for the wall of a closed ring; with tetrahedra not by name, where the estimated error in the results is a hint | 0.1.1 |
| Welds are told to last longer than they do | *Weld Fatigue* where the seam is warmer than about 100 °C in steel, 70 °C in aluminium: the strength is that at room temperature | Wrong | Type a class of its own, lowered for the temperature | Yes, when the temperature is known from the studies that go in | 0.1.1 |
| The springback comes out too large | *Sheet Forming* with many steels, where the sheet is bent there and back, as over the edge of a die | Wrong | Take it as the most to expect, and try a first part before the tools are cut to it | Yes | 0.1.1 |
| Two bodies meet too early, touch from the start or are pushed apart | *Impact*, *Drop Test*, *Thin Part Blow*: a narrow gap at a round face with coarse elements | Wrong | Smaller elements on the round faces | Yes, with the place and the gap | 0.1.1 |
| Elements of poor shape in thin blades, and stresses there that jump | Bladed wheels with elements much larger than the blade is thick | Wrong | Smaller elements on the blades; look at *Mesh Quality* | *Mesh Quality* shows them | 0.1.1 |
| Ground in layers sinks too little, and its water leaves too fast | *Settling Ground* with more than one body: 2.79 mm for 3.33 in our trial of two layers, 16 % too little | Wrong | One body with the mean values of the layers | Yes, beside the result | 0.1.1 |
| The largest contact pressure reads up to three times too high | Nonlinear studies, and others with faces that can part, at single nodes where a face ends within an element of the other one. Force, area and the pressure away from the edge are right | Wrong | Smaller elements at the edge, or the pressure some nodes further in | Nonlinear studies say so when it stands more than 1.5 times over the mean | 0.1.1 |
| The area two faces touch on reads up to a quarter too large | Nonlinear study of a body about to tip over an edge, when only a narrow strip still carries it: 7.7 mm for 6 in our trial. The force is right | Wrong | Smaller elements there; before that point the area is right | No | 0.1.1 |
| The energy taken by weak damping reads almost nothing after a jump | Nonlinear study with weak damping, a part that snaps over in one step: 39 for 22,000 in our trial | Wrong | Use the shape it ends in, which is right; not this energy | Yes, beside the number | 0.1.1 |
| Twice as many elements as foretold, so time and memory are foretold too low | Parts with thin blades | Slow | Begin with a coarse size | No | 0.1.1 |
| The mesh is made again and again | Several studies of one structure want different sizes for the same body | Slow | Give the body one size for all of them | No | 0.1.1 |
| A bar that a turning force bends far is called unstable though it stands | Nonlinear study, large displacements, a force that turns with its face, the end moved by about 70 % of the length | Refused | Trust the states before it; they are right | Yes, as unstable | 0.1.1 |
| A body held only by its contact ends its study as unstable | The last thousandth of a load that goes back to nothing | Refused | Leave 1 % of the load, or hold the body softly | Yes, with the part reached | 0.1.1 |
| The study ends before its first step, without balance | Nonlinear study with large displacements, friction and a push along the faces near what the friction holds; seen in one trial of two blocks | Refused | Bring the pressing force on in a step of its own first, or leave the friction out | Yes, with the place | 0.1.1 |
| Connections that slide are made by themselves, and *Thin Part* then refuses them | A new analysis of bodies that touch along lines | Refused | Delete these connections, and bond the bodies | Yes | 0.1.1 |
| More pairs of faces are looked at than can touch | A thin body that can touch itself, at bends sharper than three times its thickness | Slow | Nothing: the result is the same | No | 0.1.1 |
| The shape is in pieces, or swings slower than it could | *Optimise Shape* for the highest natural frequency, with few rounds: an arm of 60 by 20 by 10 mm falls apart with 30, keeps 0.5 of the frequency of the full body with 60 and 120, and 0.58 with 150 | Wrong | Allow 150 rounds or more; it stops by itself when it has settled. Compare the frequency of a few runs | Yes: that it is in pieces and still changed, not that another number of rounds does better | 0.1.1 |
| A block that friction draws along goes too far, by 13 % in our trial | *Squeal*, where the way it is drawn stands on a soft holder | Wrong | Compare shapes with it; do not take the way as a value | No | 0.1.1 |

## Analysis: heat and flow

| What happens | When | How bad | What to do meanwhile | Does it say so? | Seen in |
|---|---|---|---|---|---|
| Speeds come out that cannot be, 1738 and 3444 m/s in a stream of 12.2 m/s, and forces with them; or the flow blows up after some hundred rounds | *Flow around a Part*, turbulent, with the quick equation, around a model aircraft with thin edges: with cells of 60 mm and finer. With 68 and 80 mm it was sound | Wrong | Compare the largest speed with the stream: many times it is wrong. Take larger cells, and do not use the forces of such a run | Not enough: the result is called doubtful at most | 0.1.1 |
| The study is refused because the cells do not close | *Flow around a Part* where the body has very narrow faces, as along the ridge of a body cut in half; seen with cells of 26 to 36 mm | Refused | Another cell size does not always help; draw the body without the narrow faces | Yes, with the place | 0.1.1 |
| Losses at sharp branches come out too small | Turbulent flow through a room with more than two openings | Wrong | Use the numbers to compare shapes, not as values | Yes | 0.1.1 |
| Friction at the walls is 13 to 17 % too high | Turbulent flow at a Reynolds number near ten thousand; with the quick equation also where the first cell lies at some ten wall units, and by 1 % with the correction for corners in a flat channel | Wrong | Take the friction of pipes from a formula | Yes | 0.1.1 |
| A flame comes out too cool, by a quarter at half the radius of a long chamber (1175 K for 1600 K measured) | *Flow* with burning, far behind the burner | Wrong | Use it to compare burners, not for the temperature the walls must bear | Yes | 0.1.1 |
| Layers turn turbulent too far down the wall, by a quarter of the way on a plate | *Flow* with the place where layers turn found by one equation | Wrong | Let the stream tell the place instead: it is 7 % off there, and friction 3 to 4 % too low | Yes | 0.1.1 |
| *Adjoint* tells changes of a flow too weak, by about a tenth in a turbulent bend; for heat in a turbulent flow it was up to 5 % off | A turbulent flow | Wrong | Take the way to go from it, and compute the changed part again for the number | Yes | 0.1.1 |
| The push on a part comes out too small, by 15 to 20 % in our trials | *Moving parts in a flow*, and parts that swing in it: where the part slides along a wall that stands, as a piston in its bore, or fills a duct | Refused | A motion that comes from the flow is refused where more than a tenth of the skin of the part is missing among the cells: leave a gap of three cells, take smaller cells at the walls, or tell the motion. With a told motion the flow is computed, but do not use the push on the part nor the force over time | Yes: the refusal names the part that is missing; with a told motion the result is called doubtful | 0.1.1 |
| Water stands too high, by 7 % in our trial | *Splashing* with a layer of few parcels; the trial had eight | Wrong | Smaller parcels, until the height no longer changes | No | 0.1.1 |
| Friction of a turbulent layer on a flat plate is 2 to 3 % off | *Flow* with the first cell at one wall unit: too low by the usual equations, too high by the quick one | Wrong | Count on 3 %; other heights of the first cell do not mend it for sure | Yes | 0.1.1 |
| The pull of a wetted wall on a surface comes out 5 % too strong | Water and gas in a gap with 16 cells or fewer across, where the liquid wets the wall | Wrong | More cells across the gap | Yes | 0.1.1 |
| The correction for bends does next to nothing where the outer drum turns | Turbulent flow between turning drums with a dozen cells around | Wrong | Cells at least as fine around as across; look whether the result changes with them | No | 0.1.1 |
| A splash gains energy, by about half a per cent | Water that falls and jumps | Wrong | Shorter steps: with a third of them it is 0.1 % | No | 0.1.1 |
| A blower passes about 10 % less against a given pressure than the same wheel at that flow gives | *Blade Passage* with a gas pressed together and flat paddles on coarse cells | Wrong | Give the flow instead of the pressure behind | No | 0.1.1 |
| The balance of forces stays open | Turbulent flow in branched parts; gas with a shock on coarse cells | Refused | Smaller cells and more rounds; take forces only from a run that settled | Yes, the result is called doubtful | 0.1.1 |
| The speed grows without end and the flow does not settle | Turbulent flow through a short, smooth room between two given static pressures: nothing holds what enters | Refused | Let it enter from still surroundings (total pressure), or give the flow | Yes, the result is called doubtful | 0.1.1 |
| *Adjoint* refuses a flow | A wall that turns, such as a wheel; the heat of a flow that enters by a given static pressure | Refused | Change the shape by hand and compare two results | Yes | 0.1.1 |
| Thin layers at the walls are left out | A flow in a hollow room in space, such as a pipe: with them it does not come to rest | Refused | Smaller cells at the walls, or a flat slice of the flow | Yes | 0.1.1 |
| The rows do not come to agree | *Blade Passage* with several rows in a gas | Refused | Compute each row alone, and give the second what leaves the first | Yes | 0.1.1 |
| The study is refused | An opening at the rim of a wall thinner than a cell | Refused | Take the cell size that the message names | Yes | 0.1.1 |
| The room holds a little less liquid than it does | *Free Surface* where the walls of the room do not lie between cells: its sharp edges are cut off within a cell. Half a percent for a tray of 48 mm in cells of 4 mm | Wrong | Smaller cells: the error falls with the square of their size | No | 0.1.1 |
| A place warms 0.2 % more than it should | *Who Warms Whom* with bodies joined by a layer that conducts | Wrong | Nothing: far below what the conductance of a joint is known to | No | 0.1.1 |

## Analysis: sound, electricity, waves and light

| What happens | When | How bad | What to do meanwhile | Does it say so? | Seen in |
|---|---|---|---|---|---|
| The run goes on to its longest time although the answer stands long before | Waves over a band of frequencies computed from one pulse, where half a wave just above the band fits between the sides of the room, so that a remainder keeps swinging there | Slow | Let it run, or ask for a few single frequencies instead of a band. The answer in the band is right all the same: within 0.05 % of the energy in our trial | Yes, with the frequency that still swings | 0.1.1 |
| A finer mesh of waves does not fit into memory | *Ports* on finer meshes: the second mesh has ten times the elements of the first, the third is asked for still finer | Refused | The numbers of the last mesh are kept; begin with smaller elements and ask for a larger change to end at | Yes | 0.1.1 |

Many of these studies are new: hold them against a case you know before you use them.

## Composites

| What happens | When | How bad | What to do meanwhile | Does it say so? | Seen in |
|---|---|---|---|---|---|
| *Natural frequencies* are refused: a value cannot be used, the density or the number of modes | *Thin Part* with plies, on a body without a material | Refused | Give the body a material too and look whether the mass is right, or reckon the frequency by hand | Yes, but not what is missing | 0.1.1 |
| A part of the surface is said to have no plies, at any size of the elements | *Thin Part* with a ply limited by a rule beside plies over the whole surface | Refused | Make the limited ply a layup of its own | Yes | 0.1.1 |
| The plies cannot be laid: a face cannot be thickened yet | Two layups with several strips limited by rules, one on another. One strip works | Refused | One strip for each layup | Yes | 0.1.1 |

Look at a new layup with *Core Sample* and *Ply Book* before you compute or cut it.

## Making

None known that stays. A program for a machine knows nothing of that machine but what you typed: run each new one in the air first.

## Files

| What happens | When | How bad | What to do meanwhile | Does it say so? | Seen in |
|---|---|---|---|---|---|
| The first opening takes minutes | A part with many free-form blades whose file holds no stored shape | Slow | Save it once; afterwards it opens quickly | It shows what it does | 0.1.1 |

## Window and system

| What happens | When | How bad | What to do meanwhile | Does it say so? | Seen in |
|---|---|---|---|---|---|
| The view does not turn with two mouse buttons | The package for a browser, 0.1.1: the second button is not heard. The program on [openkangal.com](https://openkangal.com/try) has the repair | Refused | Hold Alt and drag with the left button | No | 0.1.1 |
| A preview that takes very long cannot be stopped, neither by *Stop* nor by an agent | Seen with *Multi-sections Solid* in a body made with *Close Surface* | Refused | Save before large steps. If it does not end, close the program; the recovery keeps your steps | No | 0.1.1 |
| The 3D view stays empty while the tree is right | Seen once and never again | Refused | Change the display mode. Then please [report it](guide/trust.md#when-something-is-wrong) with the log | No | 0.1.1 |
| You cannot choose for one study where it is computed | Always: there is one choice for all, *Tools > Options > Analysis > Computing*, and *automatic* decides without asking. Wanted is your choice at each study, with our proposal beside it | Refused | Set the option before you compute | The remarks of a result say where large equations were solved | 0.1.1 |
| The graphics card has nothing to do | Strength and vibration below about 400,000 unknowns, heat and flow as long as the choice is *automatic*; waves over time and most steps of a flow always | Slow | For large thin parts, heat and large flows try *the graphics card* in the same option, and compare the time. Small studies are quicker on the processor | No | 0.1.1 |
| The outline of a section has corners at free-form faces | Very heavy products | Looks | Show fewer parts | Yes, in the line at the bottom | 0.1.1 |
| Rounds look like straight pieces, or show bands | The preview of a thread, curvature combs seen from near, some turned faces | Looks | Nothing: the shape itself is exact | No | 0.1.1 |

## Agents and plugins

| What happens | When | How bad | What to do meanwhile | Does it say so? | Seen in |
|---|---|---|---|---|---|
| The volume told after a change is up to 2 % off | Bodies with strongly curved faces: this quick number is counted from the triangles of the picture | Wrong | Measure the body: that number is exact | Yes, it is called approximate | 0.1.1 |
| A packed model (`.fmu`) you allowed can do whatever you can: read files, use the network | You allow its file for a run with `--allow` | Take care | Allow only models from people you trust. The window and agents cannot allow one | Nothing runs until you allow it | 0.1.1 |
| A sketch of about sixty points takes over a minute | An agent draws it element by element | Slow | Bring the outline in as DXF, or draw it in parts | No | 0.1.1 |
