# Parts nothing holds

A static case needs a support in every direction. Something that flies, floats
or is thrown has none, and holding it somewhere puts false stress there.
**Free Part** says what becomes of the motions the restraints leave free. Without
it such a study is refused.

## The inertia balances the loads

The loads accelerate the part. Seen from the part, its inertia is a load as well,
and both together do no work along any motion as one.

1. The motions the restraints leave to all bodies as one, 1 to 6 of them, are the
   null space of what the restraints block, found on the geometry (`loose.rs`).
   A half model with a symmetry plane has three.
2. For each motion the forces of the inertia at the acceleration 1: a weight and
   a gain of turning, the same loads a person can type. Carried masses pull too.
3. As many equations as motions: loads and inertia do no work along any of them.
   They give the acceleration.
4. As many freedoms of nodes as motions are held, chosen so that together they
   stop them all. They carry nothing, since the loads are in balance, and only
   pick one of the solutions.
5. The displacements are told without the motion as one: what is left moves no
   mass along it.

The results name the gain of speed at the centre of mass and that of turning.
*Applied* stays the sum of the typed loads; *reaction* is what the supports and
the inertia give.

The turning itself is not known from the loads: a part that turns already gets a
Rotation load beside. A steady state is assumed, no vibration.

## Weak springs

For loads that balance each other as they are. Springs of a millionth of the
stiffness of the part hold it. When they would have to carry more than a
thousandth of the loads, the study is refused and says so.

Code: `kangal-analysis/src/structure/floating.rs`. Only the linear static case has
it. Proof: `tests/structure/holds.rs` (a free bar pulled at one end: the stress
falls straight; pushed sideways: `M = F x² (L − x) / L²`; one sliding face).
