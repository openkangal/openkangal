# Flow

`crates/kangal-flow`: steady and transient flow of liquids and slow gases, laminar
and turbulent, with the heat they carry. A pure crate: it knows distances,
planes and numbers, no B-rep, document or window. SI units.

## Method

| Judged | For | Against |
|---|---|---|
| **Finite volumes on Cartesian cells, halved near walls and cut by them** | takes any closed body through its distance alone, so a sliver face or a hair gap in the CAD model does no harm; most cells are cubes, the best there are for accuracy and for multigrid; mass and momentum balance exactly; steady flow directly | thin wall layers need wall functions; cells at curved walls are irregular |
| Finite volumes on tetrahedra with wall layers | wall layers follow the surface | the mesher must succeed on the *room of the fluid*, a body the user never drew; tetrahedra need several times the cells for the same error; slow linear solvers; layers fail in corners |
| Lattice Boltzmann | simple, fast on graphics cards | always in time, so a steady pressure loss costs very many steps; equal cells only, or much added complexity; memory of 19 to 27 numbers per cell; heat and high Reynolds numbers need further models |

Taken: the first. **Mesh and solver are separate**: the solver sees cells with
any number of flat faces (`Mesh`), so another mesher can be added later without
touching it, and the solver is verified on meshes of its own.

Written from the literature: Ferziger & Peric, *Computational Methods for Fluid
Dynamics*; Patankar & Spalding (SIMPLE), van Doormaal & Raithby (SIMPLEC), Rhie
& Chow, Choi (time-step independence); Menter (k-omega SST, automatic wall
treatment); Notay (aggregation multigrid). No code of other programs.

## Interface

`build(&dyn Walls, &Room, &Fineness, stopped) -> Region` (mesh and notes), then
`solve(&Mesh, &Case, &Options, &mut Watch) -> Flow`. A boundary is named by a
`Place`: a face number of the part, an opening, or a side of the box. The study
in the window needs only these, the list of `(Place, Condition)`, and
`Flow::quality` with its verdict. The formulas a user checks a flow with are
pure functions in `hand`, each with source and range.

| File or folder | Holds |
|---|---|
| `case.rs`, `case/`, `region.rs`, `options.rs`, `result.rs`, `zones.rs`, `error.rs` | the public data |
| `walls/` | distance to triangles and to simple shapes |
| `grid/` | halving, cutting, thin walls, joining small cells, the check for leaks |
| `mesh/` | the cells as the solver sees them |
| `linear/` | matrix, multigrid, iteration |
| `scheme/` | gradients and the equation of any carried value |
| `solve/` | conditions, momentum, pressure, rounds, steps in time |
| `moving/` | walls that move through the cells |
| `turbulence/`, `heat.rs`, `substance.rs` | the further equations |
| `read/` | forces, tracks, quality |
| `hand.rs` | formulas for a check by hand |

## Region

1. **Distance.** `Walls::nearest` gives distance (positive in the fluid), point
   and face. `Triangles` takes the tessellation of a solid; its deviation from
   the true surface is the caller's choice and should stay under a tenth of the
   smallest cell. A body that *is* the fluid is given with `flip`, its opening
   faces left out.
2. **Lines** of the coarsest cells run through openings square to an axis.
3. **Halving** (`grid/halving.rs`) at walls, in boxes, and in narrow passages: from
   the wall a look straight across finds whether another wall is nearer than
   the wanted number of cells. Neighbours differ by one halving at most.
4. **Cutting** (`grid/cutting.rs`): a cell is six tetrahedra around its diagonal,
   with the distance linear in each. The diagonal starts at the corner whose lines have
   even numbers, so two cells cut their common side alike, and what is alike on both
   sides of such a line gets mirrored cells. A ring has an even number of cells around;
   a corner of a small cell in the middle of a side of a large one takes the mean
   of the ends (`grid/distances.rs`). So every cell is closed exactly. A cell that was
   left whole is cut after all when a neighbour knows one of its corners otherwise.
   A wall right through a cell leaves two cells of fluid. What the fluid leaves of a cell is
   solid; where that is only the rounding of two volumes it is none, and a speck of solid whose
   sides are all too small to count touches nothing and is left out (`grid/assemble.rs`):
   without a skin it is no cell, and would take any temperature.

   **Thin walls** (`grid/sheets.rs`). Two corners in the fluid do not tell a wall between
   them. So where the wall seen from a corner is thinner than the cell is from corner to
   corner (one more question to the walls behind the surface), the edges of the tetrahedra
   are followed (`grid/trace.rs`): a ball without walls at each step, so most are free after
   a look or two. Where an edge enters a wall and leaves it belongs to the edge, and all
   cells round it use the same two points. A tetrahedron then holds a body of fluid for each
   side and the wall between them (`grid/parting.rs`); what a body has on a side of the
   tetrahedron follows from that side alone, so cells stay closed exactly. Each side of the
   wall keeps its own face. A cell with such a wall and all around it get the same size, for
   a corner in the middle of a larger side knows only the mean of its ends. Where the flow
   repeats, the lines in the last side of the region are those in the first.

   Where the ends of an edge touch round the wall on a side, that side is open. So a free rim of
   a sheet ends within a cell or so of where it is, like every sharp edge, and a slit narrower
   than a cell beside it is as wide as the cells make it. Along a wall the edges are
   followed a little above it, lower and lower where something stands there, so that the gap
   over a blade is told from a plate that stands on the wall.

   In a cell with a corner in the wall an edge is free when its ends touch by way of other
   corners of that cell: the tip of a blade is cut off as that of any body. Followed closer it
   leaves slivers, and the flow in a wheel did not settle.

   At the rim of an opening the wall has to be as thick as a cell: the plane that closes the
   opening would close, or miss, the fluid outside as well. A thinner one there is refused
   with its thickness (`FlowError::ThinRim`).

   **Openings** (`grid/closing.rs`) are cut the same way: each corner has one number, how
   far it lies before the nearest opening, and all cells around it see the same. Before a
   single opening the number is the way to its plane, so an oblique opening is flat and
   met exactly. An opening ends at its rim: beside it the plane goes on in the material,
   but not where a wall turns back and leaves fluid there (teeth with slanted inlets), nor
   where a wall stands between the opening and the fluid behind it.

   The skin of a part has a hole at each opening, so near a rim the side of the wall says
   little (`grid/rims.rs`): a point nearest to a rim where the wall turns back is fluid,
   and close behind an opening the wall is taken as it is before it.

   A cell cuts sharp edges off. Where that happens at a rim the piece stands for a strip
   of the opening and a strip of the wall, and where two openings share an edge for a
   strip of each. How wide they are a cell does not know, but the area of the opening is
   known: the pieces are shared so that each opening has it (`grid/tips.rs`). Every piece
   as a whole stays as it was cut, so the cells stay closed. An opening that still misses
   its area by more than 3 % is in `Region::off`; a study tells it, and refuses above 10 %
   with the size of cells that would do. Without a typed size the cells around a narrow
   opening are halved until three lie across it.

   Where the cells had to be closed beside a rim without a wall or an opening, a wall is
   put in, counted in `Region::shut` and told in the notes of the result.
5. **Rooms.** Parts that touch are one room. The rooms an opening reaches are the
   region; if one of them also reaches the outside it leaks, and the narrowest
   place on the widest way out is reported (`grid/leak.rs`). An opening may have several
   holes, as the end face of a flange has. Those that lead only out while another is closed
   are named (`FlowError::LeadOut`); a study takes them out, says so and makes the cells anew. Rooms nothing
   reaches are left out and counted.
6. **Joining.** A piece of less than 0.3 of its cell joins a neighbour, so no
   cell centre is too near to a wall. Slivers in a corner may choose each other; as long as
   they are too small together they join on (`join_groups`). One such cell left over, two
   thousand times smaller than those beside it, blew up the flow in a combustion chamber.

Limits: sharp edges are cut off within one cell (error of second order in
area). A sheet keeps its two sides apart however thin it is, down to a hundred-thousandth
of a cell. What is thinner than the cells in two directions, as a wire or a pin, is lost;
`Region::thin` says where, how thick it is and how large the cells are.

## Solver

- Second order in space: gradients by least squares; at faces values are
  carried to the line square to the face, so skew cells keep the order.
  Velocity: one third straight mean, two thirds upstream with gradient; in
  turbulent flow the latter alone. Heat,
  substances, turbulence: limited (van Leer).
- Pressure and velocity: SIMPLEC in rounds, for a step in time as for a steady
  flow. The flow through faces is freed from the holding back and from the step
  in time (Choi), so a steady result depends on neither.
- Time: second order backwards; the first step is of first order.
- Rounds that go wrong (`solve/settle.rs`). The state is kept each time the remainder has
  halved. When the flow blows up, or the remainder stays more than four times above its least
  for 20 rounds and is large, it goes back to that state and on with a hold up to 20 times as
  strong, which comes down again; after two setbacks what the flow carries comes from upstream
  alone until 1 % is out of balance; after five it is given up with the place where it was
  fastest. `Options::careful` begins simply and goes back sooner. A flow without trouble takes
  the same rounds to the last digit as before, and none of it changes the end.
- When a flow may end (`read/ending.rs`, `read/doubt.rs`): `Options::still` asks for numbers
  that have not moved for long; `Options::within` for numbers that are known: what a creeping one
  still has to go, from its means over three thirds of the last rounds (steps that shrink by s
  leave s/(1 - s) of the last one), and twice the standard error of its mean, from batches of
  neighbours joined in pairs until they have nothing in common any more. A number that swings
  ends the rounds too once its mean over whole periods is known, but is never called settled.
- Beginning in other cells (`read/carry_over.rs`): the mean of the nearest earlier cells that no
  wall hides.
- Pressure: conjugate residuals with aggregation multigrid (K-cycle).
- Several threads (`parallel.rs`): loops are cut into pieces that do not depend on
  how many threads there are, sums are added piece by piece in order, and sweeps
  take cells in groups of 8192. So every computer gives the same digits.
  How many: `kangal_limits::threads`.
- Turbulence: k-omega with shear stress transport, or others
  ([flow-turbulence.md](flow-turbulence.md)). At walls one law holds from
  the thin film to the logarithmic part (Reichardt; Kader for heat; sand grains
  for rough walls). It gives the friction velocity, and the energy made in the
  cell at the wall as the mean over that cell; the value at its middle is up to a
  third too much between film and logarithmic part.
- Friction at a wall: by the parabola from the wall through the first cell with
  its slope there where the layer is laminar, else by the law.
- Forces that jump from cell to cell (filter, fan) act as the mean of the faces,
  as the pressure does (`solve/push.rs`), so they leave no waves in the velocity.
- A carried value stays between those of the neighbours, and a correction for skew
  cells below the difference it corrects. A cell whose centre lies behind one of
  its own faces, as at a sharp corner between two walls, gets no gradient.
- The gradient of the velocity counts in what a cell carries on only as far as what it says
  is found around the cell (`solve/reach.rs`): in turbulent flow everywhere, in laminar flow
  only at walls and where it leads three times as far. Without it a thin cell at the root of
  a blade gave away less than it had and grew from round to round until the flow blew up.
  The gradient of the pressure is held the same way in cells at walls, in laminar flow only
  where it says more than the largest difference found around the cell: across a thin gap
  no flow answers a push that is wrong, and the pressure there grew without end.
  The parts follow by 0.3 a round; the adjoint holds them as they are.
- Neighbours that lie as good as in one plane, as in the gap over a blade, tell nothing of
  the slope across it: it is zero there (`scheme/spanned.rs`).
- The limited corrections of a carried value follow by a third a round once the
  flow stands (`scheme::Pace`). In an eddy with hardly any spreading their limits can
  still go round for ever: when the remainder does not halve in 60 rounds they may only
  grow tighter, and after 60 more they are cut by a third.
- Metal takes nearly all of its new temperature in each round (`Carried::whole_from`),
  though the fluid that feels the heat takes 0.7 of it: it conducts some hundred times better
  than the film that warms it, and held back like the fluid its mean needed hundreds of rounds.
  Where a wall lets no heat through, its temperature follows from the gradient in the cell; in
  a sliver that may be anything, so it stays within what the neighbours have.
- What is left of the heat is measured by the heat at work, and that by the most the flow
  carried in any round: where all becomes equally warm none is at work in the end, and a
  rounding would never be small beside it. A loss that would change what passes by less than a
  hundred-thousandth of a degree is told as none.
- Heat: fluid and solid cells in one system; the wall between them is a face
  like others. Warm fluid rises by Boussinesq's approximation.
- Rotating parts: a zone looked at from a turning frame ("frozen rotor"). The
  velocity stays that seen from outside; each cell sees the flow through its faces
  less what the frame sweeps.

### What a turning zone carries

Heat, a substance, burnt gases and turbulence are carried by the same flow as the cell sees it
(`solve/passing.rs`): what turns along with the zone stays where it is, and a blade that pushes
the fluid away lets nothing in. Six single stresses are told along axes that stand still, so in a
zone that turns their own turning is taken off, `Ω × R` from both sides, as `Ω × u` is of the
velocity. The quick equation makes eddies from the turning of the fluid; in such a zone twice the
part that is not shear is taken off (Dacles-Mariani and others 1995), else fluid that turns as a
whole would stir itself.

At a zone that is not round about its axis the two sides of a face see another flow. As with the
velocity, each takes its own; what is carried is then not kept to the last digit there. A round
zone has no such faces.

## Quality

`Flow::quality` gives a verdict (good, usable, doubtful) and the reasons:
rounds not finished, mass or heat not balanced, walls too coarse. Limits: residual
1e-4 / 1e-3, mass 1e-4 / 1e-2, heat 1e-3 / 2e-2; laminar speed of the first cells
over the mean 0.35 / 0.6; turbulent mean distance 300 / 1000 wall units, and half
the wall between 5 and 25. `extrapolate` tells the limit and the error from
two or three sizes of cells; an order below 0.95 or above 3.05 is chance, so the error is then
bounded by the largest difference, from above or from below.

## Measured

Problems with their references are in `kangal-verify` (physics "flow"); the tests of
`kangal-flow` hold the orders and balances.

| Case | Result |
|---|---|
| Exact flow of Kovasznay, bent cells | order 1.97 in velocity, 1.84 in pressure |
| Decay of eddies in time | second order in the step |
| Mass and heat over the region, steady and settled | below 1e-9 and 1e-8 of what passes |
| Laminar pipe, cut cells, 12 / 24 / 48 over the diameter | friction -0.5 / -0.2 / -0.04 % |
| Lid-driven cavity, Re 1000, 64 / 128 cells a side | extremes -1.8 to -2.6 % / -0.7 % (128: rounds not finished) |
| Backward step, Re 200 | eddy 0.6 % short |
| Cylinder in a channel, Re 20 | drag 0.15 % low; lift still 15 % off with 12,000 cells |
| Same, Re 100, 4,300 / 12,200 cells | drag -2 / -1 %, shedding -2 / 0 %, lift -14 / -6 % |
| Flat plate, Re 1e4 | friction 0.4 % low |
| Turbulent pipe, Re 3e4 to 1e6 | friction -2 to +3 % |
| Turbulent pipe, Re 1e4 | 13 to 17 % too much |
| Channel, first cell at 5 to 50 wall units | friction +6 to -7 % |
| Heat numbers of a channel | 0.06 % |
| Warm cavity, Ra 1e4 / 1e5 / 1e6, 40 cells a side | 0.05 / 0.3 / 2.7 % (1e5 with 80 cells: 0.02 %) |
| Flow warmed through a plate (solid and fluid together) | heat number 0.04 %, wall temperature 0.02 % |

### Turbulent flow in real parts

Three bores that meet (`samples.rs`, a manifold of 80 mm), water at a Reynolds
number of 8,000. The rounds settle at every size of cells tried.

| Cells | Forces that do not balance after 600 rounds | Loss of total pressure to the first branch |
|---|---|---|
| 1.7 mm | 0.3 % | 116.6 Pa |
| 1.25 mm | 0.4 % | 110.2 Pa |
| 1.0 mm | 0.9 % (300 rounds) | 117.9 Pa |
| 0.8 mm | 1.7 % | 121.8 Pa |
| 0.6 mm | 1.2 % (375 rounds) | 130.7 Pa |

Cells halved at the walls once more:

| Cells, and at walls | Forces that do not balance | Loss |
|---|---|---|
| 1.7 and 0.85 mm | 0.9 % (500 rounds) | 116.5 Pa |
| 1.25 and 0.63 mm | 0.8 % (400 rounds) | 127.6 Pa |
| 1.0 and 0.5 mm | 0.9 % (400 rounds) | 139.6 Pa |
| 0.8 and 0.4 mm | 6.6 %, falling (350 rounds, broken off) | 148 Pa |

**The loss does not converge with the cells yet.** It still grows by some 10 % from
size to size, so the cells are too coarse for the eddy behind the sharp edge of a
branch, even with 25 of them across a bore of 10 mm. No loss of such a branch may be
taken from this solver as a value; coarse cells give too little.

Without the three measures below the forces swing by 1 to 15 %. Changing one thing at
a time shows that the flow itself is steady (steps in time come to rest; viscosity twenty
times larger settles; freezing the turbulence changes nothing):

1. An eddy that reaches an outlet of fixed static pressure draws fluid back in, and
   that pressure gives it as much energy as it likes. What comes back in comes
   from surroundings at rest (`State::outlets`). An inlet of known static pressure
   is left as it is: it is told apart by the sign of all that passes.
2. Relaxing by a part of the new velocity hardly holds cells where the fluid is
   slow. Steady flows with openings also hold every cell by the time the fastest
   fluid takes for six cells of its size (`Solver::pause`).
3. A share of the straight mean in what convection carries lets thin free layers
   swing. In turbulent flow the value is carried from upstream along its slope alone;
   both are of second order. Laminar flow keeps the third-order mix.

Tried without effect on the loss: second order for k and omega (within 0.5 Pa).
Tried without effect on the swinging: leaving out the skew part of friction, the
transposed gradient, the shift at walls; more or less relaxation of the pressure.

### Weak elsewhere

Turbulent flow at low Reynolds numbers with the first cell between film and
logarithm: in a channel at a friction Reynolds number of 180 the friction is 8 % too
low to 9 % too high, by where the first cell ends, against 5 % at 508; the model
itself adds 5 % there. Other means of the viscosity between the first two cells
(logarithmic, harmonic) only shift that band. Heat where a turbulent stream meets a wall head on or comes back to it,
since the law of the wall gives too little there on coarse cells (not measured:
use a first cell below 2 wall units).

What the reference cases do not show and a real part does, each held by a test: a wall exactly on the diagonal of a cell left a gap; the middle of a bent piece of
wall was off in proportion to its distance from the zero of the drawing; heat ran
from cold to warm in cut cells; heat went round for ever in a cycle of some 150
rounds where oil turns in a dead corner. Against the last the limited
corrections follow by a third a round (`scheme::Pace`), while the residual is still
that of the full scheme. Every reference case is a simple shape near zero.

## Hand-over

`kangal_field::WallState` is the one type for values on the skin of a solid, in mm,
MPa, mW and K, for flow, statics and heat; `WallMap` reads it at any point of a
face. `kangal_analysis::flow` makes it from a flow (`wall_state`) and takes a wall
temperature from it (`wall_temperature`).

The film coefficient counts from the temperature of the fluid one cell away, not
from that of the inlet. So it is positive everywhere, `flux = film * (around -
temperature)` holds on each piece, and a heat study that gets another wall
temperature gets another flux of the right sign. It is a number of this mesh,
not the one of the tables; for that, divide the flux by the difference to the
temperature the table counts from.

There are two ways to a part cooled by a flow. Where the solid takes part in the
flow (`Fineness::solid`) temperature and flux at the wall are the same on both
sides within one system. Otherwise the two studies take turns, wall temperature
one way and film the other, until the heat of both agrees. `Flow::as_start` lets
the next turn begin from the last.

## Analyses that build on it

| Analysis | Where it is |
|---|---|
| Heat in fluid and solid | `Fineness::solid`, `Case::solid` |
| Wall pressure, friction and film to other studies | "Hand-over" above |
| Fan, pump: turning frame | `Rule::Turning` in `solve/zones.rs` |
| Filter, radiator, fan as a jump | `Rule::Porous`, `Rule::Fan`, `Rule::Heated` |
| Substance carried, particles (one way) | `substance.rs`, `read/tracks.rs` |
| Compressible flow | a solver of its own on the same cells: [flow-gas.md](flow-gas.md) |
| Free surface, cavitation | a solver of its own on the same cells: [flow-two-fluids.md](flow-two-fluids.md); liquids are splashed by particles too ([grains-and-free-surfaces.md](grains-and-free-surfaces.md)) |
| Flow noise | not computed from the flow; rules of thumb in [flow-noise.md](flow-noise.md) |
| Walls that move, parts that bend in the flow | `moving/`: [flow-structure.md](flow-structure.md) |
