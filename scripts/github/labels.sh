#!/usr/bin/env bash
# Creates or updates the issue labels the contribution model uses (see .github/CONTRIBUTING.md).
# Idempotent: run it again after editing a colour or description. Existing labels not listed here are left alone.
# Usage: scripts/github/labels.sh [owner/repo]
set -euo pipefail

REPO="${1:-revaultapp/revault}"

label() { gh label create "$1" --repo "$REPO" --color "$2" --description "$3" --force; }

# Type (bug comes from the bug form, translation from the translation form)
label "bug"                "d73a4a" "Something does not work as it should"
label "translation"        "5319e7" "A wrong, unnatural or too long interface text"

# Lifecycle
label "needs-info"         "fbca04" "Waiting on the reporter; closes after 14 days without a reply"
label "needs-repro"        "fbca04" "Could not be reproduced from the report yet"
label "possible-duplicate" "cfd3d7" "The triage bot found similar issues; a human decides"
label "confirmed"          "0e8a16" "Reproduced by the maintainer"
label "approved"           "1d76db" "Maintainer only: queued for the next fix batch"
label "duplicate"          "cfd3d7" "Already reported elsewhere"
label "wontfix"            "ffffff" "Will not be worked on"
label "stale"              "ededed" "No reply to a request for information"

# Priority (maintainer only)
label "priority:high"      "b60205" "Fix in the next batch"
label "priority:low"       "c2e0c6" "Fix when there is time"

# Area, one per feature group (matches the bug form's "Where in the app")
label "area:home"          "bfdadc" "Home page and folder scan"
label "area:optimize"      "bfdadc" "Compress, Convert, Resize"
label "area:duplicates"    "bfdadc" "Duplicates"
label "area:privacy"       "bfdadc" "Privacy metadata scan and strip"
label "area:video"         "bfdadc" "Video compress, trim, audio, GIF"
label "area:pdf"           "bfdadc" "PDF tools"
label "area:ocr"           "bfdadc" "Text (OCR) from PDFs and images"
label "area:settings"      "bfdadc" "Settings, theme, language"
label "area:right-click"   "bfdadc" "Open with ReVault from the file manager"
label "area:mcp"           "bfdadc" "MCP server for AI assistants"
label "area:install"       "bfdadc" "Installers and in-app updates"
