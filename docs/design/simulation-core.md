# Simulation core (foundation)

The base of the analysis layer: mesh data, sparse algebra, the linear elastic
solver and the tetrahedral mesher of a B-rep solid.
The plan of the whole layer: [analysis-environment.md](analysis-environment.md).

## Crates and dependency direction

```
kangal-fe ──► kangal-linsolve ──► faer (MIT)
   └─────► kangal-field ◄── kangal-volmesh ──► kangal-kernel, robust (MIT/Apache)
```

None of them depends on `kangal-app` or `kangal-core`; only `kangal-volmesh` sees the
kernel. They are pure Rust and build for wasm. `kangal-fe`
never sees B-rep or documents: `kangal-volmesh` turns B-rep faces and edges into
named node, element and side sets, and the later `kangal-core` layer maps
persistent face names onto those names.

## kangal-field: mesh data

* `Mesh { nodes, blocks, node_sets, element_sets, side_sets, fields }`.
  A side set is a list of `(element, local face)` pairs, local face `k` being
  `TET_FACES[k]`; `to_tet10` keeps it.
* `ElementBlock { ty, conn }`, one element type per block, flat connectivity.
  `ElementType` has tetrahedra, bricks, wedges and pyramids; the studies solve
  `Tet4` and `Tet10` only ([element-shapes.md](element-shapes.md)).
* Tet10 numbering: corners `0..4`, mid-edge nodes `4..10` on the edges
  `TET_EDGES = (0,1) (1,2) (2,0) (0,3) (1,3) (2,3)`. Corners are ordered for
  positive volume. `TET_FACES` gives the corner triples whose right-hand normal
  points outward; the Tet10 face adds the mid nodes `ab, bc, ca`.
* `Field { location: Node | Element, kind: Scalar | Vector | Tensor, data }`.
  Tensors are symmetric, 6 Voigt components `xx yy zz yz xz xy`
  (engineering shear for strain). `Mesh::set_field` checks the length.
* Helpers: `boundary_faces` (faces owned by one element), `to_tet10`
  (shared mid nodes; node sets gain mid nodes whose two ends are in the set),
  `map_nodes`, `tet_volume`.
* `generate::box_tet4(xs, ys, zs)`: rectilinear grid split into six Kuhn tets
  per cell, face node sets `x0 x1 y0 y1 z0 z1`. For tests only. Combined with
  `map_nodes` after `to_tet10` it also builds curved test meshes.

## kangal-linsolve: sparse algebra

* `Coo` (triplets, duplicates summed) → `Csr` (sorted columns, `matvec`,
  `diagonal`, `to_dense`).
* `Cholesky::factor(&Csr)` / `solve(&[f64])`: direct sparse Cholesky. Only
  the lower triangle is read. A non-positive pivot gives
  `NotPositiveDefinite` (typically missing restraints).
  `Analysis::of` tells the size of the factor before `factor` makes it.
  * **Order** (`ordering/`): nested dissection. Unknowns with the same
    couplings are one vertex. The graph is drawn together in pairs until about
    100 vertices are left, split there from twelve starts, and the split is
    improved on each finer graph (moves of single vertices, the best state
    kept). Parts below 120 vertices go to the minimum degree order of `faer`.
  * **Numbers** (`supernodal/`): `faer` 0.24 (MIT) gives the structure and the
    dense kernels, the loop over the supernodes is ours, because it has to be
    stoppable. Branches of the elimination tree with less than a 48th of the
    work are done at the same time, each by one thread from its leaves to its
    root. Above them one supernode follows the other, its columns shared out
    over the threads. The pieces do not depend on the number of threads:
    every computer gets the same numbers.
  * **Few, large pieces.** Starting threads for every dense product and
    waiting for the last of them made a factor take ten times as long on a
    computer that was busy with other work.
  * `solve_all` takes 16 right sides at once through the factor.
  * `Analysis::bordered(a, b)`: the rows of `b` come last and are not
    eliminated, which gives `B A⁻¹ Bᵀ` beside the factor. The contact uses it.
* `DenseCholesky`: factor, solution and inverse of a full matrix, in panels
  with the same threads.
* `BlockCsr`: 3 x 3 blocks per pair of nodes, 8.4 bytes per number instead of 12.
* `pcg(&Csr, b, tol, max_iter)`: conjugate gradients with a Jacobi
  preconditioner; `pcg_with` takes any `Operator` and `Preconditioner`.
  `TwoLevel` is the preconditioner of large parabolic meshes (below).
* `largest_pairs`: the Lanczos method of the modes (below).
* Long operations take `stopped: &dyn Fn() -> bool`.
* Errors are one enum, `SolveError`.

### Threads and memory

`kangal-limits` holds two numbers for the whole program: the threads a computation may use and the bytes the factors of one solution
may take (6 GiB, in a browser 1 GiB). Every loop on several threads asks `kangal_limits::threads()`, in the solvers, the mesher and
the geometry; none asks the computer itself. The memory is held in `Analysis::factor`, so it holds for every solver, also one that
does not look at the size beforehand; those that can iterate instead look at `Analysis::bytes` first. A field study takes at most
half of it for one factor.

The user sets both in Tools > Options, Analysis, Computing (`options::computing`); `computing::apply` hands them on, also in the
process a study is computed in. The memory of the computer is not read: the standard library does not tell it, so the usual value
is the same everywhere. What the limit does not count: the mesh, the matrix (1.6 GB for 750,000 nodes) and the results.

**Threads that last** (`crew.rs`). Most loops start their threads and end them, which costs
some hundredths of a millisecond on a free computer; on a full one each start waits its turn. An
engine that does so in every one of thousands of steps then waits far longer than it works: water
poured into a tank used 3.5 s of the processor in 11 minutes. `kangal_limits::together` keeps its
threads waiting for work. Who hands work out does it too, in small pieces, and at the end waits only
for threads that have begun one: when none gets a turn it does all by itself. Every piece writes into
places of its own, so the numbers are the same to the last digit. Particles, liquids and impacts use
it. It has the one `unsafe` of the workspace: safe Rust cannot lend what is borrowed for one step to
a thread that lives longer; the reason why nobody holds it afterwards stands beside it.

### Complex symmetric matrices

Waves with losses give `K - w² M + j w C`: symmetric, complex, and above the first
resonance not definite. `Analysis::factor_complex` makes `L Lᵀ` (the plain transpose, complex
roots on the diagonal) with the same loops as the real factor (`number.rs` says what differs),
on the same order and structure, so one analysis serves every frequency.

Rows are not exchanged: that would break the structure. Losses of any kind keep the pivots away
from zero; without losses a pivot can be nearly nothing at single frequencies. One below 1e-9 of
the largest number is replaced by that, and `ComplexFactor::solve_checked` refines the solution
against the matrix itself until the wanted remainder is reached, or says that it was not.
Where the terms of `A x` are very much larger than `b` (a slender part, a small room pushed
slowly), rounding alone leaves more than is wanted: up to 1e-6 of `b` is taken when it is no
more than that rounding and one more round changes the solution by less than 3e-6 of it
(`rounding.rs`). At a resonance without losses, and up to about 1e-11 beside it, that does not
hold.

### Full matrices

`DenseCholesky` for symmetric positive definite ones, `DenseLu` for complex ones without any
symmetry (boundary integrals): panels of 48 columns with exchange of rows, products in
parallel. `in_parallel` lets an engine fill its matrix on the same threads.

### Without symmetry

`supernodal/general.rs`: `L U` on the tree of the symmetric factor, for matrices whose
structure is symmetric and whose numbers are not. Two blocks for each supernode, so twice
the memory. Rows are exchanged inside the square on the diagonal only; a pivot below 1e-8
of the largest number is replaced by that. Every solution is refined, and refused when more
than 1e-9 of the right side stays left. `Analysis::factor_general` (`complex_general.rs`) is the way in
for complex matrices of other crates, as those of waves in a cell that repeats.

### Motions with damping

`quadratic/`: `(l² M + l C + K) x = 0` and `(l² M + l C + K) x = b`, `K` in parts with a
complex factor each, dampers as outer products beside it (Sherman, Morrison and Woodbury).

* **Motions** nearest to a point `s`: Arnoldi on the equation written for `(x, l x)`, scaled
  by `sqrt(|K| / |M|)`, one solution of `Q(s)` for each step, restarted from the Schur form
  (`schur.rs`). Up to 60 unknowns the basis takes in the whole space. A motion with more
  than 1e-10 of the equation left is refined and then left out.
* **Left vectors** by the same with the conjugate transpose; for symmetric matrices they are
  the conjugates. With them the answer to a swing is a sum over the motions. Two motions
  about to become one are marked `sensitive`.
* **A band**: circles along the axis of the swings, each reaching into the one before.
* **Many frequencies** (`small.rs`): solutions and their slopes at the ends and the middle span
  a small space; at the worst of 20 places another one is taken until 1e-6 of the force is
  left.

Checked (`quadratic/tests.rs`, `schur.rs`) against two masses with a damper, a friction pair that
begins to grow, a bar with a damper at its end and the same with a force that follows.

## kangal-fe: linear elastic solids

* `Material { e, nu }` isotropic. `Problem { material, restraints, loads }`.
* Restraints are prescribed values per node and direction, applied by
  elimination so the reduced matrix stays SPD. Reactions come from `K u - f`.
* Loads: `Nodal`, `Traction` and `Pressure` on a `(element, face)` pair.
  Face forces are consistent (collapsed 3×3 Gauss on the triangle, curved
  faces included). Helpers: `restrain_set`, `traction_on_faces`,
  `pressure_on_side_set`, `traction_on_side_set` (`UnknownSet` when the set
  is missing).
* Element stiffness: collapsed 3×3×3 Gauss on the tet for Tet10 (exact to
  cubic integrands, i.e. the stiffness of curved elements to a good
  approximation), one point for Tet4. Assembly goes straight into the blocks
  of the node graph (`assembly.rs`); a list of triplets would need several
  times the memory of the matrix.
* `solve_with` and `modes` take `SolveOptions { direct_corner_nodes, memory,
  stopped }`; `system.rs` chooses the method for both. Held unknowns become
  `x = 0` on both sides of the matrix. Reactions come from the elements at the
  held nodes, so the matrix is kept once only.
* `solve` → `Solution { displacement, reaction }`; `recover` → nodal strain and
  stress (each element evaluates at its own nodes, shared nodes average);
  `von_mises`; `write_fields` stores `displacement`, `strain`, `stress`,
  `von_mises` on the mesh.
* One block of Tet4 or Tet10 only. Other cases return `FeError::Unsupported`.

## Bodies that keep their volume

Rubber hardly changes its volume. An element that has to keep it at each of its
points is far too stiff, and its mean stress wrong by factors. So a ten-node
element whose resistance against a change of volume is 9.6 times that against a
change of shape or more (`HARDLY_CHANGES`; Poisson's ratio 0.45 of an isotropic one)
has one common change of volume, the mean over the element (`volume.rs`; mean
dilatation, or B-bar: Hughes 1980). For a material with directions the two are the
softest bulk and the mean shear stiffness.

Everything that is made of the strain of such an element takes it from there:
stiffness, stresses, strain energy, prestress of buckling and loaded modes,
thermal strains, the error estimate and the adjoint. The mean stress is one number an
element; at the nodes it comes from a plane fitted through the elements around each
(`fitted`). Below the limit nothing changes. Four-node elements have no more than one
point, so this does not help them; a study says so
([solution-quality.md](solution-quality.md)).

## kangal-volmesh: tetrahedral mesh of a B-rep solid

`mesh_solid(&Solid, &MeshOptions) -> VolumeMesh { mesh, node_on, stats }`.
Written from the literature (Bowyer-Watson, Shewchuk's Delaunay refinement,
conforming boundary recovery); no code of other meshers is used.

* **Size field.** `MeshOptions { size, min_size, sag, max_turn, growth,
  local_sizes, ... }`. Sources are triangles of the kernel tessellation: the
  global size, per-face local sizes, and the curvature size
  `min(chord for the sag, radius × max_turn)` of faces (principal curvatures
  from the fundamental forms) and edges. Sizes grow away from a source by
  `growth` (default 1.5); a bucket grid answers `at(p)`.
* **Skin.** B-rep vertices, then edge points placed by integrating `ds/h`
  along each curve, then the kernel's constrained face triangulation through
  those points (`tess::face_triangles`), welded by position. Edges longer
  than 1.3 h or off their surface by more than the sag are split on the curve
  (segments, at the parameter midpoint) or projected onto the surface, with
  Delaunay flips inside each face. The skin is checked closed.
* **Volume.** Incremental Delaunay with exact predicates (`robust`):
  enclosing box of six tets, stochastic walk, cavity, star. Boundary recovery
  is conforming: a missing segment is split on its curve; a missing subface
  first flips a co-circular tie the way the tetrahedralisation has it, else
  its longest edge is split. Each face skin stays a Delaunay triangulation
  (legalising flips), which is what makes splitting terminate: a needle
  triangle never appears. Regions bounded by subfaces are flooded; a region
  touching the box is outside, else the subface orientation decides.
* **Quality.** Delaunay refinement of the inside tets: circumcentre
  insertion for radius-edge ratio above 1.6, circumradius above 0.8 h, or a
  dihedral angle below 12°; a circumcentre that encroaches a segment or a
  subface (diametral ball, checked over the cavity and its neighbours), that
  would cross one, or whose cavity reaches outside, splits the boundary piece
  instead. Then slivers are removed by smoothing and flips (`improve.rs`), and
  regions are classified again. Acute angles of the part itself are not refined
  forever (`sharp.rs`).
* **Thin walls and layers.** Proximity sizing puts several elements across thin
  walls ([proximity-sizing.md](proximity-sizing.md)); layers of thin elements
  along faces are in [mesh-layers.md](mesh-layers.md); what happens when a mesh
  fails is in [mesher-robustness.md](mesher-robustness.md).
* **Tet10.** Mid nodes of segments on the curve at the parameter midpoint,
  of skin edges projected onto the surface, inside straight. An element whose
  Jacobian ratio (Keast points) falls below 0.1 halves the curving of its mid
  nodes, up to eight times, then goes straight.
* **Output.** Inside tets renumbered; for each B-rep face `face:<i>` (or the
  caller's name) a node set, an element set and a side set; for each edge
  `edge:<i>` a node and element set (seams skipped). `node_on` says whether a
  node lies on a vertex, edge, face or inside. Hash maps use a fixed seed, so
  a mesh depends only on its input.
* **Files.** `mesher.rs` (state, set-up, stage order), `size.rs` (size field,
  curvature), `skin.rs` (surface mesh: build, split, flip), `delaunay.rs`
  (Bowyer-Watson core), `predicates.rs` (exact signs, angles), `recovery.rs`
  (tetrahedralisation, boundary recovery, classification), `refine.rs`
  (Delaunay refinement), `improve.rs` (smoothing, flips), `quality.rs`
  (measures), `curved.rs` (Tet10 nodes), `output.rs` (mesh, sets, stats);
  unit tests in `*_tests.rs` beside them.
* **Consistency.** `tests/common::check_mesh` asserts that the boundary of
  the inside tets is exactly the union of the side sets: a stale inside flag
  or a lost subface shows there.

Tests: `crates/kangal-volmesh/tests/parts.rs` (box, bracket with three holes and
a fillet, revolved shaft with a rectangular and an arc groove, a local size on
one hole) and `tests/fe.rs` (solves).

| Part (size) | Nodes / tets (Tet10) | Dihedral min..max | Max radius-edge | Volume vs B-rep |
|---|---|---|---|---|
| Box 100×10×10 (2.5) | 12 295 / 7 470 | 25.0..147.4° | 2.43 | 1e-15 |
| Bracket (4) | 13 951 / 8 153 | 25.0..148.0° | 2.27 | 1.7e-5 |
| Bracket (3) | 23 387 / 14 151 | 21.9..153.8° | 5.89 | 8.5e-5 |
| Bracket (2) | 65 865 / 42 338 | 12.2..167.8° | 9.43 | 3.1e-4 |
| Shaft (3) | 33 552 / 21 388 | 11.6..164.4° | 5.13 | 1.8e-4 |

No tet below 10° in any of them; smallest Tet10 Jacobian ratio 0.15. Tet4
volumes of the convex shaft fall below the B-rep, as they must. A local size
of 1 on the r5 hole of the bracket (global 6) takes it from 141 to 1 293
boundary triangles.

## Joining them: `kangal-analysis`

`kangal_analysis::compute` takes a solid, a material, a mesh specification and
restraints and loads on face numbers, and gives the displacement and von Mises
stress at the nodes, the skin, the extremes, the energy and the reaction
([analysis-document.md](analysis-document.md)). For it the lower crates got:

- `kangal_fe::Problem::slides`: a node held along one direction only. The node's
  equations are turned so that the direction is an axis, then that axis is
  fixed (`slide.rs`), so a slider on a curved face is exact at each node.
- `side_set_area`, `load_vector` and a total force on a side set.
- `kangal_volmesh::MeshOptions::stop`: asked during recovery, refinement and
  improvement; the mesher returns `MeshError::Stopped`.

## Iterative solution

A parabolic mesh above `direct_corner_nodes`, or one whose factor would be
larger than `memory`, is solved by conjugate gradients with a two-level
preconditioner (`two_level.rs`, `coarse.rs`):

1. a forward block Gauss-Seidel sweep over all nodes,
2. an exact solution on the coarse space, the functions that are linear in each
   tetrahedron of corner nodes (matrix `Pᵀ K P`, factorised),
3. a backward sweep, which makes the whole symmetric.

**Why it converges on thin parts.** Incomplete Cholesky and Jacobi act over
one element per iteration, so their iterations grow with the length of the part
in elements, and bending of thin parts is the worst case. Here everything that
reaches far is in the coarse solution. Take from a parabolic displacement its
values at the corners: what is left lives on single elements. Its energy is
bounded by the energy of the element itself, because the only displacements
without energy, the rigid motions, are linear and leave nothing. So the bound
depends on the shape of the elements and on Poisson's ratio, not on the size of
the mesh, although the coarse elements alone are far too stiff in bending. Flat
elements are the weak side: one layer of elements much wider than the wall is
thick. Iterations of a separate prototype of the method, not of the program
itself (plates held at one end, regular grids):

| Plate, mm | Element, width : height | Poisson | Unknowns | Iterations |
|---|---|---|---|---|
| 100 x 20 x 10 | 1 : 1 | 0.3 | 5,400 | 24 |
| 100 x 20 x 1 | 3.3 : 1 | 0.3 | 7,020 | 155 |
| 200 x 20 x 1 | 3.3 : 1 | 0.3 | 14,040 | 161 |
| 100 x 20 x 1 | 3.3 : 1 | 0.45 | 7,020 | 247 |
| 100 x 20 x 1, two layers | 6.7 : 1 | 0.3 | 11,700 | 265 |
| 100 x 20 x 0.3 | 11 : 1 | 0.3 | 7,020 | over 400 |

Twice the length changes nothing; flatness does. Smaller elements in thin walls
help twice, as they are better in themselves.

**Curved edges.** The argument needs the rigid rotations in the coarse space. A
mid-side node on a curved face is not in the middle of its edge, so the mean of
the two ends would not follow a rotation. It takes the linear function of a
tetrahedron beside it at its real place instead.

**Stopping.** Converged means `1e-10` relative both in the residual and in the
norm of the preconditioner (about the error in energy). After that the residual is
computed anew. No convergence in 2,000 iterations, or a true residual above
`1e-5`, is an error.

**Limits** (`kangal-analysis`): factorisation up to 20,000 corner nodes (6,000 in
wasm) and 6 GiB (1 GiB) of factor; meshes up to 100,000 corner nodes (20,000).
Estimates behind the last one, not measurements: 100,000 corner nodes make about
750,000 nodes with 28 neighbours each, 1.6 GB of matrix; the coarse factor
has 300,000 unknowns (fewer than the 450,000 of the largest direct solution) and
takes up to about 4 GB for a compact part, less for a thin one. If it does not
fit in the 6 GiB the case is refused before the factorisation. Linear meshes are always
factorised: their equations are as many as the coarse ones.

## Modes

`kangal_fe::modes` gives the lowest modes of `K x = ω² M x`.

* **Mass** (`mass.rs`): consistent, one number per pair of nodes. The
  product of two parabolic functions and the Jacobian of a curved element has
  degree 7, so the rule has 5 points per direction; straight elements are
  multiples of one matrix. The stiffness rule would be wrong here.
* **Method** (`lanczos.rs`): Lanczos on `(K + s M)⁻¹ M`, started
  from four random vectors, each new vector orthogonal to all the earlier ones.
  Converged: a remainder of `1e-6` of the eigenvalue for the wanted modes and two
  more. One start finds an eigenvalue at most four times.
* **Modes left out**: a second, short search among the vectors orthogonal to the
  found modes. A mode lower than the highest one found takes its place, and the
  search is repeated until there is none. Each search starts from other random
  vectors: those of an earlier one have nothing left of what it overlooked. It
  ends when the chance that a mode was overlooked again is below `1e-6`, by the
  bound of J. Kuczyński and H. Woźniakowski (1992) for a random start; that takes
  30 to 50 vectors, also for a few modes. After 240 vectors, with modes that lie
  close together, a small remainder is enough. A count of the eigenvalues below
  the last one (a Sturm check) would need an indefinite factorisation.
* **Held part**: `s = 0`, restraints as in the static solution.
* **Free part**: `s = 0.001 (E/ρ)/L²` with `L` the diagonal of the box. The six
  rigid motions are known, so every vector is kept orthogonal to them and they
  never appear.
* **Partly held part**: the combinations of the six rigid motions that move no held
  direction (`left_free`) are treated the same way: left out, counted
  (`Modes::free`) and told with the result. A rigid motion that got through (a
  separate piece) shows as `ω²` below `1e-8 (E/ρ)/L²` and is an error too.
* The energy of each mode must agree with its frequency to `1e-3`.
* **Participation**: the effective modal mass over the whole mass, per axis.
* **Memory**: up to `4 n + 80` vectors for `n` modes, usually less than half.
  Above the direct limit each of them costs an iterative solution, so many
  modes of a very large mesh take long.

## Cancel

| Step | Asked |
|---|---|
| Assembly, mass, reactions, stresses | every 512 elements |
| Factorisation | every 20 million multiplications, and per 128 columns of a dense block: at most about a second on the widest ones |
| Iteration | every iteration |
| Modes | every Lanczos vector, and inside its iteration |

It cannot act in the ordering and structure of the factor (`faer`), in the
node graph, in one forward and back substitution, and in the small dense
eigenvalue problem. All are short beside the rest.

## What is verified

Tests are in `crates/kangal-fe/tests/verification.rs` (each states its
reference) plus unit tests in the other two crates. Errors measured:

| Test | Reference | Result |
|---|---|---|
| Patch test, Tet4 and Tet10 on an irregular mesh | linear displacement field is reproduced, stress constant | displacement 4e-18 / 2e-17, stress 5e-15 / 3e-14 (absolute) |
| Axial bar, Tet4 and Tet10 | σ = P/A, u = σL/E, lateral strain −νσ/E, reaction = load | all below 6e-14 relative (exact) |
| Hydrostatic pressure on a cube, Tet10 | σ = −p, u = −p(1−2ν)L/E | 1.4e-14 / 2e-15 |
| Cantilever, Tet10, 20×2×2 cells, L/h = 10 | Euler-Bernoulli PL³/3EI | 3.987 vs 4.000, 0.3 % |
| Plate with hole, Tet10, graded mapped mesh, one layer, plane strain | Kirsch: Kt = 3, σxx = −σ at the pole | Kt = 3.077 (2.6 %), pole −1.065 (6.5 %); plate half width is 10 radii, so a few percent of finite-width effect is expected |
| Sparse Cholesky and PCG on a 40×40 SPD system | dense Gaussian elimination | 1e-12 and 1e-9 |
| Cantilever meshed from a B-rep box 100×10×10, size 2.5, Tet10, shear traction on the free end | Timoshenko PL³/3EI + PL/κGA, κ = 5/6 | 1.9050 vs 1.9196, 0.76 % (bending alone 1.9048) |
| Bracket meshed at sizes 8, 4, 3, holes fixed, pressure 1 on the wall | work of the load rises and settles (no closed form) | 129.47, 129.74, 129.82: within 0.3 %; size 2 (not in the test, 2 min) gives 129.65 |

Further tests compare the iteration with the factorisation
(`kangal-fe/tests/iterative.rs`), modes with beam theory
(`kangal-fe/tests/modal.rs`) and the reference cantilever within 1 %
(`kangal-analysis/tests/frequency_cases.rs`).

Not verified: convergence rates, large models and memory.

## Not built

- Bricks, wedges and pyramids: the elements are there, no study takes them yet
  ([element-shapes.md](element-shapes.md)).
- Half storage of the matrix, and a cheaper way to the modes of large meshes
  than a full inner iteration per Lanczos vector.

## Units

One rule for every analysis crate, and one place where units change:

* A document, `kangal-analysis` and what a user reads: density in kg/m³.
* The engines (`kangal-fe`, `kangal-shell`, `kangal-impact`, `kangal-rotor`,
  `kangal-response`) take any units that go together; `kangal-analysis` hands them mm,
  N, s, MPa and t/mm³ (`TONNE_PER_MM3`).
* Heat (`kangal-heat`): mm, s, K, mW, mJ, with a capacity per volume, mJ/(mm³ K),
  so no density goes in.
* Flow (`kangal-flow`): SI; `kangal-analysis` turns its pressures and heat into MPa
  and mW/mm².
* A layup keeps kg/mm³, because its files do; `kangal-analysis::laminate` turns it.

The shape functions of a tetrahedron and their slopes are `shape_values`,
`shape_slopes` and `local_slopes` of `kangal-field`, for every engine.
