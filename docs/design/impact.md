# Impacts and drops

`kangal-impact` follows short events: a part that falls on the floor, two parts
that hit each other, a bar shot at a wall. It is a pure crate: meshes, materials
and speeds go in; histories, fields and a verdict come out. It knows no
documents and no window.

| Where | What |
|-------|------|
| `study.rs`, `drop.rs` | what goes in: bodies, floors, holds, loads; a drop from a height |
| `run.rs`, `run/` | the way through the time: made ready, forces, moves, the next step |
| `bodies.rs`, `inner.rs`, `step.rs` | elements: mass, forces, the stable step |
| `skin.rs`, `search.rs`, `friction.rs`, `contact.rs`, `edges.rs`, `floor.rs` | who touches whom, and the pushes |
| `link.rs`, `glue.rs` | bolts, springs, joints, pieces of welds; layers of glue |
| `bond.rs`, `loads.rs` | bodies that stay together, held nodes, loads over time |
| `limits.rs` | elements that break |
| `wall.rs`, `walls.rs`, `wall_contact.rs` | thin bodies as the middle of their walls ([walls-in-a-blow.md](walls-in-a-blow.md)) |
| `rigid.rs`, `turn.rs` | bodies that do not bend |
| `heavier.rs` | mass added to small elements |
| `energy.rs`, `quality.rs` | the balance and the verdict |
| `record.rs`, `result.rs` | what is written down |
| `hand.rs` | formulas to check a result by hand |

## Two ways to follow a motion

* Without equations (this crate). The forces at one time give the speeds and
  places of the next. A step costs little, but it may be no longer than a wave
  of sound needs through the smallest element. Contact, large motion and
  breaking cost nothing extra. For events up to some milliseconds.
* With equations (`kangal_fe::nonlinear::motion`). Every step solves for balance.
  A step costs much and may be as long as the motion allows. For slower
  events, and for those that begin from a loaded state.

## Elements

The elements, points and laws are those of the static nonlinear engine
(`nonlinear.md`), reached through `kangal_fe::nonlinear::Particles`: gradients on
the undeformed body, logarithmic strain, plastic flow with memory, rubber. A
change of a law reaches both engines.

* Elements of every shape, also side by side in one body. A brick with 20
  nodes takes 27 points: with 8 it could fold for nothing once its neighbours
  are broken.
* The change of volume is shared as there: at the nodes for linear tetrahedra
  that flow or are rubber, over the element for the others, by metal with middle
  nodes only as far as it flows. Without it such elements lock.
* Mass sits at the nodes (`shares.rs`). A parabolic tetrahedron gives its
  corners 1/36 and its middles 4/27 of its mass each, in proportion to the
  diagonal of its mass matrix; equal parts would give the corners none. All
  other shapes give by the same rule. The mass at the nodes makes the inertia
  of a body a little too large and, on coarse meshes, slants its axes: a cube
  of 3 x 3 x 3 cells that turns about an edge staggers by 1 % of its side in a
  quarter turn. It falls with the square of the size.
* A little viscosity acts on the speed of compression, linear and quadratic
  (von Neumann and Richtmyer). It spreads the front of a wave over some
  elements in place of ringing behind it. What it takes is counted.

Bodies whose linear elements are too stiff are named in the notes, as in the static study
([nonlinear.md](nonlinear.md), "Too stiff").

## Laws of their own

A body may have a law that plugs in from elsewhere ([nonlinear.md](nonlinear.md), "A law of its own"). It
is asked once a step with the seconds since the last. One that can become stiffer than at the start is
refused, since the longest stable step is worked out from the moduli at the start. A law that gives no
answer ends the run (`Ending::NoAnswer`): a step here cannot be cut.

## The speed of strain

`Hardening::faster` (`nonlinear/faster.rs`) raises the stress of the curve by the speed `v` of
the plastic strain, after one of two published laws:

* `1 + (v / D)^(1 / p)`, Cowper and Symonds 1957;
* `1 + C ln(v / v0)` and 1 below `v0`, the part of the speed in Johnson and Cook 1983. Their
  softening with heat is left out: a fast blow warms what flows, so at large strains the
  metal is really weaker.

`v` is the plastic strain of the step over its length, so the stress at the end of a step
solves one equation in one unknown (false position). What was above the slow curve flows
away when the strain stops. Tests: a cube pulled at given speeds carries what the law says
(2 %); a bar against a wall stays longer than a slow one and shorter than one with its
highest stress from the start. Lengths of fired bars from publications are not compared yet.

## Steps

Speeds change by half a step, places by a whole one, speeds by the other half
(Verlet's form of central differences). It keeps momentum to rounding and
energy closely, and is stable up to `2 / w` for the highest natural frequency
`w`. No mesh has a higher one than its worst element by itself.

That frequency is bounded for every element from its present shape and its
elastic constants: `w²` is the largest eigenvalue of a small matrix, and the
eighth root of the trace of its eighth power is never below it and at most
some 20 % above. Plastic flow only softens. The bound is taken again after
100 steps or as soon as the nodes of an element moved against each other by a
twentieth of its size; how fast a body turns or flies as a whole does not count,
for that changes no element. A step is 0.9 of it.

A step ends on every point of every table, so a load that jumps acts with its old
value before and its new one after, and a support is where its table says. Where a
point lies a little beyond the next step, two steps share the way.

## Loads and supports over the time

* A load is a field times a `Curve`; its work is booked with the speeds of the step.
* A held node rests, has a speed by a curve, or a way (`Study::ways`: the curve is a
  place in mm). A way gives each step the mean speed that leads exactly to its end. A
  way that jumps is refused: it would need an endless force.

## Rigid bodies

`Study::rigid` names bodies that do not bend (`rigid.rs`).

* Mass, centre and inertia come from the masses at the nodes, with those of all nodes
  that are bonded to the body. Six speeds are followed; the turning is split into turns
  about the own axes (half, half, whole, half, half), each exact, which keeps the
  angular momentum to rounding.
* Its nodes stay nodes for contacts, floors, links and glue, and their springs are made
  with the masses of the nodes as before. That is stable: tying nodes together never
  raises the highest frequency.
* What holds its nodes holds the body: the directions are made independent of each
  other over the mass, six at most.
* It has no stress, takes no part in the verdict on elements and needs no steps of its
  own. A study of rigid bodies alone takes 2,000 steps or more, so that none passes
  more than a small part of a facet.
* Rigid against rigid, or against a floor, the force follows from the spring of the
  contact, not from the bodies. The push over the time is right, its peak is not.
* A body bonded to a rigid one is led by it. Two rigid ones cannot be bonded.

## Heavier small elements

`Settings::added` lets elements that ask for short steps have more mass (`heavier.rs`),
until all of it is the given part of the mass of their body: 5 % at most. The step is
found by halving. It is density, so it adds inertia in every direction: a bar gets
slower by half of the part. `Outcome::added` says how much each body got.

## Contact

* A node below the skin of another body is pushed to the nearest point of that
  skin, along the way there; the three corners take the reaction by their
  weights. Both skins are looked at, so it does not matter which body is named
  first.
* Below means against the facets around the nearest point: at an edge or
  corner their directions together say which side is outside. Facets that look
  the same way as the node's own skin are left out, and so are depths of more
  than half a facet: a thin plate is not hit from behind.
* What comes through a face is first found just below it. A node that is found deeper at
  once came along the side of a crack or round an edge, and is left alone until it is out
  or shallow: a spring there would hold energy that nothing gave. Half a wheel that slid
  off the other half pushed its bearing so with 70 times `m r w^2`. Only what lies in each
  other at the start is pushed out from any depth.
* Beside the edge of a face a node is below its plane but not below the face. The push
  there is the slope of an energy (`edges.rs`) that fades with the way from the edge, over
  a fortieth of a facet and twice the depth, so edges that lie on each other still hold.
  Above one of the faces that meet at an edge a node is outside. A node beside an edge
  must not count fully or not at all, nor be pushed sideways by its distance from the
  edge: both make energy, or break a block against a wider plate down at the first touch.
* The spring has 0.3 of the mass that meets over the square of the first step.
  That mass goes by the weights of the corners, so it is the same for all facets
  around a node. With the mass of the lightest corner, a pressed spring would change
  with the facet found where nodes lie on nodes, and energy would be lost.
  It never shortens the step and gives way by a small part of an element. A
  bar on a wall stays there two or three elements' wave times too long. With
  0.1 it was six to ten, and the spring held 43 % of the energy of a block of
  eight layers; with 0.7 the force overshoots by 30 %. Its energy and depth are part
  of the verdict.
* The step leaves 0.76 of the limit 4 for all springs of a node. Where many
  meet at one (fine against coarse, light against heavy, a floor too) they
  are made softer together so that they take at most 0.7. A spring gives room up
  when others come and gets none back before it lets go: one that became stiffer
  under its load would make energy (3.6 % of a block that strikes a plate, 1.4 %
  without, and that falls with the step).
* The push of a floor is booked as it acts, half before and half after a
  point in time, so it equals the change of momentum to rounding.
* Every spring, of floors, solids, walls and bars, gives back what it took (`giving_back.rs`). In
  the step a node comes by and the one it leaves by, the push is found from the energy, with
  the slowing down by all springs at the place; both sides get the same push, so momentum
  stays. Without it two plates that meet flat part with up to 9 % too much or too little.
  Its energy is `k d² / 2` less `k d a h² / 8`, `a` the whole slowing down there with the other
  forces too: that is what central differences keep. A spring that is pressed evenly holds the
  whole; with `a` of the spring alone a block on the floor seemed to lose up to 1 %.
* Friction is a spring along the face that slips at Coulomb's limit. The number may fall
  with the speed of sliding (`friction.rs`): `f = f_k + (f_s - f_k) exp(-c v)`, from that
  of rest `f_s` to that of fast sliding `f_k`.
* Facets are kept in a grid of cubes. The lists hold until something may have
  moved by the margin they were made with.
* Contact measures from the nodes. A middle node that the mesher pulled off its drawn face
  ([mesher-robustness.md](mesher-robustness.md)) makes a gap begin too small, and an overlap between solids is pushed
  out. `kangal-analysis/src/off_face.rs` warns with the result where that is more than 5 % of the gap; it does not mend it.
* Rigid floors are planes without end, with the same spring.
* With `Study::itself` a body meets itself too. Which facets of one skin may touch
  is told by `kangal_fe::skins::OwnSkin`, the same in the nonlinear case
  ([nonlinear.md](nonlinear.md), "A body that touches itself"). Without it a body
  goes through itself, which the next section finds.

## Bodies in each other

A body that folds onto itself, or a contact deeper than half a facet, has nothing that
pushes, and the energy balances all the same. `through.rs` looks for both afterwards, in
every kept state.

* A node of a skin is moved a little into its own body (0.05 of a facet). There it lies
  in that body once, and in no other. How often it does is counted along a ray: skins it
  leaves less skins it enters. Twice in its own body: that went through itself.
* For another body the node is moved half a facet, as deep as the contact pushes, and must
  also be further than that from the other skin.
* What is so at the start was drawn so and is not told. Each pair of bodies is told once,
  at the first kept state that shows it, with the place on the undeformed part.
* The verdict is then poor: without the push forces are too low and the way too far.
* Not found: what goes in and out again between two kept states, what is narrower than the
  facets of both, and a wall of one row of elements that is thinner than 0.05 of a facet.

## Links

`link.rs`: bolts, springs, connectors and struts without elements of their own.

* Each end holds on to a group of nodes. Their mean place and mean turning (by
  mass) say where it is, followed step by step; a force and a moment are spread
  over them by mass, so they neither bend the group nor make a force of their own.
* A bolt is a beam seen from its middle, where pulling, shearing, twisting and
  bending do not mix. A connector resists along and about its axes, which turn with
  the first end. A strut acts along its line.
* The force on the first end acts at the place of the second one, so the moments of
  both balance wherever the bodies went.
* All links of a node have 0.3 of the limit of a step, and the contacts of these
  nodes what is left of theirs. A given stiffness above that is lowered and the result says how much is
  left; what is held takes all there is, and its energy counts with the contacts.
* A weld is a row of links, one for each piece, with the stiffness it has in a static
  case (`mesh-connections.md`, "Seams"). A piece holds on to the nodes of the
  facets beside it.
* What a link carried is told for the moment when that was most; of a row
  (`Study::rows`) for the moment when the whole weld carried most, so its pieces
  belong together.
* **Links that break** (`letting_go.rs`, `Link::breaks`): from the squares of pull, force across,
  bending and twisting over their limits adding up to 1. The forces are a running mean over some
  five steps, else noise would break it. Then its force falls with the way along the force it
  had, so that a given energy is spent; without an energy it is gone at once. Its energy counts with
  what broke. Exponents of 2 are a choice; no strength of a spot is proposed. A seam has one limit
  for each mm, whichever way the force goes. Limits do not rise with the speed, and springs,
  joints and struts do not break.
* The mass of a bolt that is not drawn is not there. It pulls with `Link::tension` at
  the start, when that is given: then it is so much longer than its ends say.

## Glue

`glue.rs`: at every node of the first face a spring to the facet of the second it lies
on, across it and along it, as stiff as the layer (`kangal_fe::coupling::Glue`) times the
area of the node. The directions turn with the facet.

* It lets go by the rule of the static case, brittle or tough, in the step in which
  it is led too far. In a static case brittle glue goes at the worst nodes first;
  here the time itself says which go first.
* Pressure tears nothing. Where all of it is gone the skins touch like others.
* What was in the part that went is counted with the broken elements, so the energy
  still balances.
* A node has 0.2 of the limit of a step for its glue. A stiffer layer is softened,
  and the result says how much; its strength stays, so it stores more before it
  breaks than the real one.
* Force and counterforce act at both sides of the layer as it is drawn. Their arm, the
  gap, makes a moment that is left out: smaller than the force times the thickness.

## Failure

An element is taken out when its equivalent plastic strain (mean over the
element) or its largest pull passes a limit, when its law says that it lets go
(`About::lets_go`, special-laws.md, "Breaking by the state of stress"), or, where that is asked for
(`Failure::step`), when it allows less than a part of the first step. The last is looked at whenever
the step is chosen anew; the result says how many went that way, because their material did not break. Its nodes and their mass stay, the
skin is found again, its elastic energy is counted as gone. What breaks depends
on the size of the elements: strain gathers in one row of them, whatever their
size. The verdict says so when more than 2 % break.

A stress-strain curve may say that it does not hold beyond its last point. The run ends in
the step in which the mean plastic strain of an element passes it (`Ending::BeyondCurve`).
A body with a breaking strain goes on with the last stress until it breaks: a curve from a
tensile test ends at the largest force, always before that.

Linear elements that flow share their change of volume at the nodes: only the
mean around a node is held, single elements differ by some percent. When some
of them break, the mean of the rest is another one. Taken as it is, that would
be a pressure out of nothing: in a small separate model of this method a torn
bar got 42 % more energy than was put in.
So every node keeps the ratio it had as a factor, and the energy of the volume
that went is counted as gone; the same bar then balances to 0.03 %.

An element that is pressed to less than 2 % of its volume breaks too where the
body can break; elsewhere the run ends and names the place.

## Drop test

The body starts just above the floor with the speed `sqrt(2 g h)`: nothing
happens during the fall. Height, direction and floor are given. It ends when
the body has been off the floor for two passes of a wave, at the latest after
forty. The report has the largest stress with place and time over all steps
(not only the kept ones), the force of the floor, the time on it, the energy
taken up for good, and the rebound.

## Quality

Nothing in the method forces the energy to balance, so the balance is the check:
what came in (motion at the start, work of loads, weight and supports) against
what is found (motion, elastic, plastic, contact, friction, viscosity, damping,
broken). The viscosity is booked as it acts, with its stress at both ends of a
step.

The largest amount off in the run is set against the most the run was given
(`Balance` in `kangal_fe::nonlinear`): the energy of the start and the work of
loads and moved supports, at the time their sum is largest. The text also says
when the error was largest. The window prints both numbers, the error in joules
and in per cent.

* Why the whole run: a bar that starts at rest has next to no energy in the
  first steps, and one with a moved end was called 5 to 7 % off for an error of
  0.1 % of what it had in the end. The price: a large error in a short early
  part of a run counts for less, so the user sees the amount in J beside the
  per cent. For bodies that bring their energy with them, as in a drop,
  nothing changes.
* Why only what was given: a run that makes energy would else be measured by
  its own error and look calm.
* The work of a load or a moved support feels the error too. But it is a force
  or a speed that is prescribed, times something that grows with the
  vibration, while the energy made grows with its square. So the share grows
  with the error. The crate has it as a test, a bar with a moved end and steps
  of 3 times the limit: the work of the support came out 86 times too large,
  the energy made 49,000 times as large as that work.
* The force of a pressure that follows the surface grows with the error too,
  so it was tried by itself: an even pressure on all faces of a block, whose
  work must be the pressure times the volume lost. In a small separate model
  it was so within 2e-6. At half the longest step 0.6 to 0.8 % of the energy
  was off, at the longest step 2.5 % on a mesh of 4 cells (a sudden load on few
  elements), and at 2 times the limit 40 times the energy given. Both engines
  have it as a test.
* Numbers that are not finite count as an infinite share, and so does any
  energy where none was given. A body at rest is off by nothing. A run that
  broke down before its end is poor whatever its energy.
* The parts of the viscosity and of the contact springs are taken of the same
  given energy.

The limits did not change. Motions with equations use the same measure
(`nonlinear.md`).

| Check | fair from | poor from |
|-------|-----------|-----------|
| energy missing or too much | 1 % | 5 % |
| taken by viscosity | 10 % | 30 % |
| held in springs of contacts | 5 % | 20 % |
| depth over the size of a facet | 10 % | 30 % |
| elements broken | 2 % | 20 % |

These limits are ours, drawn from the reference problems.

## Same numbers on every computer

Every element writes its forces in a place of its own; the sums are taken in
the order of the elements by one thread, contacts likewise. The number of
threads changes the time only.

A small study runs on one thread, because threads wait for each other more than
they work: on a loaded computer a rubber block of 1,296 elements, 2,926 steps,
needed 17 s of processor time but 387 s in all with two threads. Its
steps are right as they are: the bulk modulus and the smallest present element
set them. They begin at 1.0e-6 s, fall to 1.0e-7 s while the block is pressed
flat, and stay near 7.5e-7 s afterwards.

## Checks

In `kangal-verify`: `bar_wave`, `bars_meeting`, `bar_on_wall`, `dropped_ball`.
`bar_on_wall` has no formula behind it: it is held against what other programs
published for the same rod (21.33 to 21.42 mm long, 6.95 to 7.15 mm at the
foot; sources in its file). Accepted is what lies no further outside these
values than they lie apart.

## Not built

* A body that touches itself through a wall thinner than its facets are wide is held
  only down to half the wall.
* Conduction during a blow: a point keeps the heat of its plastic work.
* Floors that move or are not flat: a rigid body does both.
* Edges that cross edges: only nodes meet facets.
* A body that becomes rigid, or stops being so, on the way.
* A moment or an angle given to a rigid body.
* Mass added while the elements are pressed small, or only against bending.
* Going on from the end of a run.
* Bars and ropes. Thin walls: [walls-in-a-blow.md](walls-in-a-blow.md).
