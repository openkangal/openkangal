# Computing in a process of its own

Crate: `kangal-simjob`. It knows nothing of what is computed: no analysis, no
document, no geometry. Desktop only for the process; in the browser the same
calls run the job in place.

## Why a process

A thread cannot be ended, and its lack of memory, stack overflow or fault in a
native library ends the whole program with the user's design. A process can be
ended at any moment and gives all its memory back.

## Parts

| Part | File |
|---|---|
| `Job`: name, `encode`, `decode`, `run(watch)`, the same pair for the output | `job.rs` |
| `Watch`: stage, fraction, log line, "should I stop"; `stop_asked()` is the plain function a mesher takes | `watch.rs` |
| `Runner`, `Handle`, `run_in_place`; one job at a time, the others wait in order | `runner.rs`, `shared.rs` |
| `Encoder`, `Decoder` | `codec.rs` |
| `JobError { kind, detail, stage, log }`; `ErrorKind::key()` is a text key | `error.rs` |
| Program's side, worker's side, messages, job folder, meaning of an exit | `process/` |
| `Room`: a worker for others, closed in by the system ([other-computers.md](other-computers.md#the-closed-room)) | `process/room/`, `process/started.rs` |
| `HeatedRod`, the example, with a closed form | `example.rs` |

## Using it

```rust
// The first lines of main, before the log and the window:
let jobs = Registry::new().with::<StaticJob>();
if let Some(code) = kangal_simjob::serve_if_asked(&jobs) {
    return code;
}
// Later, anywhere:
let runner = Runner::new(Launch::usual());
let handle = runner.submit(job);           // poll: snapshot(), take(), cancel()
let result = runner.run(job, &mut follow); // or wait; follow answers "go on?"
```

`run` calls `follow` on the calling thread at least every 50 ms, so it fits
under a long operation that has its own progress and Cancel. Dropping a handle
cancels its job; dropping the runner ends the worker.

A job must not print to the standard output: it carries the messages, and a
foreign line there is a protocol error. The standard error becomes log lines.
A failure the caller wants to match in code belongs in the job's `Output` as a
`Result`; `JobFailure::Refused` carries a text only.

## The conversation

The worker is the same program with `--kangal-job-worker FOLDER`. On Linux it is
started from the running image, so an update of the file does no harm;
elsewhere the greeting compares the versions.

A message has a header of 16 bytes (mark `OXJB`, protocol version u16, kind
u16, body length u64, little endian) and a body.

| From the program | From the worker |
|---|---|
| Start (job name, input), Cancel | Hello (version), Stage, Fraction, Log, then one of Done (output), Stopped, Refused, Panicked, Unfit, Files |

Limits: a body 4 MiB and 64 KiB, a log line 2,000 bytes, the text of a failure
16 KiB, 200 log lines kept, a file 64 GiB. An input or output above 4 MiB
is a file in the job's folder; the message then holds only its length, never a
path. Lengths are checked before anything is allocated.

## Ends

| What happens | Result |
|---|---|
| Cancel | asked politely; after 3 s the process is ended; always `Cancelled` |
| Panic | `Crashed` with its text; its place is in the log |
| Abort, fault, `exit` | `Crashed` with the code or signal |
| Allocation failed; ended by the system (signal 9) | `OutOfMemory` |
| Foreign output, wrong version, unknown job, no greeting in 30 s | `Protocol` |
| The program closes or is ended | its end of the worker's standard input closes; the worker removes the job's folder and ends, wherever the job is |

Only the process the runner started is ended, through its own handle, never by
a number. The job's folder (`kangal-job-<pid>-<random>`, open to the user
only) is removed at every end. If program and worker are both ended from
outside, the next runner removes the folder once it is 30 days old. Only the
two known files are deleted, and the folder only when it is empty.

On Windows the worker runs below normal priority and without a console. The
standard library offers no priority elsewhere.

## A study in the worker

Code: `kangal-cmd-analysis/src/apart/` (`mod.rs` which studies and what an end means, `job.rs` what crosses, `work.rs` the worker's side),
`kangal-core/src/analysis_source_bytes.rs`, `kangal-model/src/kept_geometry/shapes.rs`, `kangal-analysis/src/meshed_bytes.rs`.

**The border is the study, not the solver.** The worker gets the analysis and the part and does the usual run (`analysis_run.rs`,
`compute_here`) of one study: meshing, solution, stresses, numbers, reasons in words. Cutting at the case of `kangal-analysis` instead
would need a format for each kind of case and result, and would leave the mesher, which can fail as well, in the program. As it is,
every kind of study goes over without a line of its own, a new one too. Each study is a job of its own: a crash costs
one study, and a run may have studies in workers and in the program.

| There | How |
|---|---|
| the analysis with this study alone, without solutions | JSON, as in the file |
| the part: its solids with names and display mesh, where each comes from, materials, fingerprints; plies, mechanisms, axis systems, other designs, what is missing in a product | `Source::to_bytes`; geometry as in `.kgeom`, the rest as JSON |
| the solutions and fields of the studies it goes on from | the analysis; `analysis_results::encode_whole` |
| the settings as they count now, the administrator's too: language, units, limits of threads and memory | `Options::to_whole_json` |
| the meshes the study can use again, by their stamps | `Meshed::to_bytes` |
| the stamp of the study | the worker works it out anew from what it got; another one means that something was left behind, and it refuses |

| Back | How |
|---|---|
| the solution, or why there is none, in words, and whether only a limit ended it | JSON |
| the fields | `analysis_results::encode_whole`: the results file with 64-bit numbers, so nothing is rounded |
| the meshes that were made, and those a refinement ended with | `Meshed::to_bytes` |

Everything a `Source` holds is carried, whatever the kind reads of it. `Source::to_bytes` takes the source apart field by field, so a
field that is added does not compile until it is carried. The laws of a mechanism go over as text and are read anew there. The
worker has the plugins of the user, since a design may contain their blocks: `serve_if_asked` takes what a program does at its
start that a computation can depend on.

* **Progress.** The worker computes on a thread with a `Progress` of its own and looks at it every 20 ms; the stage goes over, and
  the program sets it in its own progress behind the stages of the studies before.
* **Cancel.** The program's Cancel is asked every 50 ms, goes over, and is the Cancel of the worker's `Progress`: the solvers stop
  as they do in the program. If they do not within 3 s, the process is ended.
* **What an end means.** A crash or a lack of memory fails the study in words, and it is *not* tried again in the program, which it
  would take along. No worker, a folder that cannot be written, an answer that is not understood or a refusal: the study is computed
  in the program, as without a worker, and the log says why.
* **Browser.** There are no processes: `apart` is not compiled there, and every study is computed in place. So it is in a program
  that never called `kangal_commands::serve_if_asked` (tests, libraries).
* **Setting.** Tools > Options > Analysis > Compute beside the program (`computing_apart`), on by default.

**Which kinds.** All, but those worked out from numbers alone (`Basis::Numbers`). What starting a process and copying cost a small study is not measured, so there is no size below which a
study stays in the program.

**Is it the same?** `tests/common/border.rs` of `kangal-commands` watches every study a test computes, sends the same job through its
bytes and compares solution and fields. `OPENKANGAL_TEST_APART=1` does so for a whole test program, so a new kind is covered by
its own session test.

## Not here

Several jobs at once in one `Runner`: the [run list](run-list.md) has one for each study that runs. A job that goes on after the program closed. A job on another
computer goes by the same encoding through `Launch::Elsewhere` ([other-computers](other-computers.md)). In the
browser `submit` runs the job before it returns, and Cancel reaches it only
through `follow`, when the job reports something.
