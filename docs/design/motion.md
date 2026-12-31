# Motion of mechanisms

Crate `crates/kangal-motion`: bodies with joints, stiff or bending a little, moved by drives, weight, springs, friction, stops and contact. It
gives the forces that drive a mechanism and those in its joints over time, and the loads of one part at a moment. It knows
nothing of documents; it builds on nothing but vectors. Kinematics alone (where the parts go) is in
[kinematics.md](kinematics.md) and stays there.

The engine has tests and reference problems, and the Mechanism study in the window uses it. Not built: a static or fatigue
case that takes the loads of a part (`loads_at` gives them).

## Interface

`Model` tells everything in one position and one frame, the one the parts are drawn in: `Body` (mass, centre, inertia,
`fixed`), `Joint`, `Coupling` (gear, rack, cable), `Drive`, `Push`, `Spring`, `JointSpring`, `Stop`, `Contact`, `Teeth`, `Belt`, `Cam`, weight,
`StartAt`. `run(model, settings, watch)` gives an `Outcome`:

| Part | Holds |
|---|---|
| `freedom` | free motions, those left to the forces, equations said twice and the joints among which they are |
| `moments` | places, speeds, accelerations; per joint value, speed, force, moment and which components are not determined; per drive effort and power; every force on every body; energies |
| `peaks` | the moments of the largest forces between them; `every()` has both by rising time |
| `quality` | energy that went missing, how far the joints came apart, steps, whether something jams |
| `ended` | why it stopped before its time: locked, too stiff, drives against each other; what was until then stays |
| `loads_on(model, moment, body)` | all that acts on a body, turned back into the drawn position, with its own inertia: in balance |
| `telling_moments(model, body)` | the moments at which any of these loads is largest or smallest |

Any consistent units; the program uses mm, s, t, so N, N·mm and mJ.

A drive follows a law of the time (`How::Follows`) or pushes with a force or torque that may depend on time, place and speed
(`How::Pushes`). A law from a formula has no derivatives: `Law::of_values` takes them from five neighbouring values, never
outside the time asked for.

## Equations

Each body has six coordinates of its own: the centre of mass and a unit quaternion. Joints are equations between two bodies,
made of three measures (`equation.rs`): the way of a point along a direction, the cosine between two directions, the angle
about an axis with its turns counted. This was chosen over joint angles as coordinates because closed loops, which most
machines have, need no cut; because every joint gives its force at once; and because a new joint is a new list of measures.
The price is larger systems, which does not matter for tens of bodies.

For given places and speeds the accelerations `a` and the forces `f` of the equations follow from

    M a = Q + J' f        J a = c

by `J M⁻¹ J' f = c - J M⁻¹ Q`, scaled to a diagonal of ones so that lengths and angles compare, with a pivoted Cholesky
factorisation (`linalg.rs`).

**Joints that hold twice.** A flat linkage of hinges holds three motions out of its plane twice. The factorisation finds the
rank; the combinations of forces that do nothing are kept. The forces are the shortest answer, and `JointNow::undecided`
marks each component that such a combination reaches: rigid bodies do not decide it, and it must be shown as not determined.
Components that none reaches are exact. Equations that contradict each other are an error (`Fighting`), not a compromise.

**Limits.** Masses more than about 10⁸ apart cannot be told from doubled joints. A gear passes a pure moment; what its teeth
push on the bearings across is not in the forces. Freedoms are counted at the start: a linkage that starts in line with
itself counts one more than it has elsewhere.

## Time

When the drives leave no freedom, nothing is integrated (`follow.rs`): places and speeds solve the equations at each time,
starting from where the last speeds lead, in steps of at most 0.15 rad. A jump to another way of closing counts as a failure and
halves the step; when the step vanishes the linkage is locked there. So does a contradiction of the accelerations, unless a drive
says what joints or other drives say too: only such drives can fight.

Otherwise (`integrate.rs`) the accelerations are integrated with the explicit pair of Dormand and Prince of order 5(4) and a
step that follows the error. After each step places and speeds are brought back onto the joints with the least motion in the
measure of the masses (Eich 1993). Considered instead:

| Method | Why not |
|---|---|
| Implicit methods of the generalised-alpha family on the equations as they are (Arnold, Brüls 2007) | They damp or lose accuracy of low order, need the derivatives of every force, and their systems are singular with doubled joints. They win where stiffness is not of interest; here the stiffness is that of stops and contacts, whose blows must be followed anyway |
| Stabilising by added springs on the joints (Baumgarte 1972) | Its constants have no right value and it leaves the joints open |
| Joint coordinates | Loops must be cut, and the forces come in a second pass |

Very stiff dampers make the steps small. After `most_steps` the run ends with `TooStiff` and keeps what it has.

A linkage that is driven to its lock makes the steps vanish too: the speeds grow without limit there, and the error of a step
with them. So where the steps end, the joints and drives are asked to hold a millionth of the whole time later; if they cannot,
the end is `Stuck`. A contradiction of the accelerations only refuses the step, unless a drive repeats something (as above).

## Rest

With `Settings::from_rest` a run first looks for the place where all is in balance (`balance.rs`) and starts there.

- The drives stand where they start. The mechanism has no speed; what is out of balance is then the acceleration of its free
  motions, which `acceleration.rs` gives with the joints in it.
- The free motions are made from the motions of all bodies by letting the joints through what they let, and are orthonormal by the
  masses. How their accelerations change when the mechanism is moved a little along each (and brought back onto its joints) is
  its stiffness over its masses, the bend of the joints' ways included. Its values are squares of circular frequencies.
- Each step goes by pull over the *size* of that value: also where the stiffness is negative it goes downhill, so it leaves a
  crest and ends in a hollow. A step is halved when it is pulled back there harder than half of the pull it came with. No turn above
  0.3 rad and no way above a fifth of the size at once. After 400 steps it is `NoRest`: something falls or is pushed on without end.
- What is drawn exactly on a crest stays there and is told as not stable.
- Damping is what dampers and motors take along each shape over twice its circular frequency: right while it is small.
- Dry friction and contacts are left out, for with them there are many places of rest. The study says so when there are any.
- A force without energy of place (it turns with its part) makes the stiffness `A` uneven: `Rest::without_energy`. Its even part then
  says nothing of whether the place holds, for a swing can gain from the force each time. `Rest::grows` is the largest real part of
  the roots of `s² + s D + A = 0`, from the motion over a short time put after itself 40 times (`linalg::growth`); the verdict goes by
  it, and no single swings are told. Slower than 1e-4 of the fastest swing is taken as not growing.

Checked (`tests/rest.rs`): a bar that hangs and one on its head, a double pendulum `g / l (2 -+ sqrt 2)`, a chain of links whose slopes
rise evenly, two links under a push that turns with the lower one (holds, grows, falls away), a load on a spring with a damper, a force that falls with the way, a stop.

## Forces by table

Force by Table (`forms/mechanism/table_force.rs`): a force or pressure on faces of one part, or an effort in a joint, by a typed table
over the time or the angle, length or speed of a joint; straight between its points, held at its ends or beginning again. A force
on faces is a `Push` whose course asks the joint `by`; one in a joint is a `Drive` that pushes, and stands in the table of the drives.
A joint is told by its place in the list of the study. A pressure is that times the areas of the faces with their directions, so
only what does not cancel out pushes.

## Forces

- **Friction** (`friction.rs`): Coulomb on what the joint carries, `coefficient * pressing force`, with the radius of the pin and
  the length of the guide deciding how moments press. Below the speed `Model::slow` (1 mm/s) it falls to nothing, so what sticks
  creeps, slower than that. Forces and friction depend on each other and are solved in turns; when they do not agree the joint
  jams, which `Quality::jammed` says. In a joint that holds twice the friction rests on a split that is not determined.
- **Stops and contacts** (`bounce.rs`): a spring whose force grows with the speed of approach (Hunt, Crossley 1975). How much
  must be lost follows exactly from the part of the speed that is left, because the equation separates:
  `y - ln(1 + y) = -y e - ln(1 - y e)`, `y = a v0`. No table and no fit. A tile that approaches faster than the surfaces met
  (the edge of a sliding box passes it) takes no more than at the meeting.
- **Contact** (`contact.rs`, `skin.rs`): both surfaces are cut into tiles; each tile behind the other surface is pushed back by a
  bed of springs, pressure per depth (elastic foundation, Bei and Fregly 2004). A body that has gone through more than half of a
  thin wall is not pushed back.

## Bodies that bend

`Body::bends` (`bending.rs`) gives a body a few shapes. Its frame goes with its centre of mass and does not turn with the
bending, so point `k` is at `c + A (X_k + S_k y)`. The shapes have a mass of 1, are square to each other and move neither the
centre of mass nor the body as a whole; the sums `first` (`m X S'`) and `second` (`m S S'`) over the masses then
say all of the inertia, and nothing of the mesh is needed. The body has 6 coordinates and one for each shape, with their own
block in `M`.

- **Riders** (`Body::riding`): joints and loads never stand on the bending body but on bodies without mass that ride on its
  places. `riding.rs` leads their speeds and forces to the body's coordinates, so joints, friction, springs and stops
  are the same code as for stiff bodies.
- **Stiffer by pull**. A blade that turns is stiffer; a body with shapes alone gets softer instead and falls over. Two things are
  taken along: the stiffness from the pull of the masses, six tables with the products of the turning speeds, and that from the
  forces at the places. The second needs no force: how much a place comes nearer along each axis when the body bends is
  `y' G y / 2`, so it is part of the way of the place (`BendNode::nearer`), and a joint that holds the place does the rest. The
  tables also stand in the change of the moment of momentum, without which energy is made or lost.
- **No shape is left out.** How a body gives way at a joint is made of all its shapes, the quick ones too: without a single one of
  them the arm below lags 64 to 74 mm instead of 92. Shapes too quick for the steps are slowed instead, as far out under a
  force at rest as before: with all above 500 rad/s slowed the arm still lags 91.9 mm.

Limits: small bending, up to a tenth of the size. A body that bends cannot start at rest from balance, have contacts, teeth,
belts or cams on it, or give its loads at a moment. Its shapes are those of the places kept: one that slides along it needs
shapes that go with the contact, which are not built.

A Mechanism study takes up to three [condensed parts](condensed-parts.md) (`forms/mechanism/bent.rs`). A joint goes to the kept place
that shares a face with it; one without is refused with its name. Pictures show the part stiff; the chart of the bending
shows how far each place is from there.

Checked (`tests/bends.rs`; `kangal-condensed/tests/known/arm.rs`): all speeds and gains against differences, first without and then
with the stiffening tables; energy and momentum of a free tumbling body to 1e-9 over 5 s; two masses on a spring in closed form;
an arm of 1 m that is spun up to 40 rad/s in 2 s, lying two ways in space.

## Teeth

`Teeth` (`teeth.rs`) are two wheels in joints on one common part. With the unit vectors `a` from axis to axis, `z` along the axis and
`t = z x a`, the flanks touch at the pitch point along `n = +-(cos al cos b t + cos al sin b z) + sin al a`, `al` the angle of
pressure, `b` that of the teeth to the axis; a wheel with inner teeth has a radius below 0.

- `Flanks::Exact`: the coupling keeps the ratio. Its pure moments are replaced by the force `T / (r cos al cos b)` at the pitch point, so
  the bearings get what the teeth push across, apart and along. That moves nothing, but friction in the joints sees it.
- `Flanks::Give`: no equation. Each flank is a spring with the loss of a blow along `n`, met after half the play. The stiffness is even or
  goes with the place in the pitch, a wave stands for errors of the flanks. The wheels swing against each other at `own_swing`.

The stiffness from the shape (`tooth.rs`) adds what a tooth bends, shears and is pressed, what its rim gives (Sainsot, Velex, Duverger 2004)
and how both flatten, as an integral over the true flank in twelve Gauss points on eight pieces on each side of the base circle. Below the
base circle the flank goes straight to the centre. Two pairs share one rim, which is not counted: up to a fifth too stiff.

Not in it: friction of the teeth, crowned flanks, how the load spreads over the width, worm and bevel wheels, the strength of teeth.

## Belts

`Belt` (`belt.rs`) is not cut into bodies. The state keeps the unstretched length `m` in each free span; its pull is `EA (l / m - 1)`, never
below 0. A wheel passes on `R w / (1 + e)`, `e` the stretch of the span that runs on. That gives the loss of speed, the pulls and the
tensioner on an arm without further rules. Friction holds while the pulls on both sides of a wheel, less `q v^2`, are within
`exp(mu wrap)`; beyond, the belt slides as fast as it takes to keep them at that limit, which it reaches within a twentieth of the time of
a span. A chain is a belt whose running radius falls to `R cos(pi / z)` between two pins. Because the lengths are a state, a
mechanism with a belt is always integrated, also when its drives decide every motion.

## Cams

The middle of a roller stays on the line `r = r0 + s(angle)` around the axis of its cam (`cam.rs`, `Measure::Rim`): an equation, or a push
when nothing holds it back. The push is square to the line, so the guide gets its share. The change of the slope along the line
is part of the drift; without it the acceleration is wrong at once. The table of lifts becomes a periodic cubic line (`lift.rs`), whose
bend has no jumps. `cam_shape` gives the lean of the push and the smallest radius of the cam. A flat follower is not in it.

### The outline of a cam

`outline.rs` goes the other way: from a lift `s(f)` over the angle of the cam and a base
radius `rb` to the outline, for the tool of the Sketcher. The point that touches is
worked out beside the follower and turned back by `f`:

- a flat plate touches at `(s', rb + s)`; the radius of the cam is `rb + s + s''`, which
  has to stay above 0, and the plate reaches `max |s'|` to each side;
- the middle of a roller is at `(e, sqrt((rb + rr)^2 - e^2) + s)`, `e` its way beside the
  axis, and the cam lies its radius below, across the way of that middle.

Checked: a plate laid on the outline and a roller at its distance give the lift back.

## Play and wear

A joint with `Play` (`play.rs`) no longer holds its pin across the axis: the wall of the hole pushes, at the radius of the hole, with a
friction of its own. The tilt stays held, a simplification: a pin that tips in its hole is not followed. Wear (`wear.rs`) is
`k F ds` spread around the pin (Archard 1953), over the kept moments; it does not come back into the motion.

A run cannot start `from_rest` with play, a belt or a cam that only pushes: around such a place there are no small swings.

Checked (`tests/passed_on.rs`, `tooth.rs`, `lift.rs`): the push of 50 N·m, the time through a play, the stiffness of a pair of wheels, pulls and loss of speed of
a belt and its limit, a cycloidal cam, a bar on a pin with play, a pin that wears.

## Loads for a study of stresses

At a moment a part is loaded by its joints, drives, springs, contacts, its weight and its own inertia. The sum is nothing, so the
part needs only a support that carries nothing. `BodyLoads::pull_at(p)` gives the pull on each mass, `g - a - α × r - ω × (ω × r)`,
in the position the part is drawn in. `left` says how well the balance is met; the moments are
compared with force times arm, for an evenly turning part has none.

## The largest forces

A blow on a stop lasts about 2 ms, the kept moments of a second lie 5 ms apart: most of such
blows would fall between them. So every step of the reckoning is looked at (`peaks.rs`): what each
joint, drive, stop, contact, pair of wheels, belt and cam passes, and how fast each body
quickens. Where one of these is larger than at every kept moment, by more than a part in a
thousand, the whole state is kept as a moment of its own, `Outcome::peaks`. One moment serves
all that are largest there, so there are at most as many as things followed, however long the
motion. All of a moment is of one instant; largest values of different times are never put
together. The state is that at the end of a step: the true top may lie a little higher,
by about `(w h)^2 / 8` for a step `h` in a swing of `w`.

The curves, tables and pictures of the study have the kept moments and the peaks. Means over the time,
wear and the balance of the energy go over the kept moments alone, which lie evenly: a mean
would take a blow for as long as they are apart. How far a part bends is not followed between them.

Checked (`tests/losses.rs`): a mass on an elastic stop, `v sqrt(k m)` at `pi sqrt(m / k) / 2` after it
is met, with kept moments that all miss it; before, the study said 0.

## From the product

A Mechanism study (`kangal-model/src/analysis/forms/mechanism.rs`, a described kind) takes a mechanism of the analysed product as
[kinematics.md](kinematics.md) has it.

- `kinematics/geometry.rs` tells it without constraints: components a Fix Together holds are one group, the group of the fixed
  part is first; each joint has a point, the direction its values count along and its present angle and length; gears, racks and
  cables tie two values.
- `kangal-core/src/analysis_mechanism.rs` keeps that with the solids of the analysis (`Source::mechanisms`), with the solids of each
  group, the faces the joints are held by and the laws of the commands. Its fingerprint goes into the stamp, so a changed joint,
  stop, law or place puts the solution out of date.
- `kangal-cmd-analysis/src/forms/mechanism/setting.rs` makes the `Model`: masses from the solids and their materials (one that is
  left out of the analysis weighs nothing), what the study asks for each joint, forces, contacts and springs from its loads. A
  joint by its command follows the law; a command without a law is held.
- The place a joint has in the product is where the motion starts, unless its law begins elsewhere.
- A stop of a joint is as stiff as it takes for all that moves to leave it after about 2 ms: hard against the motion, soft
  enough for the steps.
- Results keep curves for every moment and pictures for as many as fit 3 million places. A joint whose force is not determined in
  some direction is told by the others, "at least".
- `handed.rs` computes the motion again and gives, at the largest force whose time is meant or at any other moment, the loads of one body with the faces they act through: those of
  the joint's constraints, else the round ones about its axis. A body that moves as one with others is refused, since what they
  pass to each other is not known.

- `passed_on.rs` makes the teeth, belts and cams of the loads Teeth of Wheels, Belt on Wheels and Cam and Roller. The pitch circles follow from
  the distance of the axes and the numbers of teeth, the radii of a belt from the cylinders picked.

Limits: a bolt that a connection of the analysis replaces has no mass here. What the teeth of a gear push on the bearings is
in the forces of the joints only with Teeth of Wheels. Parts pass through each other where no contact is given.

## Quality

Two numbers belong beside every result. The *imbalance* is the largest energy that came from nowhere, over the largest that
moved about; the energies given and lost are integrated with the motion. *Apart* is how far the joints are open. Reference
problems are in `kangal-verify`, `problems/motion/`.

## Files

`model.rs` what is given; `bending.rs`, `riding.rs` bodies that bend; `joint.rs`, `equation.rs` joints and their measures; `system.rs`, `linalg.rs` the equations;
`acceleration.rs` one moment; `balance.rs` places of rest; `start.rs`, `project.rs` onto the joints; `follow.rs`, `integrate.rs`, `run.rs` through time;
`force.rs`, `friction.rs`, `bounce.rs`, `contact.rs`, `skin.rs`, `teeth.rs`, `tooth.rs`, `belt.rs`, `cam.rs`, `lift.rs`, `play.rs` what acts; `wear.rs` what is lost; `moment.rs`, `energy.rs`, `freedom.rs`, `loads.rs` what
is told; `hand.rs` motions with known answers.
