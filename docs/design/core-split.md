# The core in several crates

The session, the document model and the file readers are separate crates. As one crate
they would be the slowest package of every build, with everything above waiting. This note
says why one large crate is slow, how the code is cut, and where new code goes.

## Why one large crate is slow

Measured on one crate of 177,000 lines in a development build (optimisation level 1). Other
builds ran beside it, so the seconds compare the parts and are not absolute.

| Part of the compiler's work | Seconds | Threads |
|---|---|---|
| Expanding macros (nearly all: the derives of serde) | 39 | one |
| Resolving names, checking types | 54 | one |
| Checking borrows | 75 | one |
| Metadata, with the optimisation of what may be inlined | 103 | one |
| Collecting the instances of generic code, dividing them | 83 | one |
| Handing the code to the code generator | 159 | one |
| The code generator | 295 | several, beside the line above |

- Two thirds of the time runs on **one thread**. More processors do not help
  one large crate; several crates side by side do.
- 28 % of the generated code was serde (stored types, each read from text,
  from a JSON value and through a flattened field), about 10 % vectors, 8 %
  slices. No single module stood out: the largest was 3 % of the lines.
- Derive macros run as **unoptimised** programs unless told otherwise: that is
  the default of cargo, in a release too. The workspace optimises them
  (`[profile.dev.build-override]` in `Cargo.toml`).

Edges against the grain that tie modules into one cycle are mostly small: a number
format kept with the commands, a constant, a function that takes a whole command
context to read the document from it.

## The crates

```
kangal-geom → kangal-kernel ─┬─ kangal-exchange ─┬─ kangal-drafting ─┐
                       ├─ kangal-sketch ───┴────────────────┼─ kangal-model → kangal-core → kangal-cmd-* → ...
kangal-base ──────────────┴─────────────────────────────────┘
```

The model also stands on the engine crates (analysis, layups, Artisan and others); the
full list is in [../ARCHITECTURE.md](../ARCHITECTURE.md#8-layout).

| Crate | Holds | Knows nothing of |
|---|---|---|
| `kangal-base` | texts by key, platform (clock, entropy), progress of long operations, how numbers are written, shared values | documents, geometry operations |
| `kangal-exchange` | files of other programs: STEP, IGES, STL, 3MF, OBJ, DXF, PDF, SVG | documents |
| `kangal-sketch` | elements and constraints of a sketch, solving, curves of the plane; names of geometry (`naming`, `refs`), what is picked | documents, planes in space |
| `kangal-drafting` | sheets, views, dimensions, annotations, symbols of drafting, what a view makes of 3D dimensions | documents, files |
| `kangal-model` | the document: features, parameters, products, analyses, drawings with their files; the update | sessions, commands, options, the registry |
| `kangal-core` | session, workspace, commands' trait and context, registry, ribbon, options, journal, recovery, diagnostics | commands by type |

## How it stays apart

- **Paths are passed on.** `kangal-core` passes on `kangal_model::*`, the model passes on
  the crates below, so `kangal_core::sketch::Sketch` works. Where a layer
  adds to a module of a lower one (`import`, `export`, `units`, `intern`,
  `asm_constraint`, `drawing`), it has a module of that name which passes the
  lower one on and adds its own.
- **`command::ModelCx`** is what the model reads of a command's context: the
  document, its build, the sketch being edited, the product's constraints.
  `Cx` implements it, so `wireframe::accepts(cx, item)` can be called with either. A
  function that changes the context belongs into `kangal-core`
  (`asm_update.rs`).
- **Texts** are looked up through a function the registry hands to
  `kangal_base::i18n` when the commands are installed.
- **The kernel fingerprint** of kept geometry (`kangal-model/build.rs`) covers
  the lower crates that make geometry.

Where does new code go? Data of a document, or anything computed from one:
`kangal-model`. Anything that needs the selection, the options or the running
command: `kangal-core`. A reader, writer or solver that needs no document: the
crate below that holds its like.

## What the split gains

A check from nothing costs about what one crate costs. The gain is that a change stays
below or above the model, and that the crates below it run side by side: after a change in
an exchange file `cargo check -p kangal-core` costs about half the processor time of the single
crate. `kangal-model` is still the largest part of the work, and whatever changes in it is paid
by everything above it.

## Further cuts

Not made; candidates if the model gets too slow to build.

- **Analysis document** (`analysis/`) can go beside `kangal-drafting`: only `file.rs` and the
  checks name `Document`.
- **Format description** (`format/`, `*_format.rs`) can stand above the model: only its
  tests and the front ends read it.
- **The rest of the model** is one cycle: a feature kind holds the data of
  every feature, and the data stand in the file that builds it. Parting the
  two means a data file and a build file per family of features.
- **Reading JSON** is generated twice, from text and from a value. Documents
  are read from a value; what is read from text (journal steps, the
  clipboard, stored references) could go through a value too.
