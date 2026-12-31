# Guide and help

**Belongs here:** what people read: the guide, the help of each tool, words in the window, examples.

**Where:** `docs/guide`, `help/` of each command crate (makes [TOOLS.md](../TOOLS.md)), `TEXT` tables, `docs/examples`,
`tools/guide.py`. Notes: [tool library](../design/tool-library.md), [tool search](../design/tool-search.md).

## The standard

| Of | What holds |
|---|---|
| Reader | Somebody who has never seen the program. Short plain sentences, no word of the code |
| Order | By what the person wants to do, then by command |
| Help of a tool | What it does, when to use it, the steps, values with units, limits |
| Truth | Says only what is so today; what is missing stands under limits |
| Example | Runs as it stands |
| Names | The same thing has the same name in window, help, guide and answers to agents |
| Others | No other program is named |

## With every change

- Help and words go with the command, in the same piece of work.
- After it: write TOOLS.md, then `python tools/guide.py`, then `--check`. Generated parts are never edited by hand.
- A changed look: the pictures of the guide that show it.

## Tests

`every_command_has_exactly_one_entry_and_every_entry_a_command`, `every_entry_says_what_it_does_and_how_in_english`,
`every_file_and_test_the_library_names_exists`, `tools_md_is_up_to_date`, `every_synonym_names_a_command`;
by hand `tools/guide.py --check`; recipes of [agents.md](../guide/agents.md) run as tests.

## Who else is touched

Tool search and the pages for agents read the same texts.

## Judged here

- The same question twice: the guide is at fault.
- A word people search for that finds nothing: a synonym for the search, and perhaps a better name.
