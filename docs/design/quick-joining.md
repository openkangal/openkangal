# Joining components quickly

Beside the constraints of [assembly.md](assembly.md). Code:
`crates/kangal-model/src/asm_seats.rs`, `asm_copy.rs`, `asm_linkage.rs`,
`crates/kangal-solve/src/rigid_pull.rs`, `crates/kangal-cmd-assembly/src/commands/asm_copy.rs`.

## The middle of two faces

Planes `n x = d` with outward normals: the middle is
`(n1 - n2) x = d1 - d2`, divided by `|n1 - n2|`; it has the same signed distance
from both, for a wedge too. Where the normals look the same way one is turned
round. The constraint stores faces, not the plane, so both middles are read
again at each Update. Its elements are the first one, the two faces of the other
component and, for middle on middle, the other face of the first. It is solved
as a coincidence with the middle plane. A tongue of 18 in a slot of 20 stands 1
from each side, in one of 24 it stands 3.

## Axis system on axis system

Origins meet, z lies along z the same way, and x is brought onto x by a turn
about z that has a sign. That is seven equations of rank six. Six would do with
"x across y", but that also holds half a turn off.

An axis system of a part is an element as a whole (so is its origin, by name): a
datum without a `part`.

## Seats

A conical face is an element of its own, with its tip, the way it opens, its half
angle and where along the axis the face lies. For all but Contact it is its axis,
as before. In a Contact:

- Two cones of one half angle (within 0.01 degree) meet where their radii are
  equal: tip on tip. A seat 0.05 larger in diameter lets a 1:10 taper in by 0.5.
  Unlike angles are refused: which edge touches first depends on which cone is
  the hole.
- A ball of radius R rests with its centre `R / sin(a)` from the tip; the ring it
  touches, `R cos(a)^2 / sin(a)` along the axis, must lie on the face.

## Copies with their constraints

The constraints on a component are those with an element of it. An element of the
component becomes the same one of the copy; an element outside is asked once,
however many constraints stand on it. Values, limits and formulas go along. A Fix
is not copied, a Fix Together only with all its components. The copy starts moved
by the way from the first partner to the new one, and the usual Update does the
rest.

## A linkage under the hand

`Rigid::pull` moves all bodies at once: a step back onto the constraints, and a
step of the grabbed point towards the cursor taken only within the motions the
constraints leave (the null space of their derivative), damped by a thousandth
where the linkage is stretched dead. One round pulls no further than a tenth of
the view's model. It is tried without turning any body first: a part that hangs
free in space is not to tumble after the cursor. The cut keeps the round short, so that the linkage does not jump to its other way of closing.
When the constraints cannot be kept, or a value would leave its limits, the
linkage stays at its last good place. Example, the test: four bars of 100, 30, 90
and 60. From an exact dead point it is not decided which way it goes.
