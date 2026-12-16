# 0002. One IPC error contract: cancelled or failed

- Status: Proposed (lands in the same release as the restructure)
- Date: 2026-12-16

## Context

Commands return `Result<T, String>`. Cancellation is signalled by the string
`"cancelled"` from four cancellable jobs (video compress, audio extract, GIF
export, PDF to images), and the frontend detects it with
`msg.includes("cancelled")`. Any error message that happens to contain the
word is misread as a cancel, and IPC catch blocks across stores and pages
format unknown errors ad hoc with `String(e)`.

Inside core, errors follow two families on purpose: simple encode/decode ops
return `Box<dyn Error>`; cancellable job ops return already formatted
`String` messages.

## Decision

- One serialized error type in core, used by every command:

  ```rust
  #[derive(Debug, serde::Serialize)]
  #[serde(tag = "kind", content = "message", rename_all = "snake_case")]
  pub enum Error { Cancelled, Failed(String) }
  ```

  Wire shape: `{"kind":"cancelled"}` or `{"kind":"failed","message":"..."}`.
- Convert only at the boundary (`From<String>`, `From<&str>`,
  `From<Box<dyn Error>>`). Core keeps its two internal families; only the
  four cancellable jobs return `Error::Cancelled` directly.
- The frontend reads errors through `ipc/` helpers (`isCancelled(e)`,
  `errorMessage(e)`), never by matching message text.

## Consequences

- Cancel detection is a tag check, not a substring match.
- One error shape for all commands, so stores and pages share one handler.
- Changing every command signature is mostly `?` or `.map_err(Into::into)`,
  guided by the compiler.
- Per-file batch results (`StripResult.error`, etc.) are data, not errors,
  and keep their `Option<String>` field.
