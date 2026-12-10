#!/bin/sh
# The tutorial (docs/tutorial.md) as a script: record, catch the first attempt, shrink it, check the fix.
set -eu
TD=${TD:-tests-decide}
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
cp "$(dirname "$0")"/original.py "$(dirname "$0")"/rewrite.awk "$(dirname "$0")"/fixed.awk "$(dirname "$0")"/tests-decide.toml "$work"/
cd "$work"
$TD record
echo "--- first attempt"
if $TD check --show 1; then echo "the first attempt should have failed"; exit 1; fi
$TD minimize --min-bytes 1
echo "--- after the fix"
sed -i 's/rewrite.awk/fixed.awk/' tests-decide.toml
$TD check
