# 0007. Offline-only processing, zero telemetry, no telemetry toggle

- Status: Accepted
- Date: 2026-07-18

## Context

ReVault's users hand it personal photos, videos and documents, often to strip
location and device data before sharing. The product promise is that files
never leave the machine. A desktop app that phones home, even "anonymously",
breaks that promise and the trust behind it.

## Decision

- All processing is local. No account, no server, no cloud features.
- No telemetry, analytics, crash reporting or usage pings. Settings shows a
  static statement saying so, not a toggle: there is nothing to turn on.
- The only network requests are:
  - the update check against the GitHub release feed (`latest.json`), at
    startup and from Settings, and the update download, verified with the
    embedded updater public key;
  - the one-time sidecar downloads of ADR 0006, started by the user.

  Neither sends file contents, file names or usage data. Links the user
  clicks (for example release notes) open in the system browser.

## Consequences

- No product analytics: priorities come from issues, discussions and
  reproducible bug reports.
- A PR that adds a network call outside the two paths above, or any
  telemetry (even opt-in), is out of scope and will be declined.
