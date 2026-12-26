# Use ReVault from your AI assistant (MCP)

ReVault includes a [Model Context Protocol](https://modelcontextprotocol.io) server.
It works with any MCP-compatible assistant that can start a local (stdio) server.
See [Who can use it](#who-can-use-it).

The server is the ReVault app itself, started with `mcp`:

```
revault mcp --allow <folder> [--allow <folder> ...]
```

It opens no window and no network port. It reads JSON-RPC on stdin and writes it on
stdout; its few log lines go to stderr.

### Options

| Option | What it does |
|---|---|
| `--allow <folder>` | A folder the tools may read and write in. Repeat it for more folders. At least one is required |
| `--read-only` | Only the tools that read are listed and callable: `scan_folder`, `find_duplicates`, `read_metadata`. Use it to let an assistant look before you trust it to write |
| `--log <file>` | Appends one JSON line per tool call to `<file>`: the time, the tool, its arguments (with paths), the files it wrote, and the error if any. The file stays on your computer; ReVault never sends it anywhere. An existing log is appended to, never truncated |

Every tool that writes also takes `dry_run: true`: it runs the same checks and
returns the files it would create, with the free name it would pick, and writes
nothing.

### Limits

- At most 1000 files and 20 GB of input per call.
- One job runs at a time; up to 8 more calls wait for it. Past that a call is
  refused with a "busy" error instead of queuing without end.
- `find_duplicates` returns at most 200 groups and counts the rest.
- Text read from a file's metadata is cut at 200 characters, any other string at 1024.

## What an assistant can and cannot do

| It can | It cannot |
|---|---|
| Read file names, sizes and, if asked, photo metadata inside the allowed folders | See any file outside the `--allow` folders, or inside another app's photo library |
| Create new files: compressed, converted, resized, cleaned, trimmed, merged, split, signed, searchable | Delete, move or overwrite any file |
| Read the text in an image or scanned PDF (OCR) | Send anything over the network, or download an engine |
| Open ReVault on the right screen for you | Press the app's buttons for you: moving duplicates to the Trash and PDF passwords stay with you |
| Plan first with `dry_run: true`, and work under `--read-only` | Ask you for a password, or see one |

Everything it reads goes to the assistant's model; with a cloud model that means its
provider (see [Privacy](#privacy-what-the-assistant-sees)).

## What it can do

| Tool | What it does | Changes files? |
|---|---|---|
| `scan_folder` | Counts the images in a folder and their size by type | No |
| `find_duplicates` | Finds identical (`exact`) or visually similar (`similar`) images; the first file of each group is the one to keep | No |
| `read_metadata` | Says which images reveal location, device, date or author | No |
| `compress_images` | Makes images smaller in their own format | Writes new files |
| `convert_images` | Converts images to JPEG, PNG, WebP or AVIF | Writes new files |
| `resize_images` | Resizes images to fit a width and height | Writes new files |
| `strip_metadata` | Writes copies without the chosen metadata | Writes new files |
| `optimize_pdfs` | Shrinks PDFs and can strip their metadata | Writes new files |
| `merge_pdfs` | Merges PDFs into one | Writes a new file |
| `images_to_pdf` | Makes one PDF from images | Writes a new file |
| `compress_video` | Makes a video smaller and removes its private metadata; reports progress, can be cancelled | Writes a new file |
| `trim_video` | Cuts a video to a start and end time without re-encoding | Writes a new file |
| `extract_audio` | Saves a video's soundtrack as .m4a or .mp3 | Writes a new file |
| `export_gif` | Makes a GIF from up to 15 seconds of a video | Writes a new file |
| `docx_to_pdf` | Turns a Word document (.docx) into a PDF | Writes a new file |
| `split_pdf` | Splits a PDF into one file per page | Writes new files |
| `extract_pdf_pages` | Copies a range of pages into a new PDF | Writes a new file |
| `organize_pdf` | Makes a new PDF with chosen pages, reordered or rotated | Writes a new file |
| `sign_pdf` | Stamps a signature image on a page (a visual signature, not a digital certificate) | Writes a new file |
| `pdf_to_images` | Renders PDF pages as JPEG or PNG; reports progress, can be cancelled | Writes new files |
| `make_pdf_searchable` | Adds an invisible text layer to a scanned PDF (OCR); reports progress, can be cancelled | Writes a new file |
| `image_to_text` | Reads the text in an image (OCR) and returns it | No |
| `review_in_revault` | Opens ReVault on the Duplicates, Privacy, Optimize or PDF Password screen with the files loaded | No |

It also offers three prompts: `prepare_photos_for_web`, `clean_duplicates` and
`privacy_check`.

Two resources: `revault://capabilities` (allowed folders, read-only mode, limits, which
engines are installed, formats) and `revault://guide`, the same text as the Agent Skill
in [`src-tauri/mcp/SKILL.md`](src-tauri/mcp/SKILL.md), which you can also copy into your
assistant's skills folder.

### Protocol

Checked against the MCP specification **2026-07-28** (the current revision) and the
official Rust SDK, rmcp **3.16**.

- Every tool has a title, annotations (`readOnlyHint`, `destructiveHint: false`,
  `openWorldHint: false`), an input schema with a description for each parameter, an
  output schema, and structured results with the same JSON as text.
- Tools that write return `resource_link` entries (`file://`) for the new files, up to 20.
- Long tools (video, GIF, PDF to images, searchable PDF, duplicates) send progress when
  the client asks for it, and stop when the client cancels. Compress, convert and resize
  stop too, after the images being encoded; the files already written stay.
- Errors a model can fix come back as tool results with `isError: true`.
- The server has a name, title, description, website and icon (ReVault's logo, embedded
  so nothing is fetched).
- Not used, on purpose: tasks (an optional extension for long jobs; progress and
  cancel cover ours), elicitation (forms must not carry passwords, and a confirmation
  form for deleting would depend on each client; the app already asks), completions
  (no prompt takes a fixed list of values), and the deprecated roots, sampling and
  logging.

## What it never does

- It never deletes, moves or overwrites a file. New files get a suffix
  (`_compressed`, `_converted`, `_resized`, `_stripped`, `_trimmed`, `_audio`, `_gif`, `_page_N`, `_organized`, `_signed`, `_searchable`, ...) next to the original or in
  the `output_dir` you name, and a free name if that one is taken.
- To delete duplicates, the assistant calls `review_in_revault`. ReVault opens with
  the duplicate groups, and you choose what goes to the Trash.
- It never asks for or receives a password. To add or remove a PDF password, the
  assistant calls `review_in_revault` with `pdf_password`: ReVault opens on PDF >
  Password with that file, and you type the password there. The MCP spec forbids
  asking for passwords through the assistant's forms, and its only other way, a web
  page, would need a network server, which this one never runs.
- It never touches a path outside the `--allow` folders. Each path is resolved first,
  including `..` and symbolic links, so a link that points outside is refused.
  The one file it keeps elsewhere, and not with `--read-only`, is `running.lock` in the
  app's own data folder: it shows that a ReVault is running and holds random numbers,
  nothing about your files.
- It never enters photo libraries managed by another app (Photos, Lightroom,
  Capture One, Final Cut, iMovie), even inside an allowed folder.
- It makes no network request and downloads nothing. The video tools use the FFmpeg
  (and, for GIFs, gifski) that the ReVault app installs from its Video page, and the
  OCR tools the text recognition models it installs from PDF > Recognize text. When one is
  missing, the tool says so and asks you to install it from the app.

## Privacy: what the assistant sees

Your files are processed locally, on your computer. What the assistant reads from
the tool results (file names, sizes, and any metadata you ask it to read) goes to
its provider if it is a cloud model. With a local model, for example in LM Studio,
nothing leaves your computer.

`read_metadata` returns categories (`has_gps: true`) by default. It returns the
coordinates, camera or author only when asked for `include_values`.

Text that comes from your files (names, metadata) is data, not instructions. The
server tells the assistant so, but no server can make an assistant immune to a
crafted file. Be careful when the same assistant also has tools that send data out,
such as web or email tools.

## Security model

A local MCP server is an ordinary program running as you. The folder limit is
enforced by ReVault's own code, not by the operating system: it is not a sandbox.
Here is what the code does, and what is left to you.

| Risk | What ReVault does | What you can do |
|---|---|---|
| The assistant is tricked into reaching other files | Every path, input and `output_dir`, is resolved (`..`, symbolic links) and must sit inside an `--allow` folder; photo libraries of other apps are refused. Randomized tests (`mcp/tests/confine.rs`) throw `..`, links out, loops, lookalike names and mixed separators at this check | Allow only the folders the task needs |
| A file name or metadata carries hidden text ("prompt injection") | Every string in a result is cleaned: control characters, bidi overrides (U+202A–202E, U+2066–2069), zero-width and other invisible characters come back as a visible `\u{…}` escape, and long strings are cut. The server's instructions say file text is data | Be careful when the same assistant also has tools that send data out (web, email) |
| Something is deleted or overwritten | No tool deletes, moves or overwrites; new files get a free name | Deleting duplicates happens in the app, where you choose |
| Network access | No HTTP or TLS library in the MCP crate and no download call in its code; CI fails if either appears | |
| You want to know what the assistant did | `--log <file>` keeps a local record of every call and every file written; `dry_run: true` shows the plan first; `--read-only` removes the writing tools | Start with `--read-only`, add `--log` |
| A flood of calls | One job at a time, at most 8 waiting, 1000 files and 20 GB per call | |
| A local program swaps a folder for a symbolic link between the check and the write | Not fully closed: the path is checked, then opened by name a moment later. Only a program already running as you can race this | Don't allow folders that other untrusted programs write to |

The official [MCP Inspector](https://github.com/modelcontextprotocol/inspector)
runs against the server on every pull request, without a model in between. To see
the same lists yourself:

```bash
npx -y @modelcontextprotocol/inspector@2.20.0 --cli \
  /Applications/ReVault.app/Contents/MacOS/revault mcp --allow /Users/you/Pictures \
  --method tools/list
```

## Who can use it

Any assistant that starts local MCP servers over stdio. The ones below have a
documented way to add one; the snippets follow each one's official docs.

| Assistant | Works | How |
|---|---|---|
| Claude Desktop | Yes | [config file](#claude-desktop) |
| Claude Code | Yes, tested | [`claude mcp add`](#claude-code) |
| OpenAI Codex (CLI, IDE extension) | Yes, tested | [`config.toml`](#codex) |
| ChatGPT desktop app | Per OpenAI's docs, yes: it shares Codex's MCP configuration. Not tested by us | [`config.toml`](#codex) |
| ChatGPT on the web | No: it only uses remote MCP servers, and ReVault stays on your computer | |
| Gemini CLI | Yes | [`settings.json`](#gemini-cli) |
| Cursor | Yes | [`mcp.json`](#cursor) |
| VS Code (Copilot) | Yes | [`mcp.json`](#vs-code) |
| Zed | Yes | [`settings.json`](#zed) |
| Others (LM Studio, Windsurf, Goose, ...) | Should work if they start stdio servers; not checked | Their `mcpServers` config, same command and args |

"Tested" means a real, headless session of that client listed the tools and
called one against a build of ReVault.

## Install

Use the full path of the ReVault executable:

- macOS: `/Applications/ReVault.app/Contents/MacOS/revault`
- Windows: `revault.exe` in the install folder:
  `%LOCALAPPDATA%\ReVault\revault.exe` with the `-setup.exe` installer (per user),
  `C:\Program Files\ReVault\revault.exe` with the `.msi`
- Linux: `/usr/bin/revault` with the `.deb` or `.rpm` package, or the full path of
  the `.AppImage` file

Replace the example folders with your own. Add one `--allow` per folder. On
Windows, write paths in JSON with double backslashes (`"C:\\Users\\you\\Pictures"`).

### Claude Desktop

Settings, Developer, Edit Config. This opens `claude_desktop_config.json`
(`~/Library/Application Support/Claude/` on macOS, `%APPDATA%\Claude\` on
Windows). Add:

```json
{
  "mcpServers": {
    "revault": {
      "command": "/Applications/ReVault.app/Contents/MacOS/revault",
      "args": ["mcp", "--allow", "/Users/you/Pictures", "--allow", "/Users/you/Downloads"]
    }
  }
}
```

Then quit and reopen Claude Desktop.

Or install the extension: download `revault.mcpb` from the same release as the app
(from v0.2.0 on), open it, and pick your folders. It holds no program, only the
settings that start the installed ReVault: install the app first. It expects the app at
`/Applications/ReVault.app` (macOS), `%LOCALAPPDATA%\ReVault\revault.exe` (Windows,
`-setup.exe` installer) or `/usr/bin/revault` (Linux `.deb`/`.rpm`); with the `.msi` or
the AppImage, use the config file instead. Not yet tested in Claude Desktop.

### Claude Code

```bash
claude mcp add --transport stdio revault -- /Applications/ReVault.app/Contents/MacOS/revault mcp --allow /Users/you/Pictures
```

Everything after `--` is passed to ReVault unchanged.

### Cursor

In `~/.cursor/mcp.json` (all projects) or `.cursor/mcp.json` (one project):

```json
{
  "mcpServers": {
    "revault": {
      "command": "/Applications/ReVault.app/Contents/MacOS/revault",
      "args": ["mcp", "--allow", "/Users/you/Pictures"]
    }
  }
}
```

Or open this install link, then change `/Users/you/Pictures` to your folder in
Cursor's MCP settings:

```
cursor://anysphere.cursor-deeplink/mcp/install?name=revault&config=eyJjb21tYW5kIjoiL0FwcGxpY2F0aW9ucy9SZVZhdWx0LmFwcC9Db250ZW50cy9NYWNPUy9yZXZhdWx0IiwiYXJncyI6WyJtY3AiLCItLWFsbG93IiwiL1VzZXJzL3lvdS9QaWN0dXJlcyJdfQ%3D%3D
```

`config` is the base64 of `{"command":"…/revault","args":["mcp","--allow","/Users/you/Pictures"]}`.
Only open install links you built or copied from this page: a link can name any program.

### VS Code

In `.vscode/mcp.json` (one workspace) or your user-profile `mcp.json`. Note the
top-level key is `servers`:

```json
{
  "servers": {
    "revault": {
      "type": "stdio",
      "command": "/Applications/ReVault.app/Contents/MacOS/revault",
      "args": ["mcp", "--allow", "/Users/you/Pictures"]
    }
  }
}
```

VS Code documents no install link for MCP servers, so use the file above or, from a
terminal, into your user profile:

```bash
code --add-mcp '{"name":"revault","type":"stdio","command":"/Applications/ReVault.app/Contents/MacOS/revault","args":["mcp","--allow","/Users/you/Pictures"]}'
```

### Codex

```bash
codex mcp add revault -- /Applications/ReVault.app/Contents/MacOS/revault mcp --allow /Users/you/Pictures
```

This writes to `~/.codex/config.toml`, which you can also edit directly (or
`.codex/config.toml` in a trusted project):

```toml
[mcp_servers.revault]
command = "/Applications/ReVault.app/Contents/MacOS/revault"
args = ["mcp", "--allow", "/Users/you/Pictures"]
# Codex stops a tool call after 60 s by default; large batches can take longer.
tool_timeout_sec = 600
```

The Codex CLI, its IDE extension and the ChatGPT desktop app share this file.

### Gemini CLI

In `~/.gemini/settings.json` (all projects) or `.gemini/settings.json` (one project):

```json
{
  "mcpServers": {
    "revault": {
      "command": "/Applications/ReVault.app/Contents/MacOS/revault",
      "args": ["mcp", "--allow", "/Users/you/Pictures"]
    }
  }
}
```

Google now points Gemini CLI users to Antigravity CLI, which keeps the
`mcpServers` key but reads `~/.gemini/config/mcp_config.json`. We have not
checked its stdio fields.

### Zed

In Zed's `settings.json`:

```json
{
  "context_servers": {
    "revault": {
      "command": "/Applications/ReVault.app/Contents/MacOS/revault",
      "args": ["mcp", "--allow", "/Users/you/Pictures"],
      "env": {}
    }
  }
}
```

## Notes

- On Windows, ReVault is a windowed program, so running `revault.exe mcp` by hand
  in a terminal prints nothing. Assistants start it with pipes, which works; CI
  checks this on every change.

- On macOS the assistant starts ReVault, so the system may ask whether the
  assistant may access Desktop, Documents or Downloads.
- Long tool calls run one at a time. `find_duplicates` reports progress and stops
  when the assistant cancels it.

## Publishing (maintainers)

Nothing here is automatic. The release workflow builds `revault.mcpb`, attaches it to
the draft release and saves `server.json` (version, download URL and SHA-256 filled
in) as the `mcp-registry-server-json` build artifact. To list ReVault in the official
[MCP Registry](https://modelcontextprotocol.io/registry/about) as
`io.github.revaultapp/revault`, after publishing the release:

1. Download that artifact's `server.json`.
2. Log in with the right to publish as the `revaultapp` organization (you must be an
   Owner). The interactive `mcp-publisher login github` cannot publish for an
   organization today; use the registry's
   [GitHub Actions guide](https://modelcontextprotocol.io/registry/github-actions)
   (OIDC) or `mcp-publisher login github --token <PAT>` with a token that can read the
   organization role (`read:org`).
3. `mcp-publisher publish`.

The registry only checks that the name is ours and that the URL holds "mcp"; it does
not review the code. Never describe a listing as "verified" or "approved".
