# ADR-0004: AGPL-3.0 with full ownership kept by the project

- **Status:** Accepted (2026-11-15, project owner); amended 2026-12-04 (GPL-3.0 to
  AGPL-3.0) and 2026-12-31 (the agreement in force), by decision of the project owner

## Context

The goal requires a licence that is entirely in our hands: OpenKangal must be open
source, and the project owner must be able to own it completely and, if needed, sell
it (for example as a commercially licensed edition). Options considered: MIT OR
Apache-2.0, Apache-2.0, GPL-3.0, AGPL-3.0, MPL-2.0.

On 2026-12-04 the owner moved the public licence from GPL-3.0-or-later to
AGPL-3.0-or-later. OpenKangal runs in the browser (web build) and offers an MCP server
over HTTP; under the plain GPL a modified version could be offered to users over a
network without its source. The AGPL closes that gap while keeping everything else.

## Decision

1. **The public licence is AGPL-3.0-or-later.** Anyone may use, study, modify and
   redistribute OpenKangal. Distributed derivatives must stay open under the AGPL, and
   so must modified versions that users reach over a network (AGPL section 13).
   Nobody else can turn it into a closed product or a closed hosted service.
2. **The project owner keeps the right to license OpenKangal under other terms too**
   (dual licensing). This is what makes selling possible: the owner is not bound by
   the AGPL for code the owner holds the rights to.
3. **Contributors assign their rights.** Whoever adds to the code gives up all rights
   in the part they add, in favour of the project owner, by accepting the
   [Contributor Assignment Agreement](../legal/CLA.md): an assignment of all economic rights, with a licence as fallback where the law does
   not allow it. Contributors may go on using their own part, and what is published stays
   under the AGPL too. Ownership therefore stays undivided, and no outside
   contributor holds a veto over point 2. No outside contribution is merged without it. (Changed on 2026-11-16 from a licence-grant CLA to an
   assignment, by decision of the project owner.)
4. **Dependencies must be permissively licensed** (MIT, Apache-2.0, BSD, ISC, Zlib,
   BSL-1.0, Unicode, 0BSD, Unlicense, CC0; fonts: Apache-2.0 or MIT, see `crates/kangal-app/assets/fonts/`).
   GPL, LGPL, AGPL and MPL dependencies are **not** allowed even though they would be
   compatible with the public licence, because they would bind the commercially
   licensed edition. Enforced by `deny.toml` in CI.
5. **Core functions are our own code** (kernel, solvers, document model, file
   formats, interaction logic), so the substance of the product is fully owned.

## Consequences

- Every source file carries `SPDX-License-Identifier: AGPL-3.0-or-later`; crates are
  marked `publish = false` until a publishing decision is made.
- The agreement in `docs/legal/CLA.md` is in force since 2026-12-31 and is accepted by a comment
  in the pull request. In some countries, Turkey among them (law 5846, articles 48 and 52),
  rights in a work that does not exist yet cannot be assigned, and an assignment must be in
  writing and name each right. So the comment comes when the work is ready, the rights
  are named one by one, and the contributor promises to sign a document when asked.
  Whether the comment alone is enough is for a lawyer to say; until then a signature is
  asked for a large part, and for all parts before a version with them is sold under
  other terms.
- Whoever merges checks the comment by hand and keeps its text in the message of the merge
  ([answers](../rules/answers.md#a-pull-request-from-outside)).
- Code copied from elsewhere may only enter under a permissive licence and with its
  notice kept; GPL-licensed third-party code may not be copied in.
- AGPL section 13: once the repository is public, every network-facing build we run
  (the web build, the MCP HTTP server) must offer its users a link to the
  corresponding source, for example in the About window and the server's info
  response.
- The names "OpenKangal" and its logo are not licensed by the AGPL; trademark use stays
  with the project owner.
