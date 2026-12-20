#!/usr/bin/env bash
# The triage bot's only way to comment: posts one comment on the issue that triggered the workflow.
# Usage: scripts/github/triage-comment.sh '<one short line for the reporter>' '<yaml triage fields>'
# The script builds the comment so its format is fixed: the human line, the fields in a yaml fence
# (read later by the batch tooling), and the AI disclosure. The workflow caps it at one call per run
# (CLAUDE_CODE_SCRIPT_CAPS), the issue number comes from the event payload, @mentions are defused
# so injected text cannot ping people, and backticks are stripped so the fence cannot be broken.
set -euo pipefail

ISSUE=$(jq -r '.issue.number // empty' "${GITHUB_EVENT_PATH:?GITHUB_EVENT_PATH not set}")
[[ "$ISSUE" =~ ^[0-9]+$ ]] || { echo "Error: no issue number in the event payload" >&2; exit 1; }
[[ $# -eq 2 && -n "$1" && -n "$2" ]] || { echo "Error: pass exactly two arguments: the human line and the yaml fields" >&2; exit 1; }

clean() {
  local s="${1:0:$2}"
  s="${s//\`/}"
  printf '%s' "${s//@/@​}" # zero-width space after @: no notifications
}

LINE=$(clean "$1" 500)
FIELDS=$(clean "$2" 3000)
BODY="$LINE"$'\n\n```yaml\n'"$FIELDS"$'\n```\n\n'"<sub>Automated triage by an AI assistant (Claude). It can be wrong; a person reviews every issue before any work starts.</sub>"

gh issue comment "$ISSUE" --body "$BODY"
