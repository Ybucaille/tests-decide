#!/bin/sh
# A Python script rewritten in Rust (one file, plain rustc) and proven identical on 1000 generated inputs.
# The same original as the tutorial. Needs: tests-decide, python3, rustc.
set -eu
export LC_ALL=C
TD=${TD:-tests-decide}
case $TD in */*) TD=$(cd "$(dirname "$TD")" && pwd)/$(basename "$TD") ;; esac
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
cp "$here"/original.py "$here"/rewrite.rs "$work"/
cd "$work"
rustc -O --edition 2024 rewrite.rs -o rewrite
cat > tests-decide.toml <<'TOML'
[original]
run = "python3 original.py"
stdin = true
[rewrite]
run = "./rewrite"
stdin = true
[cases]
generate = { kind = "lines", count = 1000, max_size = "8KiB", seed = 1 }
TOML
$TD record >/dev/null
$TD check | grep -E 'identical|differing'
