# Keyboard shortcuts

Every command shortcut comes from one table, and the user edits their own
bindings. The rules live in `kangal-core`; the window and MCP only report events.

Ways to the editor (command `shortcuts`):

- **A right click on a command** wherever it stands: a ribbon button, an entry of
  a menu, the tool library, the tool search, the command list, a macro, greyed out
  or not. **Assign Shortcut...** opens the editor on that command, already waiting
  for its keys (`Session::assign_shortcut`); **Remove Shortcut** takes them away at
  once, or in the draft while the editor is open. The menu is one
  (`kangal-app/src/command_menu.rs`) and drawn by the window, since a menu the
  command stands in closes under it; `tool_tip`, which every button passes, asks for it.
- **Tools > Customize > Keyboard**: the shortcuts there are now, and the button of
  the editor. In the command list a click on the keys of a command does the same.
- **Tools > Keyboard Shortcuts...**

## Model

`kangal-core/src/shortcuts.rs` (the bindings) and `shortcuts/{keys, editor, file}.rs`:

- `Stroke`: modifiers (`ctrl`, `shift`, `alt`) and a key from `KEYS` (the
  names egui uses: `A`..`Z`, `0`..`9`, `F1`..`F12`, `Delete`, `Backspace`,
  `Insert`, `Home`, `End`, `PageUp`, `PageDown`, the arrows, `Space`, `Enter`,
  `Escape`, `Tab`, `Minus`). `Stroke::parse` reads and `Display` writes the
  text people see: `Ctrl+Shift+Z`, `F3`, `Del`, `L`. `ctrl` is the command key
  (Ctrl, or Cmd where egui reports the platform's command key); the text says
  `Ctrl` everywhere.
- `Shortcut`: one stroke, or two pressed one after the other. The text form of two
  has a **space** between them: `S R`, `Ctrl+J Ctrl+L`. A comma separates several
  shortcuts of one command and never the keys of one (`Ctrl+Y, Ctrl+Shift+Z`).
  `S then R` is read too.
- **Defaults** are the `shortcut` field of `workbench::commands()` (`Cmd::shortcut` in the registering module), a list
  separated by commas (`Redo`: `Ctrl+Y, Ctrl+Shift+Z`). **No single-letter default** ships. A test
  lists all defaults.
- `Shortcuts`: the user's **overrides**, per command. An override replaces the
  command's defaults (an empty list is "none"); a command equal to its defaults
  has no entry.
- **Effective table**: `Session::shortcuts()` (commands with a shortcut),
  `Session::shortcut_command(&Shortcut)` (what a key runs) and
  `Session::shortcut_label(id)` (the text for menus, tooltips, the tool library
  and the tool search). One combination belongs to one command.
- **A key that starts shortcuts of two keys is no shortcut alone**
  (`Shortcut::clashes`): it could not tell whether to run or to wait. `S` beside
  `S R` is a conflict like the same key twice, in either order, also within one command.

## Two keys

`Session::press_key` (`session_shortcut_keys.rs`) gets every stroke with the time and
says what it runs. After a key that starts others the session waits
`SECOND_KEY_WAIT` (1.5 s): the status line shows the second keys there are with
their commands. The second key runs its command; any other key ends the wait and does what
it always does. A key that starts nothing never waits: without shortcuts of two keys, and
none is a default, every key acts at once.
Esc ends the wait and nothing else; a click, a digit typed into a value field and a
field that takes the keyboard end it too. The first key held down does not count as the second. Over the graph canvas
only Undo and Redo count, with one key or two.

## Keys that are not commands

Hard-coded in `app.rs` and **reserved** (`Shortcut::reserved`, refused with a
reason, as the first key and as the second): Esc (cancel; also stops a key recording and closes the editor), Enter
(OK of a dialog), Tab (moves between value fields), F2 (tool library), Ctrl+K
(tool search), plain M (next mode of the running tool) and Ctrl+PageDown /
Ctrl+PageUp (next / previous ribbon tab). Typing in a text
field and the mouse navigation are not keys of the table either.

### Enter, Tab and Esc in dialogs and the value bar

- **Dialog** (`kangal-app/src/dialog.rs`): Enter is OK, taken before any widget
  sees it, so a check box or the f(x) button with the keyboard never takes it
  as a press; the field being typed in takes its text first. Exception: a
  command whose changes apply at once (Formulas) says `enter_closes() ==
  false`: Enter applies the field and the dialog stays, only OK closes it. A
  formula the rows refuse keeps the dialog open with the reason. Tab and
  Shift+Tab go round the dialog's own widgets and never leave it; pressed
  with the keyboard nowhere they go into the dialog, and into the value bar
  while a sketch tool shows values there, not to the menus
  (`kangal-app/src/tool_keyboard.rs`). Esc is
  Cancel; with a menu or a list open over the dialog it closes only that.
  OK, Cancel and Preview are always in sight: the rows scroll in the room that
  is left. A click counts for the button that was pressed, also when the value
  it committed moved the button. A long note under the rows wraps (`TEXT_WIDTH`), so the dialog keeps
  its width.
- **A number typed into an open dialog with nothing focused**
  goes into the dialog's first value field where the first
  value is selected when the dialog opens: the rows above it may be lists or
  selection boxes (Hole's Type and Extension). The typed text replaces the
  field's text; Tab or Enter takes it (Enter also runs OK). It is never a
  shortcut. A field the user clicked keeps the keyboard; a tool with value
  fields (the value bar) keeps its own priority (precedence 4 below);
  without an open dialog a digit does nothing. `dialog.rs`
  (`dialog_typing`, `DialogKeys::first_value` noted while the rows are
  drawn) moves the keyboard to the field and gives it the text on the next
  frame, after the field selected its text.
- **Fast typing** (`held_input.rs`): keys pressed while a frame computes
  arrive together, and egui moves the keyboard before a field reads its text.
  Tab and Enter get a frame of their own, so a value typed before them is
  taken, in every dialog.
- **Value bar** (`value_bar.rs`): the last rows of
  the tool's settings window ([tool-settings.md](tool-settings.md)). **Typed values stay locked until Enter or Esc**. Leaving a field
  with **Tab, Shift+Tab or a click on another field of the bar locks what was
  typed and moves on; it never places the point** (`Session::set_live_held`,
  `Cx::live_hold`). Tab from the last field goes round to the first,
  Shift+Tab from the first to the last; the keyboard stays in the bar. egui
  moves the focus for Shift+Tab a frame late, so a field remembers the Tab
  pressed in it until it loses the keyboard. **Enter places the point** from
  the locked values, also from a field nothing was typed in (it says the
  first locked value again). Esc cancels the tool. A click in the view drops
  what was being typed (the click places the point with the locked values).
  An emptied field is unlocked.
- A field that takes the keyboard (Tab, a click, typing a number with no
  field focused, or a new point after Enter) has **its whole text selected**,
  so typing replaces it. The selection is made when the field is drawn with
  the keyboard, over the text it shows then (`focus_selecting` marks it):
  the mouse value may have changed since the focus was asked for. A field
  with the keyboard that nothing was typed into still follows the mouse.
- **The fields agree with the point to be made.** The tools compute every
  field from the point their locks give (`resolve`), and a newer typed value
  overrules older locks it contradicts (`sketch_tools::drop_contradicted`):
  while a locked field would not show its own value, the oldest lock goes.
  So H and V locked, then a length typed: H lets go, V and the length fix
  the point, and every field shows it.

## Precedence

1. While the editor records a key, every key goes to the editor.
2. The tool search box (Ctrl+K) and the library's F2.
3. A text field with the keyboard (the dialogs, the search boxes, the value
   bar): no shortcut fires at all. A single letter or any key without Ctrl is
   therefore safe to bind: it only runs when nothing is being typed.
4. A tool with value fields: a digit or minus without Ctrl / Alt is typing
   into its first field and never a shortcut (`Stroke::is_number_key`).
   Likewise an open dialog with no field focused: a number goes into its
   first value field (above).
5. Otherwise the key runs the command of the table.

## Storage

Per user, with the preferences (`prefs.rs`) under the key `shortcuts`, never in
a part file: `{"version": 1, "bindings": {"<command id>": ["Ctrl+Q", ...]}}`,
overrides only. Reading is forgiving: an unreadable file is the defaults, a
reserved key or a key used twice is dropped (table order decides), a command id
this version does not know and an entry with a key it cannot read are kept and
written back, so a file of a newer version survives. The same on the web. Two keys need no new version: `"S R"` is a string like the others,
and a program that does not know it keeps the entry unused.

**Save to File... / Load from File...** in the editor: the same text as a file
(`keyboard-shortcuts.json`), so a person has the same keys on another computer. A file
takes the place of all own bindings. Before that the editor shows every command whose
shortcuts change, and what of the file is not used: reserved keys, clashes within the
file or with a default, commands and keys this version does not know
(`shortcuts::Loading`). **Use These** puts it into the draft, OK applies it. A browser
downloads and asks for the file.

## The editor

A window (`kangal-app/src/shortcut_editor.rs`) over `shortcuts::ShortcutEditor`, a
draft kept by the session (`Session::open_shortcut_editor`, `shortcut_editor`,
`shortcut_editor_mut`, `shortcut_rows`):

- a search box and a list of every command (name, where it lives, as in the
  tool search, and its shortcuts; changed ones in bold). The options of a tool's
  own window (Profile's segment types) are not listed.
- Select a row, **Assign**, press the combination: it is added to the command at once. **Assign Two
  Keys** records two presses as one shortcut.
  A reserved key is refused with the reason in the status line.
- A combination another command has shows a line "X is already the shortcut of
  Y. Reassign it to Z?" with **Reassign** (Y loses it) and **Keep**; a key that starts
  others names all of them. Nothing moves silently.
- **Clear** removes the command's shortcuts, **Reset** gives back its defaults
  (a default another command took meanwhile stays with that command), **Reset
  all** does it for every command.
- **OK** applies the draft and stores it (`take_shortcuts_change`), **Cancel**,
  the close button and Esc drop it: the same rule as Options.

## MCP

`get_shortcuts` (every command with its shortcuts, defaults and whether it was
changed, plus the reserved keys), `set_shortcut` (`command`, `shortcut`, `add`,
`reassign`; a conflict is an error naming the other command and changes
nothing until `reassign: true`; two keys as `"S R"`), `clear_shortcut`, `reset_shortcuts`
(`command` or `all`), `export_shortcuts` and `import_shortcuts` (`preview: true` only
tells what would change and what is not used). They change the applied bindings directly; `list_commands`
and tool search rows carry the effective `shortcut`.
