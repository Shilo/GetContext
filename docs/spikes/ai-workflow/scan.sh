#!/bin/bash
# read-only scan; prints per-repo stats to repos.tsv
OUT=$1
: > $OUT
find /c/Programming_Files -maxdepth 4 -name .git \( -type d -o -type f \) -not -path '*/node_modules/*' 2>/dev/null | while read g; do
  r=$(dirname "$g")
  G="git --no-optional-locks -C $r"
  $G rev-parse --is-inside-work-tree >/dev/null 2>&1 || continue
  # skip if .git is a file pointing to worktree (linked worktree) -> flag
  linked=0; [ -f "$g" ] && linked=1
  since=$($G log --all --since=2026-05-30 --format='%H' 2>/dev/null | wc -l)
  co=$($G log --all --since=2026-05-30 --format='%B%x00' 2>/dev/null | tr -d '\r' | awk 'BEGIN{RS="\0"} /[Cc]o-[Aa]uthored-[Bb]y:[^\n]*(Claude|anthropic|Codex|openai|Copilot|Cursor|Jules|noreply@anthropic)/{n++} END{print n+0}')
  coc=$($G log --all --since=2026-05-30 --format='%B%x00' 2>/dev/null | tr -d '\r' | awk 'BEGIN{RS="\0"} /Co-Authored-By:[^\n]*Claude/{n++} END{print n+0}')
  gen=$($G log --all --since=2026-05-30 --format='%B%x00' 2>/dev/null | tr -d '\r' | awk 'BEGIN{RS="\0"} /Generated with \[?Claude Code|claude\.com\/claude-code|claude\.ai\/code/{n++} END{print n+0}')
  botauth=$($G log --all --since=2026-05-30 --format='%an <%ae>|%cn' 2>/dev/null | grep -iEc 'claude|codex|copilot|cursor|jules|openai|anthropic|\[bot\]')
  total=$($G rev-list --all --count 2>/dev/null)
  wt=$($G worktree list --porcelain 2>/dev/null | grep -c '^worktree ')
  dirty=$($G status --porcelain=v1 -uno 2>/dev/null | wc -l)
  untr=$($G status --porcelain=v1 -unormal 2>/dev/null | grep -c '^??')
  nbr=$($G for-each-ref --format='%(refname:short)' refs/heads 2>/dev/null | wc -l)
  last=$($G log -1 --all --format=%cs 2>/dev/null)
  echo -e "$r\t$linked\t$total\t$since\t$co\t$coc\t$gen\t$botauth\t$wt\t$dirty\t$untr\t$nbr\t$last" >> $OUT
  $G for-each-ref --format='%(refname:short)' refs/heads refs/remotes 2>/dev/null | sed "s|^|BR\t|" >> ${OUT%.tsv}.branches
  $G worktree list --porcelain 2>/dev/null | grep '^worktree ' | sed "s|^worktree |WT\t$r\t|" >> ${OUT%.tsv}.worktrees
done
