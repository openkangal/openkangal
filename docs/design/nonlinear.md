# Nonlinear statics

`kangal_fe::nonlinear`: plastic metals, large displacements, rubber. The load acts
in steps; each step is brought into balance by Newton's method. Bodies,
supports, beds and ties are those of `coupling::Model`
([mesh-connections.md](mesh-connections.md)).

## Interface

```rust
let study = Study { large, stages, watched, ..Study::new(&model, laws) };
let outcome = nonlinear::run(&study, &mut watch)?;   // Outcome { history, kept, ending, .. }
```

* A `Study` has load sets and stages. A stage says the factor of every set at
  its end; between, the factors change evenly. Loading and taking the load off
  is `[1, 0]`; what stays is the last kept step.
* `run` returns `Err` only for a study that cannot begin. One that begins gives
  what it reached and an `Ending`: `Complete`, `Stopped`, or a `Limit` with its
  cause, the part of the stage reached and the place that yields.
* `history` has every balanced step with the displacement of the watched nodes
  and the reactions: the load-displacement curve. `kept` has the fields.

`kangal_analysis::structure::nonlinear` is the door for the program: a
`Structure` with its loads, and `Nonlinear { behaviours, large, stages, control,
keep, watched }`. Each load has its own factor in each stage. The fields of a
step are a `StaticResult`, so every picture and tool of the linear case works on
them.

| File (`kangal-fe/src/nonlinear/`) | Holds |
|---|---|
| `study.rs`, `law.rs`, `result.rs`, `error.rs` | the interface |
| `quality.rs`, `hand.rs` | checks of a step and the verdict; formulas to compare with |
| `setup.rs` | the study checked and made ready |
| `plastic.rs`, `renewed.rs`, `rubber.rs`, `relaxing.rs`, `logstrain.rs`, `tensor.rs` | laws at a point, large strain |
| `point/` | the place where a law from elsewhere plugs in |
| `solid.rs`, `swelling.rs`, `element.rs` | points of a body, its change of volume, one element |
| `follower.rs` | pressure that follows |
| `forces.rs`, `matrix.rs`, `parallel.rs` | forces and stiffness of the model on the free unknowns |
| `joints.rs`, `touch.rs`, `meeting.rs`, `bolts.rs`, `point_joints.rs`, `turning/` | what joins the bodies beside ties |
| `anew/` | elements put right on the way |
| `reuse.rs`, `unchanging.rs` | corrections without a new factor; the stiffness that stays |
| `warming.rs` | the strain warm bodies want to take |
| `newton.rs`, `steps.rs` | one step; the way through the stages |
| `record.rs`, `support.rs`, `recover.rs` | history and quality; fields at the nodes |

## Elements

Plastic flow and rubber keep the volume. An element whose every point must do
so has more conditions than freedoms and locks: it is far too stiff and its mean
stress jumps from element to element. The remedy: the energy is split into that
of the shape, taken at every point, and that of the volume, taken for a piece
with one common change of volume (mean dilatation; a B-bar method written as an
energy):

`W = sum of points w W_shape(F) + sum of pieces V U(v / V)`

| Elements | Body | Piece |
|---|---|---|
| tetrahedra, bricks, wedges and pyramids with middle nodes | metal with a yield stress, rubber | the element; metal as far as it flows |
| tetrahedra with four nodes | metal with a yield stress, rubber | the elements around a node, each giving it a quarter |
| linear bricks, wedges, pyramids | every one, elastic too | the element |
| with middle nodes | elastic, hardly changing its volume (Poisson's ratio 0.45 and more) | the element, as in the linear case |
| tetrahedra, and all with middle nodes | other elastic | each point: the usual element, as in the linear case |

Metal shares only as far as it flows (`apart.rs`). Sharing all of it takes the energy
of the volume off bending: a wall of one element with ten nodes bent 1.38 times as far
as an elastic one, of two elements 1.05 times. So each point of an element with middle
nodes also answers to the difference between its own change of volume and that of the
element, with `K (e / (e + p))²`: `e` is the strain of first yield `Y / 3G` (0.001 for a
body that only creeps), `p` the mean plastic and creep strain of the element at the start
of the step. Without flow that is the elastic element; at ten times the strain of first
yield 1 % is left, so a limit load does not lock. Within a step it stays the same, and
what the flow sets free is booked as its work. Elements that hardly change their volume,
linear ones, laws of their own and bodies that are warm unevenly share all of it.

Because it is one energy, the stiffness is symmetric and exact, also for large
displacements; an F-bar method would give an unsymmetric one, for which there is
no solver. Four-node elements have one point, so a common value inside the
element changes nothing; the patch around a node does, at the price of a
stiffness between second neighbours. They stay a means for quick looks.

A body may have elements of several shapes; each shares after its own row. A law
of its own that answers to the volume itself has no row: every point is alone,
and linear elements lock if such a law keeps the volume. The points are those of
the linear study ([element-shapes.md](element-shapes.md), "Integration"); a
tetrahedron with ten nodes has four. Values go from the points to the nodes by
the linear function that fits them best.

`U = K/2 (1/2 (J² - 1) - ln J)`: next to the usual ones for metals, and it goes
to infinity when a body is pressed to nothing.

## Too stiff

Linear bricks, wedges and pyramids have no inner bending modes here: with large
strain such modes take false shapes (Sussman and Bathe 2014), and their change of
volume could no longer be shared before the elements answer. So the study says where
this makes a result wrong (`stiff.rs`), with the name of the body and what to choose:

* **Bending.** Every wall is followed from skin to skin through opposite faces. An
  element of length `l` in a wall of thickness `H` in `n` layers bends about
  `1 - (1 - 4G/3E) / n² + G/E (l/H)²` times too stiffly, from the energy of an element
  bent evenly. Against a strip worked out apart from the program: 2.92 for 2.90, 3.28 for
  3.35, 1.26 for 1.32. Said from 1.15 on, and always for one layer, which has one even
  stress through the wall; for a tenth of the elements or more.
* **Wedges** from a third of the elements on, when the body flows or hardly changes its
  volume: they lock where the thickness cannot change.
* **A law of its own** that answers to the volume itself, on linear elements.

Before the run the same estimate is made from the size and layers asked for
(`mesh_doubts.rs` in `kangal-cmd-analysis`). More layers alone cure nothing: the
elements must be shorter than half the wall is thick, or have middle nodes.

## Materials

* **Metal**: von Mises, return along the radius, consistent stiffness (Simo and
  Hughes). The curve is true stress over plastic strain, piecewise straight, met
  exactly. `kinematic` is the part of the hardening that moves the yield surface;
  on first loading nothing depends on it. `kangal-matdata` gives such curves, also
  from engineering ones (`Material::hardening_at`); its `AfterEnd` is `Beyond`.
* **Rubber** (`Rubber`), with the volume taken out: Neo-Hooke, Mooney-Rivlin,
  Yeoh (`c10`, `c20`, `c30`) and Ogden (pairs `[m, a]`, energy
  `m / a (l1^a + l2^a + l3^a - 3)`, so the shear modulus is half the sum of
  `m a`). They add up: a material may use any of them together. The first two
  do not follow the stiffening of rubber near its end; Yeoh and Ogden do.
  Fits to measured curves: `material-tests.md`.

## A law of its own

A new law is one type with the trait `point::PointLaw`, handed over as `Law::Own`
(`Behaviour::Own` in `kangal-analysis`). It then holds in nonlinear statics, in a motion
and in an impact, with small and with large displacements.

* It gets the strain at both ends of the step, the numbers the point kept at the start and
  the seconds, and gives stress, slope, new numbers, the energy it holds, the heat and the
  plastic strain gained. It knows no mesh and no solver. The strain is the small or the
  logarithmic one, with the warmth taken off, so a turn never enters a law.
* It says once (`About`) what it keeps (at most 36 numbers, all 0 at the start), its moduli,
  whether its slope is symmetric, whether time counts, whether it can become stiffer. A law
  without a symmetric slope is refused: the equations of these studies are symmetric. An
  impact refuses one that stiffens, because its step rests on the stiffness at the start.
* Every try begins from the numbers of the last balanced step; new ones count only when the
  step is taken. So a law must keep nothing elsewhere.
* A law whose mean stress is only bulk modulus times change of volume says so
  (`shares_volume`); the elements then share the change of volume as for metal and do not
  lock. Any other answers to the volume itself, point by point.
* No answer is a `PointFault`: a step too long, with the share it can take, is cut to that; the
  end of its data or a failure ends the study with a `Limit` that names the place.
* Without a slope of its own a law gets one from differences (`slope_by_differences`, twelve
  answers more for a point): for trying out. The slope has to be that of the step, not that of the
  rate: with the second Newton's method creeps.
* `Turned` puts a law into the axes of its material. `freed` makes a sheet or a bar of any law by
  finding the strains that leave no stress. Neither has a user in the program yet.

The laws of the program go through one function (`element::respond`), which every engine asks;
`BuiltIn` puts them behind the trait, and `point/tests.rs` holds what each law must keep to. Rubber
answers to the large strain itself and relaxation lies over another law: both stay beside it.
Not there: a temperature that changes in a step (a law is made at the temperature of its body, as
creep is), and the change of the stress with it.

A law that loses strength over a length finds the size of its element in the step
(`PointStep::size`).

## Rubber that softens, cords

* **Softening** (`softening.rs`, Ogden and Roxburgh 1999). A point keeps the largest energy `Wm`
  of its shape. Below it the stress is `y = 1 - erf((Wm - W) / (k + b Wm)) / r` of its own; at it
  `y = 1`. The energy of the volume does not count, else pressure alone would soften. The heat of a
  pull has a closed form and is booked while the energy grows. The form with `b = 0` is the
  checked one.
* **Cords** (`cords.rs`): `k1 / (2 k2) (exp(k2 (I - 1)^2) - 1)` in the square `I` of the stretch
  along them, the change of volume taken out, and only while `I` is above 1: without that pressed
  cords would push and the body would bend out at once. They do not soften. One direction in the
  material; the engine takes several.

## Large displacements

Total Lagrangian. Metals and elastic bodies use the logarithmic strain
`1/2 ln C` (Miehe, Apel, Lambrecht): the law of small strains is kept as it is,
with every kind of hardening, and a turn of the body changes nothing. The stress
that works on it is that per undeformed volume; for metals it equals the true
stress to about a thousandth.

The plastic part is taken off the strain as a sum. That holds while the directions
of the strain stay. From one start shape for the whole run a shear of 1 gave 3 % too
little stress, 2 a fifth, 4 less than half. So a point of metal begins anew before
every step after one in which it flowed (`renewed.rs`): with `tau = F S Fᵀ` its elastic
strain is `e = dev(tau) / 2G`, its new start shape `F⁻¹ exp(e)`, its plastic strain as
a tensor 0; the gathered plastic strain stays and the middle of the yield surface
turns with `R` of `F = R U`. The law sees `C` from that shape, and its stress and
slope are brought back to the undeformed body, so elements, loads and the change of
volume (counted from the undeformed body all the time) know nothing of it. Along axes
that stay it changes no digit. An impact begins anew when 0.02 of plastic strain has
gathered. Known answer: metal of `250 + 2000 p` sheared by 1, 2 and 4 carries
`Y(p) / sqrt 3` = 804.4, 1465.5 and 2787.3 MPa.

Elastic bodies and rubber have one energy of the whole strain and need no new start. A
**law of its own** keeps numbers nobody else can turn: it stays with one start shape,
and from a shear of 1 on the result says so (`Doubt::Sheared`).

A pressure follows its face; its stiffness is made symmetric. Forces keep their
direction. Ties hold for large turns, because the weights reproduce positions.
Sliders on curved faces and links to points hold for small displacements only;
links are refused with large ones.

## Equations

Every matrix is put together directly on the unknowns that supports and ties
leave (`u = T q + factor g`), the lower half only, on a structure worked out
once with its elimination order. The equations are always factorised: the
stiffness changes too much from step to step for the two-level iteration.

### Going without a new factor

On 23 725 nodes a correction takes 34 to 44 s for the factor, 10 to 13 s for
forces and stiffness and under one for a solution with the factor. With small
displacements the last factor therefore guides conjugate gradients on the
present stiffness (`reuse.rs`). It is given up, and a new factor made, after as
many rounds as take half the time of a factor (`Analysis::worth`), at least 20
and at most 200. With large displacements every stiffness is factorised: a stiffness that
is no longer positive is how an unstable state is found.

The stiffness of elastic bodies with small displacements never changes. It is put
together once (`unchanging.rs`), and a correction adds only what yields, touches
or is tightened. Their forces are worked out each time.

## Warm bodies

`LoadSet::free_strain` is the strain a whole body wants to take, `warmed` the
same at each node (`Load::Warmed`). It is part of the change of volume: every
piece that shares one wants the mean over itself, from a field that is linear in
each element, as in the linear case. The stress is that of the strain less what
is wanted. An uneven warming brought in as forces only would give right
displacements of elastic bodies and wrong stresses and plastic strains
(`uneven_warming_gives_the_stress_of_the_linear_case`).

## Creep

`Law::Creeping`: `A s^n t^p` at an even stress, `ln A` with the temperature in
it (`Material::creep_rate_at`). When the stress changes the rate is that of the
strain gathered so far (strain hardening). For an even stress a step has the
closed answer `e1^(1/p) = e0^(1/p) + (A s^n)^(1/p) dt`; a step takes the mean of
that for the stress at its start and at its end. Creep and plastic flow share
the direction of the stress, so one equation for its size gives both. Isotropic
hardening only.

Time passes in stages with `hours`. Such a stage begins with a ten-thousandth of
itself and may grow twofold; a step in which the two answers differ by more than
`Control::creep` of the largest elastic strain is cut.

## Relaxation

`Law::Relaxing` puts a `Relaxation` on elastic material or rubber: up to six
branches, each a share of the stress at once and a time in which it dies away.
The memory of a branch follows a closed formula (Simo 1987; Taylor, Pister and
Goudreau 1970), exact for a held strain and a strain that changes evenly. It
works on the stress of the undeformed body, so turning does nothing. The change
of volume does not relax. Time passes in stages with `hours`, as in creep; a
step in which more than a tenth of a share dies is cut, and one in which the
stress at once changes otherwise than in the step before by so much that the
answer may be off by `Control::creep`. Without the second rule a body that
creeps under an even load would end in one step of five times its time, 0.8 % short.

The check of energy counts what the branches hold and what they turned into
heat as one number, `Memory::kept`. A motion over time and the explicit solver
refuse materials that creep or relax.

## Joints

**Faces that can part** are met and answer as in the static case
(`mesh-connections.md`, "Contact"): the same plan, the same law of a node. The
reduction to the lines of the contact is not used: it rests on one stiffness for
all steps, and here every correction has another. The springs of the nodes (a
tenth of the static ones, by the moduli of the laws without strain) stand in the equations of the whole model instead, and
multipliers for pressure and friction are taken over in rounds within a step
until none changes by more than a thousandth.

The remainder is measured as in the static contact: against the loads and the
pushes between the faces that act now, not against what the supports carry. A
light push beside a body stretched by its supports would pass for balanced
otherwise. Where nothing acts, a millionth of the largest forces in the bodies
counts, for rounding. Among the largest forces are those that would hold a warm
body in its shape: one that may grow has none in the end.

**Friction has a limit** when asked (`Contact::most`): the shear a face holds is
`min(f p, most)`. Under high pressure the metal below the face shears before friction is
overcome.

**Overlaps come little by little** (`Nonlinear::eased`): what the faces are in each
other at the start of the first stage counts in full only at its end. `Node::over` keeps
that part apart from the gap, so a gap is never changed. Without it a large press fit
stands in full in the first step.

**A body that touches itself** (`Nonlinear::itself`, `kangal_fe::skins`) meets its own skin
before each step. Two facets may touch when

* they look at each other (the cosine of their directions is below -0.1),
* the way between them along the skin is more than `pi / 2` times the straight way, and at
  least three rings of facets: neighbours round a bend are no pair,
* neither lies behind another wall, and none is deeper than half a facet or half the wall
  below the other.

Only the undeformed and the present shape are asked, so a run that was stopped and goes on
meets the same pairs. Of every pair one facet follows. A step may bring parts together by 0.6 of
what is surely free between them; one that came further is taken again. It needs large
displacements: without them the skin does not move for the equations. Checked by hand: the
force on both sides is equal and opposite, and a ring pinched past its bore stays out of
itself.

**Wear** (`Contact::wear`, `coupling/contact/wear.rs`). A face loses `k p ds` of depth where
it slides by `ds` under the pressure `p` (Archard 1953); `k` is measured for the pair, mm²/N.
Taken off after each step this swings and grows as soon as a step wears more than about
`4 h p / (pi E*)` for elements of size `h`: hundredths of a micrometre in steel. So it stands in
the law of the node instead. The depth opens the gap, and with `p = e (o - k ds p)` a node
answers as a softer spring, `e / (1 + e k ds)`; that is calm for any `ds`. With `repeats` the
way counts so many times: the stages are one repeat of many, all taken in one go, so the
pressure of the worn shape acts for all of them. What a step wore is booked when it is
balanced, by the shares of the two faces; meeting the faces again at the end of a stage adds
nothing. The mesh does not move with the wear, and what the other face lost is booked at
the node that slides over it: for a pin that goes far over a plate its volume is right and
its place is not. `Worn::part` says when the depth comes near the size of the elements.

**A fluid that enters a joint** (`Contact::fluid`). Its pressure `P` stands on the nodes at
the edge of the joint that also belong to a face under that pressure. After every balance it
goes on to all nodes beside a wet one that press with less than `f P`; there both faces get
`P`, beside what is left of the push between the solids, and the balance is found anew until it
finds no further place. In a step nodes only get wet. At the start of the next one a node dries where the solids
press with `f P` or more beside the fluid: that is later than it might, so on the way down the
joint opens a little too far rather than too little. Friction counts the push of the
solids alone. `Entered::through` tells that it filled the joint or came to a line round it
from which it did not start. A slow leak, with a pressure that falls along the way, is not in it.

Neither is followed beyond the largest load, and the linear study refuses both.

**Glue** is the layer of the static case (`mesh-connections.md`, "Glue"). It is
elastic, so it needs no multipliers. After the rounds in which pressure and
friction settle, the nodes that were led too far lose it, in part or all of it,
and the step is balanced again until none does; brittle glue goes at the worst
nodes first. What is gone stays gone in later steps, so a layer that was led past
its strength springs back along a softer line.

**Welds, connectors and struts** are joints between points. Their stiffness
stands in the equations of the whole model, what they hold or drive among the
equations of the supports, with the factor `moved`. The tension of a strut acts
in full from the first step on. Welds and spots stay elastic: a weld that yields
has to be drawn and meshed. With large displacements they turn, and so do bolts
and springs ("Joints that turn"). A kept step tells what each of them carries (`KeptStep::joints`,
`bolts`; `NonlinearStep::fastened`, `bolts`).

With large displacements the faces are met again on the moved bodies before each
step. Directions, areas and pairs of nodes are those of its start. A step
after which the faces had turned by more than 0.1 makes the next one shorter,
and at the end of a stage the faces are met and balanced once more, so what is
kept has the directions of its own shape. Nothing drives the bodies then, so
what slid in the last step is taken as still sliding by the same way; begun from
rest, nodes would hold and slide by turns and find no balance. For the same reason faces that press
may slide by half the distance of two nodes in a step: a push goes to the place
of the other face that was met at its start. A step that slid further by half as
much again is taken again, shorter. Pressure and friction stay with their node. The structure
of the equations is worked out again only when other nodes meet.

**Bolts**: a stage with `tighten` gives the tension and leaves the length free;
afterwards the length it came to is kept and the tension follows the bodies. A
preload that no stage gives is refused.

### Forces that turn along

`turning/following.rs` (`LoadSet::turning`). The loaded face is a grip, as below; its turning `R`
takes the force and the moment along: `R F`, `R M`, spread by the present arms. How that changes
with a small turning `dt` is `dt x F` and `dt x M`, which is not symmetric. It is a product of three
columns and three rows for each load, `U V^T`, and stays beside the symmetric factor of the rest:
with `Y` and `y` solved from `U` and the remainder, `q = y + Y (1 - V^T Y)^-1 V^T y`. Leaving it out
or making it symmetric costs corrections and then the step. When the determinant of the small system
is not above zero the state is no longer stable, as with the factor itself. The rest of the change, that
of the arms at a fixed moment, is symmetric and goes into the factor.

Such a load has no energy of its own, so a load factor of buckling proves nothing: a push along the end of
a cantilever that turns along with it leaves the stiffness positive while the motion grows. Buckling
refuses it and names the motion over time. The way beyond the largest load refuses it too.

### Joints that turn

`turning/`. With large displacements a joint does not stand between points: it
holds on to the nodes of its faces itself.

* **Grip** (`grip.rs`): the nodes of an end with their shares, those of the
  spreading link. Their mean place moves; their turning is the one that fits them
  best (the polar part of `sum(share x arm now x arm then)`; a flat face gives two
  axes, the third follows). For small motions this is the spreading link.
* **Motion**: how the second end moves against the first, along and about axes that
  go with the first end; the turning as a vector whose length is the angle. A
  strut has the line between its ends instead, wherever that goes. A joint to the
  ground keeps its axes in space. A bolt is
  seen from its middle, where its four stiffnesses do not mix.
* **Forces** are the slope of the energy in that motion, spread over the nodes, so
  force and moment balance exactly wherever the bodies went. The stiffness is the
  slope of the forces; the part from the forces themselves is left out where the
  rest of the model leaves it out too. The tests hold both against differences of
  the energy.
* **What is held or driven** has no equation: that would be another one in every
  step. It is a spring 300 times as stiff as the body beside it, so it gives way by
  about a three-hundredth of what the faces there are strained; the result tells
  that motion. A firmer spring would only make the steps shorter where
  bodies turn far.
* Free turning has no end. A spring against turning counts up to half a turn, since
  the angle then begins anew; the window says so when a joint comes near. A
  joint is driven by less than 3 rad.
* Welds and connectors give their forces along the axes as drawn, seen from the
  first part.

## Beyond the largest load

A stage with `follow` finds its load. A step moves one unknown, the one that
moved most in the last step, by a given amount; the load factor is a further
unknown. Beyond the peak the stiffness is negative in one direction. A stiff
spring on the moved unknown makes it positive, so it can be factorised, and two
equations take the spring out again exactly. When the part is not stable even
with that point held, the way ends and says so.

The largest load is the peak before the part snaps through, not the largest
value on the way. A flat roof carries most a little below its first shape; then
the load falls, is zero where the bars lie flat, pulls back, and is zero again
where the roof has turned over. From there the bars are only pulled and the load
climbs without end: it passes the first peak soon and says nothing about when
the roof fails. So `a_flat_roof_snaps_through` looks for the peak before the
flat place only. To compare it with the largest value of the whole history would
be wrong.

A straight part does not buckle by itself: `Nonlinear::start_shape` moves the
nodes a little before any load, usually by the first buckling shape (`crooked`).

## The shape before the load

`structure/nonlinear/unloaded.rs`. The bodies are drawn at `x`, where they are under their loads;
the shape `X` they have without them is looked for. With `y(X)` the end of an
ordinary run from `X`, rounds of

    X = x at first,   X <- X + b (x - y(X))

go on until no node misses its place by more than the tolerance (a ten
thousandth of the size when none is given). This is the way of
M. Bols and others (2013, J. Comput. Appl. Math. 246) and of others before them.
It asks nothing of the law: what yields, creeps or touches does it anew in each
run, from the start.

* `b` is 1, and a half when the miss has grown twice in a row, a run found no
  balance or the rounds are used up; then a half with a quarter, a half and all of
  the loads one after the other, each beginning at the shape found before.
  After that it is refused with the least miss.
* No speeding up from the last two misses (Aitken): in trials by hand it
  needed no fewer runs for what bends far.
* A face that is given a movement ends where it is drawn, so it begins off it by that.
* Forces on faces keep their size and are spread over the faces of `X`; a pressure
  acts square to the faces as they move, at the end on the drawn ones.
* For elastic bodies there is a direct way, balance written on the known shape with the
  inverse of the deformation. Its equations are not symmetric. Not built: the rounds
  give the same shape, with contact and yielding besides.

Checked against: a strip that its load makes straight, in closed form.

## Weak damping

`Study::drag`: where the load finds no balance near by, the part moves on through
a thin syrup to the next one. The force is `c V (u - u0) / dt` on each node, with
the volume `V` it carries and the time of the load as `dt`. `c` is learnt: in the
first step of a stage that balances, the drag takes the wanted part (1e-4) of its
elastic energy; the smaller of what the stages say is kept.

The steps may shrink to 1e-7 of a stage (`calming::LEAST`), not to 1e-3 as
otherwise: a snap is run through in that time. At the end of a stage the part is
let go, the drag taken away, so what is kept is a balance without it. Across a
snap the drag takes the energy that is set free, so its work is no measure of
error there; `Doubt::Drag` looks at the force left at the kept states. Refused
beside creep, relaxation, `Stage::follow` and in motion.

## Bolts in turn, and going on

`Stage::pulls` has the tension each bolt is led to in the stage; `None` keeps the
length it came to. `Stage::pulled` is the part of the way left to that tension a
stage goes.

`Stage::pause` keeps the whole state at the end of the stage (`Outcome::paused`):
displacements, the memory of the materials, bolts and joints, the place the faces
were met at, the books of energy, the length of the next step. `run_on` goes on
from it with the stages behind. To give the whole run to the last digit, the
reused factor is thrown away at each pause, in a run that does not stop there
too: else its corrections would take another way. `Paused::to_bytes` begins with
`NLSTATE1`; another model is refused. The start shapes of points that began anew stand at
its end, only when there are any, and after them the volumes of points whose elements were put
right.

## Things that come and go

`Study::there` lists what can be there (`There`: bodies, ties, contacts, holds) and
each stage names one of them. The stages with the same number are a leg, with a
model and equations of their own (`standing.rs`); from one to the next goes the
kept state (`changing.rs`), so a run that is stopped anywhere takes the same way.

* **What leaves** is taken away at once. The forces that are out of balance then
  are what it has carried: their opposite, on the unknowns, pushes on and fades
  while `Factors::comes` goes from 0 to 1. This holds for bodies, holds, ties and
  contacts alike, without asking each for its forces. A contact that is switched
  on where the faces are in each other is pressed apart in the same way.
* **What comes** finds the displacements `u_b` of that moment. The equations of a
  leg are for the change since then, `u = u_b + T q + (m - m_b) g`, so a tie joins
  the parts as they stand and a hold keeps the place reached.
* **A body that comes** first rides along: an elastic solution of it alone, led
  firmly by the equations it shares with others. Its strain is counted from
  there, with large displacements by taking `X + u_b` as its undeformed places,
  and its free strain from that of the moment or from the one given, which it
  goes over to during the change. What its points remember begins new.
* A body that is not there keeps its freedoms, held still; it has no elements in
  the sums and nothing in the fields.
* The energy in what leaves goes out of the books with it.
* After a change the model is asked again whether it can move without strain.

Refused: in a motion, on a way beyond the largest load, and for a body on which a
link sits (bolts, springs, joints between points).

## Elements put right

Where a body is pressed or drawn far its elements get bad before the metal gives
way. With `Study::puts_right` the run then stops at its last balanced step, the nodes
inside go to better places, and it goes on by itself (`anew/`). Method: Lee and
Bathe 1994.

* **When** (`eye.rs`): the worst corner of an element is below 0.15 of the ideal one,
  a point has less than 0.2 of its volume, a point gathered 0.5 of plastic strain, or
  no step goes on. Three steps lie between two times, 50 times are the most. When
  nothing gets better it is asked again after twice as many steps.
* **Where to** (`places.rs`): towards the middle of the elements around, as long as the
  worst of them gets better. The skin and what is held, joined or watched stay, so no
  volume is lost, and faces, loads and contacts are what they were.
* **What goes over** (`carry.rs`): the elastic strain in the axes of the room, the
  gathered strains, the middle of the yield surface, the work, and the volume over that
  without load. The stress follows from them, so it never leaves its curve. A point keeps
  its own value and gets the difference a smooth field through the old points has between
  the two places: what did not move changes nothing.
* **From where it counts.** The body is counted from the shape it has then, as one
  that comes ([Things that come and go](#things-that-come-and-go)): `Born::from`. It is
  strained there already, so each point has a start shape (`Memory::start`), and a law
  counts by the volume without load (`Solid::ratios`).
* **Balance**: what the carried state leaves over becomes a push that fades while loads
  and supports stand. `Righted` tells it, with the plastic strain before and after.

Refused: small displacements, laws of their own and relaxation (their memory cannot be
turned), bodies that are not equally warm (temperatures belong to nodes), weak damping, a way beyond the largest load, things that come and go, a kept
state, motions. **Not there**: a new skin. It needs a mesher that starts from triangles
instead of faces of a part, so a skin that folds, or a die that fills, still ends the run.
Loads of a body as a whole, such as its weight, stay with their nodes. Displacements inside the
body are those of the nodes, not of the material.

Known answers: a block pressed to 60 % without friction, whose force is its curve times
its area however often elements are put right; rubber, which loses nothing; a block
between holding ends, whose force is that of the run without it within 5 %.

## A step

The start is guessed from the last step of the same stage; without one the
first correction starts from the balanced state, with the motion of the supports
on the right side. Each correction is taken whole when it takes a fifth of the
work of the remainder away, else a line search looks for the place without work.
When the stiffness is not positive with the stress in it, a correction is made
without that part; a state that stays so in balance is refused as unstable.

Balance: remainder below `force` (1e-4) of the largest forces met, and the last
correction below `motion` (1e-3) of the step.

## Steps

The first is a tenth of the stage, none is larger than a quarter. An easy step
lets the next grow by half; a failed one, or one that strains a point by more
than 5 %, is taken again at a third. Where plastic flow made
a step fail, later ones go only half the way there. Below `smallest` (a
thousandth) the study
ends with a `Limit`: collapse when part of the volume is yielding, else
instability, distorted elements, the end of the curve, or no balance.

No way goes on without an end: a stage takes at most 400 tries (4000 with creep or
weak damping), a motion 5000, and more only where the longest step is typed so short
that it needs them. Then the study ends with `Cause::Slow` at the last step in balance.

Where the end of a stage does not depend on the way, a stage is one step: elastic
bodies with small displacements, also with smooth faces that part. With those the
way between is a curve, so steps are taken when all are kept (`Keep::All`).

## Motion

`motion::run(study, motion, watch)` goes through the stages of the study at rest
(preload) and then through the time. The mass joins the forces of `Newton`
(`inertia.rs`); nothing else of a step changes, so plastic flow, rubber, large
displacement, ties and following pressures work as at rest. Without stages the
bodies begin without load, and need no supports.

* **Method**: Hilber, Hughes and Taylor on Newmark's formulas, `calming` 0.05.
  It takes a little energy from vibrations too short for the step and nearly
  none from the others; 0 takes none.
* **Step**: chosen so that its error (Zienkiewicz and Xie, from the change of
  acceleration) stays below a thousandth of the way gone. A step ends at every
  corner of the tables of the loads. After a jump of a load, or of the speed of
  a support, the acceleration is found anew from the balance of that moment.
* **Mass**: consistent, from the undeformed body. Damping: in proportion to the
  mass.
* **Check**: the work of loads, beds and moved supports against motion, elastic
  energy, plastic work and damping. The work is that of the loads themselves:
  with `calming` strain and mass do not balance them exactly, and the
  difference is what the method takes. It is set against the most energy the
  run was given, never against what was found (`Balance`, reasons in
  `impact.md`, "Quality"), and told in J and in per cent with its time. Good below 1 %;
  above 5 % the steps are too long.

* **Factor**: with small displacements the last factor guides the next
  corrections here too, but only between steps of one length: the mass over the
  square of the step is part of the stiffness.

What a static case can do and a motion cannot is refused with a message before
anything is computed (`check_together` in `motion/way.rs`):

| With the mass | Why not |
|---|---|
| faces that can part | a blow needs a law for the change of speed, and steps that end where faces meet; `kangal-impact` has both |
| bolts, springs, welds, connectors and struts | their forces are in the balance, but no test shows the motion, and points have no mass |
| bodies that only a joint that can open holds | the weak springs that keep them at rest would be false forces |
| creep | the time of a motion is in seconds, that of creep in hours |
| a static start that goes beyond the largest load (`follow`) | the state it ends in would not stand under its load |

Bolts tightened in the static start are refused with the bolts. Free bodies need
no supports, and the look for loose bodies is left out without a static start.
An impact refuses creep as well; beds, warming and faces that slide without
parting are refused where a structure is handed to it.

Units must go together: t, mm, s, N. Not built: what is refused above; damping
in proportion to the stiffness, because with plastic flow or large displacements
there is no one stiffness to take, and the energy check would have to know which
was meant; steps longer than the turning of a rotor allows.

## Results

The shape stress is carried linearly from the points to the nodes and averaged;
in an element that is flowing just then it is not allowed above that of its
points. The mean stress, one value per element, is smoothed by linear fits
around the corners.

## Quality

| Check | Meaning | fair, poor from |
|---|---|---|
| balance | loads, supports and beds together; the remainder of the step | 0.1 %, 1 % |
| energy | work done against elastic energy and plastic work: error of the step size | 3 %, 10 % |
| volume | swelling inside elements that flow | 1 %, 5 % |
| stress | distance to the smooth stress | 10 %, 25 % |

`Quality::verdict` gives good, fair or poor with the reasons.

## Hand calculation

`hand.rs`, each with source and assumptions: yield and plastic moment, plastic
torque, pressure of a tube for a plastic front and at its limit, of a ball at
its limit, strip with a hole, rubber in tension, the elastica.

## Measured

| Case | Found | Reference |
|---|---|---|
| limit pressure of a tube, ten nodes, 4 cells through the wall | 0.994 | 1 |
| the same, four nodes, 8 cells | 1.001 | 1 |
| growth of a nearly incompressible tube, four nodes, volume not shared | 0.32 | 1 |
| collapse force of a beam, half length 10, 20 and 40 heights | 1.052, 1.033, 1.021 | 1 |
| the same with an even moment over the middle | 1.0003 | 1 |
| limit pull of a strip with a hole | 1.022 | 1 |
| force of a rubber block in tension | 0.9997 | 1 |
| elastica, end across and along | 71.27, 38.65 | 71.38, 38.76 |

The growth of a tube with the front half way through is held against elements
along the radius alone (0.13547 mm): 0.1388, 0.1361 and 0.1357 mm with 5, 8 and
12 cells. The closed form (0.1351 mm) is 0.3 % below, because Hill's front
leaves out the change of volume.

Hinge theory is exact where the moment is even, and the force is met there. With
a force in the middle the excess falls by a third each time the length doubles,
and does not depend on the tolerance of the balance (1.0341 at 1e-4, 1e-5 and
1e-6): it fits what the theory leaves out, the length of the hinge and the shear.
The two have not been told apart.

The force does not move with the mesh: 1.0521 with four and with six elements
over the height at a half length of ten heights. With the width held it is
1.191, which is 1.031 of the value for plane strain, `2 / sqrt 3`.

Time, bar of 23 725 nodes (ten-node elements), loading past yield and unloading
in 10 steps: 15 corrections with small and 17 with large displacements, about 290
and 440 s of processor time.
