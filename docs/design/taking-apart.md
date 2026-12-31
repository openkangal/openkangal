# Taking a product apart in steps

- **Code:** `crates/kangal-model/src/taking_apart/` (`mod.rs` the steps and
  where a part is at a time, `blocks.rs` what is in the way of what, `order.rs`
  the order, `standing.rs` the bodies where the product has them), `crates/kangal-cmd-assembly/src/commands/taking_apart.rs` (the
  window, `asm_taking_apart`), `kept_looks.rs` and
  `kangal-core/src/looks_rows.rs` (rows in the tree).
- **Tests:** `taking_apart/tests.rs`, `session_looks_tests.rs`.

## What is kept

`Product::explosions`: named lists of steps in the order the parts come off.
A step has its parts, a direction in the axes of the product, a distance, a
time, and a turn if it is one of a way out. Put together is the same list backwards: last out is first in. Nothing in
it moves a component: placements, constraints and lists stay as they are.
(Explode, `asm_explode`, does move the components.)

At a time t step k is `g = clamp((t - begin_k) / seconds_k, 0, 1)` done, shown
with `g^3 (10 - 15 g + 6 g^2)`, which begins and ends at rest. A part stands off
its place by the sum over its own steps and those of the parts it goes along
with (`with`): a screw taken out of a cover moves on with the cover.

The parts are the components that are documents; a sub-product with a file of
its own goes as one part, one without is open. A deleted part is passed over
and counted in the note; parts in no step are named there when there is more
than one.

## The window

As in Simulation the placements move while the window is open, inside one undo
step taken at its start and rolled back at its end, so the view, the selection
and the paths are those of ordinary components. OK then writes the steps in a
step of their own. The slider is time; Take Apart and Put Together run it.

The view is made after an event, not in it. What reads bodies in the event (the
order, a way out) therefore takes them from `standing.rs`, which moves shapes and
threads from where the view has them to where the product has them.

## What blocks what

Part p is free along d when p, moved along d without end, meets no other
part. `blocks::blocks` looks along d at the triangles of two parts: q is in the
way of p where the two are seen over each other and q lies ahead, by more than
the band of touching parts (0.4 mm) both across and along. A screw and its hole are not in
each other's way along their axis ([clash.md](clash.md), "Threads").

## The order

Ways tried: the axes of the product and those of its threads. Fixed components never move.

1. Of the parts that are free, the one goes that is out of the boxes of its
   neighbours (the parts it touches) by the shortest way, and on by the gap (a
   tenth of the product's largest size, or as typed). It goes along with the
   neighbour that moves furthest later.
2. Where none is free: an arc p -> q for "q is in the way of p". A set moves as
   one along d exactly when no arc leaves it; the smallest such set without a
   fixed part goes as one step and is opened by itself afterwards.
3. Where every such set holds a fixed part the parts lock each other. They are
   named, and a step for them is made by hand.

Only straight ways are tried, so "locked" is no proof that a product cannot be
taken apart. More than 300 parts are refused with that reason: their
sub-products can be parts.

## In the tree

Exploded views, kept sections and clash checks are rows below the product
(`Product::looks`). A click selects one, a double-click opens it in its command,
Delete removes it. Their numbers come from the counter of the components.

## Sources

The rule of the part that is free soonest: W. Li, M. Agrawala, B. Curless,
D. Salesin, Automated Generation of Interactive 3D Exploded View Diagrams, 2008.
Arcs of blocking: R. H. Wilson, J.-C. Latombe, Geometric Reasoning about
Mechanical Assembly, Artificial Intelligence 71, 1994. The statement about sets
no arc leaves follows from the meaning of the arcs.

## Not built

- Find the Order with turns or tilted ways: a part at a time gets one by Find a
  Way Out ([way-out.md](way-out.md)). A screw is drawn straight out.
- The parts of a sub-product document as parts of their own.
- An exploded view as the source of a drawing view.
