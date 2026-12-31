# Fatigue and life of hot parts

Part of the [analysis environment](analysis-environment.md). Crate `kangal-fatigue`: plain input, plain result, no document
and no user interface. `kangal_analysis::fatigue` is the door for the commands; it adds `stress_fields`, which refuses static
results of different meshes.

## Use

```rust
let fields = stress_fields(&[&result])?;
let strength = Strength::Stress(StressLife::of(&material, 293.15)?);
let case = FatigueCase::new(fields[0], Loading::ZeroToMax, strength);
let out = compute(&case, &mut |share| true)?; // false stops it
// out.life, out.damage, out.safety, out.state, out.cycle, out.plane: one value for each node
```

The simple case needs a loading and a wanted life; everything else has a proposed value. When the material has no S-N curve
(`FatigueError::Material`), `estimate::sn_curve` can offer one; the result then carries `Note::Estimated`, which the window must show.

| Value | Meaning |
|---|---|
| life | repeats of the loading until the damage sum reaches its limit; infinite: endless |
| damage | share of the life used after the wanted repeats, failure at 1 |
| safety | factor on the loads at which the wanted life is just reached; `Overload::Amplitude`: on the amplitude alone |
| state | endless, finite, above the curve (a guess), broken by the mean stress alone |

Lives and safeties can be infinite: pictures need an upper end for the colours.

## Loading

Every loading becomes groups of steps, each step with one factor for every static case: reversed, zero to maximum, a ratio, a
history of factors, a spectrum of blocks, and combined cases. A `constant` stress (tightened bolt, press fit) is added to every
step and does not grow with the safety. Steps between two blocks of a spectrum are not counted.

### Events

`Loading::Events`: histories of any number of static cases (`Event`), each coming so many times in a repeat. Nobody knows their
order, so by default (`Meeting::Worst`) the largest cycle of each event is taken apart; the highest top is put together with the
lowest bottom, as often as both are there, then the next ones (`events.rs`). What an event closes inside that cycle stays its own.
For events that are mixed evenly this is what rainflow counts over the whole history. `Meeting::Never` counts each by itself, which
is on the unsafe side when one pulls and one presses; `Meeting::InOrder` counts each as often as it comes, and once the way through
all of them. `worst_meeting` names the two events that do the most at a node. By local strains the worst order is refused: it has
no path. On a plane judged by its shear, the pull of a cycle between two events is the larger one of both.

A pull of 200 MPa 1000 times and a push of 150 MPa 10 000 times (slope 5, 200 MPa at a million) do 0.000580 met and 0.000105
apart, 5.50 times as much.

`rainflow::without_small` leaves the turns below a band out of a history; what is kept has its values unchanged.

## Notches

`notch/`: a crack at a sharp notch does not go by the peak but by the stress a little below the skin, each part of the tensor by
itself: at half of a length `L` (`Reading::Point`) or as the mean over `2 L` (`Reading::Line`; D. Taylor, International Journal of
Fatigue 21, 1999). `L = (1 / pi) (threshold / limit)²`, both as ranges from nothing (`Length::of`; the limit is what a smooth bar
stands at the last point of its curve). A steel without a threshold takes Neuber's length `A` by its tensile strength from the
tests in NACA TN 2805 (1952), `L = 0.3144 A`; outside them the nearest one, which is said. Any other material needs the length typed.

`Support` finds the weights with which a node of the skin takes the stresses of the nodes around the way below it, by a straight
course fitted to the 16 nearest (`cloud.rs`; a straight stress comes out as it is), so no elements are needed and every static case is read alike. Looked at are nodes
with more than half of the largest stress of the body; where the stress falls by less than 5 % over `L` it counts as it is. A way
ends at the middle of the wall. Where the next node below the skin is further than `L / 2` the peak stays and the result says how
fine the mesh has to be. Nodes inside, as deep as the stress is read, take the value of the skin above them.

The factor of the size is not used with it: the same fall would count twice. It is not for local strains, welds, nitrided skins,
corrosion or grey iron.

Checked: round holes in a wide plate after Kirsch (1.79 of the pull over the line and 2.07 at the point for 1 mm instead of 3), a
bent wall of 4 mm (279.87 and 289.93 of 300 MPa).

## Counting

Three-point rainflow after ASTM E1049. A repeated history is turned so that it starts at the value farthest from zero; then every
cycle closes. `rainflow::once` counts a single run, with half cycles. Damage is summed after Palmgren and Miner.

## Which stress

S-N curves come from pulled or bent bars, so a tensor has to become one number.

- **Signed von Mises**, proposed for one static case. All stresses grow together, the principal directions stand still and the
  von Mises stress is the usual measure for ductile metals. The sign comes from the largest state; a step counts as negative when
  its deviator points against that state. So reversed shear is reversed, which the often used sign of the mean pressure gets wrong.
- **Largest principal stress**, for brittle materials: along the direction of the largest state.
- **Critical plane by shear**, proposed for two or more cases. Then principal directions turn, and a cycle in which the von Mises
  stress stays level can still do damage. On every plane and slip direction the shear is counted and `k` times the largest normal
  stress of the group is added (Findley 1959, `k` about 0.3 for steel). The sum is turned into the reversed pull with the same value
  on its worst plane, so a plain pull gets the life of the S-N curve. The normal stress is the mean stress influence; the chosen
  correction does not act beside it.
- **Critical plane by normal stress**, for brittle materials and several cases, with the chosen correction.
- **One direction**, and **shear along a line**: for welds.

**Directions that turn** (`turning`): the angle between the largest pull where the state is largest and in every other state of a
tenth of it or more. A state turned over (its product with the largest one is below zero) counts the other way round; pulls that are
alike have the plane they span as their direction. 0 for one field and nothing constant.

The search looks every 15° and then six times with half the step around the best plane, down to 0.12°. For shear that turns in
the plane the longest chord of its path counts; the smallest circle around the path can be up to 15 % larger.

**The safety is the least of all planes** (`case.rs`, `on_planes`), as the critical plane is the one with the most damage at the loads
in question (Findley 1959; Socie and Marquis, Multiaxial Fatigue, 2000). With larger loads another plane can be the worst one: a
rare pull of 150 MPa along x does the damage today, a frequent one of 140 MPa along y breaks the part first. The safety of today's worst plane is
a bracket; the planes are searched again at that factor, and only one with too much damage there can take its place, until none does. One
cycle judged by shear grows alike on all planes and needs no second search. The plane that is told is the one under the loads as they are; the
one the safety found is judged there too, for just above an endurance limit the look every 15° can pass it by. With a rare and a frequent
event it takes about 2.4 times as many planes as one search; at 300 random places the safety is less than
0.1 % above that of a search from the worst of 6000 random planes (worked out beside the program).

**A sign that hangs on little** (`Measure::as_a_pull`): in nearly pure shear pull and push are as large, and the sign of the von
Mises stress jumps with the smaller one of a hair. Where it counts as a push and the pull is within 5 %, the safety as a pull is worked
out too and told if it is less than that of the result. The number itself stays.

100 000 nodes with two cases and the shear search take about 22 s (`the_time_of_a_large_mesh`). Cracks start at the surface:
for a large mesh the caller can pass the stresses of the skin nodes only.

## S-N curves

Straight between points on logarithmic scales. Above the first point the first slope goes on and the node is marked. Below the last
point (`Below`): as the curve says, no damage, the same slope (elementary Miner) or the slope `2k - 1` (Haibach). A material curve
that does not say what holds below its end goes on with its slope, and a note says so.

## Mean stress

Each correction gives the reversed amplitude that does the same damage. A curve tested at another ratio is first turned into a
reversed one by the same rule, so its own tests keep their life.

| Rule | Reversed amplitude |
|---|---|
| Goodman | `a / (1 - m / Rm)` |
| Soderberg | `a / (1 - m / Re)` |
| Gerber | `a / (1 - (m / Rm)²)` |
| Smith, Watson and Topper; Walker | `max^(1-g) a^g`, `g` = 0.5 for the first |
| Sensitivity M | slope M up to a load ratio of 0, M / 3 up to 0.5, level beyond; `1 - M` in compression |
| Curves at several ratios | straight lines between the points of one life in the Haigh diagram |

The first three give no credit for compression. Only they know that a mean stress alone breaks the part; beside every rule, and on
planes of shear, the result says where the largest pull is above the tensile strength.

`StressLife::of` takes what the material has data for: curves at several ratios, else its sensitivity, else Goodman, and Smith, Watson and
Topper without a tensile strength. A curve without a ratio is not corrected. Curves whose tests do not reach the temperature are left
out. On planes of shear (two cases) Findley's rule takes the place of all of them. The result names the rule for each body.

## Factors

Surface `a Rm^b` (Shigley, 10th edition), or by roughness `1 - 0.22 lg Rz lg(2 Rm / 400)` (FKM guideline, rolled steel); size
`1.24 d^-0.107`, `1.51 d^-0.157`; reliability `1 - 0.08 z`. They act in full at the last point of the curve and fade on the
logarithmic scale to nothing at 1000 cycles. The notch is in the computed stress already.

They were measured on steel; the window says so for other metals. `other` is the caller's own factor.

## Estimates

Always marked. S-N curve: 0.9 Rm (even stress: 0.75) at 1000 cycles; steel 0.5 Rm up to 700 MPa and iron 0.4 Rm up to 160 at 10⁶,
aluminium 0.4 Rm up to 130 at 5·10⁸, copper 0.4 Rm up to 100 at 10⁸ (Juvinall; Shigley; Norton). Mean stress sensitivity
`a Rm / 1000 + b` (FKM guideline). Strain life: uniform material law (Bäumel and Seeger 1990), steels and aluminium.

## Strain life

For few cycles and local yielding. Neuber's rule on the cyclic curve gives the local stress and strain, branches are twice as large
(Masing) and a closed loop is forgotten (memory). Life after Coffin, Manson and Basquin, with Morrow or Smith, Watson and Topper
for the mean stress. The local state is taken as a pull; more than 10¹² cycles count as endless.

## Hot parts

`creep::compute_mission`: stages with factors for the static cases (`centrifugal`: the square of the speed), a temperature (even or
for each node) and hours.

- **Rupture**: `P = T (C + lg t)` (Larson and Miller 1952). From points, from tests with a given C, or fitted with its own C; the
  scatter of the fit allows a lower curve (`lowered(1.65)`). With times to a strain in place of times to rupture the same table
  gives the time to that strain.
- **Strain**: `A s^n exp(-Q / RT) t^p`, strain hardening from stage to stage. The stresses are those of the static cases: they do
  not relax, so strain and rupture are on the safe side where creep would spread the load.
- **Sum**: Robinson's shares of the rupture time and Miner's sum of the cycles between the stages. Failure at a sum of 1 or on two
  lines to a corner; the nuclear codes give (0.3, 0.3) for the steels 304 and 316, (0.1, 0.1) for 2.25Cr-1Mo and alloy 800H.
- **Reserve**: how many K hotter all stages could be.

The material gives the values (docs/design/material-data.md): `LarsonMiller::of` its master curve or a curve through its rupture
tests, `Norton::of` its creep rate, `StrainLife::of` strain life and cyclic curve, `MeanStress::of` the best mean stress correction it
has data for. The built-in library holds the rupture tests of the alloys 718, 713C and 247 with their reports. A result outside the
tests is counted in a note. `creep::Course` does the same over a run whose loads and temperatures change all the time
([creep-life.md](creep-life.md)).

## Welds

`weld::Weld` makes the curve of a class (stress range at 2·10⁶ cycles) after EN 1993-1-9 or the recommendations of the
International Institute of Welding, for a constant or a varying range. `weld::HotSpot` carries the stresses beside the weld on to
its toe. The caller reads the tensors at `places` and gives the result as a field with one node; measure: the direction across the
weld. `weld::Plate` finds the toe on a mesh and reads there, `weld::Along` judges it; in the window: [weld-fatigue.md](weld-fatigue.md).
For a stress through the thickness `kangal_post::linearise` gives membrane and bending.

## Quality

`judge_quality` takes the estimated error of the stresses and gives the shortest and the longest life at the worst node with a plain
verdict: holds, fails, or uncertain, when the error of the mesh decides. `hand` holds the formulas for a check by hand (Goodman,
Basquin, Miner, Larson and Miller, Robinson), each with its source.

`counted` gives the cycles of a place by range and mean with their share of the damage (none for strain life, where a cycle's
damage follows from the path before it).

## Checked against

- the counting example of ASTM E1049, single and repeated;
- hand calculations of every correction, Goodman's safety, spectra, a turning shaft under two bending cases (life of the reversed
  bar at every point), reversed shear by each measure;
- strain life put back into its equations;
- table 12 of ORNL/TM-7134 (smallest rupture stresses) for the equation of alloy 718;
- the corner stresses printed in the weld rules;
- `disc-missions` in `kangal-verify`: a finite element disc with starts, stops and creep.


## Random vibration

Random Fatigue (`forms/random_life`, `kangal_fatigue::random_damage`) takes the root mean
square `s` of the von Mises stress of a Random Vibration study and two numbers that study keeps for
each node from the moments `m0, m2, m4` of the spectrum of that stress (S. O. Rice 1945; the
von Mises stress of random parts after A. Preumont and V. Piefort, Journal of Vibration and
Acoustics 116, 1994):

* how often it comes up through zero, `sqrt(m2 / m0) / 2π`;
* how regular it is, `m2 / sqrt(m0 m4)`: 1 for a narrow band.

A new study counts after T. Dirlik (1985, "dirlik"): with `x = m1 / m0 sqrt(m2 / m4)`, which the
vibration keeps too, the amplitudes are spread as a sum of three laws, one for each peak. More
regular than 0.99 it is a narrow band; below 0.6, where two humps may stand far apart, the larger
of Dirlik and of the band after Wirsching and Light counts. The damage of one cycle over its
amplitude is read from a table made with the same curve, factors and sum.

A Harmonic Response study can go in beside it or alone (`swung.rs`). Without a rate it is a sine at
the frequency where the part moves most, with the largest stress of each place: in a random stress
the peaks are spread after Rice (1945) with `I0`, the crossings are
`sqrt((a² f² / 2 + s² f_s²) / (a² / 2 + s²))`, and both pull the same way (safe side). With a rate it is
runs up and down without a pause; the cycles come from the response, by the slope of the curve at
the largest stress. A run in a random vibration is refused: no known answer.

The other two choices: one cycle for each crossing, with amplitudes after Rayleigh in steps of 0.1 `s` up to 5 `s` (a
setting), goes through the same strength as a load spectrum: curve, factors, sum after Miner. For
a wide band the damage is lowered by P. H. Wirsching and M. C. Light (1980):
`a + (1 - a) (1 - e)^b`, `e = sqrt(1 - r²)`, `a = 0.926 - 0.033 m`, `b = 1.587 m - 2.323`. The slope `m` is
that by which the damage of the node rises with its stress, so a bent curve needs no choice; the last slope of the curve is taken to
go on for it, since the formula is one for straight lines. The steep rise at an endurance limit is no slope: with the limit at 4 `s`
and `m = 5` it gave a factor of 0.39, where cycles counted in made signals (10 to 100 Hz) give 0.72 and the slope of the curve 0.76. At
4.5 `s` 0.25, 0.47 and 0.76.

The curve counts as the material has it, without a factor for surface, size or reliability, and nothing is damaged below its limit: the result says so.
Where nothing does damage the place with the highest peak is told.

Verified: the closed form of a narrow band (0.5 %), of an even band after Dirlik and of a sine in noise (0.3 %), and of a run over one mass (1 %); a made signal of 400 waves from 10 to 100 Hz
whose cycles are counted (12 %); a held bar in the window. Limits: no stress that is there all the
time, stresses that do not change their directions, and motions in proportion to the shaking.

## The shortest life

The verdict goes by the place of least safety. Where temperatures or mean stresses differ, the shortest life can be at another
place: when it is less than 0.9 of the life at the first one, a note gives it with its body and point (`fatigue_words.rs`, `sooner_said`).

## Not built

Relaxation of stress by creep; creep that acts in the finite element model; the support of a notch by Siebel and Stieler, whose lengths
could not be confirmed; a picture of how much of the peak counts; spikes in a measured history, and one clean-up over several
cases; the moments of a mechanism as cases (static cases at the moments and events stand in); damage of block transitions; shear planes for strain life.
