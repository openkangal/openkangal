# Solving on the graphics card

Large systems that are solved by iteration can be solved on the graphics card. The
result is as exact as that of the processor; only the time differs. Crates:
`kangal-card` (the only one that knows wgpu), `kangal_linsolve::place` (what decides,
corrects and tells), `kangal_limits::Place` (the setting).

## Who does what

| Part | Does |
|---|---|
| `kangal_linsolve::place::Backend` | what a card must offer: prepare a system, solve it roughly |
| `place::outer` | double precision on the processor, until the remainder is as small as without a card |
| `place::Iterated`, `Kept` | one large system: the card first when it is wanted, the processor when that fails |
| `place::log` | what was solved where, for the remarks of the result |
| `kangal-card/levels` | the system as a row of coarser ones, made on the processor |
| `kangal-card/card` | device, shaders, memory |
| `kangal-card/run` | the iteration in short pieces of work |

The solvers do not depend on wgpu. The programs (`kangal-app`, `kangal-mcp`) call
`kangal_card::install()` in `main`, before a worker process of a study starts its work,
so a study computed beside the program has the card too. In a browser nothing is
installed: a solver there may not wait for the card, which takes another shape of the
solvers. Nothing opens a card before a system is large enough for one.

Used by Static and Natural Frequencies of solids, also of joined bodies
(`kangal-fe`: `system.rs`, `coupling/reduced.rs`), and by heat (`kangal-heat`:
`equations.rs`) where the matrix is symmetric, and by the pressure of flows. Small systems have a factor
and never go to the card.

## Exactness

WGSL has numbers of 32 bits. 64 bits are an extension of wgpu for Vulkan alone, and
sums of two numbers of 32 bits do not replace them: the language lets a shader reorder a
sum and fuse a product with it (WGSL, sections 15.7.2 and 15.7.5), which takes from such
sums what they were made for. So the card never decides how exact a result is.

`outer` is conjugate gradients in double precision whose preconditioner is a whole
solution on the card to four digits. Each round computes what is still wrong with the
matrix in double precision, has it solved, and steps along the result as far as the energy
falls. Plain correction (add the solution, repeat) ends in nothing when the matrix in single
precision is no longer positive along a soft direction, as for thin plates; here the step
is measured with the true matrix and the directions of the last six rounds are kept
orthogonal, which makes up for a few such directions.

It ends where the processor alone ends: `1e-10` (heat `1e-11`) both in the remainder and
in the norm of the preconditioner, and the remainder computed anew below `1e-5`. When four
rounds together leave more than a twentieth, the processor takes over.

## Levels

The preconditioner of the processor sweeps one node after the other and solves the coarse
space with a factor. A card does neither well. On the card every step is a
product of a matrix and a vector:

1. **Smoother.** Three steps of a Chebyshev polynomial on the upper nineteen twentieths of the
   eigenvalues of `D⁻¹ A`, down and up, with the inverse `D⁻¹` of the block of each node,
   computed in double precision. The largest eigenvalue comes from twelve steps of Lanczos.
   Steel beside rubber gives numbers of one size this way.
2. **First step of a solid**: from the parabolic functions to the linear ones, the step of
   the processor's method (simulation-core.md, "Iterative solution").
3. **Further steps**, and all steps of heat and of flows: groups of nodes that move as a rigid
   whole, smoothed once with the matrix (smoothed aggregation: Vaněk, Mandel, Brezina 1996).
   A group has six unknowns, the shifts of its middle and its turns about it. What nothing
   resists, such as the turn of a group in a line, gets a stiffness of its own and is left out.
4. **The last level** (up to 1,200 unknowns) is a full inverse.

**Differences.** A thin part that bends moves far and is strained little: `Σ a x` adds large
numbers that cancel, and rounding the entries `a` to single precision already makes the
matrix lose its soft directions. So the levels made of nodes compute

    y = Σ a (x_j - x_i) + s x_i,   s = Σ a, summed in double precision

A shift of the whole then gives exactly what it should, and a rounding error acts on the
difference of two neighbours. For this the unknowns of all nodes are along the same axes; a
node held along others is turned back.

`levels::Cycle` runs the same numbers on the processor. Tests use it, so the levels
are checked on computers without a card.

## Pressure of flows

The pressure equation of a round has the places of the one before and other numbers
(`kangal-flow/src/linear/elsewhere.rs`). The finest matrix and the inverse of its diagonal are
written anew; the levels below stay those of the round that made them, which is a
preconditioner all the same. When a solution takes half as many rounds again as the first
one after the preparation, everything is prepared anew. Where no face gives a pressure, one
cell keeps its value.

## Layout

Rows in slices of 64, the numbers that 64 lanes read at the same time side by side; shorter
rows are filled up. Rows change places within windows of 4,096 by their length. A matrix
goes to the card in pieces of 64 MB, so the limits every card has are enough (a binding of
128 MB, a buffer of 256 MB); nothing more is asked for.

## The card

A device and a queue of its own, not those of the window: what one of them loses, the other
keeps, and nothing in the window waits for the solver. A card of its own goes before a
built-in one, and the interface of the platform before Vulkan; a program that only imitates a card is none. `WGPU_BACKEND` chooses the interface.

**Memory** is asked for before anything is computed: buffers of about the size are made and
given back. wgpu refuses them when the program would take more than 80 % of what the system
lets it have on the card; then the processor does it and the remark names the size. The
asking ends with the first part refused, so the window is short of memory for a moment only.
Another program may take the memory between the asking and the making: that is found when
the buffers are made and has the same answer. No buffer is mapped as it is made, since wgpu
panics when such a one was refused. Equations too large for one buffer or one step of any
card are refused before anything is made.

**Short pieces of work.** A card does not break off what it was given: a long piece is a
picture that comes late. Steps go in submissions of about 4 ms, measured while it runs, two
at a time at most. Cancel is asked before each. A card that gives no answer for 20 s counts as
lost.

**What can go wrong** has one type, `Declined`: no card, too little memory, lost, single
precision too rough, equations that do not suit it. Each ends with the processor solving
the system from the start. A lost card is opened anew for the next system. When
the window loses its device the card is given back too (`kangal_card::let_go`): on Windows
both are one device of the system.

## Setting

Tools > Options > Analysis > Computing, "Large equations are solved on": automatic, the
processor, the graphics card (`computing_place`).

## Told

The remarks of a result say how many equations were solved where, in what time and how many
rounds, and why the card did not do it when it was to. `log` keeps one list for each
thread, `kangal_analysis::solved` takes it before and after a study.

## Times

One computer: GTX 1650 Ti with 4 GB, i5-10300H with four cores. Other programs built and
computed at the same time, so these are no more than a first look, and the processor suffers more
from that than the card. They have to be measured again on a quiet computer
(`crates/kangal-card/tests/times.rs` and `flow.rs`). Seconds of the whole solution:

| Case | Unknowns | Card | Processor |
|---|---|---|---|
| Block | 91,875 | 8.5 | 3.9 |
| Block | 408,483 | 22 | 209 |
| Plate, 2 mm thick | 32,175 | 6.0 | 9.6 |
| Plate, 2 mm thick | 125,775 | 8.5 | 493 |
| Flow, 43 rounds | 3,456 cells | 4.7 | 1.2 |

Opening the card takes one to four seconds once in a program, more on a busy computer.
Solids are solved by iteration only from about 450,000 unknowns on, so automatic takes a card
with memory of its own from 400,000 (`run/mod.rs`, `PAYS`). Built-in cards, heat and large flows
have no complete measurement; there automatic stays at the processor.

## Not built

- **Products without a stored matrix.** The largest mesh allowed today, about 750,000 nodes,
  has a matrix of roughly 840 MB in single precision, and the processor keeps its own in double precision
  for the correction. Leaving out only that of the card gains little; it pays when the mesh limit rises.
- **Levels of a flow made anew on the card** each round; they are kept from an earlier round.
- **A browser**: a solver there may not wait for the card.
