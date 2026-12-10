#!/bin/sh
# uutils diffutils (Rust) against GNU diffutils, on 1000 generated inputs per command.
# Each case is compared with a changed copy of itself (a line appended after reversing its lines, a
# byte appended, or a byte prepended), so every case has a difference to report. Timestamps in
# diff headers are blanked, both the ISO form and the ctime form that GNU uses for `diff -c` in the POSIX locale. SHOW=1 prints the first failing case of each row instead of the counts. The scripts use the fixed file name `other`: run with -j 1 (the default).
# Needs: tests-decide, `diffutils` (cargo install diffutils --locked --version 0.6.0), GNU diff and cmp.
set -eu
# The locale changes GNU's output (diff -c dates, the quotes in messages): the default is the POSIX
# locale, where messages are plain ASCII; try LOCALE=C.UTF-8 to see the difference.
export LC_ALL=${LOCALE:-C}
TD=${TD:-tests-decide}
case $TD in */*) TD=$(cd "$(dirname "$TD")" && pwd)/$(basename "$TD") ;; esac
UU=${UU:-diffutils}
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
# Differences can come from the version or the locale of the reference, so say which it was.
echo "# reference: $(diff --version | head -1); candidate: uutils diffutils (its binary has no --version; see README for the pinned version); locale: LC_ALL=$LC_ALL"
check() { # name, input kind, command that writes the second file to `other`, tool and flags
  d="$work/$1"; mkdir -p "$d"
  case $3 in
    rev_x) make='{ tac "$1"; echo x; } > other' ;;
    append_x) make='{ cat "$1"; printf x; } > other' ;;
    prepend_z) make='{ printf Z; cat "$1"; } > other' ;;
  esac
  printf '%s\n' "$make" "$4 \"\$1\" other" > "$d/orig.sh"
  printf '%s\n' "$make" "$UU $4 \"\$1\" other" > "$d/rew.sh"
  cat > "$d/tests-decide.toml" <<TOML
[original]
run = "sh orig.sh {input}"
[rewrite]
run = "sh rew.sh {input}"
[cases]
generate = { kind = "$2", count = 1000, max_size = "4KiB", seed = 1 }
[compare]
replace = [{ pattern = "\\\\d{4}-\\\\d\\\\d-\\\\d\\\\d \\\\d\\\\d:\\\\d\\\\d:\\\\d\\\\d(\\\\.\\\\d+)? [+-]\\\\d{4}", with = "TIMESTAMP" }, { pattern = "[A-Z][a-z]{2} [A-Z][a-z]{2} [ 0-9]\\\\d \\\\d\\\\d:\\\\d\\\\d:\\\\d\\\\d \\\\d{4}", with = "TIMESTAMP" }]
TOML
  (cd "$d" && $TD record >/dev/null && printf '%-10s %-6s %-12s ' "$1" "$2" "$4" && if [ -n "${SHOW:-}" ]; then $TD check --show "$SHOW" | grep -v '^$' | head -30; else $TD check --show 0 | grep -E 'identical' | tr -s ' ' | tr -d '\n'; echo; fi)
}
check diff-normal lines 'rev_x' 'diff'
check diff-unified lines 'rev_x' 'diff -u'
check diff-context lines 'rev_x' 'diff -c'
check diff-brief lines 'rev_x' 'diff -q'
check cmp-eof bytes 'append_x' 'cmp'
check cmp-byte bytes 'prepend_z' 'cmp'
check cmp-list bytes 'prepend_z' 'cmp -l'
