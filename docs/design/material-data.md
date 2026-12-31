# Material data for analysis

Crate: `kangal-matdata`. The design side's materials are in [materials.md](materials.md).

## Why a crate of its own

A part needs a density and a colour. A study needs values by physics, over
temperature, with a source, and must be told when one is absent. The crate
knows no documents, no windows and no solver, so every kind of study uses it.

## Parts

`kangal-core` keeps a `Material` of this crate in each part beside a few plain
numbers. `basic_at` takes these numbers from it at a temperature, exactly as
typed when they were typed in the usual unit (stored solutions are compared by
them); `from_basic` makes a material of a part that holds only those numbers.

## Model

`Material` holds the properties of `property.rs`, each given or not:

| Group | Properties |
|---|---|
| Mechanical | density, elasticity (isotropic, or orthotropic with nine constants), yield, tensile and compressive strength, strength by direction, damping, rubber constants |
| Heat | expansion, conductivity, heat capacity, emissivity, start and end of melting, latent heat, highest service temperature |
| Electric | resistivity, relative permittivity, loss tangent, dielectric strength |
| Magnetic | relative permeability, B-H curve, remanence, coercivity |
| Plasticity | stress-strain curve, breaking strain, strength at speed, kinematic share of the hardening |
| Fatigue | S-N curves, mean stress sensitivity, strain life, cyclic stress-strain curve |
| Creep | rupture (tests or master curve), rate, relaxation |
| Fluid | gas constant, viscosity |
| Other | fracture toughness, hardness, friction pairs, machinability, processes |

Expansion and conductivity may differ along the three material axes. All
fields are optional in the files. A library file keeps an entry it cannot read.

A `Value` keeps the number and unit as typed, a quality and a source:

| Quality | Means |
|---|---|
| Standard | the named standard states it; without a name it is an error |
| Measured | from tests the source names |
| Typical | usual value of the grade from public references |
| Estimated | derived from other values by a rule |
| Example | right order of magnitude, for trying out |
| User | entered by the user |

It is a constant, or a table over temperature: linear or in steps between the
points; outside them refused (the default), held, or continued.

- **Expansion tables** say whether they hold the mean coefficient from a
  temperature or the slope. The strain is the difference from the strain-free
  temperature, in small strains.
- **S-N curves** are straight on logarithmic scales, in amplitude or range, at
  a stated stress ratio. Below the last point: refused, endless, or continued.
  `sn_other_ratios` holds further ones, each at a stress ratio of its own.
- **Stress-strain curves** may be engineering or true, with total or plastic
  strain; `hardening_at` gives true stress over plastic strain.
- Curves at several temperatures: the stress at equal life or equal plastic
  strain is linear in temperature.

## Laws

`sets.rs` has the values that belong to one law, `laws.rs` reads them as
numbers at a temperature. When only some are given the missing one is named.

- **Strain life** (Coffin, Manson): amplitude `s'/E (2N)^b + e' (2N)^c`; b and c
  below zero. The **cyclic curve** (Ramberg, Osgood) is given, or derived:
  `n' = b/c`, `K' = s'/e'^n'`.
- **Strength by direction** (`StrengthAlong`): pulled and pressed along x, y, z, sheared in yz, xz, xy, each given or not;
  `strength_along_at` reads them. x is along the grain or the fibres, z through a layer. The plies of a layup are
  judged by it. A solid is not: a study has no material directions for a body, and its stresses follow from the
  stiffness along x alone. A safety factor of wood would say what was not computed.
- **Creep rate** (Norton, Bailey): `A s^n exp(-Q/RT) t^p` in MPa and hours, with
  ln A. Without p the rate is constant.
- **Melting**: `melting_range` gives start and end in K, the same twice when only
  the start is known; an end below the start is an error. `latent_heat` is taken
  up between the two.
- **Resistivity** in ohm mm: a current density `j` in A/mm² heats with
  `1000 rho j^2` mW/mm³. `Extra::Current` asks for it.
- **Permittivity** over that of empty space, and **dielectric strength** in V/mm for
  a layer about a millimetre thick. `conducts_at` says whether a body is a
  conductor at rest: a resistivity up to 1 ohm mm, or a metal without one.
- **B-H curve** of soft iron: points of field (A/m) and flux density, or of the
  polarization `J = B - μ0 H` that tables of electrical steel give; (0, 0) may be
  left out. It counts before a **permeability**. Between two temperatures the flux
  density at the same field is linear. Steel with a grain has a second set of
  points `across` it, in the same unit and of the same kind; without one it is
  alike in every direction.
- **Magnets**: remanence, permeability (the slope on which the flux density goes
  back) and the coercivity of the polarization (HcJ). A study makes a
  curve with a knee of them ([electro.md](electro.md)), which AlNiCo does not follow, so it is
  left out of the library.
- **Rubber**: `c10 (I1-3) + c01 (I2-3) + c20 (I1-3)^2 + c30 (I1-3)^3`, up to
  three pairs after Ogden, `m/a (l1^a + l2^a + l3^a - 3)`, and `K/2 (J-1)^2`;
  c10 alone is Neo-Hooke, without K the volume is kept. Single constants may be
  below zero, the shear modulus of the whole may not. Three values more make it softer after its
  first pull, five are cords that only pull ([nonlinear.md](nonlinear.md), "Rubber that softens,
  cords"); without them nothing changes.
- **Relaxation**: up to six shares of the stress at once, each with the time in
  which it dies away; together below 1. The times hold at one temperature: C1 and C2 (Williams,
  Landel, Ferry) move them above it, an activation energy below it, or everywhere without C1 and
  C2. Below it without an energy is refused: the formula runs away there. `swinging` gives the
  stiffness and the loss at a frequency.
- **Special law** (`special/`): a law that values do not tell, with numbers and curves of its own
  in one table per kind ([special-laws.md](special-laws.md)).
- **Breaking strain**: the true plastic strain at which it breaks, for impacts. It holds for the size
  of element it was found with, so the library has none.
- **Strength at speed** (`fast_flow`): how many times its slow yield stress metal carries at a
  speed of strain, by the power law (speed that doubles it, exponent) or the logarithm
  (factor, speed of the test, 1 per second when not given). Constants of both are refused. For
  impacts; the library has none, since they differ from grade to grade.
- **Kinematic share** 0 (the yield surface grows) to 1 (it moves).

Laws from measured curves: `material-tests.md`.

## Values over two variables

`grid.rs`: a value at every pair of two rising rows of numbers, say a yield stress over plastic
strain and temperature. In a cell it is linear along both; over a speed it runs with the logarithm
(`by_logarithm`). It gives its slopes, which a law needs for its stiffness. Beside the grid it refuses
or holds the value of the edge, never a straight line onwards. A `Grid` that exists has been checked,
also one from a file. No property of a material is stored this way yet: the laws that need it bring
their own.

## Creep

Tests are hours and stress at each temperature; one test per temperature is
enough. The master curve is the stress over `P = T (C + lg t)` (Larson,
Miller), with the temperatures and the scatter of its tests. Hotter than every
test is refused, colder is on the safe side and allowed. This crate stores and
checks; `kangal-fatigue` fits and calculates.

## Fluids

`Family::Fluid`. `fluid_at(temperature, pressure)` gives a `FluidState` in
**SI units**, because flow is calculated in them. With a gas constant the
density is that of an ideal gas; `density_at` then takes the pressure of the
atmosphere, so a gas can also be weighed. Viscosity: value or table, else the
law of Sutherland. Volume expansion: 1/T of a gas, else the slope of the
density table, else three times the linear expansion.

## Lists

`lists.rs`: friction against a partner in a state of the surfaces (at rest,
sliding), and processes with their fitness and the smallest wall. Partner and
state, and each process, occur once. These, the hardness (one number a scale,
the scales do not convert) and the machinability are mostly places for the
user's data: the built-in library has friction pairs of common metals, the
hardness and machinability a few data sheets state, and no process.

## Units

Evaluation takes kelvin and answers in mm, N, MPa, s, K, kg. In these units
conductivity is mW/(mm·K) (same number as W/(m·K)) and heat capacity
N·mm/(kg·K) (1000 times J/(kg·K)). The mass that fits N, mm and s is the tonne:
`mass_density_at` gives tonne/mm³ for inertia, `density_at` kg/mm³ for masses.
Viscosity is in MPa·s, toughness in MPa·√mm, energy per mole in mJ/mol, latent
heat in mJ/kg, resistivity in ohm mm, dielectric strength in V/mm,
flux density in V s/mm² (one is a million tesla), magnetic field in A/mm.
Temperatures as values may be typed in K, °C or °F; they answer in K.

## Checks

- `Material::check`: is it possible? Errors: not positive, Poisson's ratio
  outside -1 to 0.5, orthotropic constants that are not positive definite (at
  every point of the tables and between), temperatures that do not rise, a
  wrong unit. Doubts: far from any known material, yield above tensile
  strength, nearly incompressible.
- `Material::check_for(needs, temperatures)`: what is missing for a study.
  `Needs::of(kind)`, more by the loads (`Extra`) or by hand. A table that does
  not cover the study's temperatures counts as missing. `refining` properties
  are read when given and missed by nobody. Notes tell of example and estimated
  values, held or continued tables, and constants used far from 20 °C.
- `stamp_text(needs)`: only the numbers the study reads, for its stamp.

## Brittle or ductile

`Material::is_brittle`: no yield strength, and in compression at least 1.5 times the strength in tension (or, outside the metals, a
strength in compression alone): grey iron, ceramics, concrete. There is no switch for it; without a strength in compression nothing
is known and the answer is no. `has_no_endurance_limit` and `is_steel` go by the group of the material.

## Bodies

`Assignment<B>` holds a default and a material per body, as copies. A material
with directions needs the body's `Frame`; without one the study is refused,
because a guessed grain direction gives a plausible wrong number.

## Library files

JSON with `format: "openkangal-materials"` and `version`. A newer version is
refused. An entry that cannot be used is reported and stays in the file when
the library is saved. Import takes a rule for names already there (skip,
replace, keep both); equal materials are never doubled, built-in ones never
replaced. Names are compared without case.

## Slots

A `Slot` names one single value (`Density`, `YoungX`, `LossFactor`): its label,
its name in files and its usual unit. `Material::slots` lists those that fit
the form a material has, `set_slot` writes one and changes the form when
needed. Editor, comparison and files of rows all go through it. Values given
one by one (`parts` in `given.rs`) come and go without the others. Refused:
Poisson's ratio before Young's modulus, taking away one of values that belong
together.

## Rows of text

`csv` writes the single values at room temperature, one line per material: the
usual eight, and a column for every other one that some material has. It also
reads such files: the first line names the columns, with a unit in brackets
(`density [g/cm3]`); columns it does not know are left out, lines that are no
material are reported with their number. With semicolons or tabs a comma is a
decimal comma. `read_points` takes two columns for a table or a curve.

## Built-in library

About 150 materials in groups (`Material::group`). Each file of `builtin/`
writes its materials down with `Grade`: a source is named, and the values after
it come from there. `unchecked()` marks those of which no readable source was
found; their source says "to be checked". `stated()` marks those that were
compared with the text of the standard named: the constants of structural steels
and concrete. Strengths after a standard that was read in tables of producers only
stay `Typical`; their note says "Smallest value".

- **Names** stay once they are out: parts and templates find their material by
  them. The names of the same grade in other standards (EN number, AISI, UNS,
  JIS, old DIN) stand in the description after "Also", where the search looks.
  A grade that is only close to another is not listed as the same.
- **Temperature**: the ends of the tables of common grades hold outside, with a
  note in the study; those of hot alloys and of the fire design steel refuse.
  The mean expansion from 20 to 100 °C also holds between.
- **Strengths**: the note of each begins with "Smallest value" where a standard
  or the maker guarantees it, with the size or condition it holds for, or with
  "Typical value, not guaranteed". `builtin/mod.rs` adds the second to every
  strength that says neither, so none is unmarked; a smallest value is taken
  where one was found.
- **State**: a value that depends on it says so. PA6 is there twice, dry and
  conditioned (a third of the stiffness); silicon carbide sintered and reaction
  bonded; zinc castings name bar, wall and age, since other tables give 228 MPa
  instead of 295 for ZnAl4Cu1.
- **Sources that differ**: the value of one is used, the other stands in the
  note, such as 200 and 193 GPa for austenitic stainless steel.
- **Still to be checked**: the source of the value says "to be checked"
  (`is_to_check`, `Material::to_check`). The material window shows it as the
  quality "Typical, to be checked", and the report of an analysis lists these
  properties below the material. Naming another source takes the mark away.
- **Documents keep their own values**: a part stores its material in full, not
  a name to look up. A corrected library changes no old part; "Used" in the
  material window says that the values differ and takes the new ones on request.
- **Plastics**: the highest stress of the tensile test counts as the yield
  strength. A compressive strength is the stress at 5 % compression.
- **Prints**: strength and stiffness along the layers; what remains across them
  stands in the note and the description, because the model has one strength.
- **Directions**: woods and one-directional laminates, x along the grain or the
  fibres. The strength across is in the description. For woods without a source
  the values are examples.
- **Screws and nuts**: `Screw steel 8.8`, `Nut steel 8`, `Stainless screw steel
  A2-70`; the standard parts choose them by these names. A nut has no yield
  strength, only the stress of its proof load.
- No damping, and no yield strength of brittle materials.

"Steel" alone is the material of a part nobody chose a grade for: one constant
for each value.

### Curves

- Hot rolled steels S235, S275, S355: the four lines of Yun and Gardner (2017)
  from the smallest yield and tensile strength: a plateau up to
  `0.1 fy/fu - 0.055` (0.015 to 0.03), the tensile strength at
  `0.6 (1 - fy/fu)`. Estimated, not measured.
- 7075-T6: the shape is read from a figure of typical sheet and lowered to the
  smallest proof strength; 6061-T6: a power law through the two smallest
  strengths. The curve of these never lies above their strengths.
- Strain life of Ti-6Al-4V, 2014-T6, 304L, 100Cr6: straight lines fitted here on
  logarithmic scales to the tests of NASA TN D-1574; the plastic line only to
  strain ranges from 0.0018. Of C15 and C45 from technical cards. The metals of
  `cycled.rs` (4130 in two strengths, 4340 annealed, 5456, 1100) come from the
  same report with their strengths.
- S-N curves: a metal with a strain life and no curve gets the elastic line of
  it, fully reversed, from a thousand to a million cycles, marked as estimated.
  It holds for polished bars; the study lowers it for surface and size.

### Sources

Tables over temperature come from reports that were read, each named in the
value:

| Material | Source |
|---|---|
| Stainless steels | Outokumpu, Steel Grades, Properties and Global Standards; strengths of 304 to 2205 beside EN 1993-1-4, table 2.1 (430: 260 MPa there, 280 at Outokumpu; the lower one is used); 17-4 PH: tables of AK Steel, Ulbrich, UGI |
| Machine steels | Lucefin technical cards (physical values partly DIN SEW 310), Ovako |
| Tool steels | Uddeholm and voestalpine Böhler data sheets, Lucefin |
| Structural steels | text of EN 1993-1-1 (3.2.6), -1-2 (table 3.1, 3.4.1), -1-9 (table 8.1), marked as of a standard; strengths by thickness: tables of Arvedi, ArcelorMittal and SteelConstruction.info, for S460 and S690 of British Steel and Industeel (excerpts), after EN 10025, beside table 3.1 of EN 1993-1-1, which has 430 and 490 MPa for the tensile strength of S275 and S355 up to 40 mm where EN 10025-2 has 410 and 470 |
| Aluminium, wrought | BIKAR data sheets; NASA handbooks of 6061 and 7075 (typical strengths); stiffness in heat: Maljaars, TNO (2010) |
| Aluminium, cast | strengths: Rio Tinto; heat values of AlSi7Mg0.3: Xometry; of the others to be checked |
| Titanium | NASA CR-123775 and TN D-1574; grade 2: data sheets of Alleima, Carpenter, Ulbrich. Conductivity 21.8 W/(m·K) by Timet, Arnold and AZoM; the 16.4 some sheets print does not fit it |
| Copper, brass, bronze, zinc | Deutsches Kupferinstitut, Wieland, International Zinc Association |
| Grey and ductile iron | Kemptener Eisengiesserei, works standards after EN 1561 and EN 1563 |
| Plastics | Ensinger, Mitsubishi Chemical, Röchling (also PP, PE-HD, PVC-U), Covestro, BASF (ABS, PA66-GF30), Evonik (PMMA) |
| Melts of PS, ABS, PP (viscosity, heat) | Wen, Wang, Cyue, Kuo, Hsu, Chang, Polymers 13 (2021) 4094, tables 1 and 2, CC BY: Cross and WLF with the corrected exponent, measured on Polyrex PG-33, Polylac PA-757, Globalene 6331 |
| Melt of PC | viscosity: Hubmann and others, Polymers 15 (2023) 3147, CC BY; heat: Pina-Estany and others, Int. Commun. Heat Mass Transfer 81 (2017) 131 |
| Volume over pressure and temperature of PS, PC, PP, PMMA, PA6 | Padilha Júnior, Soares, Cardozo, Polímeros 25 (2015) 3, CC BY: Tait in two domains |
| PP, where its melt stops | crystallization of a homopolymer in Polymers 12 (2020) 2063, CC BY; amorphous plastics: the transition of the row above, ABS: the reference temperature of its viscosity |
| PA6, conditioned | BASF, preliminary data sheet of Ultramid B3S HP R01 |
| Prints | BASF, Prusa, EOS, Polymaker |
| Ceramics, borosilicate glass | Kyocera, Coherent (reaction bonded silicon carbide), Schott |
| American woods | Wood Handbook FPL-GTR-113, chapter 4; the pull along the grain is the bending strength (a low estimate, says the handbook), the shear across the grain 18 % of that along it |
| Beech, spruce: elastic constants | P. Obara, Archives of Civil Engineering 64 (2018), tables 1 and 2 |
| Concrete | text of EN 1992-1-1, table 3.1 and 3.1.3; density and heat values to be checked |
| Carbon lamina | NASA CR-3592; pressed and sheared: A. Tabiei, table of composite material properties (2017) |
| Glass lamina: strengths | the same table, E-glass / LY556 |
| Screws and nuts | Fastenal tables after ISO 898; other classes from the designation, which is nominal: ISO 898-1 guarantees a little more for 4.8 and 5.8, and `kangal-standard` has those; stainless: published tables after ISO 3506-1 |
| Ice, freezing water | NASA CR-61363 (1972), table 5-27 |
| Melting and latent heat of copper, 316, Ti-6Al-4V | DKI and Copper Development Association; PPPL table; arXiv 2207.12259, second hand and marked "to be checked" |
| Resistivity | the data sheets above; structural steels as 1.0345 of the Outokumpu table |
| Permittivity, dielectric strength, resistivity of insulators | plastics: table of a plastics distributor ("Electrical Properties of Plastic Materials"), the lowest strength of a range, of the resistivity the middle of its powers of ten; borosilicate glass: Corning sheet 7740; air, alumina, FR-4: public table of dielectric constants and strengths, second hand and marked "to be checked" |
| Electrical steels | Surahammars Bruks, catalogue of non-oriented electrical steel: peak field strength at 50 Hz, physical properties |
| B-H curve of S235, S355 | TEAM workshop problem 13: a plate of mild steel, estimated for these grades |
| Neodymium magnets | Arnold Magnetic Technologies, table of grades; permeability derived from remanence and energy product; stiffness to be checked |
| Samarium cobalt magnet | Adams Magnetic Products, table of grades; hard ferrite: public table, second hand and marked "to be checked" |
| Permeability of metals without iron | rounded to 1, public table of susceptibilities, marked "to be checked" |
| Emissivity | NASA RP-1121; friction: NASA RP-1228, table IV |
| Fracture toughness | aluminium, titanium: E. R. Johnson, Aerospace Structures (Virginia Tech), table 13.2 after Dowling; S235 to S355: lower bound from 27 J after BS 7910, to be checked |
| Crack growth | American Bureau of Shipping, Guidance Notes on Fracture Analysis (2022), section 5 with table 3, after BS 7910; aluminium and titanium carried over by their stiffness |
| Air, water | Cengel and Cimbala, Fluid Mechanics (2014), tables A-9 and A-3 |
| Combustion gas, kerosene 1:50 | NASA TN D-5452 (1969), table VI |
| Kerosene, Jet A | NISTIR 6659 (2010); heat capacity of the related JP-8 |
| Turbine oil | NISTIR 8263 (2019), oil after MIL-PRF-23699 |
| Nickel alloy 718 | Special Metals SMC-045; rupture: ORNL/TM-7134, equation 5 |
| Nickel alloy 713C, cast | NASA SP-5106 (1972), tables 90 and 91; no stiffness found |
| Nickel alloy 247, cast | Kaufman, Superalloys 1984, table III: five rupture tests only |
| Alloy 800H | Special Metals data sheet of 800H and 800HT; rupture and smallest creep rate: Booker, ORNL (OSTI 6936472), figures 4 and 16 |
| Steel 4340 | JPL 32-222 (1962), table 6; strain life fitted to tests of Endo and Morrow (1969) |

The rows for 1600 °F of the 247 alloy are marked "to be checked": the page was
read as text only.

## Not built

Material directions of the bodies of a study: with them a solid could use the
values along the axes, stiffness and strength. The library lacks 2618A for wheels, the
stiffness of the cast nickel alloys, and strengths by direction of prints and of the
woods of Europe. Without a readable source: heat values of the die cast aluminium
alloys, AZ91 and prints, PC/ABS, PP-GF30, rubbers (no maker states a stiffness), oak
and pine, conductivity of European woods, density and heat values of concrete. For pine and
oak a published table was found and not used: the pine was one weak board, and the oak
has the numbers of yellow birch.
