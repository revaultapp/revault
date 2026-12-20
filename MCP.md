# Use ReVault from your AI assistant (MCP)

ReVault includes a [Model Context Protocol](https://modelcontextprotocol.io) server.
It works with any MCP-compatible assistant that can start a local (stdio) server:
Claude Desktop, Claude Code, Cursor, VS Code and others. ChatGPT is not one of them:
it only connects to remote servers.

The server is the ReVault app itself, started with `mcp`:

```
revault mcp --allow <folder> [--allow <folder> ...]
```

It opens no window and no network port. It reads JSON-RPC on stdin and writes it on
stdout; its few log lines go to stderr.

## What it can do

| Tool | What it does | Changes files? |
|---|---|---|
| `scan_folder` | Counts the images in a folder and their size by type | No |
| `find_duplicates` | Finds identical (`exact`) or visually similar (`similar`) images | No |
| `read_metadata` | Says which images reveal location, device, date or author | No |
| `optimize_images` | Compresses images, or converts them with `format` (JPEG, PNG, WebP, AVIF) | Writes new files |
| `resize_images` | Resizes images to fit a width and height | Writes new files |
| `strip_metadata` | Writes copies without the chosen metadata | Writes new files |
| `pdf_optimize` | Shrinks PDFs and can strip their metadata | Writes new files |
| `pdf_merge` | Merges PDFs into one | Writes a new file |
| `images_to_pdf` | Makes one PDF from images | Writes a new file |
| `review_in_revault` | Opens ReVault on the Duplicates, Privacy or Optimize screen with the files loaded | No |

It also offers three prompts: `prepare_photos_for_web`, `clean_duplicates` and
`privacy_check`.

## What it never does

- It never deletes, moves or overwrites a file. New files get a suffix
  (`_compressed`, `_converted`, `_resized`, `_stripped`) next to the original or in
  the `output_dir` you name, and a free name if that one is taken.
- To delete duplicates, the assistant calls `review_in_revault`. ReVault opens with
  the duplicate groups, and you choose what goes to the Trash.
- It never touches a path outside the `--allow` folders. Each path is resolved first,
  including `..` and symbolic links, so a link that points outside is refused.
- It never enters photo libraries managed by another app (Photos, Lightroom,
  Capture One, Final Cut, iMovie), even inside an allowed folder.
- It makes no network request and downloads nothing. Video, OCR and the other tools
  that need a downloaded engine are not offered here yet.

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

## Install

Use the full path of the ReVault executable:

- macOS: `/Applications/ReVault.app/Contents/MacOS/revault`
- Windows: `revault.exe` in the folder ReVault was installed to, for example
  `C:\Program Files\ReVault\revault.exe`
- Linux: `revault` (on the `PATH` with the `.deb` and `.rpm` packages), or the
  full path of the `.AppImage` file

Replace the example folders with your own. Add one `--allow` per folder.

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

### VS Code

In `.vscode/mcp.json`, or your user `mcp.json` (command **MCP: Open User
Configuration**). Note the top-level key is `servers`:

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

## Notes

- On macOS the assistant starts ReVault, so the system may ask whether the
  assistant may access Desktop, Documents or Downloads.
- Long tool calls run one at a time. `find_duplicates` reports progress and stops
  when the assistant cancels it.
- Calls take at most 1000 files. `find_duplicates` returns at most 200 groups and
  counts the rest; ReVault shows them all.
