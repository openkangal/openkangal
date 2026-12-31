# Design note: Wheel Strength

A wheel of equal sectors under still loads, computed on one of them. The loads may
stand on some sectors only; loads alike on all may also be asked for the factor at
which the wheel buckles. Method and equations: [loaded-states.md](loaded-states.md),
"Wheels". A described kind ([../patterns/study-kinds.md](../patterns/study-kinds.md));
sector, cuts and what holds it are those of [Wheel Vibration](bladed-wheel-case.md).

## Decisions

* **One choice for all loads on faces** (`acts`): every sector, the drawn one, one of
  every `k`, or a cosine around with `h` waves, highest on the drawn sector. A force
  turns with its sector. The pull of the turning and temperatures act on every sector.
  A `k` that does not divide the sectors, and more waves than half of them, are refused.
* **Pictures.** With unlike loads every sector is a picture, up to the 24 with the
  highest stress, each in the place of the drawn one. The curve has the largest stress of
  all sectors by their number.
* **Buckling** only for loads alike on all sectors: the state before must be the same on
  each. All loads grow together, the pull of the turning too, and that is said.
* **Waves of buckling** from 0 to the number asked for, at most half the sectors. When
  the lowest factor is that of the last one looked at, it is said that more should be.
  Where it yields before the factor is reached, that is said instead.
* **Pressure turns with its face** is on, as gases and liquids do. Only loads by
  Pressure turn; forces keep their direction in their sector.
* **Safety** needs a strength by the temperature of the place, as in Wheel Vibration.

## Limits

* One body, alike on every sector; the axes of the part through its origin.
* No contact and no yielding: with these the sums of waves do not hold. A single key
  or hole needs the whole wheel.
* The sectors are shown one by one and not the whole wheel, in the axes of the drawn one.
* What the turning of the deformed wheel changes in its own pull is left out of the
  factor.
* Repeats by a shift instead of a turn, and wheels of unlike numbers of blades on one
  shaft, are not built.

## Tests

`crates/kangal-fe/tests/wheel/unlike.rs`: forces on some blades against the whole wheel,
at every node of every sector; a thin ring under pressure, `n² - 1` and `n²`.
`crates/kangal-analysis/tests/structure/wheel_load.rs`: shares of a load add up.
Window: `crates/kangal-commands/tests/analysis/session_wheel_strength_tests.rs`.
