# The map of abilities and the tool sets

Built. An assistant that connects and has never heard of the program must know from the first message on
what it can do, and must not lose its memory to a list of tools before the first step. What it was before:
instructions that spoke of a sketch and a pad only, and a list of 118 tools with 450,000 characters.

## The map

`crates/kangal-mcp/src/map/aims.json` holds the aims, things a person wants to do: a key, a line that says what can be
done, other words for it, how to begin, the limits, the recipes, the chapter of the guide, the tool sets,
the aims next to it, and with what in front it is possible. That is all that is written by hand. The rest is
joined to it when it is asked for:

| Part | Comes from |
|---|---|
| Which commands belong to an aim | patterns: an id, a beginning (`sm_*`), a group of the ribbon (`group:Sketcher `). An id fits better than a beginning, a long beginning better than a short one, both better than a group. So a new command stands on the map by itself |
| Abilities of an aim | the groups of the ribbon its commands stand in (`help::sections`) |
| What a command does, its steps and limits | the tool library |
| The keys of its dialog | the command itself, made on an empty document of its kind (`command::create`). The document of the user is not touched, and the page is the same for everyone |
| Studies | their question (`Kind::question`) |
| Recipes | the blocks of `docs/guide/agents.md` that a test runs |

A study kind is put to its aim by its id; the test says when one is forgotten. The commands of plugins stand under
`automate`.

Every page has at most 4,000 characters and names its neighbours:

```text
(nothing)                every aim, what is open and what is possible with it
strength                 begin, tools, recipes, abilities, limits, then ..., guide
strength/loads           the commands of a group
pad                      keys of the dialog, steps, limits, beside it
recipe, recipe/<key>     calls that run as they stand, and what must run before
guide, guide/<chapter>   the guide in parts, for clients that show no resources
```

`abilities {"aim": "will this bracket hold"}` looks for the words in aims, commands and summaries, and in the names of the blocks of graphs (`map/blocks.rs`), which no command makes; no model is asked. `list_commands` with a query names those blocks too, each with the call that places it.

### From the first message

A client may show its model the `instructions`, or not; the same for resources. So the top of the map is

1. in `instructions` (at most 3,000 characters),
2. in the description of `abilities`, the first tool of the list, by the titles of the aims,
3. in the answer of `abilities` without arguments, and at `openkangal://abilities`,
4. named once in a text beside the first good answer to a client that did not ask for it.

## Tool sets

Of the 450,000 characters 360,000 were output schemas. `outputSchema` is optional in protocol 2025-06-18; a client
uses it to check answers, not to call. The list leaves it out, `--output-schemas` puts it back.
With that option an answer also comes as `structuredContent` and holds to the schema (`tests/ai_ready.rs`); without it
an answer is told once, as text.

The rest is in sets (`tools/sets.rs`): the first one draws, computes, looks and saves; its list stays under 40,000
characters. `tool_sets {"on": "sketch"}` turns on another.

What the protocol allows and what clients do:

- `tools/list` may have pages (`nextCursor`). Clients read all of them, so pages save nothing.
- `notifications/tools/list_changed` says that the list is another one. Users of several clients report that it is
  ignored until the next start (seen in their trackers in December 2026; it changes with every version). So
  the answer of `tool_sets` holds the definitions itself.
- Some clients refuse a tool they have not listed. `call_tool` is on the first list and runs any tool.
- On stdio the notification follows the answer. Over HTTP the server has no stream outside a call, so
  `listChanged` is `false` there; `--tools all` or `--tools sketch,analysis` lists more from the start.

A tool that is not listed is not locked: called by its name it runs. Sets are about reading, not about rights.

### call_tool

It is taken apart before anything looks at the call (`sets::direct`, at the door of the mailbox and of the
handler): what follows sees the direct call. So a refusal, what stays with the person, `stop_calls`, the
picture of the window, progress and `document` are those of the tool. It does not run itself. Its description says that it
runs the tool it names, so that a client's question to its user has the name and the arguments in it.

### Several clients

Over HTTP each session has its own sets (`clients.rs`); a set is only turned on, never off, and nothing one client does
changes the list of another. Clients without a session share one record. 256 are remembered; one that was
forgotten begins again with the first set, and its calls work as before.

## For assistants that read files

`tools/guide.py` writes from the same file `docs/guide/skill/` (a start page and a page for each aim, plain Markdown)
and `docs/llms.txt`; `--check` says when they are out of date. It uses the aims also to put the commands into the
chapters of the guide.

## Adding

- **A command**: nothing, when its group or the beginning of its id is known. Else the test
  `every_command_and_every_study_has_one_aim` names it.
- **A study kind**: its id to the `commands` of its aim.
- **An aim**: a block in `aims.json`, a neighbour that leads to it, then `python tools/guide.py`.
- **A recipe**: a block in `docs/guide/agents.md`, its key (the title with `-`) to the aim.
- **Any of them**: write the list of what agents see again (`tests/seen_by_agents.rs`).
- **A tool**: its name to one of the sets; `every_tool_stands_in_one_set` says when it is missing.
