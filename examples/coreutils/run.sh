#!/bin/sh
# Reproduces the "Results" table of the README: GNU coreutils vs uutils.
# A command may contain `@UU@ ` where the uutils binary goes (default: at the start).
# Set BADGES=dir to also write one proof badge (SVG) per command there.
# Needs: tests-decide and uutils' multicall binary on PATH as `coreutils`
#   cargo install coreutils --version 0.13.0 --locked --no-default-features --features "cat wc cut base64 tr fold nl tac od sort uniq head tail expand unexpand md5sum sha256sum sha1sum sha512sum b2sum cksum paste seq printf comm join fmt numfmt split sum base32 basenc tsort shuf factor pr dirname basename expr ptx csplit"
set -eu
# Counts and sort orders depend on the locale: fix it, so the numbers are the same everywhere.
export LC_ALL=C
TD=${TD:-tests-decide}
case $TD in */*) TD=$(cd "$(dirname "$TD")" && pwd)/$(basename "$TD") ;; esac
UU=${UU:-coreutils}
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
# Differences can come from the version or the locale of the reference, so say which it was.
echo "# reference: $(sort --version | head -1); candidate: $($UU sort --version | head -1); locale: LC_ALL=$LC_ALL"
check() { # name kind stdin gnu-command (uutils = same command prefixed with $UU)
  case "$4" in *@UU@*) ;; *) set -- "$1" "$2" "$3" "@UU@ $4" ;; esac
  orig="${4%%@UU@ *}${4#*@UU@ }"; rew="${4%%@UU@ *}$UU ${4#*@UU@ }"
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
  (cd "$d" && $TD record >/dev/null && printf '%-34s ' "$1: $orig" && { $TD check --show 0 | grep -E 'identical|differing' | tr -s ' ' | tr '\n' ' '; echo; \
    if [ -n "${BADGES:-}" ]; then mkdir -p "$BADGES" && $TD badge --out "$BADGES/$1.svg" --label "uutils $1 = GNU" >/dev/null; fi; })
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
check tr-upper lines true 'tr a-z A-Z'
check tr-delete lines true "tr -d '0-9 '"
check sort-n lines false 'LC_ALL=C @UU@ sort -n {input}'
check sort-u lines false 'LC_ALL=C @UU@ sort -u {input}'
check sort-r lines false 'LC_ALL=C @UU@ sort -r {input}'
check uniq-d lines false 'LC_ALL=C @UU@ uniq -d {input}'
check head-c bytes false 'head -c 100 {input}'
check tail-c bytes false 'tail -c 100 {input}'
check cut-c lines false 'cut -c2-9 {input}'
check fmt lines false 'fmt -w 30 {input}'
check comm lines false 'LC_ALL=C @UU@ comm {input} {input}'
check join lines false 'LC_ALL=C @UU@ join {input} {input}'
check tsort lines false 'tsort {input}'
check base32 bytes false 'base32 {input}'
check sha1sum bytes false 'sha1sum {input}'
check sha512sum bytes false 'sha512sum {input}'
check b2sum bytes false 'b2sum {input}'
check sum bytes false 'sum {input}'
check factor lines true 'factor'
check numfmt lines true 'numfmt --to=iec'
check seq lines false 'seq 1 $(wc -l < {input})'
check printf bytes false "@UU@ printf '%08.3f|%x|%o\n' \$(wc -c < {input}) \$(wc -c < {input}) \$(wc -c < {input})"
