# Contributing to ReVault

Thanks for helping. ReVault is **open source, but not open contribution**: anyone can read, build, fork and use the code under the MIT license, but pull requests are open to collaborators only. One maintainer writes every change, with AI coding agents, and reviews it before it ships.

Why: it keeps the quality even, keeps answers fast, and means nobody spends an evening on a pull request that then sits unreviewed. SQLite, Lua, tldraw, PocketBase and OpenAI Codex work the same way. What helps most is a precise report, and that is what the rest of this page is about.

## How you can help

- **Report a bug** with the [bug form](https://github.com/revaultapp/revault/issues/new?template=bug_report.yml). Exact steps and a sample file that triggers it are what get a bug fixed in the next batch.
- **Fix a translation** with the [translation form](https://github.com/revaultapp/revault/issues/new?template=translation.yml). ReVault ships in English, Spanish, French, German and Brazilian Portuguese; native speakers are especially welcome.
- **Suggest an idea or ask a question** in [Discussions](https://github.com/revaultapp/revault/discussions). Upvote the ideas you want: votes decide what gets built next.
- **Show code.** If you already found the fix, push it to a branch on your fork and link it in the issue. It is read, and the fix is written in the main repository with credit to you.

Security problems never go in a public issue: see [SECURITY.md](SECURITY.md).

## What happens after you open an issue

1. **An AI assistant (Claude) triages it within minutes.** It only reads: it adds labels, checks for missing details and duplicates, and posts one comment that says it is automated. It cannot change code or close issues.
2. **If details are missing**, the issue is labelled `needs-info`. Reply to keep it open; without a reply it closes after 14 days, and you can reopen it with the details at any time.
3. **The maintainer reviews it** and labels it `approved` when it will be fixed. Bugs come before everything else.
4. **Fixes ship in batches.** The fix closes your issue when it is merged and goes out with the next release.

## Credit

Every reporter whose issue led to a fix or translation in a release is thanked by GitHub handle in that release's notes.

## Build from source

You do not need this to report a bug, but it is how you test a fix on your fork.

### Prerequisites
- [Rust](https://rustup.rs/), installed with rustup: it picks the version in `rust-toolchain.toml` (the code supports 1.94 or newer)
- [Node.js](https://nodejs.org/) (v22.19+)
- [pnpm](https://pnpm.io/) 11 (pinned in `package.json`; a newer pnpm switches to it automatically)
- Platform-specific Tauri dependencies: [Tauri Prerequisites](https://v2.tauri.app/start/prerequisites/). On Debian or Ubuntu, CI installs:
  ```bash
  sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libxdo-dev libssl-dev nasm
  ```

### Getting Started

```bash
# Clone the repository
git clone https://github.com/YOUR_USERNAME/revault.git
cd revault

# Install frontend dependencies
pnpm install

# Once per clone: fetch the pinned pdfium library used by PDF → Images (bash; use Git Bash on Windows)
./scripts/fetch-pdfium.sh

# Run in development mode
pnpm tauri dev

# Run Rust tests (app crate and core crate)
cd src-tauri && cargo test
```

### Checks

CI runs these on every change:

```bash
pnpm format:check   # Prettier (fix with `pnpm format`)
pnpm check          # svelte-check / TypeScript
pnpm test           # Vitest
pnpm build

cd src-tauri
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

Rust coverage: `cargo cov` (HTML report) or `cargo cov-summary` from `src-tauri/`, after `cargo install cargo-llvm-cov`.

### Project structure

- `src/` — Frontend (Svelte 5 + TypeScript). `src/lib/ipc/` is the only code that talks to Tauri; features live in `src/lib/features/<feature>/`, shared components in `src/lib/ui/`. Import with `#lib/<path>.<ext>`.
- `src-tauri/src/commands/` — Tauri IPC commands (thin layer, app crate `revault`)
- `src-tauri/core/` — Core Rust logic, crate `revault-core` (no Tauri dependency, testable)

See [ARCHITECTURE.md](../ARCHITECTURE.md) for the full layout and the key decisions behind it.

### Guidelines for code

- All code, comments, commits, and docs in **English**
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/) (`fix(privacy): ...`, `feat(video): ...`, `docs: ...`)
- User-facing strings go through i18n and need an entry in every locale under `src/lib/shared/i18n/locales/`
- No new network calls or telemetry; see [Offline only](../ARCHITECTURE.md#offline-only-zero-telemetry)
- Rust code: `cargo fmt` + `cargo clippy`
- Frontend code: TypeScript strict mode, formatted with Prettier (`pnpm format`)
- Test your changes on macOS/Windows/Linux when possible
