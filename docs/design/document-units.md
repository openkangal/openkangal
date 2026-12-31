# Units a document keeps

A part, product, drawing, analysis or design graph may keep the unit system it is worked in. Without one,
which is the rule, it is shown in the units of whoever opens it (Options > Units).

## What is kept

- One optional field `units` in the file: `mm`, `m`, `cm`, `in` or `ft-in` (`kangal_base::unit_system`). A
  file without it is as before, and one whose units were taken away again does not have it.
- Every number in the file stays in millimetres, radians and SI. The field says how numbers are written and
  read, never what they are. A part in inches in a product in millimetres therefore needs no conversion.

## Who follows it

- The window follows the document in front. `Session::follow_document_units` puts the units of the document
  into `Options::document_units`, which is not stored; `NumberFormat` is made of the options, so every dialog,
  dimension, table and report takes them from one place. Decimals and the decimal sign stay the person's own;
  the sign is offered in the same dialog and menu, but goes to the options.
- A drawing writes its dimensions, tolerances and tables in its own units, not in those of the part. Its rounding
  is that of a drawing (`Style::written_in`): inches with more decimals than millimetres, feet as feet and
  inches. In an inch drawing the value in brackets is millimetres.
- A formula without a unit stays in millimetres and degrees, in every document: the same text has to give the
  same part whoever reads it. A number typed into a row is no formula and is in the units shown.
- Numbers of the agent interface stay in millimetres and degrees. The state names the units of the document and
  those shown (`units`); `new_document` takes `units`, and the command `document_units` changes them.

## Where they come from

- Options > Units, Units kept by new documents: none (the rule), or a system for new parts and products.
- A drawing, an analysis, a graph or a component made beside a document takes the units of that document.
- The status bar shows the units of a document that keeps some; the menu there changes them or takes them away. It
  is the command Document Units (Tools), one undo step.

## Not yet

Some texts of analyses write millimetres by themselves (burst, creep life, running gap, weld fatigue, sound),
and so do Measure of an assembly's constraint, the hole tolerance table and the size in the dialog of Flat
Pattern as DXF. They say the unit, so no number is wrong.
