#!/bin/sh
# ripgrep against GNU grep -E on 1000 generated text files per flag set; both read the case on stdin.
# ripgrep is not meant to be a grep clone: this shows where they differ in practice.
# Needs: tests-decide, rg (ripgrep), GNU grep.
set -eu
TD=${TD:-tests-decide}
case $TD in */*) TD=$(cd "$(dirname "$TD")" && pwd)/$(basename "$TD") ;; esac
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
# Differences can come from the version or the locale of the reference, so say which it was.
echo "# reference: $(grep --version | head -1); candidate: $(rg --version | head -1); locale: grep runs with LC_ALL=C"
check() { # name, grep flags, rg flags, pattern (single-quote them all)
  d="$work/$1"; mkdir -p "$d"
  printf '%s' "$4" > "$d/pattern"
  printf '%s\n' "LC_ALL=C grep -E $2 -e \"\$(cat pattern)\"" > "$d/orig.sh"
  printf '%s\n' "rg --no-config --color never $3 -e \"\$(cat pattern)\"" > "$d/rew.sh"
  cat > "$d/tests-decide.toml" <<TOML
[original]
run = "sh orig.sh"
stdin = true
[rewrite]
run = "sh rew.sh"
stdin = true
[cases]
generate = { kind = "lines", count = 1000, max_size = "4KiB", seed = 1 }
TOML
  (cd "$d" && $TD record >/dev/null && printf '%-10s grep -E %-8s rg %-8s %-12s ' "$1" "$2" "$3" "'$4'" && $TD check --show 0 | grep -E 'identical' | tr -s ' ' | tr -d '\n'; echo)
}
check literal '' '' 'ab'
check lineno '-n' '-n' 'ab'
check class '-n' '-n' '[0-9]+'
check anchored '-n' '-n' '^a|b$'
check icase '-n -i' '-n -i' 'ab'
check word '-n -w' '-n -w' 'ab'
check count '-c' '-c' 'a'
check invert '-n -v' '-n -v' 'ab'
check only '-o' '-o' '[a-z]+'
