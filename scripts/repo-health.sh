#!/usr/bin/env bash
# Repository configuration health check (the work protocol, docs/roadmap.md «تشغيل المراحل»).
#
# On 2026-12-10, during M2, `core.bare = true` appeared in .git/config while an agent's worktree
# was being verified and closed, and every git command in the main checkout stopped ("this
# operation must be run in a work tree"). The cause was not established. This script detects that
# and the other settings that silently change what git does to this checkout. It only reads: it
# never repairs. Restoring a setting is a decision reported to Sultan with the evidence.
#
# Run it before starting a phase, after every merge, and after an agent's worktree ends or is
# removed. scripts/ci.sh runs it first.
# Usage: bash scripts/repo-health.sh        exit 0 healthy, 1 a problem (each one printed)
set -uo pipefail
cd "$(dirname "$0")/.."

problems=0
bad() { printf 'repo-health: %s\n' "$*" >&2; problems=$((problems + 1)); }

[ "$(git rev-parse --is-inside-work-tree 2>/dev/null)" = "true" ] \
  || bad "not inside a work tree (git rev-parse --is-inside-work-tree): look at core.bare and core.worktree"

# Settings that must not be set in this repository's own config (.git/config): each one changes which
# files git treats as the checkout, or which hooks run (the git policy forbids changing hooks).
for key in core.bare core.worktree core.hooksPath; do
  value="$(git config --local --get "$key" 2>/dev/null)"
  case "$key:$value" in
    core.bare:|core.bare:false) ;;
    core.worktree:|core.hooksPath:) ;;
    *) bad "$key = '$value' in .git/config (expected: ${key/core.bare/false}; absent for the others)" ;;
  esac
done

# A per-worktree config overrides the shared one when extensions.worktreeConfig is on.
if [ "$(git config --local --get extensions.worktreeConfig 2>/dev/null)" = "true" ]; then
  wt_bare="$(git config --worktree --get core.bare 2>/dev/null)"
  [ -z "$wt_bare" ] || [ "$wt_bare" = "false" ] || bad "core.bare = '$wt_bare' in this worktree's config.worktree"
fi

# HEAD resolves, and the object graph is connected (fast: no blob hashing).
git rev-parse --verify --quiet HEAD >/dev/null || bad "HEAD does not resolve to a commit"
git fsck --connectivity-only --no-dangling --no-progress >/dev/null 2>&1 || bad "git fsck --connectivity-only failed"

# Worktrees git knows about whose folder is gone (leftovers of agents' worktrees).
stale="$(git worktree list --porcelain | awk '/^worktree /{p=$2} /^prunable/{print p}')"
[ -z "$stale" ] || bad "worktrees whose folders are gone (git worktree prune removes them after review): $stale"

if [ "$problems" -gt 0 ]; then
  printf 'repo-health: %d problem(s)\n' "$problems" >&2
  exit 1
fi
echo "repo-health: ok (work tree, core.bare=false, no core.worktree or core.hooksPath override, HEAD and objects connected)"
