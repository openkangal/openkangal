# Contributing to OpenKangal

Thank you for your interest. Please read this before opening a pull request.

## First: the rights in what you add

OpenKangal has one owner of all rights. So code comes in only with the
[Contributor Assignment Agreement](docs/legal/CLA.md). Please read it before you start; it is short. In a few words:

- What you add becomes the property of the project owner, who may also sell OpenKangal under other terms.
- You may go on using your own part as you like, and it stays open to everybody under the AGPL-3.0-or-later.
- You accept by a comment in your pull request; its text stands in [clause 8](docs/legal/CLA.md#8-how-you-accept).
  Nothing is merged without it.

**Everybody may propose code, and not every proposal is taken in.** It is judged like every wish and every fault
([how](docs/rules/judging.md)). To save yourself work, open an issue first and ask whether the change fits. Reports, ideas and
small files that show a fault need no agreement and are just as welcome.

## Ground rules

- **Clean room.** Do not copy code, icons, help text or file-format internals from
  any proprietary software. Describe behaviour in your own words.
- **Dependencies.** Permissive licences only, never for core functions. `cargo deny`
  checks this ([docs/VISION.md](docs/VISION.md)).
- **No third-party GPL code.** It cannot be assigned to the project and would block dual licensing.
- **English** for code, comments, documentation and commit messages.
- **Say in your own words how something should work.** Do not attach screenshots, files or
  documentation text of other programs to issues or pull requests.

## A fault, a wish, a question

Each goes the same way, which you can follow yourself: [how it is judged](docs/rules/judging.md),
[whether it belongs in the program, a plugin or a macro](docs/rules/program-or-plugin.md), and
[what you will hear from us](docs/rules/answers.md). Two things help most: the need behind a wish
("I want to ...") and, for a fault, a small file you made yourself.

## How to work

1. Read [docs/DEVELOPING.md](docs/DEVELOPING.md) and
   [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) §3 ("front ends do not model").
2. Pick something from [docs/BACKLOG.md](docs/BACKLOG.md) or an open issue.
3. Read the page of the branch you work on in the [rules](docs/rules/README.md), and
   [what goes with what](docs/rules/fitting-together.md).
4. Follow the list "When a change is done" in [docs/DEVELOPING.md](docs/DEVELOPING.md) §8.
5. Before you push, run the checks of [docs/DEVELOPING.md](docs/DEVELOPING.md) §1
   (format, clippy with warnings as errors, tests, the snapshot tests and the
   WebAssembly build). To build and run the program: `cargo run -p kangal-app`.
6. Commit messages: `area: what was done` (`kernel`, `core`, `app`, `io`, `mcp`,
   `docs`, `ci`, `test`), imperative mood.

Every source file starts with `// SPDX-License-Identifier: AGPL-3.0-or-later`.
