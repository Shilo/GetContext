#!/bin/sh
# Prototype: snapshot every repository and worktree under the given parent folders
# into one text stream on stdout, for the snapshot review page beside this file.
#
# Read-only. It takes no locks, writes nothing into any repository and starts no
# network request. It runs through the shell that ships inside Git:
#
#   git -c "alias.snap=!sh docs/spikes/web-snapshot/snap.sh" snap <parent folder>... > out/snapshot.txt
#
# Limits of the prototype: renames show as a delete and an add. Lock files and
# files over 200 kB are listed without their content. Each diff is cut at 400 kB,
# and at most 30 commits and 200 untracked files are read per worktree. A worktree
# whose newest change is older than SNAP_DAYS days (14) is listed without content.
export GIT_OPTIONAL_LOCKS=0 GIT_TERMINAL_PROMPT=0 LC_ALL=C

g() {
  git --no-optional-locks -c gc.auto=0 -c maintenance.auto=false -c core.fsmonitor=false \
    -c core.quotepath=off -c color.ui=false "$@"
}
# Whole files as context, so the page can show any part of a changed file.
full_diff() {
  g "$@" --no-ext-diff --no-textconv --no-renames --full-index -U1000000 -- . \
    ':(exclude)*.lock' ':(exclude)*package-lock.json' ':(exclude)*pnpm-lock.yaml' | head -c 400000
  printf '\n'
}

now=$(date +%s)
oldest=$((now - ${SNAP_DAYS:-14} * 86400))
printf '@@@ snapshot 1 %s\n' "$now"
for parent in "$@"; do
  printf '@@@ root %s\n' "$parent"
  find "$parent" -maxdepth 4 \( -name node_modules -o -name target -o -name .venv -o -name dist \) -prune \
    -o -name .git -type d -print 2>/dev/null
done | while read -r line; do
  case "$line" in '@@@ '*) printf '%s\n' "$line"; continue ;; esac
  repo=${line%/.git}
  base=$(g -C "$repo" symbolic-ref -q --short refs/remotes/origin/HEAD 2>/dev/null)
  if [ -z "$base" ]; then
    for name in main master; do
      g -C "$repo" rev-parse -q --verify "refs/heads/$name" >/dev/null 2>&1 && { base=$name; break; }
    done
  fi
  printf '@@@ repo %s\n' "$repo"
  printf '@@@ base %s\n' "$base"
  g -C "$repo" worktree list --porcelain 2>/dev/null | sed -n 's/^worktree //p' | while read -r wt; do
    [ -d "$wt" ] || continue
    head=$(g -C "$wt" rev-parse -q --verify HEAD 2>/dev/null) || continue
    printf '@@@ worktree %s\n' "$wt"
    status=$(g -C "$wt" status --porcelain=v2 --branch --untracked-files=all 2>/dev/null)
    printf '%s\n' "$status" | grep '^# ' | sed 's/^# /@@@ /'
    printf '@@@ commit %s\n' "$(g -C "$wt" log -1 --format='%H%x09%at%x09%an%x09%ae%x09%s' HEAD)"

    fork=$head
    if [ -n "$base" ]; then
      fork=$(g -C "$wt" merge-base HEAD "$base" 2>/dev/null) || fork=$head
    fi
    printf '@@@ fork %s\n' "$(g -C "$wt" log -1 --format='%H%x09%at%x09%an%x09%ae%x09%s' "$fork")"

    changes=$(printf '%s\n' "$status" | grep -v '^# ')
    [ -n "$changes" ] || [ "$fork" != "$head" ] || continue

    # The newest change: the newest edited file, or the last commit when the folder is clean.
    newest=$(printf '%s\n' "$changes" | sed -n 's/^? //p; s/^1 \([^ ]* \)\{7\}//p' | head -n 50 | while read -r f; do
      stat -c %Y "$wt/$f" 2>/dev/null
    done | sort -n | tail -n 1)
    [ -n "$newest" ] || newest=$(g -C "$wt" log -1 --format=%at HEAD)
    printf '@@@ changed %s\n' "$newest"
    if [ "$newest" -lt "$oldest" ]; then
      printf '@@@ stale\n'
      continue
    fi

    if [ "$fork" != "$head" ]; then
      printf '@@@ commits\n'
      g -C "$wt" log -n 30 --first-parent -m --name-only --format='@@@ commit %H%x09%at%x09%an%x09%ae%x09%s' "$fork..HEAD"
      printf '@@@ committed\n'
      full_diff -C "$wt" diff "$fork" HEAD
    fi

    [ -n "$changes" ] || continue
    printf '@@@ status\n%s\n' "$changes"
    printf '@@@ uncommitted\n'
    full_diff -C "$wt" diff HEAD
    printf '%s\n' "$changes" | sed -n 's/^? //p' | head -n 200 | while read -r f; do
      size=$(wc -c < "$wt/$f" 2>/dev/null || echo 0)
      if [ "$size" -gt 200000 ]; then
        printf '@@@ large %s\n' "$f"
        continue
      fi
      printf '@@@ untracked %s\n' "$f"
      ( cd "$wt" && g diff --no-index --no-ext-diff --no-textconv --full-index -U1000000 -- /dev/null "$f" 2>/dev/null )
    done
  done
done
printf '@@@ end\n'
