# The analysis report

`crates/kangal-report` turns what the layers of an analysis say into one HTML page, the same content as
Markdown, and tables as CSV. It knows no document, no mesh and no kind of study.

## Content

A `Report` has a head (`ReportInfo`) and `Section`s. Each layer of an analysis gives its own section
or sections, with a permanent id and a `SectionKind`; several studies give several sections of one
kind. A section is a list of `Block`s: heading, text, list, key values, table, line chart, bar chart,
picture, colour scale, note.

- Project, author and date are optional and never filled in by the writer.
- Numbers are given in the units named at `Quantity` (mm, N, MPa, N·mm, s, K, kg, kg/m³, W) and shown
  in the one `UnitSystem` of the settings. A unit it does not know (`Quantity::Other`) is shown as it
  is and not converted.
- `Value::Computed` shows the chosen significant digits, zeros included. `Value::Given` shows what the
  user typed. `Value::Missing` shows a dash, never zero.
- `Value::Written` is a number the caller wrote in the units and decimals of its user; the labels of a
  `ColourScale` can be written the same way. `Picture::labels` stand on the picture as text.
- A column with a quantity names the unit in its head; a cell of another quantity is refused.

## Settings

`Settings` belong to the user: unit system, digits (2 to 9), order, sections left out, contents list,
sections on new pages. Order and leaving out name a section by its id or by the key of its kind;
names that fit nothing are ignored, so one setting serves many studies.

A shortened report says so: the head lists the sections left out. Warnings are gathered from all
sections, also from those left out, and listed under Warnings, the worst first. The head keeps their
number even when that section is left out too.

## How far to trust this

The last section of an analysis (`analysis_report/trust.rs`) has one line for each
check, with what it said: error of the mesh, several meshes, balance, false peaks,
peaks tried on finer meshes, hand calculation, values of the material, what the kind
of study leaves out, and the version of the program. A line repeats a check that ran;
one that did not run says "not checked". Nothing is judged there anew.

The conclusion names what the yield strength behind the safety factor is worth: stated
by a standard, measured, typed, typical, estimated or an example, at the temperature it
is taken at. The worst of the materials decides the words. The factor itself does not
change; an estimate or an example makes a note of the conclusion a warning.

## Writers

`outline.rs` chooses, orders and numbers once for all writers, so Figure 3 is the same picture in HTML,
Markdown (`figures/figure-3.svg`) and CSV (`figure-3.csv`).

- **HTML**: one file, no scripts, pictures as data addresses, a content policy that forbids every
  request. Print rules: A4, page numbers, table heads repeated, no figure or row cut in two. Page
  numbers in the margin need a browser that knows margin boxes.
- **CSV**: comma, decimal point, ten digits, UTF-8 without a mark. The values behind charts are
  written too. A text that a spreadsheet would run as a formula gets a quote mark in front.
- The same report and settings give the same bytes.

## Charts

SVG with its own attributes, so a chart is also a file by itself. Ticks are whole multiples of 1, 2,
2.5 or 5 times a power of ten; large and small ranges move a common power into the axis title. Zero
joins a line chart when it is about as near as the data is wide, and bars always start there. A range
below a millionth of its values is drawn as a constant. Logarithmic axes span whole decades.

Series take eight colours in a fixed order and differ by mark as well; a ninth is refused. Bars lie
down when their names do not fit below them; `bins()` marks a histogram, whose labels may be thinned.
The caller gives the colours of a `ColourScale`, so that strip and picture agree.

## Refusals

`ReportError` names the section, the block and the reason: a number that is not finite, a row of the
wrong length, a wrong quantity, an empty chart, too many series or bars, a value on a logarithmic axis
that is not above zero, a file that is neither PNG nor JPEG.

## Example

`cargo test -p kangal-report write_example -- --ignored` writes a bracket's report to
`target/report-example`.
