# Ice on bodies in a stream

A stream of cold air with a cloud of drops leaves ice on what stands in it: Flow around a Part, "It
carries a cloud that leaves ice". Asked of it: where the drops strike, how thick the ice gets, where
water runs and dries, and what heat keeps faces free.

- **Code:** `crates/kangal-ice` (balance, layer on a cold body, thickness, the net of drops, round
  nose; no other crate of ours below it), `crates/kangal-analysis/src/flow/ice.rs` and `ice/`
  (`caught.rs`, `shot.rs`, `told.rs`), in the flow crate `read/pieces.rs`, `walls/iced.rs` and
  `spray::wall_spots`; `read/even.rs`. Settings `kinds/flow_ice.rs`, rows `flow_ice_rows.rs`, load Heater against Ice
  `forms/ice_heater.rs`, engine `engines/flow/ice.rs`.
- Grains and drops that push, dry or make a film are another matter: [flow-sprays.md](flow-sprays.md).

## The catch

Drops are not counted: a hundred hits on a face still scatter by a tenth. A net of start places stands
square to the stream, five sizes before the bodies or where the room ends, its meshes 1/40 of the
shorter side of the front. The water of a triangle of the net lands between the three places its
corners strike. One whose corners strike different faces, or partly nothing, is cut in four, five
times (three for seven sizes), then goes by the corners. The area of a triangle counts by the speed
square to the net there over that far away, for the net may still feel the body. The sum on the wall is
exactly the area the water came from. A wall cuts cells anywhere, so whole pieces of it lie beside
slivers: water goes to all pieces within two sides of a whole one, each by its area and the less the
farther off, with parts that let even water come out even up to the rim (`read/even.rs`). Given to the
piece with the nearest middle, slivers got shares of 40 and spikes of ice; now single pieces are off by
about 5 %. A share above 1.5 is told as a Warning with its place. What flies by the end of a rod
crosses the plane of its last piece and has not struck it (`read/tracks/edge.rs`): counted as struck,
a strip up to 0.85 of a cell wide beside each end was heaped on the rim, with shares of 1.4 where a
stream brings 1 at the most. The net widens itself while drops at its rim strike.

Drops follow the mean flow with the drag of all grains (Schiller and Naumann), without weight: eddies
beside a wall throw drops where in truth none go. Sizes: one, or seven of equal mass after Rosin and
Rammler, half of the water finer than the size typed.

## Heat and water of a place

For each m² and second, heat counted from water at 0 °C (Messinger 1953, constants of Anderson,
NASA/CR-2004-212875):

    lands + comes = ice + runs on + dries
    lands (cw ta + V²/2) + comes cw t + q
        = h (ts - tr) + dries (cw ts + Lv) + ice (ci ts - Lf) + runs on cw ts
    dries = 0.622 hG (ps(ts) - moist ps(ta) pe/p) / pe,   hG = h/cp (Pr/Sc)^0.67

At ts = 0 it gives the ice; more than there is water: all freezes and ts < 0; less than none: ts > 0.
`tr = ta + (V² - (1-r) U²)/2cp` is the wall by the air alone, U beside the wall from the pressure there,
r 0.85 or 0.88; of a gas that is pressed together the flow tells it. The factor 0.622 stands in the
long form of that report and is missing in its short one. The pressure of vapour in the air is that
over water: the cloud is of drops.

What runs on goes to the cells beside, by the pull of the air through the faces between them. The
places are balanced in that order; circles behind an edge take 20 rounds, and what is left is told.
Where no way leads on the water stays liquid and is told as staying.

`h` is that of the flow, so heat must be carried; or that at the front line of a round nose of a typed
diameter, on all that faces the stream.

## A body kept cold

The first ice lets heat into it and freezes whole until its thickness
`Bg = ki (0 - tb)/(m Lf - E)`; then `rho Lf B' = ki (0 - tb)/B + E`, with E what a wet place loses else,
whose time is known in closed form (Myers 2001; Ozgen, Canibek 2008) and is solved for the thickness.
Told as a mean over the first shot; later shots grow on ice as on a body that takes no heat.

## Thickness and shots

A sheet `s` on a wall with curvatures k1, k2 is as thick as `B + (k1+k2) B²/2 + k1 k2 B³/3 = s` says:
no mass is made or lost by a bend. The curvatures are those of the face, less what lies on it already.
For the next shot the walls are the old ones, nearer by the ice at their nearest place (`Iced`), and
cells, flow, catch and balance are made anew. Pictures of the flow, catch and water are of the clean
bodies; the ice is that of all shots.

## Heaters

Faces kept at a temperature above freezing: the balance gives the heat. Faces with a heat: it gives the
wall. Water that leaves them freezes behind, which is told. Heat does not spread in the skin.

## Refused

Passages, sections, courses over time, flames, moving walls, liquids, fluids that change, air above
0 or below -50 °C, and a flow without heat.

## Not computed, and said so with every result

Horns of clear ice in depth, crystals, drops that splash (above 50 µm the catch is an upper bound), ice
that comes off, ice on rows that turn, blocked screens: their laws have fitted constants no open
source we read confirms. The same holds for the roughness of ice: it is a wall's height of grains,
typed. No result says that anything is fit to fly.

## Known answers

`kangal-ice/src/tests/`: the worked case of the NASA report (viscosity, density, numbers, film, share
0.62894, then our balance 0.0082183 kg/(m² s) of ice, with 333.4 kJ/kg for melting), five other
temperatures, a strip that runs dry at 33.75 mm, the heater (5940 W/m² at +2 °C), the layer on a cold
body (5.447 mm when water shows, 16.923 mm after 600 s), 5 mm of sheet on a rod of 25 mm (4.5804 mm),
and drops on a rod in a stream without friction (whole share 0.3826 at inertia 1).
`kangal-analysis/tests/flow_ice.rs` goes the whole way.
