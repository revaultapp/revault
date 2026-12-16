# Contributing to ReVault

Thank you for your interest in contributing to ReVault!

## Development Setup

### Prerequisites
- [Rust](https://rustup.rs/) 1.94 or newer (latest stable recommended; `rust-toolchain.toml` selects stable)
- [Node.js](https://nodejs.org/) (v22.19+)
- [pnpm](https://pnpm.io/) 11 (pinned in `package.json`; a newer pnpm switches to it automatically)
- Platform-specific Tauri dependencies: [Tauri Prerequisites](https://v2.tauri.app/start/prerequisites/)

### Getting Started

```bash
# Clone the repository
git clone https://github.com/YOUR_USERNAME/revault.git
cd revault

# Install frontend dependencies
pnpm install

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
- Rust code: `cargo fmt` + `cargo clippy`
- Frontend code: TypeScript strict mode, formatted with Prettier (`pnpm format`)
- Test your changes on macOS/Windows/Linux when possible
