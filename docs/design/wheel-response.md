# Design note: Wheel Response

How far a part of equal sectors swings, and how high its stress gets, when it turns
past loads that stand around it: a fan past vanes and struts, a brake disc past its
pads, a gear past the teeth of the other one. The Wheel Vibration study
([bladed-wheel-case.md](bladed-wheel-case.md)) says *where* loads and motions meet;
this one says *how much* happens there, and whether the material stands it. A
described kind ([../patterns/study-kinds.md](../patterns/study-kinds.md)).

| Layer | Where |
|---|---|
| reduced equations, no mesh | `kangal-response/src/round/` |
| waves of a sector and their products | `kangal-fe/src/loaded/waves.rs` |
| speeds, loads, resonances, stresses | `kangal-analysis/src/structure/wheel_response/` |
| study, window | `forms/wheel_response` in `kangal-model` and `kangal-cmd-analysis` |

## Method

**Waves.** Sector `j` of a mode moves in its own axes as `u exp(i d j t)`,
`t = 2 pi / N`, `d` from 0 to `N / 2`, and as its conjugate the other way round.
Shapes are scaled to `uᴴ M u = 1` over one sector. They come from the wheel under
the stress of its speed and its standing loads, with the softening of the turning.

**Load.** `n` equal loads around the wheel press on the place at the angle `a` with
`P_m cos(m n (a + W t))`. So the order `k = m n` drives the wave `k mod N`, above
`N / 2` the other way round (with the turning), at `w = k W`. The phase `k a` runs
along the sector, taken at each node. Equal orders of several loads are added in
phase: the worst case, as nothing says how they stand to each other.

**Equal sectors.** For the driven wave with its `m` motions
`(-w² + i w G + diag(w_a² (1 + 2 i z))) q = uᴴ F`, `G` the Coriolis products
`2 W u_aᴴ M (axis x u_b)`. Frequencies are found by counting signs of the pivots
(Sylvester's law of inertia), which only grow with `w`. The damping `z` is a part of
the critical one, the same for all motions.

**Resonances** lie where `k W = f(W)` between two computed speeds, with
`f² = f0² + b W²`. The answer uses shapes and forces of the nearer speed, the
standing stress is that of the resonance speed (it grows with `W²`).

**Unequal sectors.** Sector `j` has `(1 + e_j)²` times the stiffness, `e_j` the
deviation of its own frequency. Between the waves `a` and `b` this adds
`(1/N) sum_j ((1 + e_j)² - 1) exp(i (d_b - d_a) j t) u_aᴴ K u_b`, `K` the elastic
stiffness of a sector alone, so that at speed, where part of the frequency comes
from the pull of the turning, a deviation counts less. It is multiplied by
`1 + 2 i z` like the rest, so a stiffer sector keeps the same part of its own critical
damping (were the difference not damped, a wheel stiffer by `e` all around would
swing as far as the equal one). All waves both ways round are
solved together, frequency by frequency. This is the reduced model of Feiner and
Griffin (the eigenvalue problem of US patents 7 082 371 and 7 383 136 has the
squared frequencies plus a circulant matrix of the deviations), here for several
motions of each wave at once and with the forces of the turning. A spread draws
wheels from a bell curve cut at three deviations, always the same ones.

**Stress.** The swinging stress at a node is the largest von Mises stress over a
swing, in closed form from the two moments of the motion. The standing one counts
with the sign of its sum of direct stresses. Goodman's line:
`1 / safety = swinging / endured + standing / tensile`; a standing stress that
presses counts as none. The endured stress is typed or the last point of the S-N
curve, turned to reversed stress by the same line.

## What the tests hold it against

* **Published model** (Lee, Castanier and Pierre, AIAA 2005-1990, section II: 29
  sectors, disc and blade with their fitted numbers): the reduced equations give the
  same as all 58 masses solved together, to 1e-8, with a spread of the blades
  (`kangal-response/tests/response/round.rs`; a separate model in another language gave
  1e-14 and factors of 2.1 to 2.4 for a spread of 0.5 %). The paper shows its own
  factors only as curves, so they are not compared as numbers.
* **Whitehead's limit** `(1 + sqrt N) / 2` in the form of the same paper (eq. 37).
  It holds for one motion per sector and is shown beside the result.
* A sprung mass on a turning ring: `w0 + W` one way round and `w0 - W` the other.
* On a mesh: products of the waves against their frequencies and against the modes
  with Coriolis forces (`kangal-fe/tests/wheel.rs`); all sectors stiffer alike by `e`
  swing `1 / (1 + e)²` as far (`kangal-analysis/tests/structure/wheel_response.rs`).

## Limits

* One body, its axis through the origin; sectors that differ do so as a whole.
* At most 600 waves together for unequal sectors (sectors times motions).
* Friction in slots or shrouds is not computed: it belongs into the damping, which decides
  the height of every peak. What a stream does is estimated by Blade Stream or typed wave
  by wave ([blades-in-the-stream.md](blades-in-the-stream.md)); without them each result
  says that it is missing.
* The speed is kept until the swing is full. Passing through stays below that.
* The pressures come from the user, or from a flow case read off by hand; those of wakes
  from the size of the wakes.
