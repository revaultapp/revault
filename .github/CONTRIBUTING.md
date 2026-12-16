# Contributing to ReVault

Thanks for helping. Bug reports, fixes and translations are all welcome. For a new feature, open an issue first so we can agree on scope before you write code.

## Development Setup

### Prerequisites
- [Rust](https://rustup.rs/) 1.94 or newer (latest stable recommended; `rust-toolchain.toml` selects stable)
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

CI runs these; run them before opening a PR:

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

## Project Structure

- `src/` — Frontend (Svelte 5 + TypeScript). `src/lib/ipc/` is the only code that talks to Tauri; features live in `src/lib/features/<feature>/`, shared components in `src/lib/ui/`. Import with `#lib/<path>.<ext>`.
- `src-tauri/src/commands/` — Tauri IPC commands (thin layer, app crate `revault`)
- `src-tauri/core/` — Core Rust logic, crate `revault-core` (no Tauri dependency, testable)

See [ARCHITECTURE.md](../ARCHITECTURE.md) for the full layout and the key decisions behind it.

## Guidelines

- All code, comments, commits, and docs in **English**
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/) (`fix(privacy): ...`, `feat(video): ...`, `docs: ...`)
- User-facing strings go through i18n and need an entry in every locale under `src/lib/shared/i18n/locales/`
- No new network calls or telemetry; see [Offline only](../ARCHITECTURE.md#offline-only-zero-telemetry)
- Rust code: `cargo fmt` + `cargo clippy`
- Frontend code: TypeScript strict mode, formatted with Prettier (`pnpm format`)
- Test your changes on macOS/Windows/Linux when possible
