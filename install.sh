#!/bin/sh
# Installs a prebuilt tests-decide from a GitHub release: sh install.sh [VERSION] [DIR]
#   VERSION  a tag like v0.2.0 (default: the latest release)
#   DIR      where to put the binary (default: ~/.local/bin)
# Checks the sha256 published with the release before installing anything.
set -eu
repo=Ybucaille/tests-decide
version=${1:-}
dir=${2:-$HOME/.local/bin}
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  *) echo "no prebuilt binary for $(uname -s) $(uname -m): use cargo install --locked --git https://github.com/$repo" >&2; exit 1 ;;
esac
if [ -z "$version" ]; then
  version=$(curl -fsSL "https://api.github.com/repos/$repo/releases/latest" | sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -n 1)
  [ -n "$version" ] || { echo "no release found for $repo yet: use cargo install --locked --git https://github.com/$repo" >&2; exit 1; }
fi
name=tests-decide-$version-$target
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
base=https://github.com/$repo/releases/download/$version
curl -fsSL -o "$tmp/$name.tar.gz" "$base/$name.tar.gz"
curl -fsSL -o "$tmp/$name.tar.gz.sha256" "$base/$name.tar.gz.sha256"
want=$(cut -d' ' -f1 "$tmp/$name.tar.gz.sha256")
if command -v sha256sum >/dev/null 2>&1; then got=$(sha256sum "$tmp/$name.tar.gz" | cut -d' ' -f1); else got=$(shasum -a 256 "$tmp/$name.tar.gz" | cut -d' ' -f1); fi
[ "$want" = "$got" ] || { echo "checksum mismatch for $name.tar.gz" >&2; exit 1; }
tar -xzf "$tmp/$name.tar.gz" -C "$tmp"
mkdir -p "$dir"
install -m 755 "$tmp/$name/tests-decide" "$dir/tests-decide"
echo "installed tests-decide $version to $dir/tests-decide"
case ":$PATH:" in *":$dir:"*) ;; *) echo "add $dir to your PATH" ;; esac
