# Closed rooms full of a gas or a liquid

A load, **Closed Room**: faces of one or more bodies go round a room, and what is in it presses on
all of them by the volume that is left. Air springs, bags, tyres, bellows, sealed boxes, full
tanks. A pressure that stays as it is, is the load Pressure.

| Part | Place |
|---|---|
| law of the filling, hole, are the faces closed | `kangal-fe/src/rooms/` |
| equations with rooms beside them | `kangal-fe/src/nonlinear/rooms.rs` |
| a room in a blow | `kangal-impact/src/rooms.rs` |
| the load on faces of solids, what is told | `kangal-analysis/src/structure/closed.rs` |
| what the window asks | `kangal-model/src/analysis/forms/closed_room.rs` |

Nonlinear Static and Nonlinear Motion (both with large displacements), Drop Test and Impact take
it. The others refuse it.

## Law

Pressures are absolute inside; the person types the one above that outside, as a gauge shows it,
and the result tells both. With `V0` the volume at which it is full, `P0` the pressure there:

| Filling | P | firm `= -dP/dV` |
|---|---|---|
| gas | `P0 (V0/V)^n`, `n` 1 slowly, 1.4 quickly | `n P / V` |
| liquid | `P0 + Kb (V0 - V)/V0` | `Kb / V0` |
| both | one `P` for which the volumes add up to `V`, by halving | `1 / (Vl/Kb + Vg/(n P))` |

The factor `f` of the load gives `P0 = outside + f * over`. At 0 the room is shut in under the
pressure outside and presses back all the same.

**Where the filling ends** (usual): while `f` changes the room stands under `P0` and `firm` is 0;
when the step is in balance, `V0` is the volume then. So the walls give way first, and the pressure
typed is the one it has. **At the volume as drawn**: `V0` is that volume from the start. `V0` of
each room is in the kept state, behind the start shapes; older states end before it.

## Skin

The force on a node is `(P - outside) a` with `a = dV/dx`: the push of a pressure of 1 on the faces
(`follower.rs`). `V` is of the third order in the places, so `V = a . x / 3`, also on curved
faces.

Without all faces `V` has no meaning, so `rooms/skin.rs` looks first. Every edge between two
corners is passed there and back by two faces; one that is not is open. An open edge is closed by
one of another body within a tenth of its length (round edges are cut into other pieces in each
mesh). What is left is named by its place. A room round the outside of a body has a volume below 0
and is refused.

**Cut by planes of symmetry**: the open edges must lie in planes square to X, Y or Z, one for each
axis at most. Volumes are counted from a point on these planes, so the lids that are not there lend
nothing. The ratio `V0/V` is that of the whole room, so nothing else changes.

## Equations

The change of the pressure ties every node of the skin to every other: `firm a aT`. Written into the
matrix it would fill it. `Joined` solves it beside the factor of the rest `K1`:

    Z = K1^-1 A,   (1 + G AT Z) y = G AT K1^-1 r,   d = K1^-1 r - Z y

Plain rounds of "new pressure, then solve" run away with a liquid, whose part is nearly all of the
stiffness.

`K1` may have no factor though `K1 + A G AT` is firm: a rubber ball beyond its highest pressure is
stable on a given amount of gas or liquid, not under a given pressure. Then the factor of the
stiffness without stress, with the rooms, leads conjugate gradients on the true equations; a
direction with work of 0 or less says that it is really unstable.

Refused: small displacements, things that come and go, the way beyond the largest load.

## Over the time

Nonlinear Motion solves the same equations with the forces of the mass, so nothing changes in them.
While the table changes the factor a room filled in place stands under that pressure, as when air is
let in; afterwards it is closed at the volume then. When the loads "are gone at once" the room stays
full: what is let go is what pushes from outside.

## In a blow

After each step `V`, `P`, then the forces; the work `(P - outside) dV` goes to that of the loads. The
room is a spring between all its nodes, so the step is at most

    h = 2 safety / sqrt(w^2 + sum of firm |a|^2 / m)

A table over the time multiplies `over`, as when gas is let in. When an element of the skin breaks
the room stands under the pressure outside from then on, and the time is told.

## Hole

`rooms/hole.rs`: mass and, for a quick gas, energy of what is in it:

    dm/dt = -Cd A P / sqrt(R T) sqrt(2 n/(n-1) (x^(2/n) - x^((n+1)/n))),   x = max(outside/P, 0.5283)
    de/dt = dm/dt n/(n-1) R T - P dV/dt

by the midpoint, no step taking more than a twentieth of the mass. A slow gas keeps its warmth and
leaves with the exponent 1.4. When the pressure falls below that outside, air of the first
temperature comes in. Only a gas, only in a blow: a nonlinear case has no time for it.

## What is drawn

`RoomCourse` keeps for each room the pressure above that outside, over the factor of the load, the
steps done or the time; of a long run the highest and lowest of each group of points. Results and
the report draw it (`room_tables.rs`), Nonlinear Motion as its chart `rooms`.

## By formula

`kangal-handcalc/src/rooms.rs`: gas as a spring (30 and 42 N/mm for 10000 mm², 200 mm, 0.6 MPa
absolute), a room that empties (8.390827 s for 1 l through 1 mm²).

## Known answers in the tests

- gas and liquid: closed forms, 1e-6 to 1e-9;
- thin ball of R 100, wall 1, E 2100 pressed by 0.01: 0.016667 mm empty, 0.016551 with air, 1.5015e-4
  with water;
- a rubber ball filled in place, then pressed; one blown up to 1.6 times its size by a liquid;
- a thin ball that breathes: `w² = (2 E t/(R² (1-nu)) + 3 g/R)/(rho t)`;
- the same ball breathing in Nonlinear Motion;
- a hollow steel cube that is warmed: its air falls to `P0 (1 + s)^(-3 n)`, whatever the mesh;
- a rigid ball that empties: `(1 + 0.2 t/tau)^-7`.

## Not here

- The liquid has no weight and does not move: no sloshing. A liquid of parcels in turns with a body
  that bends has a known answer by a chain (column on a sprung plate), not yet by our parcels.
- The temperature of the filling over the time; two rooms joined by a hole; a liquid that runs out.
- Rooms in linear studies and vibrations.
