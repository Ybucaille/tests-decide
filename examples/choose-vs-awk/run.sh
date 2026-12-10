#!/bin/sh
# choose (a Rust "human-friendly cut and awk") against awk (GNU awk 5.2.1 in CI) for field selection,
# on 1000 generated text files per expression. Both read the case on stdin.
# choose is not meant to be an awk clone: this shows where they agree. Needs: tests-decide, choose, awk.
set -eu
export LC_ALL=C
TD=${TD:-tests-decide}
case $TD in */*) TD=$(cd "$(dirname "$TD")" && pwd)/$(basename "$TD") ;; esac
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
# Differences can come from the version or the locale of the reference, so say which it was.
echo "# reference: $(awk -W version 2>&1 | head -1); candidate: $(choose --version); locale: LC_ALL=$LC_ALL"
check() { # name, awk program, choose arguments
  d="$work/$1"; mkdir -p "$d"
  printf '%s' "$2" > "$d/prog.awk"
  cat > "$d/tests-decide.toml" <<TOML
[original]
run = "awk -f prog.awk"
stdin = true
[rewrite]
run = "choose $3"
stdin = true
[cases]
generate = { kind = "lines", count = 1000, max_size = "4KiB", seed = 1 }
TOML
  (cd "$d" && $TD record >/dev/null && printf '%-8s awk %-26s choose %-8s ' "$1" "'$2'" "$3" && $TD check --show 0 | grep -E 'identical' | tr -s ' ' | tr -d '\n'; echo)
}
check first '{print $1}' '0'
check second '{print $2}' '1'
check pair '{print $2, $4}' '1 3'
check last '{print $NF}' '-1'
check range '{for (i=2;i<=4;i++) printf "%s%s", $i, (i<4?" ":"\n")}' '1:3'
