# Nonlinear Static

A part that yields, bends far or is of rubber, followed while its loads grow:
the study kind `StudyKind::Nonlinear(Loading)` on the engine of
[nonlinear.md](nonlinear.md).

* **Metals yield**: along the stress-strain curve of the material at the
  temperature of the analysis, with its kinematic part. A material without a
  curve yields at its yield strength and never carries more; one without either
  stays elastic. Both are said in the notes of the solution.
* **It bends far**: balance on the deformed shape. Rubber needs it, and its bulk
  modulus; else it is taken as elastic, which is said.
* **Loads** rise, rise and come off, or go to and fro once, to so many times
  their size. All go together. When there are bolts, they are tightened first,
  without loads. Or they go by steps, each on its own (below).
* **The largest load may stand** for hours: elastic materials and rubber with
  values for their relaxation relax (`Relaxing`), metals creep by the creep rate of
  their material at the temperature of the analysis (`Creep`, with
  `ln A - Q / (R T)`). A material without a creep rate does not creep, which is
  said; when none has one the case is refused. The times between the states grow
  with their square, because creep is fast at first. In the library only alloy 800H
  has a creep rate: for others the values have to be entered.
* **Beyond the largest load** the load is found step by step (`Stage::follow`)
  and may fall. Only for loads that rise, without creep; the engine refuses
  bolts, faces that can part and warmed bodies here. All steps make the curve,
  about as many as asked for are kept with their fields, among them the largest
  load. What counts as reached is the load before the *first* fall: a part that
  has snapped over may carry more, but nobody gets there without the snap.
* **It can begin a little bent**, by one of its buckling shapes under the same
  loads (`BucklingCase`, `crooked`). The buckling is worked out on the same mesh in
  the same run, so no other study is needed.
* **Temperatures** of a study of heat go in as in the static case and grow with the
  loads. The material keeps the values of the one temperature of the analysis.
* **Weak damping** (`Loading::damped`) leads a part over a snap to its next
  balance ([nonlinear.md](nonlinear.md), "Weak damping"). Not beside creep or the way
  beyond the largest load: the one reads the time too, the other needs none. The
  notes say how much work it took.
* **Bodies touch themselves** (`Loading::itself`, with their friction), only when they bend
  far; it is a choice of the case and no connection, because a connection has two bodies.
  The notes say what touches at the end. **Overlaps come little by little**
  (`Loading::eased`) over the first state or step; refused when no connection can
  start with one.
* **Elements that get bad are put right** (`Loading::puts_right`), only when it bends far, and
  not beside steps, weak damping or the way beyond the largest load
  ([nonlinear.md](nonlinear.md), "Elements put right"). The notes say how often and what was lost.
* On each way a number of states is kept (`Loading::factors`), each the end of a
  stage of the engine. When the loads come no further, the last state in balance
  is kept too, the reason stands in the values and in the notes. This is a
  result, not a failure: a large number of times finds the load at which the
  part gives way.

## Steps

`Way::Steps`: the loads go by the table `Study::steps`, set up in Load Steps. A
step (`LoadStep`) has a name, the hours it lasts, how many states of it are
kept, and a cell for each item that changes: a load goes straight to so many
times its size, a bolt to so many times the tension it is tightened to.

* What a step does not name stays as the step before left it. For a bolt that is
  its length, not its tension: the others then load and unload it. At 0 it is
  loose.
* Bolts no step names are tightened together before the first step, those a
  later step names wait loose.
* A load no step names is refused with its name rather than left at zero in
  silence; so are what other studies bring in (the cell `StepCell::GIVEN`) and
  displacements the restraints ask for (`LoadStep::moved`, one factor for all).
* The factor of a state is the number of steps done: 1.5 stands half way through
  the second. `NonlinearValues::steps` has their names; with them the tables,
  curves and the report say Step.
* `engines/nonlinear/stepped.rs` makes the stages of the engine out of it, one
  for each state that is kept.

## Drawn as it is loaded

`Loading::drawn`: what is drawn is the part under its loads, and the study looks
for the shape to make (`compute_free_shape_on`, [nonlinear.md](nonlinear.md), "The shape
before the load"). An option of this study and not one of its own: laws, contacts,
bolts, temperatures and steps are the same, and the last run is an ordinary one.

* Only where the way ends under the loads: they rise or go by steps. Not beside
  the way beyond the largest load and not with a bent start; no going on from an
  earlier run, because more steps have another shape.
* `NonlinearValues::free` has how far the shape is from the drawn one and what each
  run missed. Displacements in numbers and curves count from the shape before the
  load. **Pictures stay on the drawn part**, so that stresses led into another study
  sit where the part is: each state is shown as far from the drawn part as it is,
  the last one on it. `FREE_SHAPE` is a value by place of its own.
* The notes say how close it came, how far a flat and another face are from their
  drawn form (without the movement of the face as a whole, `RigidMove`), that the
  shape holds for the first loading only when metals yield or creep, and when the
  drawn shape would buckle at less than these loads.
* Bend Against Warping puts the shape into the part as a mesh, as for printing.

## What comes and goes

`LoadStep::changes`: a body, a connection between faces or a restraint of the
study comes or goes at the start of a step. What comes in the first change that
names it is not there before. `stepped.rs` turns this into `Present`, one for each
time something changes, and the engine goes through the stages in legs
([nonlinear.md](nonlinear.md), "Things that come and go").

* A body comes without stress at the temperature its places have then, or at
  `free_at`: a weld bead at the one from which it carries. With the temperature
  of the room by mistake a bead that is laid hot would begin squeezed.
* Loads on a body are there while it is. They rise over the step it comes in.
* Bodies that are not there are hidden in the picture of the state.
* Refused: a body with a bolt, spring, weld, connector or strut on it, and an
  elastic support that comes, because these count from the place they were
  drawn at.

## Going on

At the end of each step the engine hands over its whole state (`Paused`). That of
the last whole step is kept with the fields of the case (`Step::going_on`, in the
results file behind the arrays) under the stamp the study has with these steps
alone. When the next run has more steps and that stamp still holds, only the new
ones are computed and put behind the states known already. Everything else
begins from the first step: another load, material or mesh, a changed step
before the end, results that were not kept, a state above 1 GB. The notes say when
a run went on.

## Results

A step is a state, `at` the factor of the loads; Results begins with the last
one. The curve shows the load over the way of the place that moves most, along
the direction it goes there, so a cycle makes a loop. The stresses are the true
ones at the nodes; those of single elements are not offered, because the picture
works them out for elastic bodies.

Each state has what the connections that can part and the bolts carry
(`JointState`), and the picture has the pressure between the faces on the one
whose nodes the contact counts. Creep has a strain of its own and a curve over the
time.

Its stamp has the curve, the yield strength, the kinematic part and the values
of rubber.

## Wear, and a pressure that enters

A connection has the wear of both sides (`Connection::wear`, in 1e-6 mm³ for each N and m)
and whether a pressure beside it enters (`Connection::enters`). They are shown when the
analysis has a study of this kind, which alone uses them; `asked.rs` hands them over as
`Nonlinear::between`. No wear is proposed: it belongs to the pair, the load and the
lubrication. The sliding comes from the displacements of the restraints. Only even
pressures enter (`Load::Pressure`), with their factor in each step. The tables of states
then have what was worn off and the area under the pressure; a note tells when the
wear is large for the mesh, or the pressure comes through. Results draws the depth worn off
(`Step::worn_depth`): what both faces lost together, on the one the pressure is drawn on too,
since what the other lost is booked at its nodes.

## Checked against

* A bar of ideally plastic steel that is pulled gives way at the yield strength
  times its area.
* A held beam with a load at its end that bends far: K. E. Bisshopp and D. C.
  Drucker (1945).

* A steel bar under a pressure that stands for 1000 h with a creep rate of its
  own shortens by its elastic strain and `A s^n t`.
* A column that begins 1 mm bent carries more than the load at which its edge
  first yields (the formula of Ayrton and Perry) and less than both the load of
  Euler and the one it yields at whole; then its load falls.
* A bar loaded whole, half and twice in three steps, the third added to a run of
  the first two, has the ways 1, 0.5 and 2.
* Two bars of 1000 mm in a line, the second born when the first is pulled by 1 mm:
  its stress, the locked stress without load and that of 100 K less, by springs.
* The bar bent far, drawn straight under its load: the slope without load is
  `(P / E I)(L s - s^2 / 2)`, whose sines and cosines give the end.
* Two bars that only touch press on each other with the load over their area.

## Welds, joints, struts and glue

What each carries in the last state is kept with the solution like that of a static
case (`Solution::joints`), so Results, the report and the quality page show the same
tables, and the rules judge the welds. Bolts and faces that can part have a value
in every state. A part may bend far with all of them
([nonlinear.md](nonlinear.md), "Joints that turn").

## Not built

* The mesh moved along with the worn depth, wear in blocks of repeats, wear by energy; a pressure that falls along its way through a joint.
* A course of its own for each displacement a restraint asks for; a table of steps
  for a thin part or a nonlinear motion.
* Jumping over cycles that are alike; small motions about a kept state.
* Bodies that are not there ride along only with faces they are joined to, not
  with those they merely touch; where they would be is not shown.
* Friction that changes with the speed of sliding (a step has no speed; an impact has it),
  or that differs along two directions.
* A picture of the pressure where a body touches itself; its area and force are told.
* The shape before the load with bodies that come and go, with stress locked in before,
  wear or growth; a solid with faces and edges instead of a mesh.
* Creep where a study of heat gives each place its own temperature: the engine
  takes one law for a body.
