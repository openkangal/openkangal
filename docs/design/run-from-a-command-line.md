# Computing a file from a command line

`openkangal-run FILE [options]`, crate `kangal-run`. The options stand in `arguments.rs` (`usage`) and in the
[guide](../guide/command-line.md).

It is a front end like the window: it opens the file by the tools of the agent interface (`open_file`, `save_file`), so the documents an
analysis is made of are found the same way; sets parameters by `Workspace::set_parameters`; computes through the
[run list](run-list.md); and takes the report from the command Report. It decides nothing of its own. What it lacks is added to the
session, not here.

* **A packed model** (`.fmu`) goes through `packed.rs` instead: see [exchanged models](exchanged-models.md).
* **Files stay as they are** unless `--save` is given. Then what `--set` changed is saved too, the analysis last: saved alone it would
  tell results of a part that is nowhere.
* **All inputs of a document are set at once** and checked together. One that is refused, or with which a feature cannot be made,
  ends the run before anything is computed.
* **A name in several documents** is refused, with the ways to write it (`Bracket/Wall`).
* **Codes** (`code.rs`): 0 all is computed, 1 a study failed or lacks something, 2 arguments, 3 the file or an input, 4 a file could
  not be written. A number never gets another meaning.
* **Numbers.** JSON and the table have every digit in the units of the usual options (mm, N, MPa); the text is rounded. The options of
  the user are not read: a file gives the same on every computer.
* **Standard output** has the answer alone; what happens on the way goes to the standard error, `--quiet` leaves it out.
* **Being ended from outside** ends the workers too: their standard input closes.
