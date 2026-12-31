# The run list

Studies are computed beside the work, in an order the user sets. Code: `kangal-core/src/runs/` (the list and its texts),
`kangal-core/src/workspace_runs.rs` (carries it on), `kangal-cmd-analysis/src/apart/listed.rs` (a study as a row),
`commands/run_list.rs` (the window).

## One list for all documents

`Cx::runs` is the same list in every open document. It is not saved: it is about processes, which end with the program. A row
knows its document by the permanent id and its study by the id, and holds a `Work`: may it begin, begin, look, stop, finish.
The core knows nothing of studies; anything else that computes for long can become a row by the same trait.

## Who carries it on

`Workspace::follow_runs` takes what is over, puts it into its document and begins what is next. The front ends call it: the window
at the end of a frame, every 250 ms while something runs (`run_list_ui.rs`), the server between two calls, every 100 ms
(`Server::attend`), `openkangal-run` in its loop. `runs_go` says whether there is anything to carry on.

## Rules

* **The state counts at the start.** A row takes the analysis as it is when its turn comes, so a change while it waits is computed.
  The solution gets the stamp of that moment; a change while it runs leaves it out of date, by the usual comparison.
* **What goes into a study comes first,** wherever it stands. Such a row waits by name; if what it waits for failed, it fails with
  the reason the study map gives.
* **Parts.** With n at once each gets a n-th of the threads and of the memory. A study that ends on a limit is computed once more,
  alone and with all of it. The number of threads changes no result.
* **An open window keeps its copy** of the analysis and writes it back with OK. A result that comes meanwhile waits until it is
  closed; only the window of the list itself does not count.
* **A failure** is stored with the study, as Compute does, and the next one begins, unless "Go on after a failure" is off: then
  the list is held.
* **Stop** ends the process, which gives its memory back at once. **Hold back** is for a row that waits; a process is not suspended,
  since it would keep its memory.
* **The longest time**, when one is set, stops a row and says so.
* **Undo.** Each study that comes in is one step.
* **At the end of a document's rows** `Work::all_done` is called once: the report by itself is made there
  ([Work with several studies](study-projects.md)).
* A document that is closed takes its rows with it: they fail in words, and the process is ended.

## On another computer

A row can go to another computer (`Run::on`, [other-computers](other-computers.md)): the person chooses it in the list. It takes no
place among those at the same time here, and one at a time goes to each other computer. `Ended::Here` brings it back with the
reason, which stays in its state.

## Without processes

In the browser, and with Compute beside the program off, a row is computed in place: in the browser one after the other while the
page stands still, else on a thread, which Stop asks to end.

## Not here

Designs of a parameter study as rows of their own; a list that outlives the program.
