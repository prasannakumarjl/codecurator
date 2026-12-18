#!/bin/sh
# Curator installer for macOS and Linux: downloads the `curator` binary for this machine from GitHub Releases,
# checks it against the release's SHA256SUMS.txt and puts it in ~/.local/bin.
#
#   curl -fsSL https://prasannakumarjl.github.io/codecurator/install.sh | sh
#
# Environment: CURATOR_VERSION (e.g. v0.1.0; default: the newest release),
#              CURATOR_INSTALL_DIR (default: ~/.local/bin).
set -eu

REPO="prasannakumarjl/codecurator"

say() { printf '%s\n' "curator: $*"; }
fail() { printf '%s\n' "curator: $*" >&2; exit 1; }

fetch() { # url [output]
  if command -v curl >/dev/null 2>&1; then
    if [ $# -eq 2 ]; then curl -fsSL "$1" -o "$2"; else curl -fsSL "$1"; fi
  elif command -v wget >/dev/null 2>&1; then
    if [ $# -eq 2 ]; then wget -qO "$2" "$1"; else wget -qO- "$1"; fi
  else
    fail "needs curl or wget"
  fi
}

main() {
  case "$(uname -s)" in
    Darwin) os=apple-darwin ;;
    Linux) os=unknown-linux-musl ;;
    *) fail "this installer is for macOS and Linux; on Windows run: irm https://prasannakumarjl.github.io/codecurator/install.ps1 | iex" ;;
  esac
  case "$(uname -m)" in
    arm64 | aarch64) arch=aarch64 ;;
    x86_64 | amd64) arch=x86_64 ;;
    *) fail "no prebuilt binary for $(uname -m); try: npm i -g codecurator" ;;
  esac
  target="$arch-$os"

  version="${CURATOR_VERSION:-}"
  if [ -z "$version" ]; then
    version=$(fetch "https://api.github.com/repos/$REPO/releases?per_page=1" |
      sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -n 1)
    [ -n "$version" ] || fail "could not find the newest release (GitHub API limit?); set CURATOR_VERSION=v0.1.0"
  fi

  dir="${CURATOR_INSTALL_DIR:-$HOME/.local/bin}"
  name="curator-$version-$target"
  base="https://github.com/$REPO/releases/download/$version"
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT

  say "downloading $name"
  fetch "$base/$name.tar.gz" "$tmp/$name.tar.gz" || fail "download failed: $base/$name.tar.gz"
  fetch "$base/SHA256SUMS.txt" "$tmp/SHA256SUMS.txt" || fail "download failed: $base/SHA256SUMS.txt"

  expected=$(awk -v f="$name.tar.gz" '$2 == f || $2 == "*"f { print $1 }' "$tmp/SHA256SUMS.txt")
  if command -v sha256sum >/dev/null 2>&1; then
    actual=$(sha256sum "$tmp/$name.tar.gz" | awk '{ print $1 }')
  else
    actual=$(shasum -a 256 "$tmp/$name.tar.gz" | awk '{ print $1 }')
  fi
  [ -n "$expected" ] && [ "$expected" = "$actual" ] || fail "checksum mismatch for $name.tar.gz; nothing installed"

  tar -xzf "$tmp/$name.tar.gz" -C "$tmp"
  mkdir -p "$dir"
  cp "$tmp/$name/curator" "$dir/curator.tmp"
  chmod 755 "$dir/curator.tmp"
  mv -f "$dir/curator.tmp" "$dir/curator"
  say "installed $("$dir/curator" --version) to $dir/curator"

  case ":$PATH:" in
    *":$dir:"*) say "try it: curator check --all" ;;
    *)
      case "${SHELL:-}" in
        */zsh) rc="~/.zshrc" ;;
        */bash) rc="~/.bashrc" ;;
        *) rc="your shell's startup file" ;;
      esac
      say "$dir is not on your PATH. Add this line to $rc, then open a new terminal:"
      printf '\n  export PATH="%s:$PATH"\n\n' "$dir"
      ;;
  esac
}

main "$@"
