# Design note: bearings by calculation

Rolling and plain bearings by formulas: what each ball carries at speed, how stiff
the bearing is, how long it lives, how much heat it makes. The physics is
`kangal-bearing` (no meshes, no documents); two described kinds of study show it
([../patterns/study-kinds.md](../patterns/study-kinds.md)): **Rolling Bearing** and
**Plain Bearing**. Their results go into the bearings of a rotor and into a
study of heat. All values are estimates by the methods named here; none replaces
the maker's data or a test run.

## Contact

* **Balls** touch their grooves in an ellipse (Hertz). The elliptic integrals are
  computed by the arithmetic-geometric mean, not by a fitted formula, for any
  curvatures, moduli and Poisson ratios, so ceramic balls in steel rings need
  nothing special. Force = K times approach to the power 1.5.
* **Rollers** touch along a line; the approach is Palmgren's, `3.81 (sum of
  (1 - v²)/(pi E))^0.9 Q^0.9 / l^0.8`, because Hertz has no answer for how far two
  bodies come together along a line.

## One ball

At speed a ball is pulled outward, so it presses more and flatter on the outer race
than on the inner one. Its middle settles where the energy of the two contacts less
the work of that pull is least (`element.rs`). The energy has one lowest place, so
Newton's method with halved steps always finds it. The stiffness of the pair comes
from the same second derivatives, with the motion of the ball taken out.

The cage goes round with `w/2 (1 - D cos a / dm)`, the inner ring turns. Left out: the
gyroscopic moment of the balls and what friction holds against it.

## The ring

The inner ring moves along the axis and in two directions across it, as a stiff body
whose tilt against the outer ring is typed (0 usual). Newton's method on the energy of the whole row (`ring.rs`) finds
where it carries the load. Preload is a force along the axis: by **springs** it stays
at every speed; by a **nut** the ring stays where preload and load put it at rest,
and the force changes with the speed. Clearance counts for deep groove balls and
rollers; balls with a contact angle have none and need a load or preload along the
axis. The stiffness across is that with the ring held along the axis.

Cylindrical rollers carry across the axis only. Rows of more than one bearing are not
covered: a pair is entered as two bearings.

**Cone rollers** lean on the rib of the inner ring, which is taken as stiff, so the middle
of a roller can only slide along it. The balance along that way gives the forces of both
races, and the one across it that of the rib. What the rib rubs is left out of the friction,
and the study says so.

**Along a roller**: with ends thinner than its middle or a tilted ring it is cut into 50
slices, each with its part of the same law, so an even one gives the same as before. Inner
and outer contact take half of the tilt each. The pressure is that of the worst slice, and
the life counts the even force that tires as much, by the powers 4 and 9/8 of lines.

## Life

* **Ratings** of each race by Lundberg and Palmgren (the theory under ISO 281), with
  1.3 for balls and 1.1 for rollers of the steel of today and 0.83 for the uneven load
  along a roller. A typed rating of the maker scales both races.
* **Basic life** from the force on every ball as in ISO/TS 16281: the race that turns
  feels the mean of the third powers (rollers: fourth), a place of the race that
  stands always the same ball force. Both races together by Weibull. It is given in
  hours, and as the equivalent load.
* **Static rating**: the load that dents by a ten-thousandth of the ball, 4200 MPa for
  balls and 4000 MPa for rollers.
* **Life Factors** (a load of the study): the factor for reliability, 1 at 90 % to 0.25
  at 99 %, from tables makers publish; and the factor for oil and dirt.

**The factor for oil and dirt** is that of ISO 281, whose text was not read. Compared with:

| Numbers | Source |
|---|---|
| Balls: all constants and exponents; viscosity needed | IBC catalogue TI-I-4044, equations 2.21 to 2.26 |
| Endless load, size over 100 mm (powers 0.5 and 0.3), 1500 MPa | review of ratings, Power Transmission Engineering |
| Cleanness, reliability | tables of JTEKT after JIS B 1518:2013 |
| Rollers: constants of the factor, the 8.2 of the endless load | **nothing**: the result says so |

The 22 of balls follows from the pressures, (4200 / 1500)³. The basic life uses none of these.

## Friction

Palmgren's two moments: that of the oil, `1e-7 f0 (v n)^(2/3) dm³`, and that of the load,
`f1 P dm`, with `f0` 1.3 (mist, grease) or 2 (bath) and `f1` by kind and static load.
Above a speed value (1/min times mm) of a million stirred oil makes several times that:
NASA TN D-7870 measured about 15 kW in a flooded 120 mm bearing at 25 000 1/min. The
study warns there.

## Soft supports

**Bearing Support**: springs around the outer ring, with a film of oil that is squeezed.
The film is open at its ends and torn over half the way round (or whole, at
high feed pressure), for a ring that circles once a turn (Chen and Gunter, 2007,
section 6.10); the closed formula of a short film is multiplied by what a film of this
length has of it, from the same grid without a turning skin (`film/squeezed.rs`). Bearing and support stand one behind the other: the complex stiffnesses
`K + i w C` are combined as `A (A + B)^-1 B` at each speed, and taken apart again into
stiffness and damping. The mass of the ring is left out. How far the ring goes out in
its film is typed; the Unbalance Response study tells it.

## Plain bearings

Usual is **the whole film** (`film/`, `Bush`), for any width. Beside it stand the closed
formulas of the short bearing (`plain.rs`, Ocvirk): they leave out the oil the pressure
drives round and so promise too much. With the shaft 0.6 off the middle, 50 mm thick, gap
0.05 mm, 300 rad/s, 20 mPa s:

| Width / diameter | Closed formula | Whole film | Too much by |
|---|---|---|---|
| 0.1 | 9.54 N | 9.40 N | 2 % |
| 0.25 | 149.1 N | 138.1 N | 8 % |
| 0.5 | 1193 N | 930 N | 28 % |

Farther off the middle it is worse: 43 % at 0.25 and 0.9. The study takes the closed
formulas up to a width of 0.25 only, refuses them above, and warns beyond 0.7 off the
middle.

### The whole film

A grid of its own, 96 places round and 13 along the width (192 and 21 when fine); both
halves of the width are alike, so one is solved. What flows into the box round a place
flows out again. Where the film is torn, the share of the gap that is filled is the
unknown in place of the pressure (Woods and Brewe, 1988), so no oil is lost: what is fed
in runs out at the ends, and that flow carries the heat. Places change from full to torn
and back until none wants to; the equations are a closed ring of small blocks
(`film/ring.rs`).

* **Place of the shaft**: a round bush fed at its widest gap turns its picture with the
  shaft, so only how far it stands off is sought. With a fixed feed or lobes both
  directions are, by Newton's method.
* **Stiffness and damping**: the shaft is moved and driven a thousandth of the gap both
  ways; the edge of the torn film moves along.
* **Lobes**: shells of a larger circle, `cp - (cp - cb) cos`, with `cb` the gap that is typed
  and the preload `1 - cb/cp`.
* **Warm oil**: one temperature for all of the film, half of the way between that of the
  oil that comes in and that which goes out; the viscosity by `log log (v + 0.7) = A - B log T`
  through two values of the data sheet. 860 kg/m3 and 2000 J/(kg K).
* **Told**: where the film no longer flows smoothly (Reynolds number above
  `41.2 sqrt(R/c)`), and where steel gives under the pressure by a quarter of the thinnest film.

Not in it: pads that tip, a shaft out of line, gas as the film of a shaft, rough skins, a
soft shaft or bush.

## Sizes

The parts library knows the outer dimensions of its bearings; makers do not publish the
insides. `Family::rolling_row` gives the row of balls or rollers the library draws, by
the usual proportions. The list **Bearing** of the dialog fills them in. Nothing is kept
of the choice: the row shown is the one whose values the settings have.

## Into other studies

Both kinds give the table `speeds`: speed, four stiffnesses, four dampings; x is
along the load, y a quarter turn on in the way the shaft turns.

* A **Shaft Bearing** of a Rotor Dynamics or Unbalance Response study can be *calculated by* such a study.
  Its own stiffness then does not count; its damping is added, since a rolling
  bearing damps next to nothing by itself.
* A **Heat Flow** of a study of heat can take the heat at the running speed, times a
  share: usually about half goes into each ring.

The link is an input of the study like all others, so stamps, order of computing, map and
tree need nothing new. It names the restraint or load it goes to (`Input::to`), so one
rotor can stand on several calculated bearings (`kangal-model/src/analysis/bearing_feeds.rs`).
On the map a wire joins the case to every bearing that has none yet.

Loads of all bearings of a rotor are taken to point in the same direction: each has its
x along its own load.

## Checked against

| What | Source | Agreement |
|---|---|---|
| Ball on a plate and in a groove | NASA TM-81691, table 3.2 | approach and pressure 0.5 % in the groove |
| Stiffness of a roller contact, largest force in a 210 ball and roller bearing with clearance | NASA TM-2012-217115 | 0.1 %; 2.8 % and 1 % |
| Contact angles and pressures of a 120 mm bearing at 12 000 and 25 000 1/min | NASA TN D-7870, table III | 2 degrees, 5 % (pitch circle not in the report, taken midway) |
| Load ratings | catalogue values in TM-2012-217115 | 5 % balls; 5 % rollers |
| Stiffness and damping of a short plain bearing | closed formulas of Chen and Gunter | exact |
| Load, friction, oil and coefficients of a whole film | a script of its own on the same grid; another with a finer grid and a film that ends with its pressure | to be run; the scripts agree to 1.5 % with each other |
| Damping of a long squeezed film near the middle | `3/x² (1 - tanh x / x)` | to be run |
| Forces of a cone roller | balance by hand | to be run |

The tests of `kangal-bearing` hold the crate to these numbers.
