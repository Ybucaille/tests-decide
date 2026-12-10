#!/bin/sh
# Times record and check on a big corpus: 10,000 generated cases through `sha256sum`, at -j 1, 4 and 16.
# The numbers depend on the machine; the README quotes one run. Needs: tests-decide, sha256sum, bc.
set -eu
TD=${TD:-tests-decide}
CASES=${CASES:-10000}
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
cd "$work"
cat > tests-decide.toml <<TOML
[original]
run = "sha256sum {input}"
[rewrite]
run = "sha256sum {input}"
[cases]
generate = { kind = "bytes", count = $CASES, max_size = "8KiB", seed = 1 }
TOML
secs() { s=$(date +%s.%N); "$@" >/dev/null; e=$(date +%s.%N); echo "$e - $s" | bc; }
echo "$CASES cases, $(nproc) CPUs"
for j in 1 4 16; do
  printf -- '-j %-2s  record %6.1fs  check %6.1fs\n' "$j" "$(secs $TD -j $j record --no-rerun)" "$(secs $TD -j $j check)"
done
du -sh .tests-decide | sed 's/\t.*//; s/^/recording + cases on disk: /'
