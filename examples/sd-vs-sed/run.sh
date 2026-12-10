#!/bin/sh
# sd (a Rust find-and-replace tool) against GNU sed -E, on 1000 generated text files per rule.
# Both read the case on stdin and print the result (given a file argument, sd edits it in place).
# sd is not meant to be a sed clone: this shows where the two differ in practice.
# Needs: tests-decide, sd, GNU sed.
set -eu
TD=${TD:-tests-decide}
case $TD in */*) TD=$(cd "$(dirname "$TD")" && pwd)/$(basename "$TD") ;; esac
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
# Differences can come from the version or the locale of the reference, so say which it was.
echo "# reference: $(sed --version | head -1); candidate: $(sd --version); locale: sed runs with LC_ALL=C"
check() { # name, sed expression, sd pattern, sd replacement (single-quote them all)
  d="$work/$1"; mkdir -p "$d"
  printf '%s' "$2" > "$d/sed.expr"; printf '%s' "$3" > "$d/sd.find"; printf '%s' "$4" > "$d/sd.repl"
  printf '%s\n' 'LC_ALL=C sed -E "$(cat sed.expr)"' > "$d/orig.sh"
  printf '%s\n' 'sd "$(cat sd.find)" "$(cat sd.repl)"' > "$d/rew.sh"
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
  (cd "$d" && $TD record >/dev/null && printf '%-9s sed -E %-26s sd %-16s ' "$1" "'$2'" "'$3' '$4'" && $TD check --show 0 | grep -E 'identical' | tr -s ' ' | tr -d '\n'; echo)
}
check literal 's/ab/X/g' 'ab' 'X'
check class 's/[0-9]+/#/g' '[0-9]+' '#'
check anchored 's/^(.)/>\1/' '^(.)' '>$1'
check spaces 's/ +/ /g' ' +' ' '
check groups 's/([a-z])([A-Z])/\2\1/g' '([a-z])([A-Z])' '$2$1'
check dollar 's/a/$/g' 'a' '$$'
check emptymatch 's/x*/-/g' 'x*' '-'
