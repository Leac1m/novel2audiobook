#!/usr/bin/env bash
# Fails if regenerating the ts-rs bindings changes anything (they must be committed).
set -euo pipefail
cd "$(dirname "$0")/.."
cargo test --workspace export_bindings --quiet >/dev/null
# Compare the working tree with what is staged or committed, and look for new files.
if ! git diff --quiet -- apps/desktop/src/bindings || [ -n "$(git ls-files --others --exclude-standard -- apps/desktop/src/bindings)" ]; then
  echo "The generated bindings are out of date. Run \`pnpm bindings\` and commit the result." >&2
  git status --short -- apps/desktop/src/bindings >&2
  exit 1
fi
echo "bindings are current"
