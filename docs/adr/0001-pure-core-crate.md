# 0001. Pure core crate with thin Tauri adapters, not full DDD

- Status: Accepted
- Date: 2026-12-16

## Context

All business logic (codecs, metadata stripping, dedupe, video, PDF) lives in
Rust. Until 2026-12 it sat in `src-tauri/src/core/`, a module of the Tauri app
crate. Keeping it free of `tauri::` was a convention guarded by a CI `grep`
for `use tauri::`, which misses fully qualified paths and transitive use.

ReVault has no database, no server, no accounts and no long-lived domain
state: every feature is "take files, transform them, report results". The
domain is a set of independent file pipelines, not an aggregate model.

## Decision

- Business logic moves to its own crate, `revault-core` at `src-tauri/core/`
  (`publish = false`), a member of the `src-tauri/` workspace. Its
  `Cargo.toml` has no Tauri dependency, so the compiler enforces the boundary.
- Inside the crate, code is grouped by feature (`image/`, `video/`, `pdf/`,
  `tools/`, plus flat `privacy`, `dedupe`, `scanner`, `gif`, `paths`), not by
  layer.
- `src-tauri/src/commands/` stays the only Tauri-facing Rust: thin IPC
  adapters that receive arguments, run core work on a blocking thread, and
  return results. Code that needs `tauri::` (path resolver, events, app
  handle) stays in the adapter.
- No DDD layers (entities, repositories, application services), no
  single-implementation traits.

## Consequences

- A `tauri::` import in core is a build error, not a CI grep. The grep step
  is removed.
- Core is testable with plain `cargo test -p revault-core`, no Tauri runtime.
  Unit tests stay inline (`#[cfg(test)] mod tests`) next to the code.
- Adding a feature means: a core module, a thin command, a frontend feature
  folder. No extra layers to thread through.
- If ReVault ever gains persistent state or a second front end (CLI), the
  crate boundary is already the reuse point; layering can be revisited then.
