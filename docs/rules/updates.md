# Updates and releases

Keeping the past working is hard while the program is young. So the owner decided: the rules that keep it working hold **from the
first stable version, 1.0.0, on**; the others hold from the first release. What makes a version stable, and how versions are numbered:
[ADR-0008](../adr/0008-versioning.md). How a release is made: [RELEASING.md](../RELEASING.md). What the program does not do yet is said under each rule.

## Before 1.0.0 (every 0.x)

- Files of an earlier version **may** not open. Commands, keys of dialogs and functions for macros, plugins and agents **may** change
  or go without notice a version ahead.
- It is told on top of the changelog and of the release notes of that version, with what to do: keep the old program for the old
  files, or save them as STEP with it before the update.
- An old file is refused in clear words that name the version that made it. It is never changed and never written over.
  *So today: the refusal names the version that made it, and no way of saving writes over it; see [below](#a-file-of-another-version-today).*
- Where reading the old one is cheap, it is done all the same.

## From 1.0.0 on, without exception

1. **Files stay readable.** A file saved with version 1.0.0 or later opens in every later one, with the same shape and the same numbers.
   *Not built: today a program reads its own format version and no other.*
2. **Nothing that works vanishes unsaid.** A command, an option, a key of a dialog, a function that goes is told one version before, with
   what takes its place. *There is no place yet that lists what will go.*
3. **The format of plugins and the interface for agents** are kept in the same way: what a plugin, a macro or a script of 1.0.0 calls, works on.

## From the first release on

4. **Nobody is forced.** An update is offered, fetched and started by the person. It touches no document and no setting. When the new
   version does not come up, the old one comes back by itself. *So today on Windows; on macOS and in the browser there is no such update.*
5. **Changed results are told on top.** When the same study gives another number, the changelog begins with it: which study, how much,
   why, and what to compute again. If the old number was wrong, it gets [a notice](#a-wrong-result-in-a-released-version) too.
6. **Numbers as in ADR-0008.** Last: repairs and small features. Middle: a new field of work, or a change of a file format or of the
   interface for plugins and agents. First: a great change of the whole. **A repair release changes no result, no file and no interface,**
   except where the old one was wrong; a small feature in it only adds.
7. **Rhythm.** A repair release every two weeks when there is something to give. For a crash, lost work, a wrong number or a hole in security
   work begins at once, and the release comes as soon as its trial (9) is over.
8. **Nothing goes out** with a crash or loss of work known when its candidate was made; without all tests; without the comparison with the version before (samples
   opened, known answers, time of opening and updating); without a real trial of the update from the version before.
9. **Every release is tried first.** A candidate (`-rc.1`) goes to those who want it, beside the ordinary one: for a repair release at least three days, one day
   when it repairs weight 1, weight 2 or a hole in security; for a higher middle or first number longer, as the owner says. In that time only what the
   candidate broke is repaired. What was there before goes into the known faults and the next repair release.
   *This does not hold for the very first release, 0.1.1: there is no public version before it that it could break.*
10. **Known faults are in the open.** [KNOWN-FAULTS.md](../KNOWN-FAULTS.md) is renewed from the issues for each release, and the release notes link it.
   What is repaired but **not yet in the version one can download** stands there in a part of its own, from the day of the repair on: which versions have
   the fault, which one brings the repair, what to do until then, and what to compute again. Nobody may read "repaired" and still meet the fault unwarned.
11. **The way back stays open.** Every public version can still be fetched, with its sum. The notes say how to go back and whether files saved
   with the new version open in the one before.
12. **One hand gives out.** Release and signature are the owner's alone. What others bring is read, judged and tested before it goes in.
13. **The rules are judged too.** The last check of every release asks whether our rules still hold and whether a new one is due:
   see [below](#the-rules-themselves-at-every-release).

## A wrong result in a released version

It gets a notice of its own within two working days after it is confirmed, also when the repair is not ready. In the issue it is said the same day.
The notice answers, in this order:

1. Which versions, and which study, command or material.
2. Under what conditions; how large the error can be.
3. How one sees whether one's own work is hit.
4. What to do until the repair.
5. What to compute again, once it is there.

It stands in three places: in the program and on the site (short, as [a notice](../design/site.md#notices) for the versions that are hit, with a link), and whole
in [KNOWN-FAULTS.md](../KNOWN-FAULTS.md). It stays there after the repair, with the version that repaired it: the old results are still in use.
A hole in security goes [its own way](../../SECURITY.md).

## What each version still gets

| Version | Repairs | Notices of wrong results and security | Can be fetched |
|---|---|---|---|
| The newest public one | yes, by [weight](judging.md) | yes | yes |
| A candidate, until its release | what it broke | yes | until its release |
| Every older one | no: the repair is the newest version | yes | yes, with its sum |

So a report is tried in the newest version first, with factory settings. *There is no single button or argument for these yet:* **Options > Export...** keeps
one's own, **Reset to defaults** and **Standard Layout** put back the settings and the ribbon, **Import...** brings the settings back.

## What rule 1 asks of the code, before 1.0.0

| Place | Today | What is needed |
|---|---|---|
| `kangal-model/src/doc/envelope.rs`, `open` | takes exactly its own version; any other is refused with the name of the program that made it | takes 1 up to its own |
| Beside it | nothing | a chain of steps, version 1 to 2, 2 to 3, each on the text of the file (JSON), before anything else reads it; one file for each step |
| Its callers: `doc/file_io.rs`, `product.rs`, `drawing_file.rs`, `analysis/file.rs`, `design_loop/file.rs` | ask for one version | hand over their own chain of steps |
| `xtask/src/format_bump.rs` | writes every sample in the new version | from 1.0.0 on leaves samples of public versions as they are, asks for the step, and writes a new sample |
| `crates/kangal-core/tests/samples` | one set, always the newest | one folder for each public version from 1.0.0 on, never written again; a test opens all and compares shape and numbers |
| `docs/format/*.md`, "Versioning" | a reader refuses another version; four of the five say "greater" in front and "another" at the end | older are read by the steps, newer are refused; one wording |
| Members a reader does not know | kept at the upper levels, dropped below | a new optional member below those levels is lost when an older program saves the file: either keep them at all levels, or let such a member raise the number |
| Kept geometry, kept results | another version is computed again | the shape of an old file must stay: read them too, or compute, compare and tell |
| Options, shortcuts, libraries, vault, recovery, plugin manifest | all at version 1; what a later version stored in the settings is kept beside (`options.version2`); a vault that a newer program took over is not written | the same rule; options are read forgivingly already |

A saved file goes back to the version that is running. Opening alone changes nothing on the disk; saving over a file of an older version keeps
the old one beside it once.

## A file of another version, today

| Question | Answer in the code |
|---|---|
| Is it refused? | Yes, all five kinds in one place: `kangal-model/src/doc/envelope.rs`, `open`; guarded by `only_the_format_in_its_version_is_read`. The document that was open stays (`invalid_and_newer_files_are_refused_with_a_notice`) |
| In clear words? | Yes: it names the program and version that made it (`written_by`); a file that names none is "made by another version" |
| Can *Save* write over it? | No: a refused file gives no document. When another version changed the file of an open document, *Save* names that version and offers only another name or Cancel (`workspace_changed_file.rs`, `may_save`) |
| Can *Save As* write over it? | No. Refused where the bytes go to the disk (`kangal-mcp/src/disk/save.rs`, `writable`; the check is `kangal-core/src/file_version.rs`), exports and copies too. An agent needs `overwrite: true` for any file that is there and not the document's own; over a file of another version that does not help either |
| A material library of a newer version | Not written over; the changes stay in the settings and a notice says so (`session_material.rs`, `libraries_to_write`) |

## Before a release

The list of [RELEASING.md](../RELEASING.md), and in front of it:

- [ ] No issue of weight 1 or 2 was open when the candidate was made, and no `regression` the candidate brought is open.
- [ ] Files: before 1.0.0, what no longer opens stands on top with what to do; afterwards the files of every public version from 1.0.0 on open, with the same shape and numbers.
- [ ] The [known faults](../KNOWN-FAULTS.md) were gone through: what this version repairs is out of *Repaired, not yet in the download* and in the changelog, wrong results stay with the version that repaired them, what was found is in, wrong numbers first.
- [ ] The known answers and the times are held against the release before.
- [ ] The update was done for real from the release before, and once broken off in the middle.
- [ ] What went or changed is told; from 1.0.0 on it was told one version ago.
- [ ] What agents see is [complete](agents-and-macros.md#at-every-update), held against the list of the last public version.
- [ ] An agent that does not know the program did a real job with it, beside the trial by a person and not in its place.
- [ ] The [everyday jobs](people.md#3-what-only-a-person-can-judge) were done by a person who did not write them.
- [ ] The candidate was out for its days (not for 0.1.1), and only what it broke was changed since.
- [ ] A repair release: no result, file or interface is other than before, except where the old one was wrong.
- [ ] Each repaired fault of weight 1 to 3 left a test with its smallest file or journal.
- [ ] The notes link the known faults and say how to go back and whether new files open in the version before.
- [ ] Last of all: the [rules themselves](#the-rules-themselves-at-every-release) were gone through, what was found is proposed to the owner, and the line of this version is written.

## The rules themselves, at every release

The last check before the release, and for a release of any size. It goes through the pages of [this folder](README.md), the
[brief](../AGENT_BRIEF.md) and the [contributing page](../../CONTRIBUTING.md), and asks three things:

1. **Does each rule still hold?** Is what it says still true of the program, do its links and names still lead somewhere, and does its guard still run?
2. **Was it kept?** Look at the changes since the last public version. Where a rule was broken, either the change is mended or the rule was wrong.
   A rule that is broken again and again needs a test, or other words.
3. **Is a new one due?** Look at the repairs, the reports and the wishes of the owner since the last version. A kind of mistake that came twice or cost
   much is proposed as a rule, with its reason and with what will guard it. So is the end of a rule that nobody needs any more: few rules are kept, many are not read.

What is found is **proposed; the owner decides** what comes in, changes or goes. Mending a link or a name needs no asking. A rule that is
taken in holds from the next change on and does not hold the release up, unless the owner says so. The outcome gets one line here, also when nothing changed:

| Version | Rules that were changed, new or taken out |
|---|---|
| 0.1.2 | *to be done before its release* |

## When a release was bad

Say so the same day, with what not to rely on, and how to go back; a wrong result gets [its notice](#a-wrong-result-in-a-released-version). Give out a repair, not the old version with a new number. Then ask which
guard would have found it, and add that guard before the next release.
