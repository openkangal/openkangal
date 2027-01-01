# Judging what arrives

Reports are looked at in turn; weight 1, weight 2 and holes in security at once.

Go down the list. The first answer that ends leads to [answers.md](answers.md).

1. **Can it be understood and repeated?** No: ask for the steps, the version and a small file. Wait.
   Is it there in the newest version, with [factory settings](updates.md#what-each-version-still-gets)? Only that version is repaired. In which version did it last work?
   Lost work or a crash that nobody can repeat stays open with what is known of it; ask for the log, and make the place write more into it.
2. **Is it a question?** Yes: answer it. If the guide does not, mend the guide: that is a fault of the guide.
3. **Is it there already?** Look in [TOOLS.md](../TOOLS.md), the options and the [backlog](../BACKLOG.md).
   In the program: say where. If two people did not find it, its place or its name is the fault.
   In the backlog: add what is new to that row. A row can be behind the program: when the tool can do it by now, take the row out.
4. **Is the way free?** Code, text, pictures or tables of others, a licence that binds us, a patent, a name
   that is not ours, a private design: not in this form. Say what form would do.
5. **Does the program do other than it says, or than arithmetic or the standard says?** Then it is a
   **fault**: go to 6. Otherwise it is a **wish**: go to 9. Two that look alike:
   - *Refused.* The help names this limit: a wish for more depth. It does not: a fault, weight 3.
   - *Not exact.* How far it is off is told with the result, and it stays within that: a wish for a better method. Not told: a fault, weight 1.

**A fault**

6. **How bad is it?** The first that fits:

   | Weight | What happened | When |
   |---|---|---|
   | 1 | A wrong result that looks right, lost work, a hole in security | at once, before all else; a repair release |
   | 2 | A crash or a standstill that needs the task manager | at once |
   | 3 | Refused although it can be done, done other than told, or a false alarm | next release |
   | 4 | Slow, or the window waits | next release if it stops daily work, else backlog |
   | 5 | Looks, words, a small detour | with the next work at that place |

   People stop there, misread it or give up ([people](people.md)): one step up, at least 4.
   A crash that takes no work is weight 2; one that takes work is weight 1.
   What a released version could do and the newer one cannot is a `regression`: one step up, at least 3, and before new work.
   What was taken away on purpose, and told, is none.
   A wrong result that was in a released version also gets [a notice of its own](updates.md#a-wrong-result-in-a-released-version).
7. **One case or a class?** Ask which other faces, tools, units, documents and ways in (window, agent, macro,
   block) go through the same code. If two of them fail, it is a class: repair the cause.
8. **At which part of the tree does the cause lie?** Read [its page](README.md#the-tree); write the test that fails; repair; test
   the siblings. If it cannot be repaired now, the wrong result becomes a clear refusal today, or a warning that
   stands with the result and says how far it is off, and a row in the backlog.
   A fault that stays also goes into the [known faults](../KNOWN-FAULTS.md), in plain words and with the way round. With its
   repair it moves to the part *Repaired, not yet in the download*, and out with the version that brings it; a hole in security never does. Neither page is enough alone: nobody reads it beside a number.

**A wish**

9. **What does the person want to get done?** Judge the need, not the proposed button.
10. **Does something near it exist?** Then make that one richer: an option, a kind, another input. A new
    command only when the inputs or the result are of another sort. If no branch of the tree carries it, it is a new
    branch, and the owner decides.
11. **General tool or one job?** Take [program-or-plugin.md](program-or-plugin.md). It ends in: program,
    table, example, macro, plugin, or no.
12. **What does it cost?** For the program, all four must be bearable:
    - upkeep: does somebody understand it well enough to repair it, and is there a known answer to test it;
    - speed and size: nobody who does not use it pays for it, at the start, in the update or in memory;
    - order: does the ribbon still show the way, or does one more button hide three;
    - harm: does any ability of today get worse? Then not in this form.

    And one that has to be seen: does it stay [fit for people](people.md)? Can somebody find it, understand it and go back?
13. **When?** See the order below. Say it to the person without a date.

## The order of work

1. Weight 1 and 2, wherever they are; then each `regression`.
2. What was begun is finished, with its tests and help.
3. Weight 3, first where most people pass: opening, saving, sketch, pad, fillet, assembly, drawing.
4. Shared ground that several wishes wait for, before the first of these wishes.
5. Wishes that a real part could not be made without, before wishes from a list.
6. Depth of a command that exists, before a new one.
7. Weight 4 and 5 are taken along when somebody works at the place.

Two of the same rank: the one that serves more branches of the tree, then the smaller one.

## Who decides

Whoever works on a thing decides by these pages. The owner alone decides: a release and its signature, a
change of the licence or the name, a new branch of the tree, leaving out something that works, and whatever
these pages do not answer. A case they answer badly is a reason to change the page, in the same piece of work.
