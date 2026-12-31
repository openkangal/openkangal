# Values that differ from place to place

State: a pressure, heat for each area, a film, a fixed temperature, the stiffness of a body, and the stress in a body before the loads. Written, not run yet.

| Place | Holds |
|---|---|
| `kangal-field/src/scattered/` | values between loose points: nearest, mean by distance, straight in triangles, smooth |
| `kangal-fe/src/conditions/surface.rs` | `face_points`: the places of faces at which a pressure is asked for |
| `kangal-analysis/src/structure/spread.rs` | `Load::Spread`: such a pressure, its force and moment, and how it is mended |
| `kangal-analysis/src/structure/by_place.rs` | `ByPlace::stiffer`, `ByPlace::locked` |
| `kangal-heat/src/by_place.rs` | `PlaceField`: temperatures and heat by place; films have their `FilmField` |
| `kangal-fe/src/nonlinear/uneven.rs`, `kangal-analysis/src/structure/nonlinear/own_state.rs` | bodies that differ in a nonlinear study |
| `kangal-model/src/analysis/varies.rs` | `Varies`: the formula or the points, in the document |
| `kangal-cmd-analysis/src/values_by_place.rs`, `engines/heat_places.rs`, `commands/place_rows.rs` | what the engine gets; the rows of the dialogs |

## One rule

A value by place is a number for each place of the part **as drawn**. The engine asks for it where it adds up its elements,
never at nodes, so what comes out does not depend on where nodes happen to lie. With large displacements a place keeps its
value while it moves.

It multiplies the one number the load has. That number is "Times" in the window. Everything that already works with the number
of a load goes on working: a parameter study, a load factor, a course.

A temperature is no amount that can act twice, so the values of a fixed temperature are added to its number: K above it.
With 0 °C as the number a table can hold the temperatures in °C.

## A formula

In the language of the parameters, with `x`, `y`, `z`, `r` and `angle`. The first four are lengths and `angle` is an angle, so
`5 MPa * (1 + z / 60)` is refused: a length and a plain number do not add up. `z / 60 mm` is right. Places are counted from
the origin of the part along its axes, or from a point and along directions of their own. `r` and `angle` go round the third
of these directions.

## Points

Rows of a place, mm, and a value.

| Between points | Good for |
|---|---|
| Mean of those around | the start value: works for any points, never leaves their range; a slope is only roughly kept |
| Straight | points of one plane: keeps a slope exactly |
| Smooth | few points of something smooth: keeps a slope exactly, can go beyond the values; at most 2000 points |
| Nearest | values that belong to patches |

A place farther from every point than twice what the points are apart, or outside the triangles, has no value. The study is
then refused, unless the person says that the nearest value or nothing holds there. When the box of the points is 1000 or 25.4
times too small for the faces, the study is refused and the unit named.

## Force and moment

The sum over the faces is told with the solution. A table seldom comes to exactly the force it was made from. When the person
gives the force and the moment, each value `p` becomes `p + |p| (g . c)`, where `g` is what a pressure at that place adds to the
force and the moment, and `c` are six numbers that follow from what is missing. So places without pressure stay without. The
largest change is told; above 10 % the study is refused, since the table and the faces do not belong together. What the faces
cannot give, such as a moment about the axis of a cylinder, is told as missing.

The sums are taken once more with more places; when the force changes by over 1 %, the mesh is told to be coarse for it.

## Heat

Heat for each area and the film coefficient are asked for at the places where the faces add up what comes in, a temperature
at the nodes it holds. Below absolute zero, or where a film is below 0, the study is refused with the place. A table over
time goes with it: it changes the number, so how many times the heat or film acts, or how warm the lowest place is. A film
by place cannot jump in time. The adjoint of heat and a flow that is computed in turns with the part do not know these
loads and say so.

## Stiffness and stress of a body

In Bodies, below More. The stiffness is a factor at the middle of each element and must be above 0. The strength does not
change with it.

A stress before the loads stands along the axes of the material. It is seldom in balance: the study finds the balance, and
the body moves for it. The stress shown is what is left. A frequency study knows it only through the static case whose stress
stiffens it.

A body computed with its plies (Plies in Body) takes neither: each ply has a stiffness and a stress of its own, and a
factor on the body would be lost. The study says so before it is computed.

## Which studies

| | Pressure | Stiffness, stress before the loads |
|---|---|---|
| Static | whole bodies, not slices | the same |
| Nonlinear | yes; with large displacements the mean of each side of an element counts | yes; not of rubber or a law of its own |
| Frequency, buckling | - | yes |
| Harmonic, random, shock | yes | yes |

Heat, films and temperatures by place: steady heat and heat over time, of whole bodies.

Others say so before they are computed; none takes the number for an even value.

## Nonlinear studies

The stress before the loads is taken as the elastic strain that goes with it. Its part without the mean, `s / 2 G`, is added
to the strain a law is asked with, so the metal yields when the whole stress reaches the yield stress, and creep sees the
whole stress. Its mean `m` goes in as the free strain `-m / 3 K` of the pieces that share a change of volume. The factor of
the stiffness multiplies `G` and `K`; the yield stress stays. With large displacements the strain is the logarithmic one, and
the mean stress is met up to a part `m / K` of itself.

The stress acts in full from the first step on. The energy it holds is in the balance of work and energy from the start.
Refused: a stress above the yield stress, one in a body that relaxes or that comes or goes in a step, and both for rubber and
laws from elsewhere. A buckling shape as the start is that of the bodies without either, and the study says so.

Small holes from a scan: `docs/design/scan-flaws.md`.

## Not there yet

Radiation, sources and thicknesses by place; tables with a column for the time; tables with a column for the body;
directions of fibres from points; a stress before the loads from a table; stiffness of a solid that is analysed alone;
parameters of the document in the formula.

## Tests

`kangal-field` `scattered`, `kangal-model` `varies`, `kangal-analysis/tests/structure/spread.rs` (a liquid on a wall, a bar whose
stiffness grows, a stress locked in half a bar), `kangal-heat/tests/by_place.rs` (a temperature that rises along a face, a heat
that grows), `kangal-fe` `uneven_tests` (the same two bars, and yielding that comes earlier) and `law_tests`,
`kangal-commands/tests/analysis/session_values_by_place_tests.rs`.
