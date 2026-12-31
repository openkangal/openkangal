# Work with several studies

Comparing two studies, keeping studies as a template with a small form, and reports that are written by themselves. Code:
`kangal-model/src/analysis/study_template.rs` (the template), `kangal-cmd-analysis/src/study_compare.rs` (what differs),
`leaf_words.rs` (single values in words), `commands/study_projects/` (the three windows), `analysis_report/by_itself.rs` and
`kangal-core/src/workspace_report.rs` (the report).

## Compare Studies

* **What is compared** is what a study is computed from: kind and settings, tables, the lines of a list, refinement, material,
  mesh, restraints, loads, and what comes from other studies. Names, places on the map, sensors, results and runs do not count.
* **Restraints and loads** belong together when they are of the same sort and have the same name and faces; then the same faces;
  then the next of the sort. So a copy of a study under other names has no difference.
* **Words first, places after.** Values are told in the words of the report. Whatever those do not tell apart is told by its
  place in the file (`leaves`), and two values that look alike with the decimals chosen are written out. A difference is not left
  out in silence. Two kinds of study are told apart as such; their settings are not held against each other.
* **Equal** are numbers within 1e-12 of the larger one: a file written and read again is the same model.
* **Results** stand below: every single number both kinds give, the difference, and what part of the larger it is; only where both
  are up to date.
* Both studies are of one analysis. Two files are not compared: faces and bodies of two documents have nothing to be matched by.

## Templates

* **A copy.** `Analysis::templates` holds each with a chain of its own: the studies, their meshes, materials and named faces, with
  ids of their own and without solutions. A change of the studies does not touch it. Stored as an optional member of version 1.
* **What goes in.** The chosen studies and all whose results go into them. Connections of bodies stay out: they belong to the
  analysis, not to a study.
* **The form** asks for values by their place in a setting, restraint, load or mesh (`Asked`), the same places a design graph uses,
  so a kind of study made later can be asked for without anything here. A file whose template asks for something that is not there
  is refused.
* **Limits.** A value can have a least and a most. What is outside is refused, not clipped, and the value as it was is within.
* **Making the studies** (`Analysis::bring`) gives everything new ids, leads the links to the new ones, and gives them meshes of
  their own, so that a change of one study does not change another. Materials and named faces that are there already are used.
* **Faces.** On the same part or product (its permanent id) the conditions stand on the same faces. On another one they come
  without, and the window says so; the names of what waits for faces are in the note. Local sizes on faces are left out and named.
* **Names.** Restraints and loads get new names, except in a study whose lines another one takes by name.
* **Known answer.** Untouched, the form gives the number of the study to the last digit: a value left as it is shown is not read
  back from its text.
* A template goes to others in an analysis file of its own (Save to File, From File). There is no other format.

## Reports by themselves

* **A switch in Report,** `ReportSetup::by_itself`, off unless set. The report has the sections, title and target set there and is
  about all studies.
* **When.** After Compute, and after the last study of an analysis in the run list is over (`Work::all_done`). A chain in the list
  gives one report, not one for each study.
* **Where.** Beside the analysis, `<name> report.html`, over the one before. The place comes from the program alone: a file from
  somebody else cannot name one. An analysis without a file gets it with its first save.
* **Who writes it.** The front ends, as every file (`FileRequest::WriteFiles`): the window in the next frame, the server with the
  next call, `openkangal-run` when it is told to save. Without `--save` that program writes only what it was asked for, so
  `--report FILE` stays the way to a report without touching the folder.

## Left out

* **A foreign program as a step.** A program named in a file would be started on the machine of whoever opens it. It needs a list of
  allowed programs that neither a file nor a script nor an assistant can change, and a window that asks the person each time a new
  one is named. Until that is decided, a macro or a plugin with its consent does the exchange by files.
* **A spreadsheet as a step** is the same question where the spreadsheet program computes. Tables without it are there: design
  tables and the table of `openkangal-run`.
