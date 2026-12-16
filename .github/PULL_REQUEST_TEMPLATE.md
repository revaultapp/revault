## Type of Change

- [ ] Bug fix (non-breaking change fixing an issue)
- [ ] New feature (non-breaking change adding functionality)
- [ ] Breaking change (fix or feature causing existing functionality to change)
- [ ] Refactoring (code cleanup with no functional change)
- [ ] Documentation
- [ ] Chore (dependency updates, config, CI/CD)

## Description

<!-- Explain what changed and why. Be specific about the "why" — it helps reviewers understand intent. -->

## Security & Architecture Checklist

- [ ] **No new `unwrap()`/`expect()` outside tests** — Production code uses `?`, `match`, or `.unwrap_or_default()`. If added, include `// SAFETY:` comment justifying the panic.
- [ ] **Filesystem I/O validated via `revault_core::paths`** — All new filesystem operations pass through `src-tauri/core/src/paths.rs` validation before touching the system.
- [ ] **No secrets in diff** — No API keys, credentials, private keys, or sensitive data committed.
- [ ] **No Tauri in `revault-core`** — Business logic stays in `src-tauri/core/` (no Tauri dependency, so a `tauri::` import fails to compile); only `src/lib/ipc/` imports `@tauri-apps/*` (enforced by `ipc/boundary.test.ts`).
- [ ] **New dependencies reviewed for license** — If adding a crate, license is compatible (MIT, Apache 2.0, BSD, etc.) and cross-platform. Run `cargo deny check licenses` (from `src-tauri/`) to verify.
- [ ] **`unsafe` blocks justified** — Every `unsafe` has a `// SAFETY:` comment explaining why it's sound.

## Testing

- [ ] Tests added or updated for new logic (unit tests in `src-tauri/core/src/**/*.rs` or Vitest in `src/lib/**/*.test.ts`)
- [ ] **OR** N/A — no testable logic added (e.g., pure documentation, config-only changes)
- [ ] `cargo nextest run --workspace` passes (Rust)
- [ ] `pnpm test` passes (Frontend)

## Platform Testing

- [ ] Linux ✓ (CI ubuntu-22.04)
- [ ] macOS ✓ (CI macos-latest)
- [ ] Windows ✓ (CI windows-latest)

---

**No CI required:** If this is a doc-only or config-only change, you may check "N/A" on tests above. All other changes must pass the full test suite.
