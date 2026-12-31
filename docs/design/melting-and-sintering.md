# Melt pool, cooling in a vacuum, two metals and sintering

The study Melting and Sintering answers four questions of printing by formula, without a mesh. The
formulas are in `crates/kangal-additive/src/formula/`, the settings in
`kangal-model/src/analysis/forms/melting.rs`, the window side in
`kangal-cmd-analysis/src/forms/melting/`. Warping of a whole part: [additive.md](additive.md).

## Melt pool

A source `Q` moves steadily with `v` over a thick plate; `a = k/(rho c)`, `R` the distance:

    point   T - T0 = Q/(2 pi k R) exp(-v (x + R)/(2 a))
    spot    T - T0 = Q/(pi rho c sqrt(4 pi a)) integral dt / (sqrt(t) (2 a t + s^2))
                     exp(-((x + v t)^2 + y^2)/(4 a t + 2 s^2) - z^2/(4 a t))

The integral is taken over the logarithm of the time with even steps: the ends vanish, so few steps
give nine digits. The edge is found by halving; width and depth are the largest along the track. The
spot is typed as four standard deviations, as makers give it.

Tracks melt into each other when `(distance/width)^2 + (layer/depth)^2 <= 1`, each taken as half an
ellipse.

Conductivity and heat capacity are those halfway between plate and melting temperature. The part of
the power that stays has no value that could be proved, so the table shows 0.7 and 1.3 times it.

## Radiation

A layer as warm below as above, one side free: `rho c d dT/dt = -eps sigma (T^4 - Ts^4)`. The time
from one temperature to another is closed; far above the room it is a series, as the closed form
takes the difference of two nearly equal numbers there. The temperature after a time is found by
halving.

## Two metals

Force and moment of a free strip are nothing. Elastic; the zone where both mix is left out.

## Sintering

Skorohod and Olevsky: the solid creeps in proportion to stress, pulled together by
`P = 3 alpha/G r^2`, with `phi = r^2` and `psi = 2/3 r^3/(1 - r)` for the share `r` that is solid.
Steps of Runge and Kutta in which the pores change by 2 % at most. Beside a free part: a bar under a
pull, a bar on two ends that shrinks and stiffens while it sinks, and the stress in one that is held.
The viscosity goes as `T exp(Q/(R T))` from the value at the temperature where it was measured, the
third power of the grain size grows at a rate of its own. Both are measured on a rod.

## Left out, and why

* Width and heat of real beads, pores by gas, kind of grain, sticking to the plate: no open
  measurement with all its numbers was found.
* Sintering of a whole drawn part with contact and friction on its base: it needs the solver for
  large changes of shape. Two metals cube by cube in a Printing study, powder around the part as
  cubes of its own.
* Flow in the pool, evaporation, heat of melting, cracks as it sets.

## Known answers

| Case | Value |
|---|---|
| 100 W, 800 mm/s, k 0.025, rho c 0.0055, 1400 K | tail 0.454728, width 0.121338 mm; 2.463009e6 K/s |
| Spot s = 0.025 mm, at (-0.1, 0.03, 0.02) | 3238.3274 K |
| Plate of 2 mm, eps 0.7, 1300 K, 600 s | 485.046809 K into a cold room |
| Steel of 2 mm and bronze of 1 mm, 100 K | 0.240280 mm over 100 mm |
| r 0.6, 15 000 MPa s, 3.81 MPa, 3600 s | 0.798525153 solid, 0.909119312 as long |
| Bar 40 x 2 mm on two ends, 3600 s | sinks 0.876880 mm |

Sources: Rosenthal 1946; Eagar and Tsai 1983; Timoshenko 1925; Olevsky 1998; Tang, Pistorius and
Beuth 2017.
