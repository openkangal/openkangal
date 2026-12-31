# A fine study of a detail inside a coarse one

The stress at a hole or a round of a large part needs small elements there and nowhere else. A study of the whole says how
the surroundings move; a second one of a piece around the detail takes these motions on the faces the piece was cut at.

## How it is made

1. A static study of the whole part, with any mesh, refined or not.
2. A second body in the part: the piece, such as the part intersected with a box. It is made after the analysis, which then
   still computes one body for each study (`Mesh::body`); an analysis of several bodies computes all of them in each study
   and refuses a detail.
3. A static study with a mesh of its own on that body. Its row **Detail cut out of** (feed `cut_from`) names the first study.
4. **Cut Face of a Detail** (`Restraint::AsInStudy`) on the faces of the cut. Loads and supports that act on the piece are
   given to it as to any study.

## What is computed

`kangal_analysis::detail::Coarse::moves` finds every node of the cut among the elements of the coarse mesh and takes its
displacement by their shape functions. A node outside the mesh by more than a quarter of an element is refused with its
place. The displacements come as `Load::Carried`, not as part of the restraint, since they stand at the nodes: a refinement
of the detail asks for them again on each mesh. `Hold::Carried` marks the faces.

Moves and not stresses are taken over: they need no hold against stiff motions, and the stress is then too low rather than
too high when the coarse body is stiffer than the detail.

## What is told

After every solution, as notes:

- **Force and moment** on the cut against those of the coarse study (its stress over the same faces), as a part of all that
  is carried there whatever its direction. Of a ring around a hole the sum is nothing, and nothing divided by nothing would
  say anything. Good below 2 %.
- **Stress** on the cut: the largest difference of the force per area, against the largest von Mises stress of the coarse
  study there. The rim of the cut is left out by one coarse element, or by half of what a thin body has. Good below 5 %, in
  doubt to 15 %, beyond that the cut is too near.
- **Faces the whole does not have.** Balanced forces do not prove a detail. A hole of radius a in a plate has three times
  the pull at its side; cut out at 5 a of a plate *without* the hole it gives 2.69 times, at 10 a 2.91 times. So every face of
  the detail beside the cut is looked for among the surfaces of the coarse body; when most nodes of one lie on none, the
  solution says so, with the distance of the cut in sizes of what is missing.
- **Loads and supports left behind**: those of the coarse study that act on the whole body, or on a face the piece reaches,
  and have none of their kind in the detail.

## Not done

Going back and forth between the two studies, so that the whole learns of the detail; stresses on the cut in place of
motions, as a second bound; a detail cut out of thin walls or bars; temperatures on a cut (a detail takes the field of the
whole through its feed for temperatures); flows, shaking and nonlinear steps; details in an analysis of several bodies.

## Known answers

`kangal-analysis/tests/structure/detail.rs`: the ring at 5 a and 3 a (269.5 and 232.6 MPa, stress 18 and 42 % off, by the
stress function), a piece without anything new (the plate to 1e-6), a cut outside the whole.
