#!/bin/sh
# Two ways to integrate the same signal (awk, one JSON state per step) differ in the last digits.
# Byte for byte, almost every case fails; with stdout = "jsonl" and json_tolerance = 1e-9 they match,
# and a real bug (a dropped step size) is still caught and named.
# Needs: tests-decide, awk.
set -eu
TD=${TD:-tests-decide}
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
cd "$work"
cat > orig.awk <<'AWK'
{ x += $1 * 0.1; v = v * 0.99 + $1; printf "{\"t\":%d,\"x\":%.17g,\"v\":%.17g}\n", NR, x, v }
AWK
cat > fast.awk <<'AWK'
{ x = (x * 10 + $1) / 10; v = v - v * 0.01 + $1; printf "{\"v\":%.17g,\"t\":%d,\"x\":%.17g}\n", v, NR, x }
AWK
cat > buggy.awk <<'AWK'
{ x += $1 * 0.1; v = v * 0.99 + $1; if (NR == 7) v += 0.001; printf "{\"t\":%d,\"x\":%.17g,\"v\":%.17g}\n", NR, x, v }
AWK
mkdir cases
awk 'BEGIN{srand(3); for(f=0;f<50;f++){ n=20+int(rand()*20); for(j=0;j<n;j++) print int(rand()*100) > sprintf("cases/%02d.txt",f) } }'
config() { # compare section, rewrite script
  cat > tests-decide.toml <<TOML
[original]
run = "awk -f orig.awk {input}"
[rewrite]
run = "awk -f $2 {input}"
[cases]
inputs = "cases/*.txt"
[compare]
$1
TOML
}
run() { $TD record >/dev/null; $TD check --show 0 | grep -E 'identical' | tr -s ' ' | tr -d '\n'; echo; }
printf 'bytes, reordered keys and last-digit noise:  '; config 'stdout = "exact"' fast.awk; run || true
printf 'jsonl, tolerance 1e-9:                       '; config 'stdout = "jsonl"
json_tolerance = 1e-9' fast.awk; run
printf 'jsonl, tolerance 1e-9, a 0.001 bug at t=7:   '; config 'stdout = "jsonl"
json_tolerance = 1e-9' buggy.awk; run || true
