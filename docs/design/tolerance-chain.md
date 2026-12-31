# Tolerance chain

Code: `crates/kangal-handcalc/src/chain.rs` (the numbers), `shared.rs` beside it (a
wanted gap shared back), `crates/kangal-solve/src/rigid_chain.rs` and `rigid_room.rs`
(bodies in space), `crates/kangal-model/src/asm_chain/` (a product as such bodies),
`crates/kangal-core/src/workspace_chain.rs` (parts with other sizes),
`crates/kangal-cmd-assembly/src/commands/tolerance_chain/` (the dialog).
Tests: beside the code, and
`crates/kangal-commands/tests/assembly/session_tolerance_chain_tests.rs`.

Nobody sees in a model whether a gap survives the tolerances of the sizes that
make it. Tolerance Chain (`asm_tolerance_chain`, Space Analysis) adds them up.

## The numbers

Each size has a nominal, two deviations and an effect: it widens the gap or
narrows it. Its middle lies between its limits; half the way between them is `t`.

- **Worst case:** all sizes at their bad limit at once, the middle plus and
  minus the sum of `t`. Certain as long as every part is within its limits.
- **Likely:** the middle plus and minus three standard deviations, the root of
  the sum of squares. A size made about the middle has `t / 3` for its
  standard deviation, one that lies anywhere `t / root 3`. With all about the
  middle this is the root of the sum of `t` squared. Never more than the worst
  case.
- **Draw:** 100 000 products with every size drawn as the table says. The
  numbers are the same each time, so a result does not change by looking again.
  It counts the products whose gap is not as wanted.
- **Share** of a size: its square over the sum of squares.

Example, the test: 50 less 20 less 29, each plus-minus 0.1, gives 1, at worst 0.7
to 1.3, likely 1 plus-minus 0.173.

Sources: Chase and Greenwood 1988; Montgomery, Introduction to Statistical
Quality Control. The window says in words what the likely values rest on, because
people take them for a promise.

## Faces

Two faces that look at each other give the way across the gap, out of the first
one: an overlap is a gap below zero. A size is measured along that way, and its
effect is the direction of the step from its first face to its second. Whoever goes
from one side of the gap to the other thus gets all signs right, and the gap in
the model beside the sum of the chain shows a size left out. A face that is not
square to the way is refused.

## In space

Find the Chain takes the sizes from the design itself. With the constraints
`F(x, q) = 0` and the gap `g(x, q)`, `x` the sizes and `q` the places of the parts, a
change of the sizes moves the gap by `(g_x - l F_x) dx`, where `l` solves
`F_q^T l = g_q^T` once. So a size counts with a factor, its effect: 1 along the gap,
anything else round a corner or through an angle. The angle between two faces can be
the gap too; at 0 and at a half turn it has no slope and is refused.

- **Sizes:** the dimensions of sketches and the diameters of holes that carry a
  tolerance, the distances and angles of the constraints (their tolerance is typed in
  the table), and with a general tolerance every other free length of the parts. Each
  part is copied and made again with one size smaller and larger by its tolerance, no
  less than 0.0001, and the faces of the chain are looked up by name. A size that
  drives two faces is one size; each instance of a part has its own. One that cannot
  be made is named and left out.
- **Which are listed:** those with more than a thousandth of the whole.
- **Not held:** when the gap depends on a motion no constraint holds, the part is named.
- **Held twice:** with other sizes two constraints that hold the same contradict each
  other. The older counts, and both are named.
- **Bent:** the places are solved anew at the two bad corners, with up to 10 sizes at
  every corner, and for each product of the draw (200 to 10 000, as many as the size of
  the design lets one wait for). The worst case is that of the solved parts; more than
  5 % off the straight line is said.
- **Faces that lean:** with a zone, each flat face a constraint holds shifts by half of
  it and leans by the whole of it over the width on which the two really touch, about
  two axes. A face square within 0.05 over 40 moves the top of a part 120 tall by 0.15.
- **Play:** a coincidence of two cylinders of different radius that lie in each other
  bounds the pin and does not place it. At both ends of the depth they share, its axis
  may be off by half the play in eight planes; the most the gap can go is a linear
  program (`bounded.rs`, simplex with the rule of Bland). A pin 9.98 in a hole 10.02, 15
  deep, is off by 0.18 at 60 above it. The choice is the person's: parts in the middle, or
  pushed to the bad side. The worst case then has the loosest sizes too. Radii more
  than a tenth apart are no joint.

A sub-product moves as one. Made flexible, its own constraints and sizes count.

Checked against a clutch with rollers (Wang, Closed-loop analysis in semantic tolerance
modeling, ASME Journal of Mechanical Design): flat 27.645 plus-minus 0.05, roller radius
11.43 plus-minus 0.01, ring radius 50.8 plus-minus 0.0125 give a place of 4.8105 between
4.0838 and 5.4405, which the straight line misses by 8 %.

## Shared back

Propose Tolerances shares what the gap may be off over the sizes: the least sum of
`B / t` under `sum |S| t = G` (worst case) or `sum (S t)^2 = G^2` (likely), by Lagrange,
one factor found by halving. No prices are held, so `B` is the third root of the size, as
the grades of ISO 286 grow; an angle counts as a length at an arm of 100 mm. The window
says "even effort", never "cost". Proposals are rounded down to two digits and stand
beside the table until they are taken; the middle of each size stays.

## What is typed

A tolerance is `0.1` (plus-minus), `+0.2 -0.1` or a class of ISO 286. The class is
looked up again when the size changes. The table is reached cell by cell,
`f_chain_sizes[Size 1, Tolerance]`, and as a whole: a pasted or set text with a
line for each size. An effect is `+`, `-` or a factor in the units shown; a size written
with the unit of an angle, `30 deg`, is one. Sizes found in the model are changed there;
their tolerance and how the parts lie are typed here.

## Not built

- The chain is not kept in the product: that needs its file format. What was typed stays
  in the memory of the session, for the product it was made in; what was found is found
  again.
- A sweep over all pairs that nearly touch; the pair is picked. Play in slots and
  tongues. Costs of one's own for each size, a least tolerance of its way of making, and
  the next class of fits for a proposal.
