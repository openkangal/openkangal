# Design note: Burst Speed

At which speed a turning body yields and at which it bursts, and whether that is
enough: a flywheel, a disc, a pulley, a fan, a bladed wheel. A described kind
([../patterns/study-kinds.md](../patterns/study-kinds.md)) on `kangal_rotor::burst`. It takes the
stresses of a Static study with one Rotation; nothing is solved again.

## Rule

- **Bursting.** Cut a ring through its axis: each half pulls with `rho w^2 M`, `M` being the
  integral of the radius square to the cut, and the two cut sections `A` hold it. The mean hoop
  stress is `rho w^2 V r / (2 pi A)` for a volume `V` at the mean radius `r`. The body bursts when
  it reaches a part of the tensile strength (E. L. Robinson, Bursting tests of steam-turbine disk
  wheels, Trans. ASME 66, 1944, 373-386), because a ductile section evens out its stresses first.
- **The part.** 0.75 by default. Sound discs burst at 0.76 to 1.0 of the tensile strength, one with
  slight faults at 0.72, nearly whatever the elongation between 3 and 53 % (Holms and Jenkins, NACA
  TN 1667, 1948, figures 10 to 12). The report's own scatter is why no larger one is proposed.
- **What holds.** Only what is there at every angle: the section is the part of the half plane that
  the body fills all the way round (`Section::of`, from the closed skin). Blades, spokes and keyways
  add mass and no section. A mass that is not drawn is added with its radius.
- **Several bodies** that turn together share the load: mean over all sections, limit by section and
  strength of each. A body that would not stand it alone is named, for then the joint decides.
- **Yielding.** Stresses of turning grow with the square of the speed, so at each node the factor
  that brings the von Mises stress to the yield strength gives the speed. Stresses that stay (heat, a
  press fit) come from a case of their own and are not multiplied.
- **Hot bodies.** Yield strength at the temperature of each node; tensile strength at the hottest one,
  which is on the safe side for the whole section.
- **Speed to stand.** 120 % by default, as 14 CFR 33.27 (b)(1) asks of rotors in aircraft engines.
  Other machines have their own rules; the number is a setting.

## Limits

An estimate for metals; for others a warning is shown. Notches in brittle metals, long time under
heat ([creep-life.md](creep-life.md)) and cracks lower the speed and are not in it. A
sector cut out of a disc is refused: nothing of it goes all the way round. A rim that breaks off
while the hub holds is not looked for: the rule is that of the whole section.

## Tests

`kangal-rotor`: section and mean stress of a disc with a hole, blades, sectors, the parabola of the
factor. Through the window (`session_burst_tests.rs`): a flywheel against
`rho w^2 (b^3 - a^3) / (3 (b - a))` and the stress of a thin disc at its bore, and with two blades.
