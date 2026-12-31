# Sketch dimensions: placement and labels

How the Sketcher's dimensions are placed and where their values
stay.

## Placing a dimension (quick Constraint)

- **One element** (a line's length, a circle's radius): after the pick the
  dimension follows the cursor; a click in the view makes it there. Esc or
  another command before that click makes nothing (nothing was committed).
- **Two elements** (distance, angle): the dimension is made at the second
  pick, at the place the view chooses, and its value then follows the
  cursor; the next click in the view puts it there. Every click places it,
  on geometry or not (`Request { pick: None, point: true }`).
- **Selection first** with two elements: the same, from the start of the
  command.
- Contact and the other geometric constraints have no value: they are done
  at the second pick.

**Ending rule.** The two-element dimension exists from the second pick, so
nothing can lose it: whatever ends the command other than the placing click
(Esc, another command, leaving the sketch, Undo, an agent's next call) leaves
it at the automatic place (`label: None`). The command never waits on it.
Making and placing are one undo step (the click adds no checkpoint).

While the value is being placed, the command reports the constraint
(`Command::placing`, `Session::placing_dimension`): the view draws it as the
preview at the cursor, not where it stands.

MCP: `click_element` twice makes the dimension headless; `sketch_point`
places its value, or the agent's next call leaves it automatic.

Profile's typed values and Constraints Defined in Dialog Box keep the
automatic placement.

## Labels relative to their geometry

A placed value is stored as a `sketch_label::Label` in the frame of what it
measures, not as a point, so it moves with its geometry through value
edits, formulas, drags and solves, and its extension lines keep their
length:

| Kind | Frame | Label |
|---|---|---|
| Length, Distance, DirectedDistance, Offset | the middle of the two measured points, the measured direction (H or V for a directed distance) | `Linear { along, across }`, mm |
| Radius, Diameter | the centre; the arc's middle direction (+X for a circle) | `Radial { angle, beyond }`: angle from that direction, distance beyond the rim |
| Angle | the apex; the first line's direction and the sweep to the second | `Angular { radius, at }`: distance from the apex, fraction of the sweep |

The measured points are those the view draws between: a point and its foot
on a line, the middle of a drawn line and its foot on the other line, the
first offset copy across from its source. `Constraint::label_point` gives the
label in sketch coordinates for the geometry as it stands;
`Sketch::place_label` / `constrain_at` take a point and store it relative.
`Session::drag_label` and its journal step keep a point in sketch
coordinates: replay converts it at the same geometry, so it lands at the same
label.

## Constraint Definition, numbers and toggles

The Constraint Definition dialog. A constraint carries three optional
members:

- `mode`: `Driving` (default, not written) or `Reference`. A reference
  dimension is driven: the solver leaves it out (`Constraint::drives`) and
  `constrain::measure_references` writes the measured value after each solve.
  The viewport shows its value in brackets.
- `deactivated`: the constraint stays in the sketch, drawn grey, but is not
  solved. Right-click Deactivate / Activate, or the dialog's check box.
- `number`: the part-wide number in the constraint's name (`Offset.12`).
  `DocState::number_constraints` gives every constraint numbered 0 the next
  value of `counters.Constraint`, in tree order, on reading, in
  `Session::refresh` and at the start of a rebuild.

The dialog also offers Measure direction for a length or distance between
points (along the elements, horizontal, vertical: a `Length` / `Distance`
turns into a `DirectedDistance` and back, remeasured) and the Radius /
Diameter switch for circles and arcs. A length on an arc is measured along it
or straight between its ends (`commands/arc_chord.rs`): a `Length` turns into
a `Distance` between the ends and back.

The Geometrical / Dimensional Constraints palette toggles (session
settings) are applied once, in `Session::gate_constraints`: the creation
tools and Offset record where they started (`ConstraintGate`), and with a
toggle off the constraints of that kind they made are taken out at each
refresh. A tool does not need to know about the toggles.

## Reconnect (`commands/reconnect.rs`)

The Constraint Definition shows the elements the constraint stands on as
selection boxes. A click on a box makes the sketch pick for it; the element
picked takes the place of the old one, if the same kind of constraint goes
between the new ones (`constraint::applicable`, the list the constraint dialog
offers). The value becomes the measured one, on the branch the geometry is on,
so nothing jumps; a placed value goes back to its default place. What does not
suit is refused with a note and leaves the constraint as it is. Geometric
constraints open the same dialog, without the value rows. Relations that hold
a set of elements (Offset, Pattern, Fix Together) have no boxes: their own
tools change them.

## Sector of an angle (`constrain/angle_sector.rs`)

Two lines make four sectors. While the value of a new angle is placed, the
sector the cursor is in is measured; Constraint Definition has the choice as a
row. `Part::FarSide` on a line of an `Angle` stands for the line run backwards,
so the angle of the next sector is 180 degrees less the value and
no equation is new. Moving a placed value later keeps its sector.

## Tolerances (`commands/tolerance_rows.rs`)

A dimension can carry an upper and a lower deviation (`Constraint::tolerance`),
typed in Constraint Definition or for many dimensions in Edit
Multi-Constraint, and shown beside the value. The geometry is always at the
value. A generated drawing dimension is written with it.

## Several elements in the dialog (`commands/constraint_group.rs`)

Three or more elements of one kind take a constraint together: Horizontal,
Vertical and Fix each on its own, the others every one to the first. More than
three elements of different kinds offer nothing.

## Sizes tidied

`kangal_sketch::tidy_sizes` places the values of all sizes. Level and upright
ones go to the side of the outline their middle is nearer to, in rows: the
shortest first, each one row further out than the highest before it that shares
a part of its span. Ten sizes of 10, five of 20 and the spans 0-50, 50-100,
0-70, 70-100 and 0-100 over 100 mm so take six rows. A text wider than its size
stands beside it, and goes out a row where it meets another.

Radii, angles and slanted sizes have sixteen places each around their element;
one after the other takes the one with the least covered area, then up to 200
single moves are made while they help. Labels that have a place already stay,
unless asked. The width of a text is an estimate: the sketch does not know the
zoom of the view.
