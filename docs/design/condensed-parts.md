# Condensed parts

A part with a hundred thousand unknowns brought down to the places it is joined at and a few motions. It then goes into a
mechanism whose parts bend, under the bearings of a rotor, many times into one structure, or to another program.

| Part | Place |
|---|---|
| matrices in, matrices out | `crates/kangal-condensed` (knows no mesh, no units) |
| from a mesh | `kangal-fe/src/coupling/condensed.rs`, `kangal-analysis/src/structure/condensed.rs` |
| study, its file, who takes it | `kangal-cmd-analysis/src/forms/condensed/` |
| what it asks for and gives | `kangal-model/src/analysis/forms/condensed.rs` |

## Method

`u = T q`, `Kc = T' K T`, `Mc = T' M T`: a hold on the part, so its frequencies are too high, never too low.

* **With the kept places held** (Craig, Bampton, AIAA Journal 6, 1968): how the part follows each kept way and turn, and its lowest
  motions while all are held. Exact at rest.
* **Of the free part**: its lowest free motions, those as a whole among them, and what all the others do at rest under forces
  at the places, turned so that the kept numbers themselves are unknowns.
* Each **load** adds the answer at rest that the kept shapes do not have, so the part keeps it exactly.
* Motions are kept up to twice the highest frequency wanted. The first one left out is told; the first half of it is about how far
  the part can be trusted. For each motion shown, how much too high it is follows from what is left of its equation.
* **Many motions of one large part** (`by_parts`): the part is cut again and again, motions of the pieces are kept up to some times
  the highest wanted, and one step of refinement follows. The studies do not use it: they keep 200 motions at most, which the
  usual way finds.
* `join` puts parts together by shared unknowns, the same part as often as it is there.
* Damping is one part of the critical one for every motion, `M X diag(2 z w) X' M`.

## From a mesh

A kept place is a point in the middle of its faces. **Keep their shape**: the faces go with it as one piece, as with a stiff pin.
**Stay soft**: the point goes with their mean way and turn, and passes its force on evenly. A real joint lies between the two.

The part is one body. In an analysis of several the one with the kept places is taken; connections and what stands on other
bodies do not count, which is said. Restraints hold it (a housing at its feet); without any it is free, as a mechanism wants it.

Two places that share faces or edges cannot move by themselves and are refused. When more than a tenth of the unknowns are kept,
that is said: the whole part would be as quick.

## Bending while it moves

What a mechanism needs (`bending`): the shapes without what moves the part as a whole, sums over the masses, how the pull of the
turning stiffens the shapes, and how much nearer each place comes when the part bends. The use of it is in
[motion.md](motion.md), "Bodies that bend".

* No shape is left out; more than 40 are refused. Those above the frequency asked for are slowed to it and follow as at rest.
* The stiffness by pull is that of the stresses at rest under a load of 1: one for each pair of turning speeds, one for each force at a
  place, in the frame of the centre of mass. So the forces that hold the part are not needed beforehand.

## The file

The result is one text (`Stored`): matrices in the format of Matrix Market one after the other, each from its line `%%MatrixMarket` to the
next and named by the comment under it. `stiffness`, `mass` and `damping` as lower triangles, `places`, then what a mechanism needs, and on
request the state form `x' = A x + B p`, `z = C x + D p` for forces and ways of all places. Units N, mm, t, s, rad. It is
what Results saves (`.mtx`).

## Into other studies

The same text is what other studies read (`given.rs`): nothing is computed again, and a study that is out of date stands in the
tree as such. Kept places are found by the faces of the study's own Kept Places.

* Mechanism: **Part that bends**, up to three (`condensed`, `condensed_second`, `condensed_third`). Not held, and computed for it.
* Rotor Dynamics and Unbalance Response: **Bearings stand on** ([rotor-dynamics.md](rotor-dynamics.md), "On its housing"). Held.

## Checked against

* A chain and a beam in closed form, held and free; the state form of two masses by hand; a net of 660 unknowns cut twice.
* A bar on a mesh against the frequencies of the whole mesh (`kangal-analysis/tests/structure/condensed.rs`).
* The arm that is spun up, see [motion.md](motion.md).
* In the window: the rod of a slider-crank needs nearly the torque of a stiff one, and a joint without a kept place is named
  (`kangal-commands/tests/assembly/session_bending_part_tests.rs`).

## Not built

* Several joined bodies as one condensed part, and a condensed part inside a study of strength or response.
* Damping by the frequency; shapes that go along with a contact that moves; the bent part in the pictures of a mechanism; stresses
  in it at a moment.
