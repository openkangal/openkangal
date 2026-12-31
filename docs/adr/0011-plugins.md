# ADR-0011: Plugins are scripts; compiled ones will be WebAssembly components

- **Status:** Accepted (2026-12-26). The first part is built, the second is a
  decision on the boundary only.

## Context

ADR-0007 left the plugin interface open. A plugin must not take the program down,
damage a document or do what its user did not allow, and should run on every
system, in a browser too. Most plugins people write are short.

## Decision

1. **A plugin is a folder** with a description, `plugin.json`, and scripts in the
   language of macros ([ADR-0010](0010-scripts.md)). The description says what it
   adds and what it may do. Nothing in it is run by reading it.
2. **It makes what the program knows.** A command of a plugin takes the steps a
   user would, so a document has ordinary features and opens without the plugin.
   There is no feature kind of a plugin yet; what one needs is in ADR-0007.
3. **No native libraries are loaded**, now or later.
4. **Compiled plugins, when they come, are WebAssembly components** behind the
   same functions and the same permissions as scripts.

## The two ways for compiled plugins

| | WebAssembly component | Process that speaks the agents' protocol |
|---|---|---|
| Reach | only what it is handed | all its user's files and the network; only the system could hold it back |
| Crash | a trap, the call fails | the process ends, the call fails |
| Endless loop | stopped by a limit on work | ended after a time |
| Systems | one file for all; a browser too | one build for each; none in a browser |
| Speed of a call | in the same process, data is copied | a message for each call |
| Languages | those that compile to components | any |
| Cost for us | a runtime as a dependency, a description of the interface | small: the protocol exists |

A process cannot keep the promise "it does only what you allowed", and does not
run in a browser. It stays the way for programs a user starts on their own, such
as agents: they are not plugins.

The runtime is chosen when the work begins. It must be under a permissive licence
and in pure Rust; `wasmi` (MIT or Apache-2.0) is such a one for plain modules, and
whether it carries components then has to be looked at. The description of the
interface has a version like that of `plugin.json`; a newer program keeps running
older versions.

## Consequences

- Everything a script lacks is a function to add to the script language first; a
  compiled plugin then has it too.
- Heavy computing in a plugin waits for components.
