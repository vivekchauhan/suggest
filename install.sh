#!/usr/bin/env bash
# Install or upgrade suggest on Omarchy:
#   curl -fsSL https://raw.githubusercontent.com/vivekchauhan/suggest/main/install.sh | bash
set -euo pipefail

releases=https://github.com/vivekchauhan/suggest/releases/latest/download
tmp=

die() { echo "suggest: $*" >&2; exit 1; }

is_omarchy() {
  [[ -d $HOME/.local/share/omarchy ]] && return
  command -v omarchy-version >/dev/null && return
  grep -qE '^ID="?omarchy"?$' /etc/os-release 2>/dev/null
}

main() {
  is_omarchy || die "this installer only supports Omarchy (https://omarchy.org), so it was cancelled. To build from source, see https://github.com/vivekchauhan/suggest#build-from-source"
  local arch
  arch=$(uname -m)
  [[ $arch == x86_64 || $arch == aarch64 ]] || die "only x86_64 and aarch64 are supported, not $arch"
  local asset=suggest-$arch-linux

  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  echo "Downloading suggest..."
  curl -fsSL -o "$tmp/$asset" "$releases/$asset"
  curl -fsSL -o "$tmp/$asset.sha256" "$releases/$asset.sha256"
  (cd "$tmp" && sha256sum --quiet -c "$asset.sha256") || die "checksum mismatch, nothing installed"

  install -Dm755 "$tmp/$asset" "$HOME/.local/bin/suggest"
  echo "Installed $("$HOME/.local/bin/suggest" --version) to ~/.local/bin/suggest"

  # Any mention counts, so a commented-out line stays disabled.
  if grep -qF 'suggest init bash' "$HOME/.bashrc" 2>/dev/null; then
    echo "suggest is already loaded from ~/.bashrc"
  else
    # shellcheck disable=SC2016 # the $(...) is for bash to expand at startup
    printf '\n# suggest: grey history autosuggestions\n%s\n' 'eval "$(suggest init bash)"' >>"$HOME/.bashrc"
    echo "Added suggest to the end of ~/.bashrc"
  fi
  echo "Open a new terminal, or run: exec bash"
}

main "$@"
