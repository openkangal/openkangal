# Large eddies followed in time

## Carrying a flow without eating its eddies

A turbulent flow is carried with the values from upstream. That settles well and is right for the
mean, but a wave of eight cells loses half of its energy on each of its own lengths. No eddy
outlives that.

`Options::upstream` asks for another value at each face:

    (1 - b) (u_P + u_N) / 2  +  b (u_up + slope . way)

- The plain half is **not** weighted by the distances of the cells. Only so the sum over all cells of
  the velocity times what is carried is zero wherever mass balances, whatever the cells: the energy
  of the eddies is neither made nor lost (K. Mahesh, G. Constantinescu, P. Moin, *J. Comput. Phys.*
  197 (2004) 215).
- On even cells a wave of `n` cells loses `1 - exp(-b n (1 - cos(2 pi / n))^2)` of its energy while it
  is carried over one of its lengths:

| Cells in a wave | 4 | 6 | 8 | 12 | 16 | 24 |
|---|---|---|---|---|---|---|
| b = 1, as a turbulent flow is carried | 0.9817 | 0.7769 | 0.4966 | 0.1938 | 0.0885 | 0.0275 |
| b = 2/3, as a laminar one | 0.9305 | 0.6321 | 0.3672 | 0.1338 | 0.0599 | 0.0184 |
| b = 0.05 | 0.1813 | 0.0723 | 0.0337 | 0.0107 | 0.0046 | 0.0014 |

- With `b = 0` waves of two cells grow where cells halve or are cut. 0.05 is our own choice.
- `solve/gentle.rs` takes all from upstream (`b = 1`) in cells that a wall cuts, at openings, and in the
  last tenth of the room before an outlet, where eddies have to leave.
- The slopes are held back at walls only, as in a laminar flow: a slope held back is energy lost.
- Without the option nothing changes. It is refused for steady flows and for gases that are pressed
  together.

The steps eat too: of a wave followed with 20, 40, 80 and 160 steps in a period 0.0753, 0.0114, 0.0015
and 0.0002 of its energy in each.

Tests: `gentle_tests.rs`.

## Following the large eddies

Choice "None: its large eddies are followed" of a flow over time (`FlowModel::Followed`,
`Turbulence::Followed`). No equations for the mean of the eddies: the flow is the one flow that is
there, and only what is too small for the cells is told by a formula (`unseen.rs`; F. Nicoud,
F. Ducros 1999), with `g` the slopes of the velocity and `D` the cube root of the volume of a cell:

    S = (g + g^T)/2          Sd = (g g + (g g)^T)/2 - I trace(g g)/3
    nu = (0.325 D)^2 (Sd:Sd)^(3/2) / ((S:S)^(5/2) + (Sd:Sd)^(5/4))
    k  = (nu / (0.094 D))^2                                             told only

It is nothing in plain shear and dies away as the third power of the distance at a wall, so it needs
neither that distance nor damping. It is not nothing where fluid turns as a solid body: in the core
of a strong swirl it is too thick. Published factors lie between 0.325 and 0.5; it is a setting.

Walls have no law: the first cell has to stand within one wall unit.

### The course

1. The averaged flow by the usual equations, in the same cells. It tells the length of the large
   eddies, `sqrt(k) / (0.09 omega)`, and the part of their energy the cells can follow,
   `1 - (D / L)^(2/3)`: four fifths want eleven cells in an eddy. Said before anything else.
2. That flow with made eddies of its energy thrown in (`Flow::stirred_up`).
3. Steps that are alike, twenty rounds each at most. Said after: the part of the energy that was
   followed, how far the first cells stand from the walls, and how many cells a step crosses, where
   more than 0.3 eats eddies.

### Eddies that are made

`swarm.rs`, after Jarrin and others 2006. `N = V / s^3` bumps at chance places in a box that is `s`
thicker than the opening on every side, each with a sign for each direction:

    u(x) = U(x) + N^(-1/2) sum  a e  sqrt(V / s^3)  T((x - x_k)/s) T((y - y_k)/s) T((z - z_k)/s)
    T(x) = sqrt(3/2) (1 - |x|)

where `a a^T` are the stresses. They go on with the mean speed; one that leaves comes in again at a
chance place. Their mean over the opening is taken off, so that as much enters as was typed. Their speed
goes together over `0.75 s`; `s` is held to two cells at least and to 0.4 of half the height of the opening
at most. Of an Inlet only the strength is known, so its eddies swing alike in all directions; `Swarm`
itself takes any stresses, which its test uses.

### Known answers

| What | Where | Wanted |
|---|---|---|
| Added viscosity for five sets of slopes, and its power at a wall | `unseen.rs` | 1e-6; 3 |
| Stresses and length of made eddies | `swarm.rs` | those asked for |
| Eddies that die away at Reynolds number 100, energy at 2 and 4 s | `problems/flow/decaying_eddies.rs` | 0.109048, 0.086819 of 0.125 |
| Channel at friction Reynolds number 392 (Moser, Kim, Mansour 1999): mean speed, seven speeds, three energies | `followed_tests.rs`, by hand only: hours to days | 17.545 over the height |

### Not covered

- Averaged walls with eddies followed away from them: no measured blunt body was at hand to prove it.
- The way after an inlet until made eddies are real ones, and noise: the remarks say so.
- Heat, carried substances, gases, the age of air, grains, flames, fast gases, zones, moving walls, sections, rough walls: refused, not
  shown to be right.
- Sides that repeat on a drawn part. `blocks` repeats in all directions, which the tests use.
- 0.05 as the part from upstream has no source; the channel with 0.02 and 0.1 would show what hangs on it.
- A picture of the part that is followed, and an estimate of the time before the run.
