# Materials, mass properties and Measure Inertia

Behaviour: a material is applied from a library to a part or to a
body, the part keeps a copy of it, Measure Inertia weighs what is shown, and
Shading with Material draws the material colours. Layout follows the single
ribbon (ADR-0006): a MATERIAL group beside INSPECT in Part Design.

## One model

The values are those of `kangal-matdata` ([material-data.md](material-data.md)).
A part keeps for each material:

- plain numbers at 20 °C: density, Young's modulus, Poisson's ratio,
  expansion, yield strength, and the colour. Zero is a value nobody gave;
- `data`: everything known, with tables, curves, directions and sources.
  It is optional.

`Material::at(celsius)` gives the plain numbers at another temperature; what
the tables do not cover there becomes zero. Of a material with directions the
values along x stand for all. A material that has only the plain numbers is the
library's one when these are equal (`is_same_as`).

An analysis may name the temperature its materials are read at (`temperature`,
°C, optional; chosen in Analysis Material). `analysis_state::resolved(own,
of_part, celsius)` is the one place that decides which material counts.

## The libraries

`material::Library` holds what the user has, kept in the preferences store
under `material_library` and shared by every
document of the workspace:

- the built-in library, read only (`kangal_matdata::builtin`,
  [material-data.md](material-data.md), "Built-in library");
- the user's own library;
- project libraries: files `.kmaterials` several people open. The last text
  read is kept, so the materials are there without the file; the desktop reads
  the files again when it starts, and OK in the material window writes a
  changed one back. Nothing merges the changes of two people. The window reads
  the files again when it opens and before it writes; when one was changed by
  somebody else, the user says whose changes stay (`others.rs`), and changes that
  could not be written are kept until then (`Project::unwritten`);
- favourites and the twelve materials used last, by name.

A user material cannot take a built-in name. When a later release brings a
built-in material of a name the user has, the user's one becomes "Name (2)".
Changing a library never touches parts; "Where used" in the window tells which
ones have other values and renews them.

## The window

`materials`, from Part Design, from an analysis, without a document from the start page's toolbar, and by the button Materials...
of Apply Material and Analysis Material. Code:
`kangal-cmd-base/src/commands/material_window/`, one file per page.

| Column | Holds |
|---|---|
| Left | search, what is shown, the tree library / group / material, New, Duplicate, Delete, Favourite, Compare |
| Middle | a page: values; tables and curves with a chart; friction and processes; find by limits; on a chart; comparison of up to three; where used; libraries and files |
| Right | the body and Apply (in an analysis: Use in this study), a temperature, what each kind of study is missing there |

It works on a copy of the libraries: OK keeps the changes, Cancel drops them. A
change enters the copy as soon as the material is possible; a curve with one
point waits in the draft and the window does not close with it.

The groups beyond the usual values are folded (`SheetRow::open`) until they
hold one or are clicked. Folded rows stay in the sheet, marked `hidden`, so an
agent reads and types them by name.

The window is made of shared parts, none of which knows materials:
`Command::columns` (three columns), `FieldValue::Table` with `Command::sheet`
and `set_cell`, `FieldValue::Chart` with `Command::chart`, `Command::levels`
(a list as a tree), `FileRequest::Text` (a chosen text file goes to a row).
An agent types into a cell with the key `f_matw_sheet[Density, Value]` and
pastes a table with `f_matw_points`.

### On a chart

`chart.rs`. Two properties of every material against each other, at the temperature typed at the right. Each family has a colour, the
materials are dots (`Command::chart_dots`): a click on one shows it, as a row of the table does.

The line of equal merit is `y = C x^n`: on it `y / x^n` is the same, and the table is sorted by that, given as a multiple of the line.
The line runs through the chosen material, else through the best one. For a light part the mass at a given stiffness or strength is
worked out from the bending formula, with the size of the section free (Ashby, Materials Selection in Mechanical Design):

| Part | Mass goes with | Slope over density |
|---|---|---|
| Pulled, stiff / strong | `rho / E`, `rho / sigma` | 1 / 1 |
| Beam of a square section, bent | `rho / E^(1/2)`, `rho / sigma^(2/3)` | 2 / 1.5 |
| Plate of a given width, bent | `rho / E^(1/3)`, `rho / sigma^(1/2)` | 3 / 2 |

A material with directions stands with its value along x. Those without one of the values are not left out silently: they are counted
and named. The test makes a beam and a plate of two materials on one line and finds the same mass.

## In the document

`DocState::materials` (`MaterialTable`): `part` (optional) and `bodies`
(body id and material), each a full copy of the material. Outside the
feature list like the graphic properties: no feature reads it, the update
key does not change, applying a material rebuilds nothing (the update runs
no feature). `properties.material` holds the part's material name (what
title blocks and data management read).

Precedence for a body: its own material, else the part's, else none
(Measure Inertia then takes 1000 kg/m³, and says so).

The standard properties of a part include `nomenclature` and `revision`.

## Commands

- **Apply Material** (`apply_material`, MATERIAL group; also the button in
  File > Properties): dialog at once with a Target box (empty: the part; a
  body or a feature of it: that body), a search over every library, the family, the material list ("No
  material" first: removes the target's own) and the chosen material's
  values. OK = `material::apply`, one undo step. Refused in products and
  drawings (the parts keep their own).
- **Materials** (`materials`): the window above.
- **New Material** (`material_new`), the short way: name, family, values, colour; OK puts
  it into the user library; Remove from library takes the named one out.
- **Measure Inertia** (`measure_inertia`, INSPECT and SPACE ANALYSIS):
  dialog at once; empty box = everything shown (part bodies, or every part
  of a product at its placement); a body or a component narrows it. Rows:
  volume, area, mass, density (when shared), the default-density note,
  centre of gravity, inertia matrix at the centre of gravity (Ixx Iyy Izz,
  Ixy Iyz Ixz with the tensor's sign), principal moments M1 ≤ M2 ≤ M3 and
  axes A1..A3. Overlay: G and the three principal axes. Nothing is
  stored: there is no Keep option as in Measure, since a kept inertia would
  need its own feature kind.
- **Properties** (File): Part Number, Description, Nomenclature, Revision
  edited, custom properties as a list with Property / Value rows and Set /
  Remove; OK writes all as one undo step; the Part Number keeps the
  uniqueness rule of part-number.md. Material read-only with the Apply
  Material... button (writes what was typed, then opens Apply Material).
- **Shading with Material** (`view_shading_material`, DISPLAY): shaded, no
  edges; a face with no graphic colour takes its body's material colour,
  else the part's.

## Precedence of colours

Graphic colour (face → feature → body, Properties) wins over the material
colour, which wins over the default. `FaceLook::material` carries the
material colour; `Session::visible` resolves it only in Shading with
Material. A product and a part edited in context take the parts' looks
unresolved (`visible_unresolved`), so the mode of the view showing them
decides.

## Mass properties

Kernel (`kangal_kernel::measure`): the face integrals include six second
moments (∫x², ∫y², ∫z² from q³/3·n; ∫xy, ∫yz, ∫zx from ½q²q'·n), integrated
with the same Green's theorem and Gauss–Legendre rules as volume, shifted
to the centre of gravity (`solid_mass_properties`). Meshes use signed
tetrahedra (`mesh_mass_properties`). `MassSum` adds bodies of several
densities (parallel axis rule); `principal_axes` is a Jacobi
eigen-solver (ascending, right-handed). Core `mass.rs` picks the bodies and
densities; a product's materials come with its view (`Build::materials`).

Units: volumes mm³, density kg/m³ (kg/mm³ internally), mass kg, inertia
kg·mm² — fixed whatever the length unit (new `Unit`/`Quantity` variants
Mass, Density, Inertia; MCP units `kg`, `kg/m3`, `kg*mm2`).

## Export

`material::export_material(doc, body) -> Option<(&str, [u8; 3])>` gives the
name and colour of a body's material to the exporters
(`kangal-model/src/export/part_body.rs`).

## Checks

Session tests (`session_material_tests.rs`): steel flange with a bore and
six holes (volume, mass, Izz, Ixx against closed forms, 1e-9), aluminium
housing with four rounds and a shell (volume and centre of gravity in
closed form, 1e-9), two bodies of steel and ABS (sum and combined centre of
gravity), box and cylinder inertia (1e-9), a product of two placed
instances, save / open / undo / no rebuild, Shading with Material
precedence, Properties editing, New Material into the library.
