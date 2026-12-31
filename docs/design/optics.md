# Design note: light

Light as rays: lenses and mirrors, how sharp they are and what errors of making
cost; lamps, light guides and lit parts. Waves count only where a lens is judged
(wavefront, contrast, the smallest spot). How a kind of study is described:
[../patterns/study-kinds.md](../patterns/study-kinds.md).

| Part | Where |
|---|---|
| Glasses, surfaces, lenses, lamps; no document, no window | `crates/kangal-optics/` |
| What the two studies ask for and give | `crates/kangal-model/src/analysis/forms/light/` |
| From bodies to surfaces and back, texts, help, icons | `crates/kangal-cmd-analysis/src/forms/light/` |
| Rays in the picture | `crates/kangal-cmd-analysis/src/picture/ways.rs` |
| Lens Row: feature and its solids | `crates/kangal-model/src/lens/` |
| Lens Row: dialog | `crates/kangal-cmd-part/src/commands/lens/` |

Lengths in mm, angles in rad, wavelengths in nm. An index is that against air at
20 °C, as data sheets give it; so air counts as 1.

## Glasses

`kangal_optics::glass` has 11 glasses, 4 crystals, water and 3 plastics, each with its
formula of dispersion, the change with the temperature where it is known, the loss
and the source. The numbers were read in the database of refractiveindex.info (CC0).
Any other glass is given by index and Abbe number: two terms of Cauchy's formula
through both, good in visible light only. The material library has the same names
with density and expansion; the elastic values of these glasses are not checked.

## Lenses

* **Rays** meet planes, spheres, conics and even polynomials (ISO 10110-12) by
  Newton steps from the exact conic; refraction and reflection are those of
  directions in space. The share of light at each face is Fresnel's, or that of
  its coating: given shares, or thin layers by their matrices (`surface/coating.rs`),
  two of them laid on one another so many times. A layer may swallow light.
* **Near the axis**: focal length, principal planes, pupils (W. Welford,
  Aberrations of Optical Systems).
* **Third order**: Welford's sums for each surface with the part of aspheric shapes,
  and the two colour errors, in wavelengths.
* **Real rays** fill the stop evenly: each is aimed at its place in the stop. Spots,
  the plane where they are smallest together, ray errors, light within a circle.
* **Wavefront** against a sphere about the middle of the spot, in Zernike's functions
  (R. Noll's order); contrast by the overlap of the pupil with itself; the peak of
  a point from the same wavefront.
* **Colours** each have a weight, which is in the light of every ray and so in the middle,
  the radius, the best plane and the contrast. All alike without being told.
* **Over the field** (`field.rs`): the middle ray against f·tan or another rule; the two
  places where rays close to it come together; the light. For the light the plane of the
  entrance pupil is filled with even cells, and those that get through every rim, the stop
  among them, are counted: the beam through the stop widens and moves at a slant, a stiff
  beam of the axis would be wrong by 5 % at 20 degrees.
* **Image of a point** (`point.rs`): the sum of the pupil's cells with their phase, for each
  colour by its light. Where the wave is too rough for the net the spots of the rays count
  alone. A pupil that is cut is cut here and in the contrast too.
* **F-number** (`aperture.rs`): the diameter is the focal length over it; for a near object the
  diameter with which the real ray at the rim has the angle for it.
* **Laser beam** (`laser.rs`): waist, its place and the rims' part, by the rays near the axis; the
  errors of the lens are not in it.
* **Errors of making**: each alone to both sides, the sum of their squares for what
  is expected, then many lenses with all errors by chance. Turned round: from the
  largest spot allowed each value gets the same part of the square that is left, its limit
  is searched for, and as many lenses by chance within the limits prove it.
* **Improve**: a wide search (`kangal-optimize`), then damped least squares on the ends
  of the rays. The last bent surface always takes the radius that keeps the focal
  length. With other glasses allowed (`exchange.rs`) each piece tries its five nearest on the
  map of index and Abbe number, its faces towards air keeping their power; the best single
  exchange is kept, round by round; glass and air never get thinner than asked for, in the middle and where
  the outermost light goes.

## From bodies to surfaces

The Light In face gives the axis: through the middle of its rim, square to it. A line
along it through all bodies gives the faces in their order; two that touch (within
0.001 mm) are one surface. A plane or a sphere of the kernel is taken as it is, any
other face gets a conic with even terms through 600 of its points, and the table says
how far the face lies from it. The rim of a face is its clear diameter. So lenses
that were imported, cut or drawn by hand are judged as well as those of Lens Row.

Refused, with a reason: faces that lean by more than 0.2 rad, prisms, bent paths, and
lenses without a focus. A mirror whose middle is a hole is not found.

## Mounts

Every body of the study light does not go through stands in its way: tubes, holders, hoods,
rings, the back of a mirror (`lens/mounts.rs`; from bodies: `light/path/mounts.rs`). A bore is
looked at in 72 half planes each 0.2 mm. Round within 2 % it is a row of rings; any other body,
and one the axis goes through, is met by its triangles. Faces that are surfaces of the lens
are left out, so are the faces the axis goes through where the light has ended. Light
is looked at from the object to the picture plane. Not counted, and told: a body on the
axis before the first face, and moves of a holder from a static case.

A mount narrower than the stop is told of on the axis: which rim is the stop decides the
aberrations, so the user says it (Aperture Stop).

## Light Path

Loads: Light In (beam, object, angle of the picture), Aperture Stop, Clear Body,
Light Finish. Results: first-order numbers, surfaces, spots, sums, Zernike parts,
effects of errors, the curves of contrast, ray errors, light within a circle and
the lenses by chance; the angle light meets the faces at, as a field; the rays.
Further: the picture from its middle to its edge, what stops the light at each angle, limits
of making, a laser beam. The stop is what an Aperture Stop says, else the narrowest face.

Left out: a picture sent through the lens, a perfect lens as a stand-in, lists of lenses that
can be bought, the phase of coatings and polarised light, errors of its own for each surface.
Prisms, mirrors that lean and gratings are in a study of their own ([bent-light.md](bent-light.md)); layers and
their phases in [light-waves.md](light-waves.md).

## Warm and bent

The case takes temperatures from a heat study and displacements from a static one of
the same bodies. The nodes of the skin on each face are found by the numbers of the
faces kept with the result.

* **Displacements**: the move and the lean of a face, and a polynomial of 6th degree
  for what is left.
* **Temperatures**: the index of the mean temperature by the formula of the glass; and
  what is not even over the face as an extra way on the wavefront: thickness times
  change of the index, as a polynomial of 4th degree. It turns the rays, but not the
  numbers near the axis. The expansion of the glass is part of the displacements:
  a static case with the same temperatures.

Not counted: the index under stress.

## Lighting

Rays start at the faces that shine or at a point before them, by a pattern, and go
through all bodies. At each face one way is drawn by the shares of light, so that no
ray divides and every count is right on average. Places on faces are counted by
shares of the corners of small triangles: even light gives even values up to the rim.
More parts are sent until the largest relative error of the sums is below what is asked for, at
most twice as many at a time. The run is cut into equal parts whose scatter gives the error of each number. The
random numbers belong to the ray, not to the thread: the same seed gives the same
result on every computer.

Curved faces are the triangles of the picture to find a ray's hit, and the exact
face of the kernel gives the place and the direction. Colours are spectra; the
results are values of the CIE of 1931 (C. Wyman and others 2013).

The colour temperature is that of the nearest glowing body in the chart of 1960, by the golden
section; farther than 0.0054 from it the study says that the light is not white.

Light Source is all of its light in lumens; the pattern (matt, even, cone, ten measured
strengths from 0 to 90 degrees) only spreads it. A face can reflect by a table over the wavelength,
and a clear body can be milky: a free way between throws and the angles of Henyey and Greenstein.

### Measured lamps

`lamp/file/` reads LM-63 (`TILT=NONE` or `INCLUDE`, type C) and EULUMDAT. The strengths become the
rows of the load (half plane, angle, cd), so the document needs no file. Half planes that stand
for a quarter or a half are filled up; between angles it is straight in both, and the lumens are
the exact integral of that: a cosine lamp at steps of 5 degrees has 0.9994 of its light, which is
not scaled away. Which way round the half planes are counted, that symmetry 3 starts at 270
degrees and that the factor of line 24 multiplies are not proved by a real file. In a room each
point of the faces sends the whole pattern: nearer than five times the size of the lamp that is a
guess.

### Rooms

* **Daylight**: skies 1, 5, 7 and 12 of the standard of 2003 and a disc for the sun. Rays start far
  outside against the picked faces, by the light each triangle gets; a sky by the cosine with its
  brightness as the weight.
* **Work Plane**: a grid in the smallest box about the face, without its border; cells beside the
  face do not count. Rays pass and are counted from the front, also for each source alone.
* **Eye**: rays back along the light. Mirrors and glass send them on, a matt face shows the light
  thrown back there by the run over pi, so light through lenses is in it and no second run is
  needed; faces that shine and the sky show themselves. The glare looks at half of all directions
  in steps of a degree: places above seven times the mean, joined when they touch; UGR (CIE 117)
  and for windows DGP (Wienold and Christoffersen 2006). The picture is an SVG file with a PNG in it.

Not there: colour rendering (its samples and the tables of daylight have to be fetched with their
licence, and the bell curves of the eye are too coarse for it), measured scatter, files of rays,
glowing dyes, points and the sun as seen by an eye, light thrown back by the ground outside, light
that bends around edges, mirror shapes computed for a wanted pattern.

## Pictures

`Step.ways` in `analysis_fields.rs` holds lines of points with a colour; they are kept
with the results ([../format/kresults.md](../format/kresults.md)) and drawn as thin
rods. Shown without a value, the bodies are drawn by their edges alone, so that rays inside
glass are seen.

## Lens Row

A feature of Part Design. `Lens` keeps the rows (`kangal_optics::lens::rows::LensRow`); each
piece of glass is a solid in a body of its own. The first piece keeps the row, the
place and the margin; the others name it (`of`) and their number, so any of them opens
the whole lens and all follow a change. A piece that is gone from the row says so in
the tree and is deleted by the user, since holes or fits may hang on it.

The solid is one outline turned about the axis: the front, a flat ring from the
smaller face out, the rim, the ring at the back, the back. Planes and spheres are exact;
a conic is a cubic spline over 48 spans with exact ends (off by less than 1e-6 mm for
usual lenses). Two lenses that share a surface touch along it; rows that run into each
other are refused.

Each body gets the material of its glass, unless the user gave it another. A glass by
its numbers becomes plain glass with these numbers as its name (`1.52/64`), by which the
studies know it.

Radii, distances, diameters and conics are parameters (`Surface.2\Radius`), so a design
study or a design loop can change them and watch the spot of a Light Path study.

Not there: mirrors in the row, faces that are not round about the axis, edges of rims
broken by the row itself (Chamfer does it), more glasses than the list.

## Tests

Closed forms: a thick lens and its planes, an object near by, mirrors, the ellipsoid of
Descartes, the best bent single lens, the contrast of a perfect lens, real rays against
the third order; a lamp over a table, two matt discs, a white hollow, a pane, a rod that
guides light, a ball lens. Three lenses are checked against a separate calculation in
another language (`crates/kangal-optics/src/lens/tests.rs`, `lamp/tests.rs`, `lamp/room_tests.rs`,
`lamp/eye_tests.rs`). A published
triplet gives its first order, distortion, curved picture and light over the field, also with a
ring before it (`lens/field_tests.rs`); layers, laser beams and the rings of a point have
closed forms.
