# Parameters and formulas

Every length, angle and count the document stores can be driven by a
formula, and the user can name values of their own. This note is the model,
the formula language, how parameters are addressed, how formulas take part in
the update, how values are shown in display units, where we differ from the usual way on purpose, and how the model can be extended.

Code: `kangal-model/src/params/` (`mod.rs` table and evaluation, `expr.rs` the
language, `fields.rs` the feature numbers by path), `kangal-model/src/units/` (the
number formatter), `kangal-core/src/session_params.rs` (the session's operations and
the formulas of dialog rows), `kangal-cmd-general/src/commands/formula.rs` (the
Formula dialog). Design tables, rules and checks: [design-table.md](design-table.md).

## 1. Model

The usual model, kept:

- A **feature parameter** is a number a feature stores: a pad's first
  limit length, a hole's diameter, a pattern's instance count, a sketch
  dimension's value. The feature keeps it where it always was (`f64` in mm or
  radians, `u32` for a count); nothing in the feature definitions changed
  shape. `params::fields` is the one table that says which field of which
  kind is a parameter, by a stable path, with its kind and the dialog row
  that edits it. A test (`every_stored_number_of_a_feature_is_a_parameter`)
  fails when a feature writes a number to the file that is not in the table.
- A **user parameter** (`UserParam`) is a named value of the document: kind
  Length, Angle, Real, Integer or one of [values.md](values.md), a value, a comment. Default
  names follow the kind (`Length.1`, `Angle.1`, `Real.1`, `Integer.1`).
- A **relation** (`Relation`, a Formula) drives exactly one parameter,
  the `target` (a user parameter or a feature parameter), with a formula over
  other parameters. Names: `Formula.1`, ... A relation can be deactivated
  (it then drives nothing).

`ParamRef` names any parameter: `User(ParamId)` or `Feature { feature, path }`.
`ParamId` is the id space of user parameters and relations, with its own
`next_id` (never reused), beside the feature ids.

**Why the formula is not inside the value type.** The formula is not stored in
the field as `Param { value, formula }`. It is in the relation table, and the
field keeps the evaluated number. Reasons:
it is the usual model (parameters are attributes of features, relations are
separate objects listed under Relations); every reader of a feature (the
build, previews, patterns, MCP, other programs reading the file) keeps
reading plain numbers with no evaluation step; the incremental update sees a
changed number exactly where a formula's value changed; design tables, rules
and checks are further *drivers* of parameters and fit the same table without
touching the features again. The one value type is therefore
`ParamRef` + `ParamKind` + the value as `f64`: the same for every field, the
same in MCP, the journal and the dialogs (`ParamRow`).

## 2. Paths

A feature parameter's path is relative to its feature, written with `\`: `Pad.1\FirstLimit\Length`. The stored form keeps the feature's id
and the path below it (`{"Feature": {"feature": 12, "path": "FirstLimit\\Length"}}`);
the feature's tree name is put in front only when shown.

| Feature | Paths |
|---|---|
| Pad, Pocket | `FirstLimit\Length`, `FirstLimit\Offset`, `SecondLimit\Length`, `SecondLimit\Offset` |
| Shaft, Groove | `FirstAngle`, `SecondAngle` |
| Hole | `Diameter`, `Depth`, `Offset`, `BottomAngle`, `TaperAngle`, `HeadDiameter`, `HeadDepth`, `HeadAngle`, `Thread\Diameter`, `Thread\Depth`, `Thread\Pitch` |
| Chamfer | `Length1`, `Angle`, `Length2` |
| Edge Fillet | `Radius` |
| Translation | `Distance`, `X`, `Y`, `Z` |
| Rotation | `Angle` |
| Scaling | `Ratio` (Real) |
| Rectangular Pattern | `FirstDirection\Instances` (Integer), `\Spacing`, `\Length`, `\Row` (Integer), the same for `SecondDirection` |
| Circular Pattern | `Instances` (Integer), `AngularSpacing`, `TotalAngle`, `Crown\Circles` (Integer), `Crown\Spacing`, `Crown\Thickness`, `Row`, `Crown\Row` (Integer) |
| Point | Coordinates `X`, `Y`, `Z`; On curve `Length`, `Ratio`; On plane `H`, `V`; Between `Ratio` |
| Line | `Start`, `End` |
| Plane | Offset `Offset`; Angle `Angle` |
| Sketch | `Dimension.N` for its dimension constraint `N`, shown by kind: `Sketch.1\Length.3`, `Distance.N`, `Angle.N`, `Radius.N`, `Diameter.N` |

A path is accepted with the feature's body or set in front
(`PartBody\Pad.1\FirstLimit\Length`), any case. The parameters of a
definition type that is not chosen (a point's coordinates while it is On
curve) are not listed: they are not part of what the feature means now.

**Rename safety.** Formulas and targets store ids; names are looked up only
when text is typed and printed only when shown. Renaming a feature, a user
parameter or a relation changes no stored formula.

## 3. The formula language

```text
expr    := term (("+" | "-") term)*
term    := unary (("*" | "/") unary)*
unary   := ("-" | "+") unary | power
power   := atom ("^" unary)?             right associative: 2^3^2 = 2^9
atom    := number unit? | name "(" args ")" | name | "(" expr ")"
number  := digits ("." digits)? (("e" | "E") ("+" | "-")? digits)?
unit    := one of the table below (mm, in, deg, N, MPa, ...)
name    := letter (letter | digit | "_" | "." | "\")*  |  `any text`
```

- **Functions:** `sin cos tan` (of an angle), `asin acos atan` (give an
  angle), `sqrt` (halves the dimension: `sqrt(A * B)` of two lengths is a
  length), `abs`, `min` and `max` (any number of arguments of one
  dimension), `round floor ceil` (lengths in mm, angles in degrees), the
  constant `pi`. Names of functions and `pi` are reserved; any case.
- **Units:** the table `params/unit_lit.rs`: every length, angle, area, volume,
  mass, time, temperature, force, moment, pressure, energy, power, velocity,
  acceleration and frequency unit the display knows, metric and inch-pound
  (`mm um thou in ft yd`, `deg rad grad turn`, `g kg lb`, `N kN lbf`,
  `Pa MPa GPa psi`, `J`, `W hp`, `Hz rpm` ...); a density or a speed is
  written as a quotient (`1 kg / 1 m^3`). Fields, formulas and design tables read the
  same table.
- **Conditions, `if`, texts** and what they may be mixed with: [values.md](values.md).
- **A leading `=`** is allowed (`=H*2`) and ignored.
- **Stored form:** references by id, `{u:3}` for user parameter 3 and
  `{f:12:FirstLimit\Length}` for a feature number; the display form writes
  names, in backquotes when they are not plain (`` `my width` ``). Both forms
  come from one printer over the parsed tree, with the fewest parentheses.

**Dimensions.** Every value carries powers of length, angle, mass, time and
temperature. Mixed kinds are refused by name (`between a length and a force`). `+`, `-`,
`min`, `max` need one dimension; `*` and `/` combine them; `^` needs a
dimensionless exponent, and a whole one when the base has a dimension. A
number written without a unit is *bare*: next to a length it is mm, next to
an angle degrees, and at the end it takes the target's kind (so `10` for a
length is 10 mm and `30` for an angle is 30 degrees). A dimensionless result
(`k * 10` with `k` a Real) also takes the target's kind; a length into an
angle, or a length² into a length, is refused. An Integer target needs a
whole value (within 1e-9); a count or a sketch dimension cannot be negative,
whether given by a formula or typed (the message names the parameter's
unit and why: an angle dimension is measured in the sense it was placed,
see [solver.md](solver.md)).

**Errors** are values (`FormulaError`), written out in the language of the
moment: syntax (with the character position), an unknown unit, name or
function, the wrong number of arguments, a dimension mismatch (`Cannot use
'+' between a length and an angle`), a domain error (division by zero,
`sqrt` of a negative, `asin(2)`), not an integer, negative, a missing
parameter (a deleted feature), a broken upstream formula, a cycle (with the
parameters on it), a formula nested too deep or too long. The parser refuses
nesting past `MAX_DEPTH` (128); the evaluator has its own limit,
`MAX_EVAL_DEPTH` (twice that), for trees made in code and never parsed:
past it the value is `TooDeep`, never a stack overflow.

## 4. Where formulas are entered

- **The Formula dialog** (`formula`, Tools > Formula..., §7).
- **Any value row of a dialog.** Typing `=H*2` or any text that names a
  parameter into a Length, Angle, Number or Integer row is
  `Session::set_field_formula(key, text)`. The session evaluates it (with the
  same checks as a relation, against the number the row edits when that is
  known), gives the row the value, and keeps the formula with the row: the
  front ends show the value with an f(x) mark, and `Session::set_field`
  refuses a plain value for that row (`err_field_driven`) until the formula
  is removed (`clear_field_formula`, or empty text). At OK the formulas of
  the rows become relations on the numbers of the feature the dialog wrote
  or redefined (`Cx::committed`, `fields::path_of_key`), in the same undo
  step; a row whose formula was removed leaves its number plain. Opening a
  dialog on a feature shows the formulas that drive its numbers. Cancel
  keeps the relations as they were. Text without a name is a plain value in
  display units (`2 in`, `10 mm`, `3 * 25`).
- **A sketch dimension's dialog** (double-click a dimension) works the same:
  `DimensionEdit::param_target` names the dimension. The solver always gets
  the evaluated number.
- **Settings windows of the sketch tools**: a formula only gives the row its
  value (there is no stored number to drive).
- **Session and MCP**: `add_parameter`, `set_parameter` (value or formula
  text), `set_parameter_value`, `set_formula`, `remove_formula`,
  `rename_parameter`, `delete_parameter`; each is one undo step and a journal
  step, and a refusal leaves no undo step.

## 5. Update order

`Document::apply_relations` evaluates the relations in the order of what they
read (a topological order of relations by their targets; not list order) and
writes each value into its target, writing nothing that is already so. A
sketch whose dimension changed is solved again. `Session::refresh` calls it
first, as part of the change that made it (no undo step of its own), so undo
and redo restore applied states.

The update engine then needs nothing new: the incremental update keys every
feature by its definition, so **only the features whose numbers a changed
parameter drives run again** (and what depends on them, as for any edit). A
parameter nothing reads runs nothing. In Manual update mode
(`o_update`) the values follow at once and the features they change are
marked to update, like any other definition change.

A formula that cannot be evaluated any more (a value out of a function's
range, a deleted parameter) leaves its target at the last good value and is
an **update error of the feature it drives** (`err_formula` with the formula's
error as the detail): the feature is updated as if it were absent, the tree
marks it failed and Update Diagnosis lists it, like any failed feature. A
relation on a user parameter that fails shows its error in the tree and in
`relation_errors`. Nothing panics. A cycle, a wrong dimension and an unknown
name are refused when the formula is entered, so they reach a document only
through a hand-edited file.

**Deleting.** Deleting a user parameter deletes the relations that drive or
read it. Deleting a feature deletes the relations that drive its numbers, and
with "Delete all children" those that read them; without, those are kept and
fail as broken (a missing parameter). Deleting a sketch dimension deletes the
relations on it (`prune_dimension_relations`).

## 6. Display units: the one number formatter

`units::NumberFormat` (from the options: a unit and decimals per quantity, the
decimal sign, fractions, powers of ten; `Options::number_format` for typed,
`reading_format` for computed values; [options.md](options.md), "Units") is the
only place that turns a stored value into text or text into a stored value.
Storage stays mm, radians and SI. It is used by the dialog rows and settings
windows, the value bar, sketch dimension labels, Measure readings and kept
measures (`FieldValue::reading_text_in`), the parameter rows of the tree, the
Formula dialog, the analysis results and report, and the text members of MCP
replies. MCP's numeric members stay mm and degrees (a fixed machine contract,
documented in mcp.md).

**Two ways to read a number** (`units/thousands.rs`). A typed number may have
signs between its thousands. `1,234,567`, `1,234.5` and `1.234,5` have one
meaning, and so have `12,5` and `0,125`. `1,234` has two: with the decimal
point in the settings it is 1234, with the decimal comma 1.234, and the status
line (`Session::tell_typed`; a note of `set_parameter`) says how it was read and
how the other is written. A point alone is always a decimal one, since formulas
are shown with it; with the decimal comma `1.234` is remarked on. Between the
brackets of a function a comma separates, as before. Only typed text is read so:
the formula language and what is stored have no thousands, and the journal
keeps the text as it reads in every setting.

**The decimal sign** (`units/settings.rs`, `SIGN`) is the person's own, like the
unit system beside which it is offered (Options > Units, Document Units, the menu
of the units in the status bar), and is taken neither from the document nor from
the computer. A point until it is chosen otherwise.

- *Sentences.* Notes and results of analyses write their numbers with a point and
  are stored so. The window turns them when it shows them: `Style::said`
  (`units/said.rs`) through `Session::said`, for notes, lists, tables, labels in
  the view, colour scales, charts, messages and tooltips. It turns a point only
  where it is surely that of a number; names (`Pressure.1`, `AlSi7Mg0.6`, `Plate
  2.5`), versions, bolt classes (`8.8`), material numbers (`1.4301`), files and
  formulas keep theirs. A number in doubt keeps the point as well: it is still
  read rightly, a changed name is not. The texts of the program itself (help,
  examples) stay as written.
  A number with ten digits or more after the point was computed and not typed: it is
  written with six that count (`-84.29999999999998` as `-84.3`), by `readable`
  (`kangal-base/src/numbers.rs`). That is done with whole sentences, where notes and
  refusals are kept and where any text is shown or given to a script, so an engine
  that forgets to round is no fault for the person.
- *Typed cells and rows.* A command says with `Command::takes_number` where it asks
  for a number; the session reads it there by `Style::plain_number`, before the
  command and the journal get it. So `1.234,5` means the same in a table as in a
  dialog row, and a macro has the point.
- *Programs* always read and write a point: every answer of the agent interface
  and of `openkangal-run`, the texts of this formatter too. `units::reader` notes
  who reads, `Style::has_comma` asks it, and `Workspace::for_program` writes what
  an open dialog holds again, before the answer for the program and after it for
  the person. The notes of a solution are kept with a point
  (`NumberFormat::with_point`).
- *Always a point*: files, exports, macros, plugins, and tables pasted or read from
  a file. Drawings have a sign of their own
  (`DrawingWords::comma`), since paper must not change with its reader.

`NumberFormat::parse_over(text, old)` reads what a field holds: a text equal to
the way `old` is written gives `old` back to the last bit, so rounding on
display never reaches a document.

A plain value typed into a field is read in the display units; inside a
formula a number without unit is always mm or degrees, whatever is
displayed, so a document means the same for every user.

## 7. The Formula dialog

`commands/formula.rs`, a normal command dialog drawn from its rows: Filter on
name (text), Show (All, User parameters, With a formula, or one kind), the
list of parameters (`ListRow::text`: name, value in display units, `= formula`),
and for the selected parameter its Name (editable for user parameters), its
Value (editable unless driven, then the formula's value with f(x)), its
Formula (text; empty removes it), Remove formula, Delete parameter; then New
parameter of type and New Parameter. Each change is one undo step at once;
OK and Cancel close the dialog. A refusal is said in its message row.

Keyboard: the changes apply as they are made, so **Enter applies the
field being typed in and the dialog stays** (`Command::enter_closes` is false
here; every other dialog keeps "Enter is OK"); Tab moves on and applies too;
only OK, or Esc, closes the dialog. The parameter list (`LIST_HEIGHT` in
`tool_settings.rs`) shows about ten rows before it scrolls.

A sketch dimension reaches the same formula line from its contextual menu:
right-click on the dimension offers **Definition...** (its edit
dialog, as a double-click) and **Edit formula...** (`Session::
edit_constraint_formula`: the dialog with the formula line of the Value row
open, `Cx::formula_open`). On empty sketch the menu has only Isolate.

Under More the formula has a name row (the tree's Rename on a relation opens
it), and a user parameter can be locked (`ParamLimits::locked`): it
keeps its value until it is unlocked; typing, a formula, a table or a rule that
wants another one is refused with its name.

**Equivalent Dimensions** (`know_equal`): the numbers chosen get one new user
parameter that drives them all (`Document::make_equal`). It is nothing of its own
in the file: a parameter and formulas.

**Knowledge Inspector** (`know_inspector`, `params/dependence.rs`): what a
parameter is computed from and what follows it, through formulas, tables and
rules, and what another value would change, computed on a copy. It lists values;
geometry is not rebuilt for it.

### Copied into another document (`params/carry.rs`)

The formulas on the numbers of the copied features come along, with the user
parameters they read and the formulas of those. A user parameter the other
document has by the same name and type is used instead of a second one, so the
copy follows that document's value; the status bar names it when the values
differ. A formula that reads a feature that was not copied is left out, its value
stays, and the status bar says how many.

## 8. Tree

Under the part, after the origin planes: a **Parameters** node with the user
parameters (`name = value`) and a **Relations** node with the relations
(`target = formula`), each shown only when not empty (there is no option to hide them; we show them as soon as there is something, which
is what users want once they made one). A failed relation is drawn in the
error colour with its reason as the tooltip. Double-click opens the Formula
dialog on it; the contextual menu has Edit, Rename (the Formula dialog's
Name row), Delete.

## 9. Chosen differences from the usual way

- The Formula dialog applies each change at once (one undo step each); OK
  and Cancel only close it. Apply / OK / Cancel would commit at the end.
- Parameters and Relations nodes are shown whenever they are not empty
  (no option needed).
- A dimensionless value fits any target (`k * 10` into a length is mm);
  it is neither warned of nor refused.
- Functions use lower case names (`sin`, `sqrt`) in any case; units are suffixes
  (`10mm`).
- No "Formula.N" editor of its own: a relation is edited through its target
  in the Formula dialog.
- No measure parameters and no reactions.

## 10. Extending the model

- **Other drivers.** Design tables and rules drive `ParamRef`s beside relations; a
  parameter driven by one is refused a formula (`ParamError::Driven`,
  [design-table.md](design-table.md)).
- **Plugin features** would register their parameters by giving `fields` a table for
  their kind (path, kind, dialog key, getter, setter): the `slots` match becomes a
  registry lookup, and paths and the stored form stay. Only built-in kinds exist
  ([ADR-0007](../adr/0007-plugin-boundary.md)).

## 11. Not built

- **Parameters across documents (assemblies).** `ParamRef` would gain a variant naming
  another document by its permanent id.
- Undo of a parameter change while a dialog is open on the same feature shows the
  restored value only after the next sync of the dialog.
