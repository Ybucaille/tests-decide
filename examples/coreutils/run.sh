#!/bin/sh
# Reproduces the "Results" table of the README: GNU coreutils vs uutils.
# A command may contain `@UU@ ` where the uutils binary goes (default: at the start).
# Needs: tests-decide and uutils' multicall binary on PATH as `coreutils`
#   cargo install coreutils --version 0.13.0 --locked --no-default-features --features "cat wc cut base64 tr fold nl tac od sort uniq head tail expand unexpand md5sum sha256sum sha1sum cksum paste"
set -eu
TD=${TD:-tests-decide}
UU=${UU:-coreutils}
work=$(mktemp -d)
check() { # name kind stdin gnu-command (uutils = same command prefixed with $UU)
  case "$4" in *@UU@*) ;; *) set -- "$1" "$2" "$3" "@UU@ $4" ;; esac
  orig=$(printf '%s' "$4" | sed 's/@UU@ //'); rew=$(printf '%s' "$4" | sed "s|@UU@ |$UU |")
  d="$work/$1"; mkdir -p "$d"
  cat > "$d/tests-decide.toml" <<TOML
[original]
run = "$orig"
stdin = $3
[rewrite]
run = "$rew"
stdin = $3
[cases]
generate = { kind = "$2", count = 1000, max_size = "8KiB", seed = 1 }
TOML
  (cd "$d" && $TD record >/dev/null && printf '%-34s ' "$1: $orig" && $TD check --show 0 | grep -E 'identical|differing' | tr -s ' ' | tr '\n' ' '; echo)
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
check sort lines false 'LC_ALL=C @UU@ sort {input}'
check uniq lines false 'LC_ALL=C @UU@ uniq -c {input}'
check head lines false 'head -n 3 {input}'
check tail lines false 'tail -n 3 {input}'
check expand lines false 'expand -t 4 {input}'
check unexpand lines false 'unexpand -a {input}'
check paste lines false 'paste -s -d, {input}'
check md5sum bytes false 'md5sum {input}'
check sha256sum bytes false 'sha256sum {input}'
check cksum bytes false 'cksum {input}'
