# Security Policy

## Reporting a Vulnerability

**Do not open a public issue.** Use GitHub's [private vulnerability reporting](https://github.com/revaultapp/revault/security/advisories/new) or email **revaulthq@gmail.com**.

Include the ReVault version, your OS, and steps or a file that reproduces the problem. We aim to acknowledge reports within 48 hours and to ship a fix for critical issues within 7 days.

## Scope

ReVault opens files you give it and writes new files next to them, so the areas that matter most are:

- Parsing untrusted images, videos and PDFs (crashes, memory exhaustion, code execution).
- Path handling: writing outside the chosen folder or overwriting existing files.
- Metadata that survives a strip the app reports as complete.
- The ffmpeg/gifski downloads (pinned SHA-256) and the signed in-app updater.

Bugs in ffmpeg, gifski or pdfium themselves should also go upstream.

## Supported Versions

| Version | Supported |
|---------|-----------|
| latest  | Yes       |
