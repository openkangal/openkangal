# Small detail found and taken away

A list of the holes, pockets, bosses, letters, rounds, chamfers and slivers of a body
below a size, to keep or take away together: in the part (**Small Detail** of Part Design)
or for one analysis alone (**Small Detail** of Analysis), where a bought part can also be
replaced by a plain body of the same mass.

Method: S. Joshi and T. C. Chang, "Graph-based heuristics for recognition of machined
features from a 3D solid model", Computer-Aided Design 20 (1988): a feature is a part of
the graph of faces, cut out where the edges between faces change their kind. Here the cut
is at inner loops of faces, which needs no library of shapes.

| Place | What it does |
|---|---|
| `kangal_kernel::detail` | finds the details of a solid, by faces; makes the plain body |
| `kangal_kernel::defeature` | closes the solid over faces that go ([remove-face.md](remove-face.md)) |
| `kangal_model::detail` | details by the names of their faces, taken away in steps and made again |
| `kangal_model::analysis::Simpler` | what an analysis asks for, stored in its file |
| `kangal_core::analysis_detail` | the solids of an analysis in that shape |
| `kangal_cmd_base::commands::small_detail` | the list both dialogs show |

The same finder, without a size, stands behind Find Features
([found-features.md](found-features.md)), which makes features of what it finds.

## Size

One size holds for all kinds. What is measured is what a person would name:

- a hole: its largest diameter, with its steps;
- a round: its radius; a chamfer or a sliver: its width;
- a pocket, a boss, a letter: the second longest side of the smallest box around it that
  stands on its face, round edges by their own shape and not by the chords of the picture.
  A long thin rib is therefore as small as it is thin or low.

A sliver is a face at most a twentieth of the size wide. Edges that short which belong to
no detail are counted and told: no face can go for them. The mesh settings of an analysis
join them (Join slivers and short edges).

Proposed is a sixteenth of the longest side of the body, which is also the element size a
mesh starts from: detail below it is smaller than an element.

## Islands

From an inner loop of a face, all faces are reached that do not lie behind another inner
loop. A blind hole hangs on one loop, a through hole on two, a branched channel on more.
Whether the island lies inside or outside the face it stands on tells holes and pockets from
bosses. Its round walls about one axis make it a hole. An island of more than 600 faces is
no small detail.

## Strips

A round is a cylinder or a torus of one radius that meets both neighbours smoothly and turns
by less than 175 degrees: with more, the faces beside it would never meet. Rounds of one
radius that run into each other are one detail. A chamfer is flat (or a cone), turns by 10
to 80 degrees at both sides and is less than half as wide as the faces beside it. What is
narrow and neither is a sliver.

Not recognised as a detail: rounds of a changing radius and rounds along free-form edges, which
are not surfaces of one radius.

## Radii

**Fillet Radii** (`fillet_radii`) lists all fillets by radius, of any size and also those of a
pocket or a boss (`detail::fillets`, `detail::by_radius`). Cylinders and tori are read as strips
are. On any other face the lines across are looked at: from one long side to the other they must
be arcs, the same within 1 % at both ends and in the middle, with the middle of the circle along
the normal. Each side is read at 17 places; the least and the largest radius are the row.

One fillet is a chain of such faces that go on into each other over a section, an arc of their
own radius. The ball in a corner takes the colour of a fillet there and is none more. Radii
within 0.001 mm are one row; a changing radius has a row of its own.

A round drawn in a sketch looks the same in the solid and counts too. A blend whose sections are
no arcs (a corner of three different radii, a curvature-continuous blend) is not listed.

## Steps

Details that touch cannot always go together: one round ends in another. `take_away` tries
them one by one. Those that do not touch each other and can go make a **step**; the rest is
tried on what the step left, until nothing more goes. What stays is told with the reason.
A step is what one Remove Face feature holds, so a part gets one feature for each step and
nothing new in its file.

Faces are followed by their numbers, not by their names, while this runs: when a piece of a
face goes, the pieces left are numbered anew.

## Plain bodies

The smallest box or round bar around the body, of those that lie along one of its own
directions: its flat faces, its round axes, or the axes it is drawn in. The 16 directions
with the largest faces are tried. The bar is the smallest circle around the outline seen
along the direction.

The body keeps its mass: its material gets the density times the volume of the real body
over that of the plain one. The centre of mass moves to the middle of the box; the stiffness
and the moments of inertia are those of the plain body. The dialog says how large the plain
body is beside the real one.

## For an analysis alone

`Analysis::simpler` names the body, the faces of each step and the size they were looked for
with, or the plain body. `Source::made_simpler` replaces the solids before anything reads
them: meshes, stamps, pictures and every kind of study follow without knowing of it, and a
change makes old solutions out of date.

- It holds for the whole analysis, not for one study: studies share the bodies and may share
  a mesh, and one can feed another. Two shapes of a body need two analyses.
- Faces that stay have the names they had, also the pieces of a face some of which are gone.
  Restraints and loads stay where they are. Detail something stands on is not offered to go.
  A plain body has new faces: what stood on the old ones is told as lost and picked again.
- When the part changes, the steps are made again by name. Faces that are gone are passed
  over; a step that cannot be made ends it there, and the next solution says so.
- A design trial (a graph, a shape study) makes its trial solids simpler the same way.
- Every solution notes which bodies were simpler and how much of their volume is left.

A round that is taken away leaves a sharp corner, where the stress of a linear study grows
with every finer mesh. The help says so; the choice is the person's.

## In the window

Only slivers are marked to go at first: anything else may have been drawn for a reason. A
click on a row or on a face in the view marks it, a second click keeps it; one button marks
all. Zoom to it frames the row clicked last. Show what is left
computes; so does OK when it was not done. When something turns out to stay, OK tells it
once and marks it in the list; the next OK takes the rest.

With several bodies an analysis lists them, those in a simpler shape with a mark. Going to
another body keeps what was set for this one.

## Left out

- Told after a run what stress a hole taken away would have had at its rim. For main
  stresses s1 and s2 across its axis at that place it is the larger of 3 s1 - s2 and
  3 s2 - s1 (a round through hole far from edges). Until then the help warns.
- A plain box with the inertia of the body, for motions; the box here has its size.

- Faults of a read body (gaps, overlapping faces) found and healed by kind.
- An outline pulled straight as a plain body, beside the box and the bar.
- Threads that are only a mark on a hole: they are no faces.
