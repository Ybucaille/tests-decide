#!/bin/sh
# The tutorial (docs/tutorial.md) as a script: record, catch the first attempt, shrink it, check the fix.
set -eu
export LC_ALL=C   # one locale for the original and the rewrite, so the output is the same everywhere
TD=${TD:-tests-decide}
case $TD in */*) TD=$(cd "$(dirname "$TD")" && pwd)/$(basename "$TD") ;; esac
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
cp "$here"/original.py "$here"/rewrite.awk "$here"/fixed.awk "$here"/tests-decide.toml "$work"/
cd "$work"
$TD record
echo "--- first attempt"
if $TD check --show 1; then echo "the first attempt should have failed"; exit 1; fi
$TD minimize --min-bytes 1
echo "--- after the fix"
sed 's/rewrite.awk/fixed.awk/' tests-decide.toml > t.toml && mv t.toml tests-decide.toml
$TD check
