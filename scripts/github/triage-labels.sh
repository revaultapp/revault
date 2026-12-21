#!/usr/bin/env bash
# The triage bot's only way to label: adds labels to the issue that triggered the workflow.
# Usage: scripts/github/triage-labels.sh bug area:video needs-info
# The issue number comes from the event payload, never from arguments, so the bot cannot touch
# another issue. Only the labels below are accepted: the bot can never add approved, confirmed,
# wontfix or a priority, which are the maintainer's decisions (approved starts a fix batch).
set -euo pipefail

ISSUE=$(jq -r '.issue.number // empty' "${GITHUB_EVENT_PATH:?GITHUB_EVENT_PATH not set}")
[[ "$ISSUE" =~ ^[0-9]+$ ]] || { echo "Error: no issue number in the event payload" >&2; exit 1; }

ALLOWED='^(bug|translation|needs-info|needs-repro|possible-duplicate|area:(home|optimize|duplicates|privacy|video|pdf|ocr|settings|right-click|mcp|install))$'
ARGS=()
for label in "$@"; do
  if [[ "$label" =~ $ALLOWED ]]; then
    ARGS+=(--add-label "$label")
  else
    echo "Skipped label not allowed for the bot: $label" >&2
  fi
done
[[ ${#ARGS[@]} -gt 0 ]] || { echo "Error: no allowed labels given" >&2; exit 1; }

gh issue edit "$ISSUE" "${ARGS[@]}"
