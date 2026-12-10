#!/bin/sh
# Usage: sh run.sh <layout letter A|B|C|D> <run-name> [steps...]
# Needs playwright-core installed in a scratch folder; point PLAYWRIGHT_CORE at its module directory.
# Uses the installed Edge; no browser download. Screenshots go to DRIVE_OUT (default: %TEMP%\redesign-runs).
# Add DRIVE_QUERY="side=hidden" to start with the sidebar collapsed.
here="$(cd "$(dirname "$0")" && pwd)"
exec node "$here/../drive.mjs" "$@"
