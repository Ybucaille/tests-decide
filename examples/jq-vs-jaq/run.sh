#!/bin/sh
# jq (the C original) against jaq (a Rust rewrite), 1000 generated JSON documents per filter.
# Filters must not contain single or double quotes (they are pasted into TOML and into sh).
# Needs: tests-decide, jq, and jaq on PATH (cargo install jaq --locked).
set -eu
TD=${TD:-tests-decide}
case $TD in */*) TD=$(cd "$(dirname "$TD")" && pwd)/$(basename "$TD") ;; esac
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
# Differences can come from the version or the locale of the reference, so say which it was.
echo "# reference: $(jq --version); candidate: jaq $(jaq --version | cut -d' ' -f2); locale: LC_ALL=${LC_ALL:-unset}"
check() { # name filter...
  d="$work/$1"; mkdir -p "$d"; name=$1; shift
  cat > "$d/tests-decide.toml" <<TOML
[original]
run = "jq -c '$*' {input}"
[rewrite]
run = "jaq -c '$*' {input}"
[cases]
generate = { kind = "json", count = 1000, max_size = "4KiB", seed = 1 }
TOML
  (cd "$d" && $TD record >/dev/null && printf '%-10s jq -c %-36s ' "$name" "'$*'" && $TD check --show 0 | grep -E 'identical' | tr -s ' ' | tr -d '\n'; echo)
}
check identity .
check strings '[.. | strings] | length'
check types '[.. | type]'
check keys 'keys? // empty'
check sum '[.. | numbers] | add'
check sorted '[.. | numbers] | sort'
check numbers '[.. | numbers] | length'
