# Design note: maps of compressors, turbines, pumps and fans by the mean line

`kangal_turbo::offdesign` says what a stage does away from the point it was sized
for. A map needs dimensions only: those of a drawn Bladed Wheel (with its
diffuser or guide vanes, when they are drawn) or those of a stage just sized.
Networks ([network.md](network.md)) read the maps.

## Radial compressor

Method of M. R. Galvas, NASA TN D-7487 (1973), one mean streamline.

| Part | Taken from |
|---|---|
| Incidence | the part of the relative velocity square to the best angle is lost; best angle by blockage (Stanitz) |
| Blade loading, friction, gap, disc, recirculation | the set of Oh, Yoon, Chung (1997), as the sizing |
| Slip | Wiesner |
| Gap before the vanes | swirl keeps its moment, friction on both walls |
| Diffuser | 0.75 (vanes) or 0.55 (plates) of the ideal recovery by the area it opens to; velocity square to the vanes is lost |
| Choking | speed of sound in the throat of the wheel, relative to it, or in that of the vanes |
| Surge | with vanes the range of flow by the Mach number before them (figure 2 of the report); the peak of the pressure ratio where that comes first and without vanes |

Surge is a criterion, not a result: it says where tested stages stopped being
steady. The piping around the compressor moves it.

Compared with the tested compressor of the same report (72 000 rpm, pressure
ratio 6.4; curves read by eye; the test in `offdesign/tests.rs` repeats the
comparison):

| Speed | Ratio near surge, measured / found | Choking flow, kg/s | Best efficiency |
|---|---|---|---|
| 100 % | 6.4 / 6.3 | 0.70 / 0.71 | 0.785 / 0.78 |
| 90 % | 4.97 / 4.65 | 0.64 / 0.64 | 0.815 / 0.80 |
| 80 % | 3.75 / 3.5 | 0.525 / 0.50 | 0.815 / 0.795 |
| 60 % | 2.25 / 2.1 | 0.33 / 0.32 | 0.78 / 0.78 |

## Turbines, axial and radial

A row is an expansion with a loss coefficient (axial: Soderberg, at the Reynolds
number of the flow behind the row at each point of the map; radial: the
coefficients of Dixon and Hall the sizing takes). Both rows have a throat that
may choke; behind a choked one the flow goes on expanding and turns away. The
pressure between the rows is the one at which both pass the same flow. The
inlet velocity square to the blades is lost. A gap over the blades costs 1.5
times its part of the height.

The blades of a sized compressor wheel stand as they lose least, or as much
further open as their throat needs to pass 1.05 times the flow it was sized for.

The throats of a sized stage are cut so that it passes its flow in the state it
was sized for, as one does on the bench. Those of a drawn stage are what is
drawn.

## Pumps

`offdesign/pump.rs`, a centrifugal wheel with a volute, from a drawn Bladed Wheel or a pump just
sized. Work by Euler with the slip of Wiesner; the head is that less

| Loss | Taken from |
|---|---|
| Blades met askew | 0.7 of the energy of the velocity square to the best way (Gülich) |
| Friction in the wheel | Churchill 1977 with the roughness, and 0.0015 more for a flow that is not that of a pipe (Gülich) |
| Slowing down along the blades | 0.05 (D u₂)², Coppage 1956, as the compressors |
| Volute | its throat suits one flow, which goes with the speed; at another half the square of the difference, times 0.7; the flow outwards and 3 % and 7.5 % of the squares of swirl and throat velocity: estimates |

Behind a wide eye the slip is larger (Wiesner's limit, after Galvas 1972), and splitters share the work
that slows the flow (0.6 for 0.75, Galvas 1973); both also for compressors.
The leak through the seal of the eye passes the wheel once more. Discs drag after Daily and Nece
(1960) as smooth ones: their law for rough ones is not known to us from a source that can be read, so a rough
pump takes more power than told. Bearings and shaft seals are not counted.

Flow with the speed and head with its square hold exactly once friction does not know the size
(`Rubs::Even`); with real walls a slow or small pump is a little worse.

Compared with the shrouded wheel of NASA TN D-4613 (1968) in water, without a volute, head over the
square of the rim speed (read by eye from figure 7):

| Flow coefficient | 0.29 | 0.336 | 0.38 | 0.50 |
|---|---|---|---|---|
| Measured | 0.835 | 0.84 | 0.83 | 0.795 |
| Found | 0.874 | 0.88 | 0.881 | 0.872 |

It is made for 0.363; at 0.56, half as much again, the curve is 14 % too high.
Pumps sized for a duty come back to its head within 8 %.

So a head is told as lying from 10 % below to 5 % above the curve. Below half the flow the pump is made for,
water runs back out of the eye and into the rim, which no such sum follows: the band grows to
20 % and 15 % at no flow. The network draws both edges of the band beside the curve.

## Fans

`offdesign/fan.rs`, an axial wheel without vanes, as just sized: three sections with the flow leaving
at its angle, and the losses of rows of blades by how much they slow the flow (Lieblein, NASA SP-36,
chapter VI), the walls after Howell, the gap as in the sizing. When the blades at the mean radius
slow the flow by more than Lieblein's limit of 2 they stall. Below, the pressure is taken to stay
what it is there, with a band from 40 % below. The swirl behind the wheel counts as gained. A drawn
fan has no curve yet: its blade angles are not those of the flow.

## Limits

* One streamline: a wheel badly matched from hub to tip is judged too well.
* A map is computed for one pressure before the machine. In thinner gas a network
  lets what the turbine misses to its best efficiency grow with the fourth root
  of the Reynolds number; with typed maps not, since they mostly say standard air
  whatever they were measured in. Compressors and radial turbines keep their
  losses.
* No vaneless nozzle ring or volute of its own: a radial turbine without drawn
  vanes is fed as its rim needs it to pass what the outlet passes without swirl,
  between 50° and 72° from the radius.
* Axial compressors and fans have no computed map; type their curve.
