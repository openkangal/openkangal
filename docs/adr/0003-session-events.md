# ADR-0003: Front ends report events to a Session

- **Status:** Accepted (2026-11-15)
- **Context:** In an earlier attempt, dialogs, sketch tools and toolbars were coded by
  hand in the GUI. The result looked like a CAD program and did not behave like one, and each
  new command needed new GUI code.
- **Decision:** All interaction logic lives in `kangal-core`. A front end reports events
  to `Session` (`run`, `click`, `activate`, `point`, `hover`, `set_field`, `ok`,
  `cancel`) and renders the state it exposes (prompt, dialog fields, tree, meshes,
  preview, rubber band). Commands implement the `Command` trait; workbenches and
  toolbars are tables.
- **Why:** The interaction rules (command → selection, selection → command,
  prompts, filters) are implemented once and apply to every command. The same API
  serves the GUI, headless tests and AI agents (MCP), and gives command journaling and
  macros almost for free.
- **Consequences:** Dialog layout is limited to what the field model can express; when
  a command needs a richer dialog, the field model is extended rather than bypassed.
