# Carried masses

A part often carries things nobody models: a motor, a battery, a load, cables,
paint. A carried mass stands for one of them.

- **At a point.** Its mass sits at a point (by default the middle of its faces),
  with moments of inertia about X, Y and Z through that point. The faces lead
  the point by a spreading link: the point moves as they do on average, and they
  stay free to deform, so the mass makes nothing stiffer.
- **Spread.** Even over the area of the faces, without inertia of its own.

## Where it counts

**Statics.** Weight, turning and gaining speed pull on it as on the bodies:
force `m a`, moment `−(ω × Jω) − Jα`. These are a force and a moment on the
faces (`kangal-analysis/src/structure/masses.rs`), so every study that takes
the loads of the bodies (static, nonlinear, contacts, the state a buckling or
vibration stands under) has them without more. Such a load without a density of
the bodies is refused.

**Vibration.** The mass matrix gets the mass and the inertia on the diagonal of
the freedoms of the point, and the shares of a spread mass on those of its nodes
(`kangal-fe/src/coupling/masses.rs`). The link then brings the point to the nodes,
as for forces. Frequencies, participation, the total mass and the response by
modes know it.

**Refused by name.** A turning structure seen from itself (the Coriolis terms of
a point are not there), a bladed wheel, a rotor of beams, an impact, a motion
over time, walls and bars, and a computation on a grid. None of them leaves a
mass out silently.

## Limits

The moments of inertia are about the axes of the part; products of inertia are
not entered. A mass whose faces lie on one straight line has nothing that turns
it. The faces of one mass belong to one body.

Tests: `kangal-analysis/tests/structure/holds.rs` (weight on a cantilever,
`33/140` of the bar at the end mass, two freedoms with inertia, response
against frequency case).
