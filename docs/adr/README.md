# Architecture Decision Records

| ADR | Decision | Status |
|-----|----------|--------|
| [0001](0001-pure-core-crate.md) | Pure core crate with thin Tauri adapters, not full DDD | Accepted |
| [0002](0002-ipc-error-contract.md) | One IPC error contract: cancelled or failed | Proposed |
| [0003](0003-office-pdf-rejected.md) | No Office to/from PDF conversion | Accepted |
| [0004](0004-pdfium-single-thread-actor.md) | pdfium behind a single-thread actor | Accepted |
| [0005](0005-jxl-decode-only.md) | JPEG XL is decode-only | Accepted |
| [0006](0006-sidecars-on-demand.md) | ffmpeg and gifski downloaded on demand with pinned SHA-256 | Accepted |
| [0007](0007-offline-zero-telemetry.md) | Offline-only processing, zero telemetry, no telemetry toggle | Accepted |

New ADR: copy the shape of an existing one (Status, Date, Context, Decision, Consequences), take the next number, add a row here.
