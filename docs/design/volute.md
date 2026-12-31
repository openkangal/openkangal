# Design note: Volute (Part Design)

- **Code:** `crates/kangal-turbo/src/volute/` (`section.rs` the section, `mod.rs`
  the sizing, `scroll.rs`, `spout.rs`, `shell.rs` the solid of the flow,
  `casing.rs` the housing), `crates/kangal-model/src/volute.rs` (feature),
  `crates/kangal-cmd-part/src/commands/volute.rs` (dialog).
- **Use:** housings of pumps, blowers, radial fans and turbochargers.

## 1. Sizing

The flow enters through a slit all around at the angle `a` from the radius,
so a radian of it brings `width * r * c_r` with the swirl `c_r tan(a)`. After
the angle `phi` the section has taken `phi / 2 pi` of the flow.

- **Swirl falling with the radius** (constant angular momentum): the integral
  of `1/r` over the section grows by `width / tan(a)` a radian. For a circle
  it is `2 pi (R - sqrt(R^2 - rho^2))`, for parallel walls the outer wall is a
  logarithmic spiral; the tests compare with both.
- **The same mean speed:** the area grows by `r width / (k tan(a))` a radian,
  `k` the speed over the inlet swirl. The 0.85 it starts with is that of a free
  swirl a little outside the inlet, a choice of this program.

Sources: Dixon and Hall, *Fluid Mechanics and Thermodynamics of
Turbomachinery* (the volute behind a radial compressor); Guelich,
*Centrifugal Pumps* (casings). Friction in the volute and the density that
rises in it are left out.

The angle comes from the vanes of a diffuser, or from the sizing of the wheel
(`duty::leaving`); it stays the same through a gap between parallel walls.

## 2. Sections

A slit up to the base radius, there a room that grows: a circle through both
ends of the slit; a trapezium; a circle in the corner between the plane of one
wall and the cylinder at the end of the slit, that corner filled. Sections are
nested and share the lines of their flanks. The first one is a little larger
than the slit asks for: a circle of just that size would grow at an infinite
rate. Its area is not counted; it is what runs round again past the tongue.

## 3. The solid of the flow

Built face by face, no booleans: four quarters of slit walls, flanks, belt and
inlet. In the half plane of the angle 0 the last section stands around the
first. The strip next to the first, as thick as the tongue, is closed: the
blunt edge of the tongue. The rest leads into the outlet, whose lines are
straight from the opening to the round end along the tangent. The outlet moves
outwards where the beginning of the room would else leave less than half the
tongue between them.

The belt goes through its sections at places crowded towards the ends of a
quarter, on as many spans as keep its edges within 4e-7 mm of the flanks.

## 4. The housing

A larger scroll and a larger outlet, joined, less the flow, by the boolean of
the kernel. The wall is as thick as asked beside the belt or thicker; in the
corner of a one-sided volute it may be down to 0.6 of it next to the tongue.

## 5. Limits

- The edge of the tongue is flat; Edge Fillet rounds it.
- One outlet, straight. Double volutes with a rib and flanges are not made: a
  flange is a Pad on the end.
- The inlet volute of a radial turbine is the same shape run backwards; its
  sizing from the turbine's duty is not offered, the angle is typed.
