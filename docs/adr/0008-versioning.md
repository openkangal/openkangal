# ADR-0008: Version numbers and release names

- **Status:** Accepted by the owner (2026-11-18), before the first release.
- **Changed by the owner (2026-12-27):** the file formats begin anew at version 1
  with the name OpenKangal, and a program reads its own format version and no
  other.
- **Changed by the owner (2026-12-28):** the first release is `v0.1.1`, one number
  serves tools and people, and its places mean what the table says. The second
  name of the form "V0 R2 SP1" is given up.
- **Added by the owner (2026-12-31):** the rules that keep the past working hold
  from the first stable version, `v1.0.0`, on. See "Before and after 1.0.0".

## Context

Tools (Cargo, GitHub releases, package managers) expect a version of three
numbers. People have to see from it at a glance how much has changed.

## Decision

A version is `v<first>.<middle>.<last>`.

| Place | Raised when | Example |
|---|---|---|
| **last** | Repairs between releases and small features. A file of the version before opens as it is. | `v0.1.1` to `v0.1.2` |
| **middle** | A new field of work or a large group of features; also every change of a file format or of the interface for plugins and agents. The last number begins at 0 again. | `v0.1.4` to `v0.2.0` |
| **first** | A great change of the whole program. The owner decides it; `v1.0.0` says that the program is ready for daily work. The others begin at 0 again. | `v0.9.2` to `v1.0.0` |

- When in doubt between two places, the higher one is raised.
- The program, its packages, the git tag, the website and the changelog all show
  the same number: `OpenKangal 0.1.1`, tag `v0.1.1`. The workspace version in
  `Cargo.toml` is its only source; every crate takes it from there.
- A trial version before a release has the ending `-rc.1`, shown as
  `OpenKangal 0.2.0 (rc 1)`.
- **The first release is `v0.1.1`.**
- The **file format number** is its own counter,
  raised by any change of the stored document; the middle number of the version
  rises with it. The About window and the document properties show
  both.
- One function in the core formats the display name from the Cargo version, so
  the window title, the About window, MCP `get_state` and bug reports agree.

## Before and after 1.0.0

Before `v1.0.0` a new version may refuse files of an earlier one, and commands, keys
and functions may change or go. It is told on top of the changelog and the release
notes, with what to do; an old file is refused in clear words and never written over.
From `v1.0.0` on, files stay readable, nothing vanishes without notice one version
before, and the format of plugins and the interface for agents are kept in the same
way ([updates](../rules/updates.md)).

**What makes a version stable** (*proposed; the owner has not decided on these points*):

1. The files of the two versions before it open in it with the same shape and numbers,
   through steps from format to format, and a test holds it.
2. For three months no public version had an open fault of weight 1: a crash, lost work,
   a wrong number.
3. Every everyday job of the [list](../rules/people.md#3-what-only-a-person-can-judge) was finished by a
   person who did not write it, without help.
4. Over the last two versions no command, key of a dialog or function for plugins and
   agents went or changed its meaning (the list of what agents see shows it).

## Consequences

- The changelog has one section for each version.
- A repair that needs another file format waits for the next middle number.
- The website is told of each release (its newest version, a notice for a security
  fault), so that every program out there learns of it.
- Tags, releases and merges to `main` are still made only after the owner
  says so.
