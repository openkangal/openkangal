# Results of plugins

A plugin leaves ordinary features ([plugins.md](plugins.md)). The part also
remembers which command of which plugin made them and with what values, so that a
double-click opens the plugin's dialog again.

## What a part keeps

`DocState::plugin_results`, a list of `PluginResult` (`kangal-model/src/plugin_result`):
the plugin's id, name and version, the command, the rows of its dialog, and the
features and parameters the run made. A row keeps its value; a pick is kept by the
lasting name of what was picked, a file by its name **and its text**, so nothing is
read from a disk later.

The result is written by `Session::remember_result` within the undo group of the run
(`Step::RememberResult`). A result all of whose features were deleted goes with the
last of them.

## Opening a part

No script runs, also not in Compute Again: the features are the part's own and are
computed like any others. When the plugin is not here, is off, or is of another
version, the program says which one and which version made the features.

| The plugin is | Double-click opens |
|---|---|
| here, of the same version | its dialog with the values it was given |
| here, of another version | the same, with a row that names both versions; rows the old version did not have keep their first value |
| off or not here | the feature's own dialog, and the message |

*Edit This Feature Alone* and *Release from the Plugin* in the tree's menu open the
feature itself and make the features the part's own for good.

## In place

OK runs the script in a copy of the part (`Workspace::to_try`) as it was before the
result: without the result and what follows it (`Document::before_result`). So the
script finds what it found the first time, and a failure touches nothing. What comes
of it is compared with that copy (`Document::result_change`) and put into the part as
one undo step (`Session::change_result`):

- the first new sketch takes the place, the id, the name and the look of the first old
  one, and so for each kind; what stands on the features keeps its picks;
- features there are more of are added behind the result, those there are fewer of go.
  When something else needs one of these, the change is refused and says what;
- a pick that no longer finds its face fails at that feature, as after any change of
  a sketch.

### Changed by hand

The script makes its features anew, so what was changed in them by hand would be lost.
Names, looks, what is hidden or deactivated and formulas put on a value are kept
without a question. For the rest the part keeps a sum of every feature and parameter as
the script left it (`state`, `by_hand.rs`). What differs now, or was deleted, is named
as the dialog opens (`Document::changed_by_hand`), and OK refuses until *Replace the
changes made by hand* is checked. An agent gets the refusal with the names and the row
to set. The run itself refuses too, whoever asks for it without that word. Undo brings
the changes back.

A difference nobody made by hand can count as one: geometry of a sketch that followed
something else, a value driven by a formula added later, or a definition a later
version of the program writes in another way. It is named once too often rather than
lost in silence.

Tables, rules and checks a script makes cannot
be made again in place; that is refused in words.

The journal has the change itself (`Step::ChangeResult`), not the dialog: recovery and
replay need no plugin. It is not part of a recorded macro.

A box refuses what the result itself made or what follows from it
(`Document::result_may_use`).

## Limits

- Parts only: in products and drawings a plugin's work is not remembered.
- Copies made with Copy and Paste are ordinary features.
- Pairing is by kind and order. When a plugin's new version makes the same kinds in
  another order, features that stand on them may find another face.
