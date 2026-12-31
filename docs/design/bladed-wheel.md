# Design note: Bladed Wheel (Part Design)

- **Code:** `crates/kangal-turbo` (pure: `sizing/` the mean-line design,
  `duty.rs` what the dialog asks it, `blade/` the shape of one blade,
  `wheel/` the solids, `spec.rs` the dimensions that are saved),
  `crates/kangal-model/src/bladed_wheel.rs` (feature, face names),
  `crates/kangal-cmd-part/src/commands/bladed_wheel/` (dialog).
- **Use:** the compressor, guide vanes and turbine of a small turbojet, a
  fan, a pump wheel, each as one feature: hub, blades, root fillets, ring
  or free tips, bore. Also the fluid of one sector and the housing.

## 1. Conventions

The axis is Z, the back of the wheel stands on z = 0, the front (the eye of
a radial wheel, the inlet of an axial one) looks towards +Z. mm and radians
in the geometry, SI units in the sizing, the units of the dialog in `Duty`.
Blade angles are measured from the meridional direction at hub, half way and
tip, and are positive in the sense usual for the kind of wheel: a compressor
blade leans back against the rotation, a turbine blade turns the gas. Which
way that is about the axis is decided in one place, `WheelSpec::wheel`.

## 2. Sizing

Mean-line theory, one file a machine. It gives a sound first wheel, not a
finished one; every efficiency is an estimate and is marked so.

| Machine | Method |
|---|---|
| Radial compressor | Eye (with the room the front edges leave free, so that it passes its own flow), slip and work after the gas turbine book; losses by the set Oh, Yoon and Chung collected (blade loading, skin friction, clearance, disc friction, recirculation); the diffuser behind it |
| Axial turbine | Triangles and annulus with a free vortex across the span, losses after Soderberg, blade numbers after Zweifel. The blades are half as thick at the tip as at the root (0.2 of the chord there), and the pull at the root is that of a blade whose cross-section falls to half; the longer camber at the tip of the drawn blade is not in it |
| Radial turbine | Radial blades at the rim met with the least relative speed, exit without swirl, outlet within Rohlik's limits (0.7 of the rim), up to 0.85 where the gas would leave faster than half the speed of sound, as in small turbochargers. Where the rim would be wider than 0.16 of the diameter the nozzles turn the gas less than 72° (down to 50°); where the outlet would pass 0.75 the wheel grows and takes the gas with less swirl, up to 35° against the blades, the end of the range radial blades take without loss |
| Axial fan | Free vortex, Carter's deviation, solidity by Lieblein's diffusion factor, Howell's drag |
| Pump | Main dimensions after Gülich, slip after Wiesner, efficiency after Anderson's chart, suction head needed |
| Turbojet | The ideal gas cycle with component efficiencies that joins the stages (`sizing/jet.rs`) |

Sources: Saravanamuttoo, Rogers, Cohen, *Gas Turbine Theory*; Dixon and
Hall, *Fluid Mechanics and Thermodynamics of Turbomachinery*; Gülich,
*Centrifugal Pumps*; Logan and Roy, *Handbook of Turbomachinery*; the papers
are named at the head of each file. `sizing/tests.rs`
compares with worked examples of the first two.

A limit that is passed gives a warning, never a refusal: tip speed, relative
and absolute Mach number, slowing down, diffusion factor, choking, loading,
reaction at the hub, pull at the blade root, cavitation. Only a duty no
wheel can do is an error, and it leaves the dimensions as they were.

## 3. One blade

`Meridian` is one polynomial (or a line) in the half plane of the axis, for
hub and casing: a quarter turn close to an ellipse, with no curvature at its
ends. Splines or arcs joined there cost the blades three times the knots,
because every kink of the wall comes back in the foot of the fillet.
`Camber` puts a point at (m, s): m along the blade, s from hub to casing.
The wrap angle is the integral of tan(blade angle) over the radius along the
meridian, for three sections; between them a parabola. The fibres from hub
to tip may be free, straight (flank milling) or radial. `Skin` adds the
thickness: elliptic leading edge, the largest thickness where it is asked,
a cut or elliptic trailing edge. A splitter is the same camber started
later.

Each side of a blade is a B-spline of degree 7 along and 5 across, through
points crowded towards its ends, on as many spans as it takes for its foot
and tip to lie within 4e-7 of the surface they stand on (`check_solid`
allows 1e-6): about 24 along a compressor blade. The root fillet is a ball rolling between
blade and wall, solved for each station.

## 4. The solid without booleans

A union of fourteen twisted blades with a hub costs many surface
intersections. They are not needed: the feet are known beforehand. So one
blade of each row is laid out, turned into the crown, and joined to the hub
by its own foot edges:

1. The hub is revolved by the kernel. Its wall has a seam at angle 0, which
   blades would cross; the seam is replaced by a curve that runs through the
   passage beside the first blade, half a pitch from it and a quarter once a
   splitter stands there (`seam.rs`). Where that leaves less than a quarter of
   half the gap to a foot, another way is taken: moved to one side, or moving
   over later. Of those with that much room it is the one that moves over most
   gently (a steep one needs very many points as the side of a passage), else
   the one that keeps clearest. The sides of a passage go by the same rule.
2. Every foot becomes an inner loop of the wall. Blades that end at the rim
   of a radial wheel cut its rim circle into arcs instead.
3. Tips close with a face on the tip surface, or stand on a ring by the same
   steps.
4. `check_solid` has the last word.

A name of a face is the number of the turned face, or the number of the
blade and of its face; 40 numbers a blade, so splitters do not renumber the
others.

## 5. Fluid and housing

The passage of one sector is bounded by the whole lines of hub and casing, a
face in front, one behind, and two sides that follow the camber half a pitch
beside the blade. One side turned by the pitch is the other, as periodic
conditions need. The blade (with the splitter) is a hole in it; the gap over
free tips belongs to the fluid. The test of every kind: fluid of all sectors
+ blades = the turned flow path.

A passage or housing with `of` set uses the dimensions of another Bladed
Wheel and follows it.

## Stages on one shaft

Stages (`kangal_turbo::stages`, `commands/stages.rs`) sizes several wheels for
each other in one window. What they belong to is a choice:

- **a pump**: up to twelve equal wheels that share the head, all sized for the
  suction of the first; the further ones refer to the first (`of`);
- **a fan with vanes behind it** (next section);
- **a turbocharger**: a radial compressor and the radial turbine that drives it
  back to back, at one speed; the turbine gives the power of the compressor and
  what the bearings take, and is refused when the gas would leave it below the
  pressure around;
- **a small gas turbine** (`engine.rs`): radial compressor, its diffuser, guide
  vanes and an axial turbine. The figures of the whole are the cycle of
  `sizing/jet.rs` with the efficiencies of the two stages.

OK makes a Bladed Wheel for every wheel, in a body of its own on a plane of its
own. There is no feature for the row, so nothing new has to be learnt to change
a wheel and nothing new is in the file. Everything around the wheels is drawn
with the ordinary tools; the perforated drum of a combustor or a silencer is a
Shaft, a Shell and a Hole with a Circular Pattern in rows along the axis
([part-options.md](part-options.md) section 4).

## Vanes behind a wheel

`straighten.rs`, `sizing/vanes.rs`: guide vanes that take the swirl out. Behind
a fan they stand in its ring; behind a pump, a radial compressor or its
diffuser in the ring the flow is bent into, whose diameters the designer
gives. `r c_u` stays on the way there (no friction in the bend), so the angles
at hub, middle and tip are those of a free vortex. The back edge goes past the
axis by Carter's deviation, the number follows from a diffusion factor of 0.45
half way up and shares no factor with the blades before (Dixon and Hall,
chapters 3 and 5). The bend itself is a turned part.

## 6. Limits

- The tips are those of the cold, resting wheel. The clearance to make them
  with can be found from the running state (`running.rs`): the gap wanted
  plus the growth of the wheel by heat and spin, less that of the housing.
  The spin is that of a disc of even thickness (Timoshenko), an estimate.
- The room or the housing around a radial wheel is a feature of its own:
  [volute.md](volute.md).
- Diffuser vanes stand on a flat plate, sized from the compressor they
  belong to: the vanes begin at 1.1 of its diameter, end at 1.5, and turn the
  flow 20 degrees back towards the radius.
- The return vanes between two wheels of a pump are not made.

## Shaping by hand

`shaping/`. The lines of hub and casing, the blade angle along the hub, half
way and the tip, and the thickness at hub and tip can each be moved by up to
five points. `Fibres`, `loading` and `thickest_at` choose between whole families
of blades; with the points a curve can have any smooth run between its ends.

- Kept is the change against the sized curve (a part of the length, an angle, a
  part of the thickness), so the ends stay with the dimensions and a wheel
  sized again keeps its shaping. Reset empties the points.
- The change is a sum of bells through the points, 0 at both ends; for the
  lines of the flow path with no slope there either, so that they enter and
  leave as before. No corner at any order: the faces of the blades are laid out
  along it with their usual accuracy. The moved line is one polynomial of
  degree 9 through the exact places; it misses a point by some thousandths of
  its move.
- Refused in words: lines that turn back, come together below 0.15 of their
  distance or leave the wheel, angles beyond 85 degrees, less than a tenth of
  the thickness. Blades that touch are found as before.
- With radial fibres the angle has no freedom; its points do not count.
- Points are dragged in the chart (`Command::chart_handles`, `move_handle`) or
  typed in the table.

## Known sections

`blade/section.rs`. `section` takes the thickness from a measured family instead of the typed
numbers: the four-digit one (NACA report 460) or 65-010 (report 824, ordinates as recomputed by
R. L. Carmichael, public domain), scaled to the largest thickness at hub and tip; right from about
6 to 12 %. The table of the 65 series is held as one smooth function of the root of the way,
within 0.005 % of the chord: a curve with corners in its bend would take the faces of a blade many
spans. The back edge keeps its typed thickness, added evenly along the blade, for a sharp one
cannot be made. The nose is run by an angle as the elliptic one, over the first 4 %.

`middle` = `EvenLoad` runs the angles as the middle line of a section with an even load, its
turning that of the arc of the same height. Its slope is endless at both ends; it is taken as if
the load began and ended a hundredth of the blade beyond them.

## Shape from loading

`blade/course.rs`. `middle` = `Loaded`: the angles at both edges stay, and between them they
follow from where the blade takes its load at the hub and at the tip: `d(r Vt)/dm` grows from
nothing at the front edge, stays, and falls to nothing at the back edge. With `r Vt` known the
angle is `atan((Vt - w r) / Vm)`, `Vm` from the area across the flow for a fluid of one density. The
speed of the wheel over that of the fluid follows from the edge at which the fluid has no whirl:
the front one, behind a turbine the back one. By hand: 0 to 10.5 m²/s at 150 mm, 1000 rad/s and
120 m/s over 50 mm wrap the blade by 17.914 degrees. The fluid is taken to follow the blade.

## Checks beside the shape

`checks/`, for every kind of wheel, from the definition alone:

- area across the flow of all passages along the blade, less the thickness of
  the blades; the throat as the shortest way from one blade to the next at nine
  spans, over the height there;
- the mean speed that carries the flow through that area with the rothalpy of
  the inlet (Dixon and Hall, chapter 7), taken at the radius whose square is the
  mean over the area, without losses, and the difference of
  the two sides `2 pi / Z cos b d(r c_u)/dl` (Stanitz and Prian, NACA TN 2421);
- from them: speed out over speed in, largest speed over speed out, the flow
  over the one that chokes the throat, and the angle of the flow against the
  front edge where it comes without swirl.

- of blades with straight lines the largest turn of a flank from hub to tip, and how deep a
  cutter laid along it cuts in at the ends, `R (1 - cos(turn / 2))`;
- of a fan the flow from hub to tip: [hub-to-tip.md](hub-to-tip.md).

The flow is taken along the blades; at a rim it slips and the sides come
together, so the last tenth of the curves is too large. No boundary layers: it compares
shapes, a flow analysis judges them.

## The wheel as it runs

With `running.whole` the dimensions are those of the hot, turning wheel. The
wheel is made with radii shrunk by heat and spin and the other lengths by heat,
the housing by its own heat; the fluid keeps the running shape. The spin moves
every radius in proportion to the rim's, as an even disc roughly does. Blades
also untwist and lean when they turn: that is not taken back.

## While values change

Laying a compressor blade out exactly and checking the whole wheel takes
seconds, so the dialog shows `wheel::draft`: the turned bodies and the plain
skins of the blades as triangles, trimmed at the tip, without fillets. It
refuses what can be seen cheaply (sizes, noses, a fillet that finds no place
at three stations). The solid is built once, at OK, where blades that run
into each other or over an edge are refused in words; the update of the part
takes the same solid from the kept ones. The passage and the housing are
shown exactly. `clear.rs` says at once what surely fails: feet over the edge
of the hub, blades that run into each other. It counts half of a root fillet,
so that no wheel that can be built is refused; the rest is found at OK.
