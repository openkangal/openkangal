# Elements of other shapes: bricks, wedges, pyramids

State: strength of linear studies (static, vibration, buckling, loads of all kinds, ties between bodies), heat (steady, over
time, radiation, contacts, electric heat), nonlinear studies with and without motion, impacts, the measures of the mesh and all
result tools take them. A crack cuts them into tetrahedra first. The adjoint takes tetrahedra only and refuses by a sentence.
Decision: [ADR-0012](../adr/0012-meshes-of-several-shapes.md).

| Place | Holds |
|---|---|
| `kangal-field/src/element_type.rs` | `ElementType`: nodes, edges, faces, names |
| `kangal-field/src/solid/` | shape functions, integration points, `Solid` (one element with its places), faces |
| `kangal-field/src/check.rs` | `check_shapes` for all, `check_elements` for engines that take tetrahedra only |
| `kangal-field/src/search.rs` | the element at a point and the nearest point of the skin, any shape |
| `kangal-field/src/generate.rs` | `box_mixed`, test meshes in which all shapes meet |
| `kangal-fe/src/shapes/` | stiffness, mass, strains, loads on a face |
| `kangal-fe/src/elements.rs` | which points an element takes in its mesh |
| `kangal-fe/src/nonlinear/{kind, solid}.rs` | points, sharing of the volume and recovery in the nonlinear engine and the impact |
| `kangal-crack/src/meshed/split.rs` | any shape cut into tetrahedra for a crack |
| `kangal-heat/src/{element, shapes, pieces}.rs` | conduction, film on a face, pieces for heat over time |
| `kangal-post/src/spots.rs` | how the result tools cut an element |
| `kangal-volmesh/src/quality_shapes.rs` | measures of the shape |

The shape functions are in `kangal-field` and not in the engine of strength, because heat, field maps and the search need
the same ones.

## Numbering

Corners first, then in the parabolic types a middle node for each edge, in the order of `ElementType::edges`.
A face goes round anticlockwise seen from outside; `ElementType::faces` has them, and side sets use their numbers.
The faces of tetrahedra keep the numbers of `TET_FACES`.

| Shape | Corners | Local coordinates |
|---|---|---|
| Brick, 8 or 20 nodes | lower side anticlockwise from above, then the upper one | each from -1 to 1 |
| Wedge, 6 or 15 | lower triangle anticlockwise from above, then the upper one | `r, s >= 0`, `r + s <= 1`; `t` from -1 to 1 |
| Pyramid, 5 or 13 | base anticlockwise from above, then the top | `t` from 0 to 1; `r, s` within `1 - t` |

The grid file format turns the triangle of a wedge the other way round; a writer will have to swap two corners. Today the
exchange files refuse the new shapes.

## Shape functions

Brick and wedge: the serendipity family. The pyramid has quotients (Bedrosian 1992), so each face carries the same
functions as the triangle or four-sided face of its neighbour. The parabolic corner function is in all shapes the linear
one less half of the functions of the middle nodes at its edges, so only the linear functions and the middle ones are
written down. All parabolic types hold every function of the second degree, which a test checks.

At the top of a pyramid the slopes depend on the direction; the code gives those along the middle line. No integration
point lies there.

## Integration

The points of a stiffness are as many as bent faces need to give the volume and the balance of a constant stress
**exactly**: 2 or 3 Gauss points in each direction, for a pyramid drawn together towards the top (the quotients become
polynomials there). So the patch test holds for bent elements too. A product of two shape functions (mass, heat stored)
takes one point more.

**The brick with 20 nodes is the exception: 8 points in strength.** With 27 it locks where the material hardly changes its
volume (91 % of the movement of a thick tube at a Poisson ratio of 0.4999, 9 % at 0.499999); with 8 the tube is right in both
cases. The strains of warmth and prestress, the energy and the
stresses are taken at the same points. Mass, loads and heat keep the full rule. Two consequences:

- *A lone brick and a row.* 8 points do not see six forms of a single brick. Between bricks that have neighbours along two
  directions these forms do not fit together and die out. A lone brick could take them freely, and so could a row, one brick
  wide and one high. Bricks without neighbours along two directions get all 27 points (`elements::Points`, `alone`); a test shows
  the forms with 8 points and none in a lone brick, a pair or four in a square.
- *Bent sides.* 8 points do not integrate a bent brick exactly, so an even stress on bricks with bent **inner** sides is right
  only as far as the bend is small. Straight ones, of any slant, pass the patch test to rounding.

## The brick that bends

A brick with 8 nodes and nothing else is much too stiff in bending. `shapes::stiffness` gives it three inner displacements
in each direction, `1 - r²`, `1 - s²`, `1 - t²`, and takes them out of the element's equations. Their slopes use the shape at
the middle of the element, so that a constant stress does no work on them (Taylor, Beresford and Wilson 1976); without that,
elements that are no parallelepipeds would fail the patch test. `shapes::node_strains` takes the same modes back in.
`shapes::plain_stiffness` leaves them out.

**Only for boxes.** The inner modes help while the sides are parallel. Cross lines tilted by 6 degrees in turn leave 85 % of the
movement, 14 degrees 49 %, 45 degrees 8 %. So parts that are swept take 20 nodes.

Linear wedges and pyramids have no such modes and stay stiff in bending. They take the mean of the change of volume over the
element (`shapes/mean.rs`), so that they do not lock near a Poisson ratio of 0.5.

## What a mesh of several shapes must keep

- A four-sided face lies on a four-sided face, never on two triangles. `Mesh::outer_faces` shows such places, for the three
  faces then count as skin. Pyramids join the two kinds.
- Elements, element sets and side sets count over all blocks.
- `Mesh::to_parabolic` gives all shapes middle nodes, shared by neighbours of any shape.

## In the studies

- **Warmth.** The strain of warmth is fitted one degree below the displacements, as in tetrahedra: with values at the corners in
  the parabolic types, even in the linear ones. Otherwise a warm beam would show stresses that are not there.
- **Ties, loads and film on faces with four sides** use the true place on the face, found by Newton's method where it is bent or
  skew. Where two bodies pass heat, such a face is cut into eight triangles.
- **Nonlinear studies.** The points are those of the linear study. All shapes but tetrahedra take one change of volume for the
  element as soon as the metal can flow, in rubber and near a Poisson ratio of 0.5; the linear ones always. The brick with 8
  nodes has **no** inner modes there: with large strain they can take false shapes. So one layer of linear bricks is too stiff
  in bending in a nonlinear study, and linear wedges lock where the strain lies in the plane of their triangle. The study
  says so before it runs and in its result: take middle nodes ([nonlinear.md](nonlinear.md), "Too stiff").
- **Impact.** The same elements; a brick with 20 nodes takes all 27 points, for its neighbours may break away and leave it
  alone. The mass goes to the nodes by the diagonal of the mass matrix ([impact.md](impact.md), "Elements").
- **Cracks.** Each four-sided face is cut from its corner with the lowest number and each element filled from its own lowest
  corner (Dompierre and others 1999), so neighbours agree and no corner is added ([cracks.md](cracks.md), "In the mesh").
- **Heat over time.** Parabolic elements are cut into linear pieces. A brick gets nodes in the middles of its faces and of
  itself for that; the results are those of the nodes of the mesh.
- **Results.** Sections and surfaces of equal value cut an element from its middle to the triangles of its faces, and each face
  about its own middle, so neighbours agree and a cut closes.
- **Measures.** Each corner is held against that of the ideal shape (scaled Jacobian, shape, aspect ratio); a linear brick is
  searched for a place inside where it is turned over, with a bound that misses none; in parabolic types the nodes and the
  points are looked at, which is no proof.
- **Error.** From the means at the nodes ([error-estimate.md](error-estimate.md), "Other shapes"). A refinement leaves
  such bodies as they are and refines the others.

## Known answers (tests)

Constant strain and an even pull on meshes of each shape and of all together, pushed out of shape, linear and parabolic with
bent faces; an even heat flux on the same; volume of bent elements against the integral over their faces; six rigid motions and
no other without force; a cantilever of one layer of bricks within 1 % of Timoshenko's beam.

In whole studies: that strip against the hand formula with one and two layers (0.9987, 0.9955, 20 nodes 0.9886) and its first
frequency; a thick tube at a Poisson ratio of 0.3 and 0.4999 against Lamé; heat through a bar of all shapes, between bricks and
tetrahedra, through a wall with a film on both sides, and a body that cools evenly; probes, cuts and flows on the same bar.

Beyond the linear studies: a bar of all shapes, pushed out of shape, that yields evenly to and fro; its stiffness against
differences of its forces; the thick tube at 0.4999 and its limit pressure; a wave through a bar whose shapes change; a bar of
all shapes that turns, and one that flows; the known K1 and K2 of a front in bricks and in wedges.
