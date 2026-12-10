#!/bin/sh
# uutils diffutils (Rust) against GNU diffutils, on 1000 generated inputs per command.
# Each case is compared with a changed copy of itself (its lines reversed, or its first or last bytes
# cut off), so every case has differences to report. Timestamps in diff headers are blanked.
# Needs: tests-decide, `diffutils` (cargo install diffutils --locked --version 0.6.0), GNU diff and cmp.
set -eu
export LC_ALL=C
TD=${TD:-tests-decide}
case $TD in */*) TD=$(cd "$(dirname "$TD")" && pwd)/$(basename "$TD") ;; esac
UU=${UU:-diffutils}
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
check() { # name, input kind, command that writes the second file to `other`, tool and flags
  d="$work/$1"; mkdir -p "$d"
  printf '%s\n' "$3 \"\$1\" > other" "$4 \"\$1\" other" > "$d/orig.sh"
  printf '%s\n' "$3 \"\$1\" > other" "$UU $4 \"\$1\" other" > "$d/rew.sh"
  cat > "$d/tests-decide.toml" <<'TOML'
[original]
run = "sh orig.sh {input}"
[rewrite]
run = "sh rew.sh {input}"
[cases]
generate = { kind = "KIND", count = 1000, max_size = "4KiB", seed = 1 }
[compare]
replace = [{ pattern = "\\d{4}-\\d\\d-\\d\\d \\d\\d:\\d\\d:\\d\\d(\\.\\d+)? [+-]\\d{4}", with = "TIMESTAMP" }]
TOML
  sed -i "s/KIND/$2/" "$d/tests-decide.toml"
  (cd "$d" && $TD record >/dev/null && printf '%-10s %-6s %-12s ' "$1" "$2" "$4" && $TD check --show 0 | grep -E 'identical' | tr -s ' ' | tr -d '\n'; echo)
}
check diff-normal lines 'tac' 'diff'
check diff-unified lines 'tac' 'diff -u'
check diff-context lines 'tac' 'diff -c'
check diff-brief lines 'tac' 'diff -q'
check cmp bytes 'head -c 100' 'cmp'
check cmp-list bytes 'tail -c 100' 'cmp -l'
