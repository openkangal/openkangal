# The messages of a run

Code: `crates/kangal-core/src/messages.rs` (the list), `workspace_messages.rs` (what fills it),
`crates/kangal-app/src/messages_ui/` (bell, panel, what floats), `crates/kangal-mcp/src/tools/messages.rs`;
texts in `crates/kangal-cmd-general/src/modules/messages.rs`.

**The rule: messages wait in one panel; nothing lies over the model until somebody presses a button.** Only what
needs an answer before work can go on stays there: unsaved documents, recovery after a crash.

## The list

The workspace keeps it, so the window, scripts, tests and agents read the same one. A message has a kind (error,
warning, done, news), a text, the time, the document, the command and the feature or study it came from, how often
it was said, and whether it was read. The same one said again moves to the front, is counted and is unread again.
200 are kept, of 2000 characters at the most. It is of this run only: nothing of it is stored or sent.

What shows today where it belongs, in the dialog, in the tree or in the status bar, shows there as well. The panel
is the memory.

## What fills it

`Workspace::follow_messages` looks at the places by which a message reaches the person and compares them with
what they told before. The code that makes a message knows nothing of the list, so none can be forgotten.

| Place | Kind | Unread |
|---|---|---|
| Notices of every document: files that cannot be read or saved, imports, refusals | error, or news | yes |
| Features and constraints that failed since the last look, with the reason; more than three at once as one message with their number | error | yes |
| The same for warnings, but not for those a document is opened with | warning | yes |
| The error of a command | error | not when its dialog shows it |
| The status bar: why something was not done | error | yes |
| The status bar: other notes | news | no, it stays there until the next command |
| Macros, and what the program says beside them (recovery, the account) | done or error | errors |
| Studies and other long computations that ended | done or error | yes, but not those the person stopped |
| The view: it draws without the graphics card | warning | yes |
| Settings that could not be read at the start, with the place their damaged file is kept at | warning | yes |
| The update of the program: ready, or why not | done or error | yes |

It is called when an event has ended: by the agent interface after each call, by the window when no button of the
mouse is down and nothing was typed for 0.7 seconds. What flickers while a value is dragged or typed is no message.

## The window

The bell stands at the right end of the line of the menus, with the number of unread messages and notices in the
colour of the worst. The panel opens below it. On top is what waits for the person: the question of the first start, a
newer version with its buttons, answers to reports, notices of the site ([site.md](site.md)). Then the messages, the
newest first: a filter by kind, *Clear All*, and at each *Go To*, *Copy* and *Remove*. *Go To* shows the document and
selects the feature or study; it is not there while a command runs in that document, which would take the click.
An open panel makes messages read.

A new message stands over the view for some seconds: an error 12, a warning 8, the others 5. At most three stand at a time, at
the lower right, beside toolbars, dialogs and windows; without a free place they only go to the panel. Time does
not count while the pointer is on them or the window is not in front. Their buttons do not take part in the walk of
the Tab key.

`Session::notice` stays until its message has gone from the view, so an agent beside a person can still read it in
`get_state`; afterwards it is in the list.

## Agents

`messages` gives the list, by kind and from a number on. It is read only: what is read, removed or cleared is the
person's to say. The answer to a call still says at once what went wrong with it.
