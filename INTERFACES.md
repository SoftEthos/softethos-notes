# SoftEthos Notes · Terminal and local AI use

Installed commands are `softethos-notes`, `softethos-notes-cli` and `softethos-notes-mcp`. The portable examples below use `./notes` and `./notes-mcp`. Opening the GUI in a terminal with `SOFTETHOS_NOTES_DB` set uses that path. Run `unset SOFTETHOS_NOTES_DB` to return to the chooser.

To work with an open notebook, click the path below its name and choose **Copy File Path**. Use that exact absolute path for `--db` in either the CLI or the MCP server. For example, if you created Long View in Documents, run `./notes --db "$HOME/Documents/Long View.bnotes" list`. The GUI remembers a folder for its file picker. This does not select a notebook for the CLI or MCP.

From the portable folder, point the tools at the same notebook as `./try-notes --trial`. The example assumes an empty trial. Use the exact path printed by the launcher. If you already have entries, substitute the ID printed when you add Jane.

```sh
export SOFTETHOS_NOTES_DB="$PWD/trial/Notes.bnotes"
./notes add 'Jane Smith'
./notes add 'Sent contracts' --parent 1
./notes capture --parent 1
```

Enter one line at a time. **Ctrl+D** on an empty line finishes capture.

```sh
./notes list
./notes show 1
./notes search contracts
./notes stats --json
```

`list` shows top-level notes. `show` displays an entry with its parent or a top-level note with its entries. `search` finds literal text on both levels. Pages count from the newest record, using `--limit` (1–500, default 100) and `--offset` (default 0). The terminal prints each page of entries in chronological order. JSON returns newest first. The installed programs are `softethos-notes-cli` and `softethos-notes-mcp`.

`--db` takes priority over `SOFTETHOS_NOTES_DB` and the normal notebook location. On Linux the default is `~/.local/share/softethos-notes/Notes.bnotes`. An absolute `XDG_DATA_HOME` replaces `~/.local/share`. `--actor` labels new entries. `copy` and `check` are local administrative commands described in [README.md](README.md).

When another writer is active, use the pair of flags printed at the end of the page, for example `--offset 50 --as-of 83`. The ID fixes the newest record eligible for the list, its counts and its entries. Omit both flags to start a fresh view. Using just an offset requests a position in the current live list.

### Contributor and session

`--actor` accepts a name of 1–128 characters. It defaults to `Unknown`. Each CLI launch, desktop window or MCP server connection gets its own random session. A single `capture` keeps the same session for every line. Use a new launch to change a CLI or MCP contributor. The desktop has its own saved name per edition.

```sh
./notes --actor Enkidont capture --parent 1
./notes --provenance list --by-actor Enkidont
./notes --json search reserve --by-method MCP
./notes list --since 2027-04-20T00:00:00.000Z --before 2027-04-21T00:00:00.000Z
```

The terminal includes UTC timestamps. `--provenance` adds the label, method and full session ID. A JSON note includes `created_at`, `actor`, `method` and `session_id`. All four fields are required. Use `--by-session` with the complete 32-digit hexadecimal ID. Filters span both levels, combine with text and use exact names. Methods are `Desktop`, `CLI` or `MCP`. The UTC interval includes the start and excludes the end. Repeat the same filters when paging.

For MCP, send `by_actor`, `by_session`, `by_method`, `since` or `before` to `search_notes`. Example arguments are `{"by_actor":"Enkidont","by_method":"MCP"}`. These are read filters. A write cannot set attribution fields. Anyone can choose a name at launch. Treat it as a declaration, never an access check.

### Named notebooks

The desktop accepts an existing notebook as one argument. Pass the same file to each tool that should work on it. The Linux installer names the commands `softethos-notes`, `softethos-notes-cli` and `softethos-notes-mcp`.

```sh
./softethos-notes "$HOME/Documents/Long View.bnotes" &
./notes --db "$HOME/Documents/Long View.bnotes" list
```

The two Linux launcher actions run `./softethos-notes --new-notebook` and `./softethos-notes --open-notebook`. Each takes no further arguments and requires a graphical display. An explicit selection takes precedence over environment and trial settings. Cancelling exits successfully. Use the separate CLI or MCP interface for headless access.

## Connect an assistant

Start the trial once to create the file. Configure a local MCP client to run the server over standard input and output. Replace both example paths with absolute paths on your machine.

```json
{
  "mcpServers": {
    "notes": {
      "command": "/absolute/path/to/notes-mcp",
      "args": ["--db", "/absolute/path/to/trial/Notes.bnotes"]
    }
  }
}
```

The default client can read the entire selected notebook. It may send results to a model provider. Use a separate trial for experiments. Add `"--write", "--actor", "Assistant"` to the argument list only when the assistant may add permanent entries. The actor label records attribution. It does not verify identity.

| Tool | Use |
| --- | --- |
| `search_notes` | Omit `q` and all filters for home. Supply `q` to search both levels. |
| `read_note` | Supply an `id` to read a note and its entries. |
| `note_stats` | Count top-level notes, entries and their total. |
| `create_note` | Write mode only. Supply `text` and optionally a top-level `parent_id`. |

### Reading long results

- For another page, repeat the same tool and query with `as_of` from the first reply and `offset` set to the latest `next_offset`. Stop when `next_offset` is absent. A page can be shorter than `limit` to keep messages small.
- MCP shows previews of long text. If a record has `next_text_offset`, keep its text and call `read_note` with that record’s `id` and `text_offset` set to that number. Append the returned text and repeat until `next_text_offset` is absent. Offsets count Unicode characters. Use `text_offset: 0` to start the text from the beginning without its children.
- A short write receipt still confirms the full entry. Local CLI and desktop reads keep the original text.

### Core requests

The desktop and `./notes request` use the same four operations, respectively `list`, `get`, `stats` and `add`. Each request accepts one JSON object. Supply `around_id` with `get` to locate a matching entry on an older page.

```sh
printf '%s\n' '{"op":"get","id":1,"around_id":2}' | ./notes request
```

Every save commits one permanent record. Blank text, NUL characters, text over 1 MiB and attempts to add a third level are rejected.
