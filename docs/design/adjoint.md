# Design note: Adjoint

After a study is computed, one more solution tells for every place of the
surface how a chosen result changes when the surface moves there. So it says
where material should be added or taken away, and which dimension to change,
without computing one design after the other. Optimise Shape finds a shape
anew; Adjoint improves the one that is drawn.

## Method

A result `J(u, s)` depends on the solution `u` and on the shape `s`, and `u`
follows from `R(u, s) = 0`. The adjoint `w` solves `(dR/du)^T w = -(dJ/du)^T`.
Then

    dJ/ds = (partial J)/(partial s) + w^T (partial R)/(partial s)

for every movement `s` at once: one linear solution for each result, however
many places and parameters there are.

To first order only the movement of the surface square to itself counts, so
an engine gives one number for each piece of the skin.

Open literature: M. B. Giles, N. A. Pierce, "An Introduction to the Adjoint
Approach to Design", Flow, Turbulence and Combustion 65 (2000);
K. K. Choi, N.-H. Kim, "Structural Sensitivity Analysis and Optimization"
(Springer, 2005); R. T. Haftka, Z. Gürdal, "Elements of Structural
Optimization" (Kluwer, 1992).

## The parts

| Part | Where |
|---|---|
| What an engine hands over | `kangal_field::Sensitivity` |
| Which engine for which kind and result | `kangal-cmd-analysis/src/engines/adjoint.rs`, `ENGINES` |
| The static case | `engines/static_adjoint.rs`, `kangal_analysis::adjoint`, `kangal_fe::adjoint` |
| Steady heat | `engines/heat_adjoint.rs`, `kangal_analysis::adjoint`, `kangal_heat::adjoint` |
| Frequency | `engines/frequency_adjoint.rs`, `kangal_analysis::adjoint`, `kangal_fe::adjoint::frequency` |
| Flow | `engines/flow/adjoint.rs`, `kangal_flow::Movable` |
| Which results the dialog offers | `kangal-cmd-analysis/src/forms/offered.rs` |
| The kind of study | `kangal-model/src/analysis/forms/adjoint.rs`; pattern [study-kinds](../patterns/study-kinds.md) |
| Pictures, table, words | `kangal-cmd-analysis/src/forms/adjoint/` |

`Sensitivity` stands on flat pieces of the skin, whatever grid the engine has:
`raw` is the change of the result for 1 mm outward and 1 mm² of skin, not
smoothed. Outward is out of the solid. `held` names faces that must not move,
`frozen` what was held as it is though it would change (always shown),
`remarks` the rest.

A new engine is a function of the type `engines::adjoint::Adjoint` and a line
in `ENGINES` with the kinds and results it follows and the inputs whose change
it knows (`takes`); a new result is a variant
of `Sought` and a choice of the setting `result`. The dialog lists the results
that have an engine; the file knows all of them. A result without an engine
for the kind of the study is refused by name.

## The input

`solved`: a study of any kind that is computed from the shape
(`Basis::Solutions` is not). The picture stands on the skin of that study. A
study that takes results of others is refused unless its engine follows these
too (`takes`), and so is one with a wire back (study-loops.md), but for the mass: they change with the shape, and leaving that
out would be wrong without anyone seeing it. A static case may take the
temperatures of a steady study of heat.

## The map

"Per mm" means nothing without saying how much of the surface moves. The value
at a place is the change of the result when the surface is raised there as a
hump `(1 - (d/r)²)²`, 1 mm high in the middle and 0 at the radius `r`:

    v(x) = sum over pieces of raw · area · max(0, n · n_x) · (1 - (d/r)²)²

So it reads "Pa per mm". Pieces that face away, such as the back of a thin
wall, do not move with it. On a flat skin the hump moves a third of its
circle. The radius is 3 pieces of the skin or 1/40 of the size of the bodies,
whichever is more, or what is typed, but at least 2 pieces; it stands beside
the numbers. On held faces the value is 0.

"Way to go" points out where more material helps and in where less does, in
percent of the strongest place.

## From the surface to the parameters

For each free parameter (no formula, table or graph sets it) two copies of the
design are made, a little larger and a little smaller, by the same means as in
a parameter study. Nothing is solved. The movement of a place `x` is the exact
signed distance to the body as it is less that to the changed body; it needs no
matching of faces, so it holds when faces are split, renamed or gone. Then

    dJ/dp = sum over places of effect(x) · (way(+) - way(-)) / 2h

* The step moves the surface by about 1/1000 of the size of the bodies, of a
  length no more than 2 % of itself.
* Pieces that are close and look the same way share a place (about 4000 in
  all): the distance is exact, and so not cheap.
* There and back differ by more than a tenth: "does not follow evenly". One of
  both cannot be made: said, too. A face that is held moves along: said, for
  the numbers do not have it.
* Whole numbers have no small step and are left out.
* Rows are in the order of the change for each mm of movement where the
  parameter moves the surface farthest: so lengths and angles compare.

## Results

| Result | Studies | See |
|---|---|---|
| Mass | every one whose picture is the surface of its bodies | no solution needed, `raw` is the density |
| Largest stress (smooth mean) of the part or of a region, displacement of a place, compliance | static, one solid or joined bodies | Static, Joined bodies |
| Force of a support, load factor of buckling | static and buckling, one solid | Static |
| Highest temperature (smooth mean), temperature of a place, mean over the volume | steady heat, one solid | Heat |
| The static results of a part a steady study of heat makes warm | static, one solid | Heat into static |
| Natural frequency | frequency, one solid, no loads | Frequency |
| Pressure loss, unevenness of the outflow, force on the walls | flow through a part, flow around a part | Flow |

A result in °C has no percents: its 0 is only a mark on a scale.

The mass is the other side of every trade, and it
proves the way from the surface to the parameters without any solver.

## Static

`K(x) u = f(x)` with the nodes at `x`. For a result `J(u, x)` the adjoint
solves `K w = dJ/du`, 0 where the displacement is given, with the factor of
the case (`kangal_fe::solve_and`). Then

    dJ/dx = (partial J)/(partial x) + (partial)/(partial x) w . (f(x) - K(x) u)

with `u` and `w` held. The discrete equations are followed, not the continuous
ones, so differences can be held against it to many digits.

* Volume, for node `a` with the gradient `g` of its shape function `N`:
  `[(w.b - sigma_u : H_w) g + (sigma_u H_w + sigma_w H_u)^T g + N (db/dx)^T w] dV`,
  where `H` are the displacement gradients, `sigma_u` is the stress with the
  warming and `sigma_w` without it. `b` is an even field `A x + c`: weight,
  acceleration, spin and spin-up are all that.
* Faces with tangents `t1`, `t2`: what the load does depends on the area vector
  `t1 x t2` and, for a liquid, on the place. A total force is spread over the
  area there is, so growing faces take less on each mm².
* Largest stress: the largest von Mises stress the study shows jumps from node
  to node. Followed is the mean `∫ s^(p+1) dV / ∫ s^p dV` with `p = 24`, times
  what brings it to the largest one; that factor is held, and the result says
  how much of the largest one the mean is and whether to take the amount as
  close (within a fifth) or as an estimate only.

The way to that mean, on a plate with a hole of radius 5 under tension. The
slope of the largest stress itself with the radius, from new meshes of the
same kind, is 25.98 MPa/mm:

| Mean | Part of the largest | Slope, scaled |
|---|---|---|
| `(∫ s^p / V)^(1/p)`, p = 12 | 0.53 | 36.6 |
| the same, p = 24 | 0.69 | 31.3 |
| the same, p = 48 | 0.81 | 28.7 |
| `∫ s^(p+1) / ∫ s^p`, p = 6 | 0.59 | 55.3 |
| the same, p = 12 | 0.87 | 26.5 |
| the same, p = 24 | 0.94 | 25.9 |

So the usual mean says the right way but overstates the amount by 40 %; the
weighted one with `p = 24` does not on this part. A part whose peak hangs on
a few elements keeps an error nobody can see from the inside: compute again
after a small step.

* Compliance is `f . u` of the forces, without those that stand for the
  warming. Displacement is that of the nearest point of the mesh along the way
  it goes now.

* Region: the same mean with each place weighted by `(1 - (d/r)²)²` of its
  distance from the middle. The middle is where the stress is largest now, or
  the point given, and stays there.
* Force of a support: `F = w . (K u - f)` with `w` the way at its nodes and 0
  elsewhere, so the adjoint solves for the load `-K w` with the supports held.
* Load factor of buckling: with `K v = -lambda G(u) v` and `v . K v = 1`,
  `d lambda = v . (dK + lambda dG) v + lambda v . G(du) v`. The stresses in
  `G` hang on `u`, which one more static solution takes into account.

From the nodes to the skin: when the surface moves the mesh goes along, middle
nodes in the middle and corners by Laplace's equation, those on the surface
only along it (`kangal-fe/src/adjoint/carry.rs`); the transpose of that brings their slopes to the
movement square to the surface. If the corners of a flat side stayed where
they are while the wall of a hole in it moves, the one row of elements beside
the hole would take all of the movement, right where the stress is largest,
and the error of the mesh would show as a slope: 62 instead of 48 MPa/mm at a
hole of radius 4 with a coarse mesh, 27 instead of 15 at one of radius 1.5. A
middle node on the surface goes along its own normal, or a round wall would
get dents. The place whose displacement is asked for stays, and so do nodes
between two faces of one smooth surface. A node on an edge moves
by `sum h_i d_i`, with `d_i . n_j = 1` for `i = j` and 0 else, so its slope
splits into one part for each face.

Restraints: their faces do not move. Their rim does, with the faces beside
them, so the height of a clamped bar is right up to the clamp.

Refused in words: results of other studies but steady
temperatures, a mesh that is refined step by step, supports that are elastic,
move or only press, bearing loads, forces at a distance and moments.

## Joined bodies

The structure is one linear problem with its joints
(`kangal_analysis::structure`), so the adjoint is one more solution of that,
and each body has its own terms. The faces that are joined do not move, as
those that are held. When the face beside one moves, the rim goes along the joined
face, and its nodes come to lie on another place `x` of the other body. The
equation of the joint follows: with the joint forces `t_u` and `t_w` on the node,
`-(t_u . dw/dx + t_w . du/dx)` along the face (`kangal_fe::adjoint::along_joints`).
Left out, a bar drawn higher would seem stiffer by the turn of its root, 30 % too
much for the bar of the test. Joints that can open or slide are first solved as they
are, then taken as they stand; that is followed only when both give the same
motion within 2 %, else it is refused. A tightened bolt keeps its free length,
which the result says.

Refused in words: temperatures between bodies, a force spread over faces of
several bodies, supports that are elastic, move or only press, struts under tension, a structure nothing holds. A force of a support and buckling are for one body.

## Axes of the material

A body whose material has axes ([directions.md](directions.md)) goes the way of
joined bodies, also when it is alone. Straight axes stay as they are when the
surface moves: the terms above hold with the turned stiffness, and an even
warmth holds back the stress `D e0`. The material does not go along with the
surface; what comes to lie at another place takes the axes of that place.

Round a line the stiffness of an element is that of the axes in the middle `m` of
its corners. When that goes round by `d phi = (a x r) . dm / r²`, with `a` the line and
`r` the arm, the stress changes with the strain held by
`W s - s W + D (e W - W e)`, `W` being the matrix of `a x`. So each corner gets a
quarter of `- (that : H_w) dV`, and the largest stress a term of its own.

Refused in words: warmth of a body with axes round a line, a stiffness by the
temperature of the place, a material with axes that hardly changes its volume, the
force of a support and buckling.

## Heat

The balance `R(T, x) = 0` of a steady state is not linear: conductivity, films
and radiation may follow the temperature. The adjoint solves
`(-dR/dT)^T w = dJ/dT` with all of that, 0 where a temperature is given. What
a conductivity that follows the temperature adds is not symmetric, so the
symmetric part of the state preconditions and the rest is multiplied on. Then
`dJ/dx` is that of `w . R` with `T` and `w` held:

* Volume: `-(k grad T . grad w) g + (g . k grad T) grad w + (g . k grad w) grad T`;
  heat made per volume grows with it, a total one is spread thinner.
* Faces: what comes in goes with the area; a total flow is spread over the
  area there is.
* Mean temperature: `∫ T dV / V`, with the movement of the volume.
* Highest temperature: with `r` the part of the way from the lowest to the
  highest, the mean `∫ r^25 / ∫ r^24`, as for the stress. The lowest is held.

A place where the study gives the temperature is refused: no shape changes it.
Refused, too: heat between bodies or facing surfaces, currents, films that a
flow or still air gives, a moving spot, and studies over time.

## Heat into static

`K u = f(x, T(x))`. After the static adjoint `w` the change of `w . f` with
the temperature at each node, `∫ N_i s'(T) E / (1 - 2 nu) div w dV` with the
free strain `s(T)`, is the right-hand side of the heat adjoint; its terms and
the static ones add up. For the stress `s(T)` also stands in the result
itself; both come from one derivative. The strain is fitted straight over
each element, as the load is.

The heat is solved again on the mesh of the static case, so that one set of
nodes moves. The result says so. A study of heat over time is refused.

## Frequency

With the mode `v` of modal mass 1 there is nothing to solve:
`d omega² = v . (dK - omega² dM) v`. Modes within 1 % of each other are
followed by the mean of `omega²`: of equal modes none has a change of its own,
their mean has, and the mesh alone makes such a difference. The result says
which modes it took. Loads that stiffen or soften the part are refused.

## Checked by real steps

On demand the first parameters of the table are made larger and smaller by a
step that moves the surface by 1 % of the size of the bodies, at most 10 % of a
length, with the element sizes of the design as it is. The result is computed
for both. The table sets the two numbers side by side: they agree within 10 %,
the direction is right and the amount rough (35 %), or the number is not to be
trusted. From the bend of the three values it says how far the tangent holds:
where the square term is a tenth of the straight one.

On the surface a field says how alike the places of a hump answer: 100 times
the change over what it would be if nothing cancelled. Below 30 % no way to go
is drawn: there the answer changes sign within the hump, as beside a sharp
corner.

## Loads and material

They move no surface, so the mesh stays and a difference of two computations
with 1 % more and less is exact enough: every number of the loads and supports,
and stiffness, Poisson's ratio, density and expansion of each material. It is
off until asked for, since each takes two solutions.

## What a tolerance matters

The tolerances a hole or a sketch dimension has of its own are not read yet. The
table takes the general ones of ISO 2768-1:1989 for the class chosen, times the change with 1
more. Below it stand the root of the sum of squares, what to expect as a rule,
and the sum, the worst case. Both hold as long as the tangent does.

## Several results

Weigh Changes (`forms/weigh`) reads the tables of up to four adjoints and solves
nothing. All numbers are the change with 1 % more of a dimension, in percent of
the result, towards the worse. The way that helps all is against the shortest
vector among the means of the changes (J.-A. Désidéri, "Multiple-gradient
descent algorithm (MGDA) for multiobjective optimization", C. R. Math. 350
(2012)); where that is nearly 0 the results trade against each other, which the
study says instead of a way.

## Two results

An Adjoint study can take a second result `H` of the same study beside the first `J`
(`forms/adjoint/two.rs`, `kangal_field::Holding`): added with a weight `w`, or held. The changes
with the skin are added up piece by piece, so everything after them, the map, the table and the
checks by real steps, is as for one result.

    added:  g = dJ + w dH
    held:   g = dJ - (dJ . dH) / (dH . dH) dH

The product is the sum over the pieces of both changes per area times the area. Along `g` the
held one does not change, to first order, and `J` changes by `g . g`. How long `g` is over `dJ`
says what is left; below 1/1000 both go together everywhere and the study says so instead.

With one held the row of a parameter is the change of `J` once the surface has brought `H`
back along `dH`; the parameter alone does change `H`.

The mass is known on any pieces. Beside another result it stands on the pieces of that one, and
the faces that result says nothing of, such as the outside of a pipe, are added: they have
weight and no other effect. Held faces stay for both.

Two results of a flow whose cells follow it have different cells: refused in words.

The second result changes with large steps as the first does: compute again and see how far it
went. Three results and more, and limits that are not touched yet, are for Weigh Changes and
Goal Search.

## In Goal Search

Goal Search of a design graph can go by the changes too
([design-loop.md](design-loop.md), "Slopes"). `DesignBench::slopes` follows a number of a
study it has just solved, for the dimensions the search varies only
(`forms/adjoint/followed.rs`). `engines::adjoint::NUMBERS` says which number is which result.
No Adjoint study is needed in the analysis.

Here nothing may be guessed, for nobody reads the remarks: a dimension that moves held faces,
is a whole number or cannot be changed to either side gives no slope but the reason. A change
is scaled by the number the study shows over that of the adjoint.

From there [goal-search.md](goal-search.md), "Steps", goes along the changes. For
faces without a dimension see [improve-shape.md](improve-shape.md).

Each result is followed by itself, so two results of one study solve it twice more.

## Flow

Loss of pressure of a Flow through a Part and force of a Flow around a Part, steady
and laminar or turbulent; swirl of what leaves and moment on the walls besides:
[adjoint-flow.md](adjoint-flow.md).

## Where it does not hold

* Large steps: it is a tangent. Change a little, compute again.
* Where the result itself has no slope: contact that opens or closes, a
  largest value that jumps to another place, a flow that does not settle.
* At sharp inner corners the stress has no limit, and so neither has its
  change; round them first.
* A small change of a high stress: the mesh leaves a few percent of the stress
  over the size of the notch. At a hole of radius 1.5 with 300 MPa the drawn
  slope is about 15 MPa/mm, the told one 20.
* A parameter that makes holes or faces appear or vanish at its present value.
* Movements along the surface, such as an edge between two loads on one face,
  do not show: only movements square to it count.

## Proof

* The hump on a flat plate against a third of its circle, both sides of a wall
  apart (`kangal-field/src/sensitivity.rs`).
* The held one does not change along the way that is left, on three pieces by hand
  (`kangal-field/src/two_results.rs`).
* The table for the mass of a bar and of a bored block against central
  differences of the volume at three steps, the map against the hump
  (`kangal-commands/tests/analysis/session_adjoint_tests.rs`).
* Static, node by node (`kangal-fe/src/adjoint/tests.rs`): displacement,
  compliance and stress of a bar under pressure, total force, liquid, weight,
  spin and warming, of a warm spinning disc and of a plate with a hole against
  central differences at three steps. Closed forms: a cantilever
  (`-3 u / h`, `-u / b`) and the bore of a spinning disc.
* Static, from solid to skin (`kangal-analysis/tests/static_adjoint.rs`): bars
  drawn, meshed and solved with other heights, three steps; an even stress
  falls as `-sigma / h`.
* The largest stress from solid to skin (`kangal-analysis/tests/static_adjoint.rs`):
  a bent bar against `-2 sigma / h`; a strip with a hole, for its width and the
  radius, against Heywood's formula and against strips drawn, meshed and solved
  larger and smaller at three steps. The largest stress of a new mesh is off by
  about 1 %, so these steps are wide.
* Static, through the window: the row of the height in the table for a bent
  bar.
* Static with a warming that differs from node to node, and the change with
  these temperatures (`kangal-fe/src/adjoint/tests.rs`). The largest stress at the
  hole itself, without the mean, against what is told: within 3 %.
* Heat, node by node with everything that can be followed at once, three
  steps; the tip of a fin against `1 / cosh(m L)` for its thickness and length
  (`kangal-heat/tests/adjoint.rs`).
* A bar heated at its end, its growth with these temperatures, and the
  frequency of a clamped bar, flat and square, against closed forms, from
  solid to skin (`kangal-analysis/tests/adjoint_heat_and_tone.rs`).

* Region, support and load factor node by node against central differences
  (`kangal-fe/src/adjoint/more_tests.rs`); from solid to skin a column against
  Euler's load and columns drawn higher and lower, a support, and a bar joined
  to a block of another material, at three steps
  (`kangal-analysis/tests/adjoint_depth.rs`).
* Axes of the material: node by node, straight with warmth and round a line
  (`kangal-fe/src/adjoint/axes_tests.rs`); bars drawn higher and lower
  (`kangal-analysis/tests/adjoint_axes.rs`).
* In the window: checks by real steps, loads, material and weights
  (`session_adjoint_tests.rs`), joined bodies and a bore that get better step by step
  (`session_design_graph_use_tests.rs`, `session_flow_search_tests.rs`).

The formulas and the meshes of the node tests were also worked through with a
separate program: the slopes agree with the differences to 1e-7 at the
smallest step, the closed forms to 1 %.
