# Exchanged models

Models of other programs in ours and ours in others, by the open standard for the exchange of models (FMI 2.0 and 3.0). A package is
a zip with a description in XML and a library with C functions. Crate `kangal-packed`; as a block among others it runs in a
[block diagram](block-diagrams.md).

| Part | File |
|---|---|
| Package: list, checks, contents, writing | `archive.rs`, `package.rs` |
| Description of both versions in one form | `description/` |
| Units as powers of the base units | `units.rs` |
| Several models in step | `together.rs` |
| One model by itself | `alone.rs` |
| Loading and calling a library | `library/` |
| The process it runs in | `worker.rs` |
| A model of ours given out | `giving/`, `kangal-given-out`, command `ana_give_out` |
| From a command line | `kangal-run/src/packed.rs` |

## Reading

The list of files is looked through before anything is unpacked. Refused are names that leave the folder, links, encrypted or
split files, two names that differ only in capitals, more than 2 GB, and more than 200 times the packed size (above 16 MB). Definitions
of a document type in the XML are refused, so nothing outside the file is read. What a description leaves out has the value the
standard gives it. The structure counts variables by place in 2.0 and by reference in 3.0; ours are places from 0. A missing list of
dependencies means all, an empty one none.

## Permission

A library is foreign code. It is run only when a person allowed the file by its SHA-256. The worker reads the file again and unpacks just
the bytes it has checked. The permission is not in any document, or a document sent by mail would bring its own. On the command
line it is typed for every run and kept nowhere. `--allow` counts for the models in the block diagrams of an analysis too; the window
and the agent interface cannot give it, so there a diagram with a packed model is refused with the hash to allow.

The worker (`docs/design/simulation-jobs.md`) guards the documents against a crash, **not** the person against a hostile file: it has all
the person's rights. `RunPackage` refuses to run in the program itself. A model that does not come back from a call within 60 s ends its
process. A library that writes to the standard output disturbs the messages of the worker; the run then ends with an error, not
with wrong numbers.

## Running

Order of the calls: values of the start, initialization, then inputs, step, outputs. Times come from the count of steps. In 3.0 the model is asked
to deal with its events itself. 2.0 says with a discarded step that it wants the end. The logger of 2.0 takes any number of arguments, which
Rust cannot read, so lines are written down without their numbers.

`together.rs` knows no packages, only something that goes on by a step:

| Way | Error with the step |
|---|---|
| at once: all from the start of the step | first order |
| in turn: each hears those before it | first order |
| repeated, inputs straight over the step (or their middle) | second order; all must be able to go back |

Tested with two stores of heat that solve their own part exactly.

## Among other blocks

The block Packed Model has the file, the names of its inputs and outputs, values for its parameters and the time between two exchanges.
The diagram goes on by its own steps and stops at each exchange: what the model gives stands still until the next one, and it hears its
inputs with one exchange of delay. A loop through a model is therefore never solved at one moment; a shorter time between exchanges
makes the delay small. The whole diagram runs in the worker (`RunDiagram`).

## Giving out

Give Out a Model writes a Fast Warmth study ([fast-models.md](fast-models.md)) as a package of 2.0 or 3.0. Nothing is compiled where the
person works: the crate `kangal-given-out` is built in advance as a library, once for each system, and goes into the package unchanged. The data
beside it, `resources/model.json`, says which model it is. The token of the description is the SHA-256 of that data; the library
compares it at the start and gives no model when it differs.

| Value | Unit | |
|---|---|---|
| `power` | W | input, from 0 to the largest power it is given out for (preset: that of the learned run) |
| `start` | K | parameter |
| `rise`, `temperature` | K | outputs, of the warmest place |

Each term of the network nears the held power by `1 - exp(-H/tau)`, so a step is exact and stable at any length. The state is a list of numbers and can be
kept and written down. The description carries the sentences of the study: the told error, what was held fixed, what is a guess.
Refused is a study that is out of date, whose told error is above the one allowed, or whose power is not known (then the resistances belong to
the run and not to a watt).

**Which systems.** The program looks beside itself for `given-out/<system>/` with the names of 3.0, takes only libraries that hold the mark of
this form of the data, and says in the dialog which there are. With none, as in a browser, it says so and writes nothing. While the program is
developed the compiler's own library for this computer is found. Building one for each system belongs to a release
([RELEASING.md](../RELEASING.md)).

**Rights.** The library stays AGPL-3.0-or-later with an additional permission (section 7) for this one crate: what it is given out with is not covered
by that licence because of it. The notice stands at the head of every file of the crate and is no licence file of the repository. Every package
has it in `documentation/licenses/`, with the address of the source for that version, the text of the licence, the notice of the
language's standard library, and whatever lies in `given-out/notices/`. The permission reaches only files that carry the notice, so the crate draws in nothing; a
test walks the lock file and fails when it draws in a crate of ours without the notice, or one from elsewhere whose free terms do
not stand beside it.

* **The wording of the notice is a draft. A person who knows licences has to look at it before the release.** It then changes in `notice.rs` and at every
  head at once; the test holds them together.
* Whoever besides the owner writes code in these files has to agree to the permission.

Known answer: resistances 1, 2, 3 K/W with 0.1, 1, 10 s rise by 2.549683 K after 1 s of 1 W; read back and run by its own library with
exchanges of 1, 0.1 and 0.037 s, to 1e-12.

## Waits

* Other models of ours given out: whole fields, reduced matrices, tables, block diagrams. The engine of the diagrams stands on crates without the notice.

* Loops through several models solved at each moment, and the time between exchanges chosen by the energy at the joints.
* Models that give only slopes: they need the time engine with its search for events.
* Shorter steps by itself when a model does not take one; lists, texts and bytes; 3.0 with events told outside.
* A command in the window with a permission that is kept on this computer.
