#!/bin/sh
# Do the Git mechanics behind the redesign hold? Runs in a fresh temporary repository with its own
# Git configuration. It touches no other repository and no global configuration.
#   sh worktree-mechanics.sh
# Prints PASS or FAIL per question. Leaves nothing behind.
set -u
W="$(mktemp -d)"
trap 'rm -rf "$W"' EXIT
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL="$W/gitconfig" GIT_TERMINAL_PROMPT=0
git config --global user.name spike
git config --global user.email spike@example.invalid
git config --global core.autocrlf true
git config --global init.defaultBranch main
git config --global advice.detachedHead false

say() { if [ "$2" = "$3" ]; then echo "PASS  $1"; else echo "FAIL  $1  (got: $2, expected: $3)"; fi; }
A="$W/app"
git init -q "$A"
printf 'one\ntwo\n' > "$A/a.txt"; printf 'keep\n' > "$A/b.txt"
git -C "$A" add -A && git -C "$A" commit -qm "Initial"
git -C "$A" worktree add -q "$W/wt-nav" -b t3/nav-polish
git -C "$A" worktree add -q --detach "$W/wt-codex"

# 1. One call maps every branch to the folder that has it checked out.
map="$(git -C "$A" for-each-ref --format='%(refname:short)=%(worktreepath)' refs/heads | grep -c '=.')"
say "for-each-ref %(worktreepath) names the folder of each checked-out branch" "$map" "2"

# 2. Git refuses to switch a folder to a branch another folder holds.
err="$(git -C "$A" switch t3/nav-polish 2>&1)"; code=$?
case "$err" in *"already used by worktree"*) hit=yes ;; *) hit=no ;; esac
say "switching to a branch held by another folder is refused, with the folder named" "$code-$hit" "128-yes"

# 3. A review mark keyed to the blob survives the agent committing the file.
N="$W/wt-nav"
printf 'one\nTWO\n' > "$N/a.txt"
before="$(git -C "$N" hash-object a.txt)"
git -C "$N" commit -qam "Polish nav"
after="$(git -C "$N" rev-parse HEAD:a.txt)"
say "the blob ID of an uncommitted file equals the blob at HEAD after the commit" "$before" "$after"

# 4. A reviewed file that is edited again gets a new blob ID.
printf 'one\nTWO\nthree\n' > "$N/a.txt"
again="$(git -C "$N" hash-object a.txt)"
if [ "$again" != "$before" ]; then r=changed; else r=same; fi
say "editing a reviewed file again changes its blob ID" "$r" "changed"
git -C "$N" checkout -q -- a.txt

# 5. The diff against the merge base is one continuous view across a commit.
printf 'keep\nmore\n' > "$N/b.txt"
base="$(git -C "$N" merge-base HEAD main)"
d1="$(git -C "$N" diff --raw "$base" | awk '{print $4, $6}')"
git -C "$N" commit -qam "Extend b"
d2="$(git -C "$N" diff --raw "$base" | awk '{print $4, $6}' )"
n1="$(printf '%s\n' "$d1" | awk '{print $2}' | sort | tr '\n' ' ')"; n2="$(printf '%s\n' "$d2" | awk '{print $2}' | sort | tr '\n' ' ')"
say "diff <merge-base> lists the same files before and after the commit" "$n1" "$n2"

# 6. Untracked files are missing from that diff until they are committed.
printf 'new\n' > "$N/c.txt"
in_diff="$(git -C "$N" diff --name-only "$base" | grep -c '^c.txt$')"
in_status="$(git -C "$N" status --porcelain | grep -c '^?? c.txt$')"
say "an untracked file is absent from the diff and present in status" "$in_diff-$in_status" "0-1"

# 7. Commit times can be read per folder.
t="$(git -C "$N" reflog -1 --format=%ct HEAD)"
case "$t" in ''|*[!0-9]*) ok=no ;; *) ok=yes ;; esac
say "the per-folder reflog gives the time of the last commit" "$ok" "yes"

# 8. A detached folder has no trustworthy branch-like name.
name="$(git -C "$W/wt-codex" name-rev --name-only HEAD)"
real="$(git -C "$W/wt-codex" symbolic-ref -q --short HEAD || echo none)"
say "a detached folder has no branch (symbolic-ref is empty)" "$real" "none"
echo "NOTE  name-rev calls that detached folder \"$name\": a nearby ref, not its branch. Do not show it."
