#!/bin/sh
# bat (a Rust "cat with wings") against GNU cat, on 1000 generated inputs per mode.
# bat is not meant to be a cat clone: with its output on a pipe it behaves like cat, and this shows
# how far that gets and where its formatting flags start. Needs: tests-decide, bat, GNU cat.
set -eu
export LC_ALL=C
TD=${TD:-tests-decide}
case $TD in */*) TD=$(cd "$(dirname "$TD")" && pwd)/$(basename "$TD") ;; esac
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
# Differences can come from the version or the locale of the reference, so say which it was.
echo "# reference: $(cat --version | head -1); candidate: $(bat --version); locale: LC_ALL=$LC_ALL"
check() { # name, kind, cat flags, bat flags
  d="$work/$1"; mkdir -p "$d"
  cat > "$d/tests-decide.toml" <<TOML
[original]
run = "cat $3 {input}"
[rewrite]
run = "bat --no-config --color never --paging never $4 {input}"
[cases]
generate = { kind = "$2", count = 1000, max_size = "8KiB", seed = 1 }
TOML
  (cd "$d" && $TD record >/dev/null && printf '%-10s %-6s cat %-6s bat %-24s ' "$1" "$2" "$3" "$4" && $TD check --show 0 | grep -E 'identical' | tr -s ' ' | tr -d '\n'; echo)
}
check plain-text lines '' '--plain'
check plain-bin bytes '' '--plain'
check show-all bytes '-A' '--show-all --plain'
check numbers lines '-n' '--number --style=numbers'
