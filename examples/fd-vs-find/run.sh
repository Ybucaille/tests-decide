#!/bin/sh
# fd (a Rust find alternative) against GNU find, on 200 generated directory trees per query.
# Each case is a text file; its lines become file names (and subdirectories, when they contain a
# `/` after cleaning), so the trees are random but reproducible. Output is sorted: only the set of
# paths is compared. Needs: tests-decide, fd, GNU find.
set -eu
export LC_ALL=C
TD=${TD:-tests-decide}
case $TD in */*) TD=$(cd "$(dirname "$TD")" && pwd)/$(basename "$TD") ;; esac
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
cat > "$work/mk.sh" <<'SH'
# Build tree/ from the lines of $1: up to 40 names; characters other than letters, digits, `_` and `.` become `-`, `_` becomes a directory level.
rm -rf tree && mkdir tree
head -n 40 "$1" | tr -c 'A-Za-z0-9_.\n' '-' | sed 's/^\.*//; s/_/\//g; s/^\/*//; s/\/*$//; s/\/\/*/\//g' | while IFS= read -r p || [ -n "$p" ]; do
  [ -n "$p" ] || continue
  case /$p/ in */../*|*/./*) continue ;; esac
  mkdir -p "tree/$(dirname -- "$p")" 2>/dev/null || continue
  touch -- "tree/$p" 2>/dev/null || true
done
SH
# Differences can come from the version or the locale of the reference, so say which it was.
echo "# reference: $(find --version | head -1); candidate: $(fd --version); locale: LC_ALL=$LC_ALL"
check() { # name, find expression, fd arguments
  d="$work/$1"; mkdir -p "$d"; cp "$work/mk.sh" "$d/"
  printf '%s\n' 'sh mk.sh "$1"' "cd tree && find . $2 | sed 's|^\./||' | sort" > "$d/orig.sh"
  printf '%s\n' 'sh mk.sh "$1"' "cd tree && fd --hidden --no-ignore --color never $3 . | sed 's|^\./||; s|/\$||' | sort" > "$d/rew.sh"
  cat > "$d/tests-decide.toml" <<TOML
[original]
run = "sh orig.sh {input}"
[rewrite]
run = "sh rew.sh {input}"
[cases]
generate = { kind = "lines", count = 200, max_size = "2KiB", seed = 1 }
TOML
  (cd "$d" && $TD record >/dev/null && printf '%-10s find %-26s fd %-14s ' "$1" "$2" "$3" && $TD check --show 0 | grep -E 'identical' | tr -s ' ' | tr -d '\n'; echo)
}
check files '-type f' '--type f'
check dirs '-mindepth 1 -type d' '--type d'
check everything '-mindepth 1' ''
check byname "-type f -name '*a*'" "--type f --glob '*a*'"
check depth1 '-mindepth 1 -maxdepth 1' '--max-depth 1'
