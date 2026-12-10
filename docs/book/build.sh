#!/bin/sh
# Builds the documentation site from the files that already live in the repository, so there is
# one source of truth: README.md (the guide), docs/agents.md, the coreutils report, the changelog.
# Needs: mdbook. Output: target/book/
set -eu
cd "$(dirname "$0")"
src=src; rm -rf "$src"; mkdir -p "$src/assets" "$src/badges"
cp ../assets/*.svg "$src/assets/"
cp ../../examples/coreutils/badges/*.svg "$src/badges/"
# The README starts with an HTML banner (logo, badges): the guide starts at its first heading.
awk '/^## /{on=1} on' ../../README.md | sed 's|docs/assets/|assets/|g; s|(examples/coreutils/REPORT.md)|(coreutils-report.md)|g; s|(docs/agents.md)|(agents.md)|g; s|(docs/tutorial.md)|(tutorial.md)|g; s|(docs/comparison.md)|(comparison.md)|g; s|(CHANGELOG.md)|(changelog.md)|g; s|](examples/|](https://github.com/Ybucaille/tests-decide/blob/main/examples/|g; s|](src/|](https://github.com/Ybucaille/tests-decide/blob/main/src/|g; s|](LICENSE|](https://github.com/Ybucaille/tests-decide/blob/main/LICENSE|g' | sed '1i # Guide\n' | sed 's/^##/#/' | awk 'NR==1{print; next} {print}' > "$src/guide.md"
sed 's|docs/assets/|assets/|g' ../agents.md > "$src/agents.md"
cp ../../examples/coreutils/REPORT.md "$src/coreutils-report.md"
cp ../tutorial.md "$src/tutorial.md"
sed "s|(../README.md#|(guide.md#|g" ../comparison.md > "$src/comparison.md"
cp ../../CHANGELOG.md "$src/changelog.md"
cp ../../CONTRIBUTING.md "$src/contributing.md"
cat > "$src/SUMMARY.md" <<'SUM'
# Summary

- [Guide](guide.md)
- [Tutorial: rewrite a tool and prove it](tutorial.md)
- [Use it with an agent](agents.md)
- [How is this different from…](comparison.md)
- [GNU coreutils against uutils](coreutils-report.md)
- [Changelog](changelog.md)
- [Contributing](contributing.md)
SUM
mdbook build
