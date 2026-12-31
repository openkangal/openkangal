# Documentation

## Using the program

| Document | Content |
|---|---|
| [Guide](guide/README.md) | What do you want to do? The [first part](guide/start.md) in ten minutes |
| [Tool reference](TOOLS.md) | Every command: what it does, steps, values, limits (generated; F2 in the program) |
| [Macros](guide/macros.md), [plugins](guide/plugins.md) | Automating the program and adding commands; [examples](examples/) |
| [For agents and scripts](guide/agents.md) | Driving the program without a mouse, with eighteen recipes; the [protocol](design/mcp.md) |
| [Known faults](KNOWN-FAULTS.md) | What goes wrong today, how bad it is, and what to do meanwhile |
| [Verification](verification.md) | Problems with known answers and the errors of the program (generated) |
| [Changelog](../CHANGELOG.md) | What each release holds |
| [Release notes of 0.1.1](release-notes-0.1.1.md) | One page for somebody who has never heard of the program |

## File formats

| Format | Schema |
|---|---|
| [.kpart](format/kpart.md), parts | [JSON Schema](format/kpart.schema.json) |
| [.kproduct](format/kproduct.md), assemblies | [JSON Schema](format/kproduct.schema.json) |
| [.kdraw](format/kdraw.md), drawings | [JSON Schema](format/kdraw.schema.json) |
| [.kanalysis](format/kanalysis.md), analyses | [JSON Schema](format/kanalysis.schema.json) |
| [.kgraph](format/kgraph.md), design graphs | [JSON Schema](format/kgraph.schema.json) |
| [.kgeom](format/kgeom.md), kept geometry; [.kresults](format/kresults.md), kept results | |

## Developing it

| Document | Content |
|---|---|
| [Start here](../AGENTS.md) | One page: where things are, what to read for which task |
| [How we work](rules/README.md) | The rules as a tree: [judging what arrives](rules/judging.md), [program or plugin](rules/program-or-plugin.md), [fit for people](rules/people.md), [lessons](rules/lessons.md) |
| [Vision](VISION.md) | The goal, licence and ownership rules, design principles |
| [Architecture](ARCHITECTURE.md) | Layers, the command model, the document model, the crates |
| [Developer guide](DEVELOPING.md) | Building, testing, a map of the code, recipes for extending it |
| [Layer patterns](patterns/README.md) | The fixed shape of code in each layer |
| [Design notes](design/README.md) | How each part works and why, by subject |
| [Decision records](adr/) | Decisions that are expensive to reverse |
| [Work package brief](AGENT_BRIEF.md) | The rules in short, for one piece of work |
| [Releasing](RELEASING.md) | The release checklist |
| [Contributor agreement](legal/CLA.md) | Who holds the rights in code that is added, and how to accept it |

## What comes next

| Document | Content |
|---|---|
| [Roadmap](ROADMAP.md) | Where the program stands and where it goes |
| [Backlog](BACKLOG.md) | What is open, by subject, most valuable first |

A file that moves needs its readers changed with it: tests check the notes named in the
tool library, and code comments cite documents by path.
