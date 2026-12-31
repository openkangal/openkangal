# Clashes, free motions, chains and other solutions of a sketch

What Sketch Solving Status says beyond a count, and the relations that came with
it. The solver itself is in [solver.md](solver.md).

## Clashes

A clash is a smallest set of constraints that cannot hold together: without any
one of them the others can. `kangal_solve::System::clashes` finds it by taking
constraints out, the oldest first, and leaving out each that is not needed for
the failure; above 60 constraints it halves first. When one is found, its
youngest member is set aside and the search goes on, so several clashes of one
connected drawing are all found, up to 16; the list gives the one drawn first
at the front. Every trial starts from the drawing
as it is, and only a set that fails by more than 1e-6 counts. Where nothing is
found although the solver fails, the window says that no solution was found from
here, not that something clashes.

`System::conflicts` (the red constraints) tried to remove single constraints
only. With two separate clashes in one connected drawing no single removal
helps, so its list was empty and callers took the sketch for solved. It now
falls back to the members of all clashes, and last to whatever does not hold.

The value that fits a dimension is the one measured in a drawing solved without
it. In the chain 15 + 25 = 40 with 15 made 16, the ways out are 15, 24 and 41.
Three ways out are offered for the chosen member: that value, read-only, or
taken out. A dimension given by a formula is not overwritten.

## Free motions

`kangal_solve::System::freedoms` gives the null space of the equations, per
connected piece. `constrain/motions.rs` first splits off what the piece does as
a rigid body (along H, along V, in another direction, turning) and reduces the
rest to motions that move few elements. For each it names the size of a line, an
arc or an angle that changes most; that size holds it. The motion is right to
first order only, so the animation solves at every step and waits where the
drawing cannot follow.

## Length of a chain

`ConstraintKind::ChainLength` gives lines and arcs that meet end to end one
length together, as a belt round pulleys. Splines are measured numerically. The
least motion moves everything a little when all else is free: fix one end. An
open belt of 400 round two pulleys of radius 20 has them 137.168147 apart.

## Other solutions

Constraints keep the side they were made on (`side`, `ccw`, `reversed`).
`constrain/others.rs` turns the choices of one element over, all together at
most six of them, solves each setting, and drops failures, collapsed elements
and drawings that are the same within 1e-6. The nearest comes first. Solutions
that differ in no stored side, as the mirror image of a triangle of three
lengths, are not found.
