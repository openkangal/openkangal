# Security policy

## Reporting a vulnerability

Please report a vulnerability **privately**, not in a public issue. Use GitHub's
private vulnerability reporting: on the repository page open the **Security** tab
and choose **Report a vulnerability** (a security advisory only the maintainer
sees). Describe what you found, the version (Help > About OpenKangal), and how to
reproduce it; a small file that triggers it helps.

You can expect an answer that the report was read, and a fix or a decision in
the open once it is safe to publish. OpenKangal is a young project run by a small
team, so there is no fixed response time.

## What is in scope

- **Files:** native files (parts, products, drawings, analyses, graphs, kept
  geometry), imported STL, STEP and IGES files, macros, journals and plugins that
  crash, hang, exhaust memory or run something unintended when opened.
- **The MCP server and its HTTP transport** (`openkangal --mcp --http`, and
  `openkangal --mcp-port`): access from outside the local machine, bypassing the
  local-only binding, reading or writing files the user did not mean to expose.
  Anyone who can connect to an open port can drive the program; that is
  documented ([docs/design/mcp.md](docs/design/mcp.md)) and is not a
  vulnerability by itself.
- **Recovery files** (the records written for crash recovery on the desktop and
  in the browser's local storage): reading them back must not execute or leak
  anything.

Everything else, such as a wrong volume or a failed boolean, is a normal bug:
use the issue forms.

## Supported versions

Only the latest release gets fixes.
