# Kinematics of assemblies

A product can hold mechanisms: parts joined so that they move against each
other, driven by commands. There are the joints Revolute, Prismatic,
Cylindrical, Rigid, Spherical, Planar, Universal, Even, Screw, Gear, Rack and
Cable, a fixed part, one command per joint with limits and a law over time,
limits of the other motions, Mechanism Analysis, Simulation with Commands
and the Trace of a point. The behaviour
is the usual one of kinematics in large CAD programs; the layout is a tab of
Assembly Design (KINEMATICS), not a workbench of its own.

## What is stored

A product stores its `mechanisms`
(`crates/kangal-model/src/kinematics/mod.rs`, [kproduct.md](../format/kproduct.md)):

- **Mechanism**: a name, the product whose components it moves (`owner`, as
  of a constraint), the fixed part and the joints.
- **Joint**: its kind, its two parts, the ids of the constraints that hold
  it, the placement of the second part relative to the first where its values
  are 0 (`zero`), its command (`Drive`: the motion and its limits), whether
  its values count the other way, and `turned`.
  Also, all optional: `stops`, how far it goes in motions no
  command drives, and `law`, the value of its command as a formula of `t`, or
  `table`, the same by rows.
- **Gear**: two revolute joints, the sizes of the two wheels (only their
  ratio counts), internal or external, and the phase they mesh in.

`turned` is the angle at the last position kept with whole turns counted.
The placements tell an angle only up to a turn; a gear needs the turns, or
its wheels would jump to other teeth.

The ids come from the product's `next_id`, so a selection item made of one
(`product::constraint_item`) names a constraint, a joint or a mechanism
without doubt.

## Beside the assembly constraints

A joint is made of ordinary assembly constraints. There is one description of
how two parts sit together, and one solver.

| Joint | Constraints | Leaves |
|---|---|---|
| Revolute | Coincidence of two axes, Offset of two planes across | a turn |
| Prismatic | Coincidence of two lines, Offset of two planes along | a slide |
| Cylindrical | Coincidence of two axes | both |
| Rigid | Fix Together | nothing |
| Spherical | Coincidence of two points | three turns |
| Planar | Offset of two planes | two slides, a turn |
| Universal | Coincidence of two points, Perpendicular of two lines | two turns |
| Even | Coincidence of two points | three turns, the twist between the shafts held beside |
| Screw | Coincidence of two axes | a turn, the slide linked to it by the pitch |
| Gear | none | couples two angles |
| Rack | none | couples an angle and a length |
| Cable | none | couples two lengths |

What a joint leaves free is computed from its constraints, not believed: a
joint whose constraints leave another motion is refused when it is made, and
marked in the tree and in the analysis when a later edit breaks it.
`kinematics/axis.rs` names the kind from the motions left, for the check of a
joint made and for Joints from Constraints alike. A screw is checked as the
cylindrical joint its constraints make: they do not tell a pitch.

The simulation changes placements only. Constraints of the product that
belong to no joint (an Offset that holds the slide where it is) do not take
part, and are not changed until Keep Position.

Deleting a joint keeps its constraints. Deleting a component deletes its
joints; deleting a joint deletes the gears, racks and
cables on it.

## Making a joint

The dialogs open at once with empty boxes: line 1, line 2, plane 1, plane 2 in
turn of the two parts. The distance between the planes is what it is now until
it is typed, so making a joint does not push parts along the axis. OK adds the
constraints, brings the parts together, and sets the zero of the joint there.
The part nearer the fixed one becomes the first: values are of the part that
moves. The joint goes to the mechanism selected in the tree, else the newest
one of the active product; with none, a new one is made. Its fixed part is a
component held by a Fix constraint, if there is one.

### Joints from constraints

For every two components with active constraints between them and no joint,
the motion those leave decides the joint. When they leave none and exactly one
Angle (else exactly one Offset) holds the last motion, the joint leaves that
constraint out and gets a command in its place: that value was the position.
Pairs that leave another motion are counted in the note.

## Moving it

`kinematics/machine.rs` builds the rigid bodies of the mechanism over
`kangal_solve::rigid`. The parts of the joints, and what is fixed together with
them, are free; the fixed part and every other component are held.

- `kangal_solve::joint::Coordinate` is the angle or length of a joint, unwrapped
  to within half a turn of where it was. Its axis is found in the frame of the
  first part from the pair at `zero`, so it does not depend on the position.
- `Linked` holds a coordinate at a value (a command), or the sum of one and a
  multiple of another (a gear).
- `Rigid::follow` takes a command to its value in steps of at most 0.1 rad or
  5 mm. Each step starts from where the last two lead, which carries a
  linkage past a position where it could go two ways, and is halved when the
  solver does not follow. Where even the smallest step fails, the mechanism
  can go no further and stays at the last position reached.

### Limits

`Machine::drive` (`kinematics/drive.rs`) looks after each of its steps
whether a joint has gone past a limit of a motion that no command drives. If
so the last step is halved from its start until the mechanism stands just
before the limit (a millionth of a micrometre), and says which joint it is. A
joint that is past its limit already may come back, not go further. The
limits of a command are those of its slider.

### Stop at a clash

The same halving stops the simulation before two parts run into each other,
to a hundredth of a millimetre of the step. What a clash is, the space
analysis says ([clash.md](clash.md)): parts that cross by less than the
contact band touch, so a pin in its hole does not stop anything. Pairs that
clash already when the dialog opens do not count. Two parts that move as one
are not looked at; two that move against each other are. The two parts the
mechanism stopped before are drawn highlighted and named in the State row.

### Laws

A command can have a law: a formula of `t`, the time in seconds, that gives
an angle or a length (`36deg * t`, `20mm * sin(90deg * t)`). It reads the
parameters of the product as they are when the simulation opens. As soon as
one joint has a law the list of the simulation has a row for the time; its
slider and Play then take every command with a law to its value at one time,
in at least 200 pieces over the whole duration, so that they move together.
A law that gives more than the limits of its command stays at the limit.

A law can be a table of times and values instead (`kinematics/time_table.rs`,
`kangal_motion::table`). Its pieces are polynomials, so its speed and acceleration
are exact and not taken from values beside each other. Three ways between the rows:

- **It rests at every row**: `h u^3 (10 - 15 u + 6 u^2)` with `u` from 0 to 1, at the
  most `1.875 h/T` fast with `5.7735 h/T^2`. Dwells are two rows with one value. Tables
  of several joints run on one time, which makes them the key frames of a motion.
- **Never beyond the rows**: cubic pieces with the slopes of Fritsch and Carlson
  (1980). The acceleration jumps at the rows; a mechanism study says so.
- **Without a jerk**: the cubic spline, straight at its ends or closed. It may go
  beyond the rows; the window tells how far.

Before the first row and after the last it stands still, or it begins again, for
which the last value must be the first.

### Zero Here

Edit Joint can count a joint's values from where the parts are now: `zero`
becomes their placement, `turned` 0. The gears, racks and cables on it get
the phase they have at this position, found from the mechanism without them,
so nothing moves.

The degrees of freedom are the unknowns less the rank of the equations, of
the whole mechanism at its position. A planar linkage in space has more
equations than it needs; the rank does not mind.

### Even shaft joint

Two shafts whose axes meet, with a constant-velocity joint between them. The points
are brought together by a Coincidence. The joint keeps the direction of each shaft in
its own part and adds one equation (`kinematics/even.rs`, `Relation::Untwisted`): with
two directions x, y across each shaft, `x1 . y2 - y1 . x2 = 0`. The turn from one shaft
to the other is a bend by `b` about an axis across them and a twist `g`, and the left
side is `(1 + cos b) sin g`: nought for no twist only, at any bend below 180 degrees,
also while the bend changes. The directions are taken where the joint has its zero, so
the shafts turn alike from there. With 30 degrees between them a single universal joint
runs up to 4.1172 degrees ahead and behind (test). A mechanism study refuses it by name.

### Gears

The two joints have a part in common, the one that carries both wheels. Seen
from it the wheels turn opposite ways (external) or the same way (internal),
at the inverse ratio of their sizes. A rotor on an eccentric whose ring gear
has 3 teeth for 2 of the housing's gear is an internal gear between the
housing-shaft and the shaft-rotor joint: the common part is the shaft, and one
turn of it turns the rotor by a third.

A size can be typed (teeth) or taken from a circular edge or a cylindrical face
of each wheel, its pitch radius; a rack takes its travel, the circumference,
from the pinion's the same way.

### Racks and cables

A rack links the length of a prismatic joint to the angle of a revolute one
(mm per turn, the circumference of the pitch circle), a cable the lengths of
two prismatic joints. Which way an axis counts comes from the constraints, so
a rack that runs the wrong way is given a negative travel. Two slides in line
count the same way for a cable: a ratio of -1 is a weight that goes up as the
other goes down.

### Joints on curves

*Point on Curve* (`JointKind::PointCurve`) keeps a point of one part on a curve of another,
*Rolling* (`JointKind::Rolling`) lets curves of two parts touch in a plane, with or without
slip. Both stand on elements of the parts (`Joint::on`) and make no constraints. An edge
stands for all that go on from it smoothly (`kinematics/edge_track.rs`): one curve, counted
by its length, which is summed by Gauss over pieces; closed without an end, open with a
stop at both ends.

The place on a curve is no unknown of the solver (`kangal_solve::track`). It follows from
the poses: the foot of the point, or the place where both tangents run alike and the way
between the curves is square to them, by Newton from where it was last. There the distance
does not change with the place, so the equations have the rows of a point on the tangent;
rolling, `L1 - e L2` stays the same, has the row "no motion along the tangent at the
contact". Speeds and freedoms need nothing of their own. A command along a curve asks for
`tangent(s) . (point - curve(s)) = 0` at the length `s` wanted.

- Curves roll from where the parts touch when the mechanism is read; no phase is stored.
- Rolling holds the curves in contact, not the parts in the plane: other joints do that,
  and planes that lean to each other are refused.
- Two straight curves, or two bent alike, have no one place of contact and are refused. A
  pin in the round end of its slot is a point on a curve.
- The edge where two round faces cross is known by points; a point may go along it, but
  nothing rolls on it.
- The forces of these joints are not known: a mechanism study refuses them by name.

## Trace

The path of a point (a corner, the centre of a circular edge or of a sphere)
while one command goes from its lower to its upper limit, the others held:
drawn in the view, with its length and extent, seen from the product or from
a component as if that one stood still. Its points go to a table on request.
Nothing is stored in the product: the path follows from the mechanism at any time.

On request OK gives the path to the part it is seen from, as a Curve from a Table in the
axes of that part (`kinematics/way.rs`, `Workspace::add_given_features`), and beside it the
borders of the slot a round pin needs: the parallels of the path at its radius. The curve
is frozen: a part that followed a product that holds it would make a ring. A path that runs
over itself is given once: the first loop, or the longest piece in which it does not turn
back. The slot is refused where the pin is wider than the path bends, for a path out of a
plane, and for a straight one, whose plane is not told.

## Graph

The way, the speed and the acceleration of a joint or a point, over the time or
over a joint (`kinematics/graph.rs`, `kangal_solve::rigid_rates`). The motion is one
command that goes evenly over its range in the seconds typed, or the laws.

The equations of the joints hold all the time, so their derivative is nought:
`J v = b`, with the speeds of the commands in `b` (Haug 1989, chapter 3). `J` is the
Jacobian the solver has, so the speed at a place is exact and does not depend on the
steps. The acceleration is the change of that speed along the motion: `v` solved
again a hair (a ten-thousandth of a radian) to both sides. What the laws themselves
speed up by is added.

The greatest speed and acceleration are looked for between the steps too
(`graph::greatest`): beside each of the highest steps the mechanism is moved to
places in between until the top is found. Beside a gap only the steps count, for
there the values may grow without end. Read at the steps alone, a crank of 45 with a
rod of 160 and twelve steps a turn would tell 730.9 mm/s for 751.9.

Where the parts stand in line and could go two ways the rank of `J` falls: no speed
is told, the curve has a gap and the window counts them. A mechanism with a freedom
that nothing drives is refused.

Test: crank 50, rod 150, one turn a second against the closed formula (Norton, Design
of Machinery, 2012): the slide goes 331 mm/s at the most.

## Distance in Motion

The exact distance of two components (`clash::min_distance_moved`, the one
Distance Analysis gives) at each of the positions a command goes through
(`kinematics/range.rs`, the same as Trace), worked out side by side: a curve,
the least value and where it is, a table on request. It is measured where the
steps are; the least value between two steps can be a little less. Where the
kernel refuses a position the triangles answer, with their accuracy
([clash.md](clash.md), "When the exact way gives no answer").

### Belts

A belt or a chain (`JointKind::Belt`, `kinematics/belt.rs`) ties the angles of the
revolute joints of its wheels: the radius times the turn is the same for all, against the
sense for a wheel that presses on it from outside. Two wheels of which one lies outside are
a crossed belt. Each wheel after the first is linked to the first one, as a gear; the first
two stand in the kind, the others in `Joint::wheels`. A mechanism study has it as couples of
the same ratios; `kangal_motion::Belt` with its pull and slip is chosen there.

Its length (`round`), with `s` = 1 for a wheel it runs round to the left and -1 for the
others: from centre to centre `e`, `D` apart, `k = (s1 r1 - s2 r2) / D`, the normal
`n = k e + sqrt(1 - k^2) (ey, -ex)`, a straight piece between `c + s r n` of the two, and
round a wheel the turn of `n` from one piece to the next. Refused where `|k| > 1` and where
a third wheel is not touched. For a length wanted the last wheel is moved in steps and by
halving (`moved_for`): the window says how far, the parts are not moved, for its place is
a matter of the frame. Axes that move against each other are not known: every wheel needs
a part in common with the first.

### A table over another joint

A table can go over the command of another joint in place of the time
(`TimeTable::over`, `kinematics/follow.rs`): the lift over the angle of a cam that is not
there. Such a command follows wherever its lead goes, by hand or by a law, in the same
steps; a row of it in a list moves the lead. With `y(x)` its speed is `y' x'` and its
acceleration `y'' x'^2 + y' x''`. The lead needs a command of its own that follows no other:
no rings, no chains. A follower that was moved off its table is brought to it on the next
way. A motion study refuses it by name: there the lead may be pushed, not told.

## Clashes in Motion

Which parts run into each other while a command goes through its range
(`kinematics/clashing.rs`): the clashes of the simulation (`clash::depths_after`) at
every step, without a stop. For each pair the border between a step without and a step
with a clash is halved to 0.01 mm or a thousandth of a degree. A clash that begins and
ends between two steps is not seen, and the window says how far apart they are.

### Between two steps

With **Also between the steps** (off at first) each pair is asked at every stretch between
two steps in which no step met it (`kinematics/between.rs`). `d0` and `d1` are the gaps at its
ends, `s` the way the corners of the box of the one go as the other sees it, the lesser of the
two views, measured over four chords and taken 1.15 times for the arcs. While
`s < d0 + d1 + 2 b` nothing can have gone deeper than `b`, the 0.4 mm of a contact (Mirtich
1996, conservative advancement, told by ways in place of speeds). Else the middle is looked at
and each half again, at most 96 places; what is left then is told as not decided. The gaps are
those of the boxes when they do, else the exact ones less their accuracy. By hand: a plate 1 mm
thick passes another in one step of 5 mm, free at both ends, touching from 0.2 to 0.4 of a
second at 10 mm/s.

A stretch beside a step with a clash is not asked again, and a mechanism that goes out and back
between two of the four places would escape.

### How deep

How deep they go into each other is the least move that takes them apart, as in Clash.
Its greatest is looked for by the golden section between the steps beside the deepest one
(`deepest`). It is not told where only the triangles say that the parts cross.

Simulation with Commands can light up the same pairs where it is, on request, for it
costs a check at every picture.

## Swept Volume

The union of a component's solids at every position. A boolean of hundreds of
solids whose faces lie nearly along each other does not survive, so their
distance functions are joined instead (the least of them) and the surface is
found on a grid of cells, as for a Generative Texture. The mesh is therefore
approximate, by the cell and by the steps: what lies between two positions is
not filled, and the window says how far the component goes from one to the
next. The mesh is shown and saved as STL; nothing is stored. An imported mesh
has no distance function here and is refused.

The way is that of W. Schroeder, W. Lorensen and S. Linthicum, Implicit modeling of
swept surfaces and volumes, IEEE Visualization 1994: the least distance over a row of
placed copies on a grid, then its skin. It stays with the positions given and with the
grid as a whole: no search for a best moment between two positions, and the skin is not
followed from cell to cell. A finer result comes from more positions.

## Mechanism Analysis

The degrees of freedom without and with the commands, the joints with their
parts, values and faults, and what is to be done: no joint, no fixed part, a
part tied to nothing, a joint that does not work, freedoms without a command,
more commands than freedoms.

Below that, as information and never a warning: joints that hold only what others
hold too and may be left out (the second hinge of a door), and joints that hold
something twice between them though each is needed, as in every linkage in one
plane ([assembly.md](assembly.md), "Held twice"). The commands do not count there.

## Simulation

A slider for the chosen command, its value typed, steps forward and back, Play
and Pause. As Explode does, the dialog moves the placements of the document
inside one undo step: closing it rolls that step back. **Keep Position** makes
the position the product's own (one undo step): the placements, `turned` of
the joints, and the values of the Offset, Angle and Fix in space constraints
outside the joints that the motion broke, or the next Update would undo it.
Reset goes back to where the dialog opened, or to the position last kept.

Play is `Session::tick(seconds)`, called by the front end once a frame. It
sets the slider as the user would, so the journal records it, folded to the
last value. An agent without a clock sets the slider or presses the steps.

## Not built

- Joints on surfaces, and the forces of those on curves.
- The envelope of an edge that is no round pin, and a trace that follows its mechanism.
- A tensioner that moves while the belt runs.
- A film of a motion, and keys for the camera and for what is shown.
