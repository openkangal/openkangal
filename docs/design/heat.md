# Heat conduction

Code: `crates/kangal-heat` (meshes, no geometry) and `crates/kangal-analysis/src/heat/` (faces of solids). Units: mm, s, K, mW. A
conductivity has the same number as in W/(m·K); a film coefficient a thousandth of the number in W/(m²·K).

## What there is

- `steady` and `over_time` for a `HeatModel`: bodies on Tet4 or Tet10 meshes, conditions on their side sets (temperature, heat
  flow, flux, convection, also with values that differ from place to place, radiation to surroundings), heat sources, contacts (perfect, a conductance, a gap filled with a gas),
  rods for bolts.
- Conductivity over temperature and along three axes, heat capacity over temperature. Loads over time as tables; two points at one
  time are a jump.
- `warming` hands the temperatures of any step to a static case as the strain each body wants to take, also on another mesh.

The door for commands is `kangal_analysis::heat`: `compute_heat_on`, `compute_heat_steps_on`, `warming`. `HeatSteps::flux` gives the
flux at a kept step and `start_from` begins another computation there.

## Equations

Freedoms are the nodes of all bodies and two ends for each rod. Whatever couples freedoms (an element, a face with a film, a pair
of elements in contact, a rod) is a cluster with its places in one symmetric matrix (`pattern.rs`). What never changes is added up
once; each round adds the rest at the temperatures so far (`system.rs`, `acting.rs`).

Given temperatures are taken out of the equations. The heat through such a face is what its nodes lack, so the flows balance to
rounding. A node with two given temperatures takes the later one, and a note says so.

## Solution

Rounds (`settle.rs`): conductivity and coefficients from the last temperatures, radiation with its slope. They end when no
temperature changes by more than 1e-4 K; when the changes swing, only a part is taken. Up to 30,000 nodes a factor, above it
conjugate gradients with a symmetric Gauss-Seidel sweep. The factor is kept while the matrix is the same.

Times for a block of 95,000 nodes (66,500 ten-node elements), measured with `tests/times.rs` in an optimised build. They
show why large models use conjugate gradients:

| | constant conductivity | conductivity over temperature |
|---|---|---|
| steady, conjugate gradients | 10 s | 30 s, 5 rounds |
| steady, factor | 103 s | 703 s |
| 600 s in 39 steps | 70 s | 468 s |

A steady state is refused in words when nothing sets the level of a body (`level.rs`), or when it falls below absolute zero.

## Contacts

The common area is cut exactly, piece by piece (`meeting.rs`). The flux across it is `([u] - τ s) / (ε + τ)`: `[u]` the jump of the
temperature, `s` the flux the elements show, `ε` the resistance of the contact, `τ` a small one of the elements. This is Nitsche's
method in the form of Juntunen and Stenberg (2009) for a finite resistance: one formula from perfect to nearly closed, positive
definite, and exact for a linear temperature on any meshes. The side with the larger resistance in its elements counts more in `s`.
Ties of `kangal-fe` were not used: they are made for a perfect joint of displacements and take freedoms out, which a resistance does
not allow.

A gap filled with a gas conducts `k / (gap + added)`, `k` at the mean of the two faces. Two faces close together that also
radiate to each other are `Pass::Radiating`: wide grey plates, with or without a gas between them. A paste is a gap of its own width.

`Friction` makes heat in a contact, half of it on each side of its resistance; the exchange through the contact shares it out. The
fluxes of the two sides differ then, and the terms of the method that contain them get their part, so the result stays exact for
linear temperatures.

A bolt is a rod between two points, each joined to the part of its faces that the bolt of a static case presses on, through a
quarter of its diameter of its own material.

## Pressed joints

`Pass::Pressed` (`pressed.rs`): two flat faces of bare metal, pressed the first time. They touch at the tips of their roughness,
and what is between the tips conducts beside them: `h = h_c + h_g`.

    h_c = 1.25 k m / s (p / H)^0.95        k = 2 k1 k2 / (k1 + k2),  s and m of both faces by the root of their squares
    h_g = k_g / (Y + M)                    p / H = erfc(Y / (√2 s)) / 2,   M = k_g / h_f
    h_f = P c / (2 T) · a / (2 - a) · (1 + z / 4)      what a gas carries when its molecules do not meet each other

`p` is the pressing on the drawn area, `H` the hardness of the softer skin, `s` the root mean square of the heights and `m` the mean
slope of their flanks. `h_c`: Milanez, Yovanovich and Mantelli (AIAA 2003, eq. 7); `h_g`: Song and Yovanovich (J. Thermophysics 2,
1988, 43); `h_f` with `a = 0.80` for nitrogen on machined steel: a report of Sandia (osti.gov 1264272); `Y` follows from heights that
are spread as chance does it. The conductivities are those of the bodies across the joint at its temperature. Known for `p / H` from
1e-6 to 2.3e-2; outside the study is refused. Of thick skins the hardness is several times that of the bulk; the slope is seldom
known, so compare half and twice of it. A second pressing gives a better joint than the first; bent faces that touch in one spot
are not covered. A paste or a pad is a gap of its own width (`HeatPass::Filled`).

The pressing is one number for the joint. That it differs from place to place, as beside a bolt, needs values by place.

## Thin layers

`Coat` (`coat.rs`) puts layers on faces without elements through them. Their inside has the temperature of the body, their outside
a freedom of its own at every node, and between the two the temperature follows the resistance: `T = Ta (1 - φ) + Tb φ`. For layer
`i` with `φ` from `p` to `q`, conductivity `k` along it and thickness `t`:

    R = Σ t / k,   A0 = k t,   A1 = A0 (p + q) / 2,   A2 = A0 (p² + p q + q²) / 3
    W = [A0 - 2 A1 + A2,  A1 - A2;  A1 - A2,  A2]
    ∫ grad Ts · W grad Tu + (Ta - Tb)(δTa - δTb) / R

An even wall is exact. The heat stored has the same shares with `ρ c` in place of `k`, kept at the nodes. Conditions named by the coat act on its
outside. Not for a spot of heat smaller than three thicknesses, edges within two of them, or changes faster than `t² / (π² a)`.
In the window (`Wall Layers`) all loads on its faces go to the outside (`engines/heat_more.rs`, `lay`); connections, faces that see
each other and a flow on such faces are refused by name. Sheets that stand alone, without a body below them, are not there: they
need the middle faces of thin parts.

## Streams in channels

`FaceAction::Stream` (`stream.rs`): a fluid that grows warmer along a line through a bore. The wall is cut into pieces along the
way. Over a piece with the wall `A` at the mean `Tw`:

    N = h A / (m c),   e = 1 - exp(-N),   T_out = T_in + e (Tw - T_in),   beside the wall  Tw - (Tw - T_in) e / N

The last is the mean over the piece, so what the wall gives is just what the fluid takes, with any number of pieces. The film stands
in the matrix, the temperatures of the fluid come from the walls of the round before. In the window (`Channel Stream`) the way is
straight and the film that of a round bore for the fluid as it enters.

## Regulated heat

A `Switch` (`switch.rs`) feels a temperature (a place, the mean of faces, the warmest place) and lets its loads act in part.

- **On and off** (`Rule::OnOff`), over time: a step that carries the sensor past its limit is made again up to that moment, found on
  the parabola through the start, the first stage and the end, until the limit is met within a thousandth of the band
  (`over_time/events.rs`). The step then ends there, or a new one ends at the switching when there is a wait, and the next starts
  small. The sensor may run behind its place: `dS/dt = (T - S) / lag`. More than 1000 times is refused.
- The same in a **steady state**: there is none, so the share of the time is found that keeps the middle between the limits.
- **By a table** (`Rule::By`): the part and the temperature it makes must fit. The part is enclosed from both sides
  (`regulate.rs`), so a kink cannot throw it to and fro.

Heat by the temperature of each place itself is `Strength::ByTemperature`: where it falls with the temperature its slope goes into the
matrix, where it rises the rounds climb from the cold side and find the colder of two states.

By hand for a block of 500 J/K that loses 2 W/K, with 200 W between 58 and 62 °C in a room of 20 °C: 25.021 s off, 16.673 s on.

## Radiation between faces

`Enclosure` names faces that see each other, of any bodies, with their emissivities. Surfaces are grey and send out and throw back
evenly to all sides; what lies between takes no part. The directory `radiation/` does this:

1. The element faces become flat triangles in patches, one patch for each when there are few, at most 1000 (`facets.rs`). A patch
   has one value for the heat that arrives; what leaves follows the temperature at every point.
2. How much of its view one patch gives to another is integrated over the points of the smaller triangle; from a point the other
   triangle is exact (Lambert's sum over the edges, `lambert.rs`). Near triangles are cut in four up to three times.
3. Lines through a tree of all skins tell what stands between (`rays.rs`): eight lines between two patches first, and only when
   they differ four lines from every point. A shadow smaller than that can be missed.
4. Planes of symmetry show images; a line to an image is thrown back on its way and meets the things themselves (`mirrors.rs`).
   Planes that face each other show twelve images to each side.
5. In a closed space the views of each patch must make a whole. What is missing is shared out without a difference between there
   and back, and its mean part is `view_error` in the quality: good up to 2 %, poor above 5 %, refused above 10 % with the advice to
   add the missing faces. With surroundings the rest of the view belongs to them.
6. The heat thrown to and fro is solved with a full factor over the patches (`exchange.rs`).

What a face sends out stands in the sparse matrix; what arrives couples all patches. Newton's rounds use both, solved by the
stabilised two-sided conjugate gradients (`krylov.rs`) with the factor or sweep of the sparse part before them. So loose shields
settle in a few rounds. The balance counts what the surroundings take, worked out apart from what the faces lose.

## Natural convection

`FaceAction::NaturalConvection` finds the film at every point from its own temperature. `surface_in_still_fluid` in `kangal-analysis`
reads kind and size from the faces. Fluid values are taken at the mean of surface and fluid temperature.

| Surface | Formula | Rayleigh numbers | Paper |
|---|---|---|---|
| Upright wall | (0.825 + 0.387 Ra^1/6 / (1 + (0.492/Pr)^9/16)^8/27)² | 0.1 to 10¹² | Churchill, Chu 1975a |
| Lying cylinder | (0.60 + 0.387 Ra^1/6 / (1 + (0.559/Pr)^9/16)^8/27)² | 10⁻⁵ to 10¹² | Churchill, Chu 1975b |
| Ball | 2 + 0.589 Ra^1/4 / (1 + (0.469/Pr)^9/16)^4/9, Pr from 0.7 | up to 10¹¹ | Churchill 1983 |
| Level, warm and looking up, or cold and down | 0.54 Ra^1/4, then 0.15 Ra^1/3 | 10⁴ to 10⁷, to 10¹¹ | McAdams 1954 |
| Level, warm and looking down, or cold and up | 0.27 Ra^1/4 | 10⁵ to 10¹¹ | McAdams 1954 |

The size is the height, the diameter, or for level faces area over outline.

The papers themselves are not free to read. The formulas and ranges were read in open teaching pages that cite them: wall, cylinder
and level faces at dspe.nl (Thermomechanics, "Regime 5: natural convection", after Bejan), sfu.ca (M. Bahrami, ENSC 388, "Natural
Convection") and sjsu.edu (Y. Shabany, "Natural Convection Heat Transfer"); the ball at mhtlab.uwaterloo.ca (M. Yovanovich, ME 353,
"Natural convection from isothermal spheres") and its range at archive.nptel.ac.in (course 103103032, module 5, lecture 22). They
differ on level faces: dspe.nl ends at 10⁹ looking up and at 10¹⁰ looking down, the others at 10¹¹, which is used. All change from
the first law to the second at 10⁷, with a jump of 6 %. A jump keeps the temperatures from settling, so here the change is made
where the two laws meet, at 4.7·10⁶; between the two numbers the film is up to 6 % above the sources.

Beyond a range the film is still computed, and `Note::OutsideFormula` tells the user that it is an estimate. The largest Rayleigh
number on the faces counts, because every surface passes through small ones on its way to the temperature around it.
`Note::OutsideFluid` does the same for the temperatures the fluid is given for.

Air (`air.rs`) is known from 100 to 2000 K at the pressure of the sea. Its conductivity and viscosity follow the equations of
Kadoya, Matsunaga and Nagashima (J. Phys. Chem. Ref. Data 14, 1985, 947), its density and heat capacity the table of Lemmon and
others (the same journal 29, 2000, 331), both at srd.nist.gov. The table of a text book made from other measurements is
within 3 % up to 500 °C and 4 to 6 % lower at 1000 °C.

Checked with the warm glass door of a question of the University of Sheffield ("All about thermofluids", free convection): 1060 W,
which is 7.0 W/(m²·K).

## Blown faces

The load Blown Surface finds one mean film from the speed of a stream (`kangal_analysis::heat::Blown`; the formulas are in
`kangal_flow::hand`, once for the whole program).

| Faces | Formula | Reynolds numbers |
|---|---|---|
| Plate, sharp edge | `0.664 Re^½ Pr^⅓`, from 5e5 on `(0.037 Re^0.8 - 871) Pr^⅓` | 1e3 to 1e7 |
| Plate, stirred | `0.037 Re^0.8 Pr^⅓` | 5e5 to 1e7 |
| Rod | Churchill and Bernstein 1977 | to 1e7, with Re Pr above 0.2 |
| Ball | Whitaker 1972, with the viscosity at the face | 3.5 to 7.6e4 |
| Bore | Hausen 1943, Gnielinski 1975 | to 5e6 |

The fluid is taken at the mean of its temperature and the one typed for the faces, for a ball at its own. From 5e5 on the plate laws hold for
Prandtl numbers up to 60 only, so oils are refused there. Air thins with the height above the sea (standard
atmosphere). Outside its range a formula gives no film and the study does not start: a wrong film would look like a right one.
It is a load of its own beside Turning Surface, not a third way of Convection, whose stored form has no room for a fluid.

By hand (`kangal-handcalc/src/heat.rs`): a wall, tube or ball, a fin, a plate, rod or ball that cools (the series for plate and ball),
and a thick body, in Compare with Hand Calculation. The formulas stay in `kangal_heat::hand`.

## Turning surfaces

The load Turning Surface finds the film from the speed, by place and time (`kangal_analysis::heat::Turning`,
`engines/heat_walls.rs`). `Re = w r² / v` with the radius of the place, `Nu = h r / k`; for a shaft both with the diameter.

| The faces are | Formula | Read where |
|---|---|---|
| Disc in the open, laminar | `Nu = c Re^½`; c by the Prandtl number from the similar solution of von Kármán's equations, worked out here: 0.3286 at 0.72 | the 0.3286 at arXiv 1305.2882 (Harmand and others, review of 2013), table 1 |
| the same, turbulent | `0.0197 · 2.6^0.2 · Pr^0.6 · Re^0.8` (Dorfman, one temperature) | same review: 0.0196 for air, measurements 0.0179 to 0.0197. The form for other fluids is **to be checked** |
| between them | evenly from Re 2·10⁵ to 3·10⁵ | same review: laminar up to 1.8 to 3.6·10⁵ |
| Disc beside a wall, closed around | `0.675 Re^½`, `0.0217 Re^0.8`, never less than `k / gap` (Nikitenko, air, gaps of 0.018 to 0.085 of the radius, up to 10⁶) | same review, 2.4.4 |
| Shaft in the open | `Nu = 0.318 Re^0.571`, 2000 to 40 000, air | abstract of Özerdem, Int. Comm. Heat Mass Transfer 27 (2000), osti.gov 20030401 |
| Round, housing close by | `h = Nu k / (2 gap)`; `Nu = 2`, from Ta 41 `0.212 Ta^0.63 Pr^0.27`, from 100 `0.386 Ta^0.5 Pr^0.27`; `Ta = u gap / v · (gap / r)^½` | after Staton and others 2005 and Gazley 1958 |
| Bore with flow | laminar 3.66 and more near the mouth (Hausen), from Re 4000 Gnielinski, evenly between 2300 and 4000 | Gnielinski: `kangal_flow::hand`; Hausen: same manual, whose extracted text gives 0.0688 and 0.4 where 0.0668 and 0.04 are used here: **to be checked** against the paper. With 0.4 a short pipe would have a tenth of the known film |

- The fluid is taken at its own temperature. Air follows the pressure by its density.
- Friction: the wall sees `T + Pr^⅓ u² / (2 cp)`, `u` the speed of the wall. In gaps that is an estimate.
- Other fluids than air beside a wall and on a shaft: scaled by Prandtl as the free disc and by `Pr^⅓`; an assumption.
- Beyond the measured range the film is still computed, and the solution says so.
- Not counted: that a bore turns, flow along a gap, air blown on a disc, a wall that is not smooth.

Over time the rows of the schedule are taken in eight steps each, because a film does not follow a speed evenly; at each step
the film is a field (`FaceAction::ConvectionOver`).

## Cooled walls

The load Cooled Wall stands for hot gas on a wall that a coolant passes through many small holes (`CooledWall`). The holes are not
drawn; their effect is spread over the hot faces. For `G` kg/(m²·s) of coolant over the wall:

- **In the holes** the coolant takes the part `e = 1 - exp(-h A / (G cp))` of the way from its own to the wall temperature, `h`
  from the bore formulas above, `A` the walls of the holes in 1 m² of wall.
- **On the wall** a film with the effectiveness `n` lies between gas and wall. It is as warm as the coolant leaves the holes, which
  follows the wall. So the heat into the wall stays a line in its temperature: film `h (1 - n e) + G cp e`.
- **Rows.** Each row counts as a slot with the same flow: `1 / (1 + C x / (M s))`, with `M s` the coolant of a row over the mass
  flux of the gas. Read in NASA TM X-2809 (Marek 1973, ntrs.nasa.gov 19730016204), equation 2: C is 0.05 ± 0.02 behind a burner,
  0.15 within one, 0.01 in calm wind tunnels. A row of holes as a slot of equal area: D. Bogard, Gas Turbine Handbook 4.2.2.1
  (netl.doe.gov), good while the jets stay on the wall. Rows behind each other: `1 - Π(1 - n)` (Sellers 1963, **to be checked**).
- **Even outflow**, as from a porous wall: the film is `h b / (e^b - 1)` with `b = G cp / h`. It follows from the balance of a
  layer of constant thickness.

Not counted: hot spots between holes, jets that lift off (type the effectiveness then), more film from the stirring of the jets,
and that the heat is taken within the wall and not at its face. To compute the film itself, Blowing Wall in a flow case.

Not checked: a disc and a gap against a flow case, and a cooled plate against a measurement.

## Boiling walls

A Boiling Wall is a convection whose film follows the temperature `t` of the wall, as
`FaceAction::Convection` with a film over temperature (`kangal_analysis::heat::Boiling`):

    q = film (t - around) + q_bubbles                                       (Rohsenow 1953)
    q_bubbles = viscosity latent √(g (d_l - d_v) / tension)
                (capacity (t - boils) / (factor latent Pr^n))³              (Rohsenow 1952)
    q_most = 0.131 latent √d_v (tension g (d_l - d_v))^(1/4)                (Zuber 1958)
             (1 + 0.1 (d_l / d_v)^(3/4) capacity (boils - around) / latent) (Ivey, Morris 1962)

Factor and exponent belong to the pair of liquid and surface: 0.0128 for water on polished
copper, 0.0132 on polished stainless steel, 0.0060 on brass, all with `n` = 1; 1.7 for other
liquids. Water that boils has its densities and surface tension from IAPWS SR1-86(1992) and
R1-76(2014), the heat of boiling from the law of Clausius and Clapeyron
(`kangal_matdata::boiling_water`).

Past `q_most` a film of vapour lies on the wall. That state is not computed: the curve of the
bubbles goes on, so that the temperatures settle, and the first note of the solution says how
many times too much heat there is. The judgement is by the warmest place of the faces.

## Moving heat

`FaceAction::Spot` is a bell of heat on a path over faces. Steps are at most the time in which it moves by half its radius. What the
faces catch of it is reported; a spot smaller than the elements is not caught well.

## Electric currents

The potential follows the equation of the temperature, so `electric/` uses the same elements, contacts and solvers, with volts for
kelvins and amperes for milliwatts; the materials are taken at the temperature of the heat. The heat of the current comes from the
same sums at the same points as the equations, so together it is exactly what the terminals bring in. `electric::steady` and `electric::over_time` find
the potential anew in every round of the temperatures. Charges at rest and magnetic fields are not there. A terminal has a
voltage, a current that is even over its area, or a current at one voltage that is found (a cable shoe on a bar,
`electric/shoes.rs`): the potential with such terminals at zero, and one more for each of them alone, are added so that the currents
are right. All have the same matrix and one factor.

### Coolers and generators by current

`electric/warm_side.rs`. With the Seebeck value `a` of a body the current is `j = -s (grad V + a grad T)` and the heat flow `-k grad T +
a T j`; the heat made is `-j . grad V`, which holds the Joule and the Thomson heat, so they are not added again. The Peltier heat of
a joint comes by itself, from what the two sides bring there. `a grad T` is the slope of `A(T)`, the integral of `a`, taken at the
nodes: the potential has it as a given drive at the temperatures of the round, and what the current brings goes to the nodes as
`a T j . grad N`. A terminal without a temperature lets no heat through; its lead has no Seebeck value.

One round after the other would settle slowly near the best current and not at all beyond it when the cold side is free, so the
rounds of such a study are mixed (`mixed.rs`, D. G. Anderson 1965): of the last eight the state is taken whose change is least.
Laws and closed forms of a leg: J. L. Perez-Aparicio, R. Palma, R. L. Taylor, Int. J. Heat Mass Transfer 55 (2012) 1363. Tests:
`crates/kangal-heat/tests/coolers.rs`. A whole cooler with its solder has not been compared with a measured one.

## Over time

Two implicit stages a step (the diagonal Runge-Kutta method of order 2 that forgets what is infinitely fast), so a sudden change
dies out without swinging. The heat stored is the exact integral of the capacity between two temperatures, so a peak (melting) loses
nothing.

Ten-node elements are cut into eight linear ones on the same nodes (`pieces.rs`), and the heat is stored at the nodes. A parabola
cannot follow a sudden temperature inside an element: beside the hot surface it falls below the coldest temperature there is.
Linear elements do not, and with the middle nodes they are half as large. Bricks, wedges and pyramids with middle nodes are cut in
the same way, about added nodes in the middles of their four-sided faces and of the bricks. What reads such temperatures between
the nodes (points, paths, cuts, another mesh) reads them in the same pieces (`Between::Pieces`), not on the parabola.

The error of a step is estimated from how the speed of the temperatures bends over it, and kept below a thousandth of the
spread of the temperatures unless asked otherwise. Steps end on every point of the tables and on every time to keep; after such a
point they start small again.

Where a node reaches the melting range or leaves it, its speed changes at once, and a step across that moment has an error in
proportion to its size. `front.rs` foresees it: from the heat each node takes up now and the heat still to come (the integral of
its capacity) it finds which nodes change within the step, and shortens it until it ends before that or is short enough. How much
such a change bends the estimate is learned from the steps made. It only proposes; whether a step is good is judged as before.

A run ends before its time (`Ends`) when the warmest place reaches a temperature, met as a thermostat meets its limit, or when
nothing changes any more: the place that changes fastest slows down from `v1` to `v2` over a step, so the temperatures die out with
the time `dt / ln(v1 / v2)`, and `v2` times that is still to come. It is not looked for while a table still bends or a thermostat is there.

Melting is heat on top of the capacity between two temperatures (`HeatMaterial::with_melting`). A node moves by the heat the round
gives it and not by the temperature, so it stops where it melts instead of jumping over it.

## With a flow

The flow of a fluid and the heat in a part are computed one after the other and hand each other values on the skin as a
`WallState` of `kangal-field`, the one type both sides know. `film_by_place` makes a condition of its film coefficients and fluid
temperatures. They are read at every integration point of the faces, and the exchange is solved with the temperatures, not put in
as a given flux, so repeating the two settles. A face the flow does not know is refused by name; a coefficient of zero lets no heat
through. `wall_state` gives temperature and flux of the walls back. `ConvectionOver` takes films at several times.

`settle_with_flow` runs the two in turns until the wall has one temperature. Plain turns creep, because the film of the first cells
is much stronger than that of the whole flow; so each round mixes the last ones (Anderson 1965).

In the window a flow case with heat can go into a study of heat (`Feed` `film`, `engines/heat_flow.rs`). Its films act on every face
the fluid touches that has no temperature or film of its own; a fixed temperature of the part is told to the flow. The film is that
of the first cells, so what they take depends on how warm the flow had its walls. Therefore a steady heat case computes the flow
again until both agree (`Input::both_ways`, on unless switched off), and the flow's own conditions of heat at the walls do not
count there. Over time the flow stays as it is. The results of the flow case are not changed by it.

A Blade Passage study of a gas whose walls take heat goes in the same way (`kangal_analysis::flow::rows_in_turns`): what one passage
has at its walls counts on all blades, at the last pressure behind and the full speed of the study.

The reference problem is `plate-over-channel`. With cells of 1 mm the rise of the wetted side is 1.7 % too small and that of the
heated side 1.2 %, where 2 % is allowed; with cells of 2 mm it was 3.2 % and 2.1 %. It passes, but from these two meshes no order of
convergence can be stated: that the rest of the error goes away with the mesh is likely, not shown. The table of verification computes it
with cells of 0.7 and 0.5 mm as well.

## Heat from losses

Another computation (an alternating field) knows its losses in its own tetrahedra, with the air around the bodies meshed too.
`heat_from_losses` takes them as W/mm³ of each element with the body it is in, and gives a source with mW at the nodes
(`Strength::AtNodes`). Each loss is spread over the nodes of the element that holds it by the shape functions, which add up to one:
every body gets exactly the heat it has there. Losses too far outside the mesh of the heat are refused, not dropped.

In the window a Steady Heat study or a Heat over Time takes them from an Alternating Field study by the feed `losses`
(`engines/heat_losses.rs`); the results file keeps the elements that make heat, so a reopened document needs no new field. It goes one
way: the field is not computed again with the resistivity of the warmer metal, and the result says so.
A study of electromagnetic waves keeps with its solution the places its power is lost at; a Steady Heat study or Heat over Time takes them
as a link ([waves.md](waves.md), "Heat"; `heat_from_places`, `engines/heat_losses.rs`).

## In the window

The loads of a study are `Load` of `kangal-model`; `engines/heat_loads.rs` turns them into conditions, `engines/heat_current.rs` the
electric ones into terminals.

| Load | What the dialog asks | What it becomes |
|---|---|---|
| Convection | the film: given, or that of still air with the way up | `Convection`, or one `NaturalConvection` for each plane, cylinder or ball of the faces |
| Turning Surface | what the faces are, axis, gap, speed or flow, fluid; or a schedule | `ConvectionBy`, over time `ConvectionOver` |
| Cooled Wall | hot gas, coolant, holes, what the coolant does outside; or a schedule | the same |
| Radiation | emissivity; the faces see large surroundings, each other and the surroundings, or each other only | `Radiation`, or one `Enclosure` for all such loads of the study |
| Regulated Heat | acts in bodies, through faces or as a film; on and off, by a band or a table; what it feels | a source or condition with a `Switch`, or `Strength::ByTemperature` |
| Rubbing Faces | friction, pressing, speed, or a table of them over time | `Friction` for each area |
| Film by Temperature | the film over the temperature of the wall | `Convection` with `Coefficient::OverTemperature` |
| Channel Stream | flow, temperature at the entry, direction, bore, fluid | `Stream` |
| Wall Layers | thickness, conductivity, density and heat capacity of each | a `Coat` |
| Symmetry Plane | flat faces the model was cut at | a `Mirror` of every enclosure |
| Friction Heat | faces of a connection, heat | `Friction` in the contact of that connection |
| Moving Heat | faces, edges of the way or two points, heat, radius, speed, start | `Spot`; only in Heat over Time |
| Voltage, Electric Current | faces, volts or amperes, at one voltage or even | terminals of an `ElectricBodies` |

- Faces that see each other with their surroundings need one temperature around; two different ones are refused.
- A body conducts current when its material has an electrical resistivity. A connection passes current where it passes heat without
  resistance or by a conductance; `Connection::contact_resistance` (Ω·mm²) is its own electrical resistance, whose heat is made there. Air, bolts and springs pass none.
- Melting needs no command: in Heat over Time a material with a melting temperature and a latent heat takes it up. A part that gets
  warmer than that without a latent heat says so in the remarks.
- In a study over time the main value of a load can have a table (`Item::over_time`): times and values as typed or pasted. It is
  part of the stamp only when there is one.
- Results: heat through each load in W, over time in J; views missed between faces in percent; of a current its heat, the largest
  density, voltage and current of each terminal and, between two, the resistance. The pictures of voltage and current density are
  those of the last moment.

Across a gap a connection can pass heat by radiation, with still air in it or nothing (`HeatPass::Radiation`); each side has its
emissivity, and the faces count as wide plates. For faces that are not close together Radiation with views is right.

Not counted: alternating currents that crowd to the surface.

## Thermal stress

`warming` maps the temperatures to the mesh of the static case, body by body, and turns them into the free strain of each node.
The strain and not the temperature is handed over because an expansion that follows the temperature is known to the material only.
`structure::Load::Warmed` takes it; forces, stresses, energy and estimated error follow from it (`structure/warmed.rs`). One body with
this load goes the way of several bodies. Vibration and buckling under it take the free strain at each point off the strain that
makes stress (`Prestress::uneven_strain`), and a refinement carries it to each finer mesh.

## Quality

`HeatQuality` comes with every result: heat in against heat out and stored, the change the last round still made, the estimated
error of the flux with the elements that make most of it, and over time the largest error of a step. `verdict` is the worst of
them: good, fair or poor.

## Finer meshes

`kangal-analysis/src/heat/errors.rs` gives the error of the flux in every
element by the general way of [error-estimate.md](error-estimate.md): the flux
`-K grad T` at the temperature and place of each sample, its energy `|q|^2 / k`
with the mean conductivity of the element, each body by itself, so that the
flux may jump where materials meet. Temperatures that differ by less than 1e-9
of themselves are even and have no error. The loop is that of all studies
([analysis-options.md](analysis-options.md), "Refinement"). Checked on a bent
conductor whose corner counts as 0.559 squares (conformal mapping).

## Hand calculation

`hand` has the formulas a user checks a result with, as pure functions with their source: heat through a wall, hollow cylinder and
hollow sphere between two sides (`through`), a fin with a cooled tip, a body of even temperature, and a thick body whose surface
suddenly gets another temperature.
