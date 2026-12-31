# The program and the project's site

Code: `crates/kangal-core/src/site/`, `crates/kangal-net`, `crates/kangal-app/src/site/`,
`crates/kangal-mcp/src/tools/problem_report.rs`; texts and settings in
`crates/kangal-cmd-general/src/modules/site.rs`. The update: `crates/kangal-update`,
`crates/kangal-net/src/files.rs`, `crates/kangal-app/src/site/update.rs`.

## The switches

`site::LIVE` says whether the site is there. It is **on** since the first release; that one line turns it
off. While it is off, *Report a Problem* opens the issue page and *Guide* the guide of the
repository, as before; no support button is shown and nothing of the site stands behind the bell, the settings below are not
in the Options window, and nothing is asked of the network. Tests turn it on for one session with
`Session::set_site_live`. A **debug build** with an address in `o_site_address` takes the site there for
open: so it is tried before the day. No setting and no variable does that in a release.

`site::ACCOUNTS` says whether a person can sign in. It is **on** since the first public release. An account is
optional by design: every report can be sent without one, and nothing in the program ever needs one.

## Addresses

The address of the site stands once: `kangal_name::SITE`. The setting `o_site_address` replaces it. Only an
`https` address counts, or in a debug build `http` on this very computer, for a trial; anything else
falls back to the project's own. The links to the network ask the same once more for every request
(`site::may_ask`).

**The person at the window sets it**, and whether the program asks for notices: agents and macros read
these settings and cannot change them, by no way (`Setter::Person`, [options](options.md)). Otherwise a text an
agent reads could send reports, notices and links to somebody else.

The pages a person opens in the browser stand in one table, `site/pages.rs`: address, text, where a link
stands (Help menu, *About*, Plugins, beside what is sent) and which switch it needs. A page more or a
link elsewhere is a change of one line, and of its text in `modules/site.rs`. The program adds `?lang=<en or tr>&v=<version>` and
nothing else.

## The report

A report has parts, and what is shown is what is sent: the window, the agents' tool, the file and the
form are all made from `Draft::parts`.

| Part | Content | Goes |
|---|---|---|
| `message` | What the person wrote, at most 10 000 characters | always |
| `report` | `report.json` of the [bug report](diagnostics.md): program, system, name of the document, names of the last actions, timings, failed features | always |
| `language` | `en` or `tr` | always |
| `log` | The last 256 KiB of the log | with its tick |
| `screenshot` | A picture of the view, PNG, at most 4 MiB and 8000 pixels a side | with its tick |
| `email` | An address for questions | with its tick |

All ticks are off at first. The part and the journal are never in it; *Save Bug Report* makes an archive
with them that the person passes on by hand. The facts and the log are taken when the report is begun,
so what was read is what goes. In the log the person's own folder is written `~` (`site/home.rs`). The site takes 512 KiB of `report.json`: of a very large document the
longest list is halved from its end until it fits (the slowest features come first and stay), and
`"shortened": true` says so. In all it takes 5 MiB.

The running command stays when a report is begun, since it may be the problem. The report belongs to
the program and goes along to another document.

**Sending is for a person.** Only the button of the window calls `send_problem_report`. An agent can
write the report, read every part and keep it as a file (`problem_report`), like it can prepare a macro
of somebody else but not agree to it.

| Answer | What the person is told |
|---|---|
| 201 | It arrived, with the address to follow it at. The site shows that address only once, so there is a button to copy it. An address outside the site, a long one or one with odd signs is not taken |
| 413, 422, 429, 503, another, none | Why, and after how many minutes to try again when the site says so (`Retry-After`). The report is offered as a file at once and stays open to be sent again |

A report closed while it is on its way comes back only when it did not arrive.

## Notices

`GET /api/v1/notices` tells the newest version and short notices, the same answer for everybody. Which of
it is for this program is decided in it (`site/notices.rs`): by version, system, language and time.

| Rule | Why |
|---|---|
| The program asks, nothing is pushed: once in 24 hours, with the mark of the last answer (`ETag`). After no connection again in an hour | The site needs no list of its users |
| Before the first time a sentence says so, and nothing is asked before the person has answered it, by *Check Now* neither. It stands over the view once, for 12 seconds, then unread at the top of the panel until it is answered, at the next starts too. *Do Not Ask* beside it turns `o_site_newer` off | A person should know of every connection, and may say no |
| "Not modified" counts only when the mark was sent, and a mark is kept only when it is short and plain | Something in front of the site may say it to anybody |
| The question names the program and its version, no account and nothing about the person | |
| A text is one line without control signs, cut at 80 and 400 characters; a link leads to a page of the site or is dropped | It comes from outside |
| A notice with a date, version or kind that cannot be read is left out | It may be over, or not for this program |

They stand in the [panel of messages](messages.md) behind the bell at the top of the window, above the messages of the program, and under Help > Messages.
No window opens by itself but for a notice of security or a version that runs with a known fault, once.
*Skip This Version* is silent until the version after it; a fault of security cannot be skipped. What was
read, done with and skipped is kept on this computer (`notices` in the preferences). The settings:
`o_site_newer` (versions and security; without it nothing is asked at all), `o_site_releases`, `o_site_news`,
`o_site_events`; the last two are off at first.

Agents read the notices and the newer version with `problem_report`, marked as text from outside. To
open, skip or finish one is for the person.

When the site does not give an answer of its own (it is closed, or something stands in front of it), nobody else
is asked: the program waits an hour. A second host is built when the project holds one; a name that nobody
holds yet could be taken by somebody else, who would then speak to every program.

## The update

*Update Now* beside the newer version fetches it, and *Restart Now* puts it in place. Nothing is fetched
without the first and nothing exchanged without the second; there is no setting that does it alone, and
agents and macros have no way to it: which program runs on this computer is the person's to say.

**Trust is in a key, not in the site.** The program holds the public half of an Ed25519 key
(`kangal-update/src/key.rs`); the owner alone has the private half. While the constant is empty the button is
*Download* and opens the page. The site gives, at `GET /api/v1/update`, one JSON object, at most 64 kB, status 200, not sent on:

```json
{"list": "<the list as one text>", "signature": "<128 hexadecimal signs>"}
```

The signature is over exactly the bytes of that text, so nobody has to write it again in the same way. The
text is again JSON:

```json
{"kind": "openkangal update 1", "version": "0.1.2", "packages": [
  {"system": "windows-x64", "size": 81234567, "sha256": "<64 hexadecimal signs>",
   "url": "https://github.com/openkangal/openkangal/releases/download/v0.1.2/openkangal-v0.1.2-windows-x64.zip"}]}
```

`sign_update` writes the whole answer; the site hands the file on as it is.

| Check | Why |
|---|---|
| The signature first, then the reading | Nothing unsigned is even looked at |
| `kind` | Another text signed with the same key is no update |
| The version is later than the one that runs | An old list, signed as it is, must not bring back a known fault |
| The address is below the site or the releases of the project; a request is sent on three times at the most, to the two named hosts of its files | A slip in a list leads nowhere else |
| Size (at most 512 MB) and SHA-256, before anything is written | |
| Only the program, the named texts and `given-out/<folder>/<file>`; one other name refuses the package. At most 1 GB unpacked | No file lands anywhere else |

What remains: the owner's key. Who steals it and can also answer in the place of the site can give any program to
everybody. A site that is taken over alone cannot give anything of its own. It can keep silent about a new version, and it
can go on giving an older list that is signed: whoever has a version before that one is led to it and no further, also when it
has a known fault. The list has no date at which it ends, because then the button would fail for everybody whenever the owner
does not sign in time. When the notice named a later version than the signed one, the window says so before *Restart Now*.

**The exchange** (`swap.rs`, `start.rs`). The files wait in `openkangal-update/new` beside the program, on the
same disk, so that each is only moved. *Restart Now* is an ordinary Exit with its questions; Cancel there leaves all as it is.
When the window is gone the old program moves each old file to `old/` and the new one to its place, the program
of the window last, and starts it with the documents that were open. It waits, without a window, until the new one
has drawn and has written `alive`. A new version that loses its graphics device before that starts itself anew, hands this duty on and
waits for the next one. If the new one ends before that, or says nothing for fifteen minutes, the moves are
undone in reverse and the version before starts and says so. After a good start the folder goes, once
the program before has ended.

| What could go wrong between | What stands against it |
|---|---|
| Two windows take an update | One at a time holds `openkangal-update.lock` beside the program, from the unpacking until the new version has come up (`hold.rs`). The system holds it, so a program that was ended by force holds nothing up. The other window is told |
| A file in `new/` is changed or was cut off while it waited | Each file is on the disk before the update is ready, and its SHA-256, taken from the package that was checked, is compared just before its move. Another one stops the exchange, and all moves are undone |
| The power fails, or the program is ended by force, between two moves | `moving` names all files, written before the first move (`moving.rs`). The next start of the program, or the next update, puts every old file back, also over a new one, and takes away what was not there before. After the last move the new version stands whole and stays |
| It computes for other computers | *Restart Now* names them and waits. After Exit the port is closed before the exchange |


| Told and not done | How it is seen |
|---|---|
| Something computes, for this computer or for a friend | The list of runs, the operations of the window, and what [others](other-computers.md) have here |
| Another window, or the program for agents | The marks of the runs in the recovery store ([recovery](recovery.md)); a program that runs cannot be opened for writing |
| The folder may not be written, or belongs to the system | It is tried before anything is fetched. No rights are asked for: the page opens |

Not done: macOS, where a program is a folder with a signature over all of it and there is no such package yet (the
button is *Download*); a program somebody gave another name; the browser, which has the newest version when the page is loaded
again. The marks of other runs are exact on Windows; elsewhere one that crashed counts as open until its heartbeat is old.
If the power fails between the two moves of the program of the window itself, there is none to start: a person moves
`openkangal` from `openkangal-update/old` back by hand, and the next start does the rest. The same holds where the power fails after the last
move and the new version then never draws: nobody waits for it any more, and the version before lies whole in `old`.

## The account

A person can have an account at the site; nothing in the program needs one. It lets the person read the
answers to their reports in the program. Registering, passwords and everything else is on the site: the
program never asks for a password and never sees one. The window says all of this before the button, and
what goes to the site with it: name and version of the program, the system, the language.

Signing in is by a code, after the manner of RFC 8628 (`site/account.rs`, `site/session_account.rs`):

| Step | What happens |
|---|---|
| Help > Sign In | `POST /api/v1/device` with the name `OpenKangal on <system>`, never that of the computer |
| Code | The window shows it large, with a button to copy it, the time it is still valid, *Cancel*, and the address of the page, for a machine on which no browser opens; the page opens in the browser, always at our own address, whatever the answer names |
| Waiting | `POST /api/v1/device/token` at the interval the site names, 5 s more after `slow_down`, until the code runs out. It can be cancelled; a sign-in that comes yet is withdrawn at once |
| Signed in | The site's word for this program, the token, goes to the store of the system |
| It does not come | The window says why: the site is not reached, signing in is closed there (503 `closed`; with a `Retry-After` while waiting it is a pause), no more codes for now, the code ran out, not allowed |
| Sign Out | `DELETE /api/v1/me/token`, and the store forgets it. When the site is not reached the person is told, in the window or, when it is closed, among the messages |

**The token** goes to the site that gave it and to no other: it is kept under that address, and another
address in the settings has none. It is never in settings, log, journal, reports, answers to agents or
the text of an error, and `Debug` does not print it; a test looks for it in these places. A 401 with
`signed_out` means the site does not know it: it is forgotten and the person is told once.

| System | Store (`kangal-net/src/keep`) |
|---|---|
| Windows | Credential Manager, on this computer only (`windows-native-keyring-store`) |
| macOS | Keychain (`security-framework`) |
| Linux and its relatives | Secret Service of the desktop (`secret-service`) |
| Web, or a machine without such a store | None: until the program ends, and the window says so |

`keyring`, one interface over them, is not finished in its newest version; the small crates for each
system are used directly. The store works on a thread of its own, since it may ask the person to unlock it.

At the start the program looks in the store and asks the site nothing about the person. Who is signed in
is asked when a window shows it.

**A report** goes in the person's name when somebody is signed in; the window says so and a tick takes it
away. The e-mail address is not sent then, the site knows it. A dead sign-in leaves the report unsent, and
the person may send it without the account.

**Agents** see whether somebody is signed in (`signed_in`), not who. They cannot sign in or out, read the
person's reports or answer them.

## My reports

Help > My Reports (`site/my_reports.rs`): the list, 20 a page; one report with its answers; an answer to
it; and a report sent without the account taken in by the address shown after sending. One thing is asked
at a time. Texts are shown as they are, never as HTML. With the daily question for notices the list is
read too, so that an answer shows at the bell; the panel names the reports and opens each.

## Support

A button in the start window, in *About* and after a report that arrived; never beside an error or
during work. *Hide* beside it turns `o_site_support` off. No feature depends on it, nothing is counted.

An agent gets the project's words on it as `support` in the answer of `problem_report`, only beside a report that is ready or sent
and only while the option is on; how it passes them on (once, calmly, no promise, never paying itself) stands in
[the guide](../guide/trust.md). They stand nowhere else an agent reads, for a program that asks for money through the
assistant of a person would lose the trust of both.

## Sending

The session does not reach the network. It makes a `Request`; the front end has a `Link` that carries it
out beside the window and brings a `Reply`. `Session::serve_site` hands both over once a frame;
`serve_store` does the same for the store of a sign-in. A link
sends what the request holds and no cookie, follows no redirect (a sign-in must not go to another
address), and answers every request, also when it gives up.

No answer is read further than 1 MB, in the browser too, where it is read piece by piece. A time to wait
(`Retry-After`) counts as a day at the most.

**Only the site's own answer counts** (`site/genuine.rs`). A host, a firewall or the net of a hotel may
put a page of its own in front of the site, also with the status 200. An answer is of the site when it is
`application/json` and has the members promised for the question, or is an error with its word
(`{"error": "..."}`); signing out and *not modified* have no body. Every other one counts as no
connection: a report is kept as a file and the person is told, nobody is signed in or out by it, notices
stay silent and are asked for again after an hour. Waiting for a sign-in stops after four such answers in
a row, each awaited twice as long. Only 401 with `signed_out` ends a sign-in.

`crates/kangal-net` has the two links:

| Where | How |
|---|---|
| Windows, macOS, Linux | `ureq` with `rustls` and `ring`, one thread for each request, eight at the most. The system judges the certificate of the site, so one that a company adds to the system counts. A proxy is taken from the usual variables (`HTTPS_PROXY`, `NO_PROXY`). It gives up after 15 s without a connection, 30 s without an answer, 180 s in all |
| Web | `fetch` of the browser, 180 s in all. The browser sends its own `User-Agent`. A build that the site does not serve itself needs CORS there: its exact address, the heads `Authorization`, `Content-Type`, `If-None-Match`, and `ETag`, `Retry-After` shown |

`ehttp`, one interface over both, cannot be told to leave redirects alone, so `ureq` is used directly.

## Tests

`kangal-net/tests/server.rs` (the real way, against a server on this computer),
`kangal-commands/tests/general/site_tests.rs` (switch off and on, every answer), `site_account_tests.rs` beside it (the
account, with a store of its own), the units beside the
code, `kangal-update` (all of the update, without a network), `kangal-app/src/app_site_tests.rs`, `app_update_self_tests.rs`, `kangal-mcp/tests/tools/problem_report.rs`.

## Trial

The program with a real site, over the network, by hand:
`cargo test -p kangal-app site_trial -- --ignored --nocapture`, or one of them by its name.

| Test | What it does |
|---|---|
| `the_open_site_answers` | Asks the open site for notices and sends nothing |
| `a_report_reaches` | Sends a report to the site running on this computer |
| `a_person_signs_in` | Sign In, the code, a report in the person's name and My Reports, the next start, Sign Out, and that the old sign-in is dead. It prints the address and the code and waits until somebody agrees in the browser |

`OPENKANGAL_TRIAL_SITE` is another address (`https`, or `http` on this computer); `OPENKANGAL_TRIAL_AGREE` a
program that agrees in the person's place, called with the address and the code. Its trial account is its own
matter: no value of a trial stands in the repository. The sign-in stays in the memory of the test, not in the
store of the system.
