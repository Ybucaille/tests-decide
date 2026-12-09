#!/bin/sh
# Reproduces the "Results" table of the README: GNU coreutils vs uutils.
# Needs: tests-decide and uutils' multicall binary on PATH as `coreutils`
#   cargo install coreutils --version 0.13.0 --locked --no-default-features --features "cat wc cut base64 tr fold nl tac od"
set -eu
TD=${TD:-tests-decide}
UU=${UU:-coreutils}
work=$(mktemp -d)
check() { # name kind stdin gnu-command (uutils = same command prefixed with $UU)
  d="$work/$1"; mkdir -p "$d"
  cat > "$d/tests-decide.toml" <<TOML
[original]
run = "$4"
stdin = $3
[rewrite]
run = "$UU $4"
stdin = $3
[cases]
generate = { kind = "$2", count = 1000, max_size = "8KiB", seed = 1 }
TOML
  (cd "$d" && $TD record >/dev/null && printf '%-28s ' "$1: $4" && $TD check --show 0 | grep -E 'identical|differing' | tr -s ' ' | tr '\n' ' '; echo)
}
check cat bytes false 'cat -A {input}'
check wc bytes false 'wc {input}'
check wc-lines lines true 'wc'
check cut lines false "cut -d' ' -f2,4 {input}"
check base64 bytes false 'base64 {input}'
check fold lines false 'fold -w 17 -s {input}'
check nl lines false 'nl -ba {input}'
check tac lines false 'tac {input}'
check od bytes false 'od -c {input}'
